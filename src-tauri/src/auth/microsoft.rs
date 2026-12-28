use crate::auth::yggdrasil::format_uuid_hyphenated;
use crate::config::models::{AccountKind, AccountMeta};
use crate::config::secrets::MicrosoftTokens;
use crate::error::LauncherError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const MS_SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone)]
pub struct MicrosoftEndpoints {
    pub device_code_url: String,
    pub token_url: String,
    pub authorize_url: String,
    pub xbl_url: String,
    pub xsts_url: String,
    pub mc_login_url: String,
    pub mc_profile_url: String,
}

impl MicrosoftEndpoints {
    pub fn production() -> Self {
        Self {
            device_code_url:
                "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode".into(),
            token_url: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
            authorize_url:
                "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize".into(),
            xbl_url: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts_url: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            mc_login_url:
                "https://api.minecraftservices.com/authentication/login_with_xbox".into(),
            mc_profile_url: "https://api.minecraftservices.com/minecraft/profile".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodePrompt {
    pub user_code: String,
    pub verification_uri: String,
    pub device_code: String,
    pub interval_secs: u64,
    pub expires_in_secs: u64,
}

pub fn pkce_s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn generate_random_urlsafe(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn parse_oauth_callback_query(
    request_line: &str,
    expected_state: &str,
) -> Result<String, LauncherError> {
    let target = request_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| LauncherError::Auth("回调 HTTP 请求格式无效".into()))?;
    let parsed = Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|e| LauncherError::Auth(format!("解析回调参数失败: {e}")))?;

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;
    let mut error_desc: Option<String> = None;

    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            "error_description" => error_desc = Some(v.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = error {
        return Err(LauncherError::Auth(format!(
            "微软授权被拒绝 ({err}): {}",
            error_desc.unwrap_or_default()
        )));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(LauncherError::Auth("OAuth state 校验不匹配，已中止登录".into()));
    }
    code.ok_or_else(|| LauncherError::Auth("回调中缺少授权码 code".into()))
}

fn validate_client_id(client_id: &str) -> Result<&str, LauncherError> {
    let trimmed = client_id.trim();
    if trimmed.is_empty() {
        return Err(LauncherError::InvalidInput(
            "请先在「设置」中填写通过 Mojang 审核（aka.ms/mce-reviewappid）的微软应用 Client ID"
                .into(),
        ));
    }
    Ok(trimmed)
}

pub async fn start_device_code(
    client: &reqwest::Client,
    client_id: &str,
) -> Result<DeviceCodePrompt, LauncherError> {
    let cid = validate_client_id(client_id)?;
    let ep = MicrosoftEndpoints::production();
    let resp = client
        .post(&ep.device_code_url)
        .form(&[("client_id", cid), ("scope", MS_SCOPE)])
        .send()
        .await?;
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "请求微软设备码失败: {text}"
        )));
    }
    let val: serde_json::Value = resp.json().await?;
    Ok(DeviceCodePrompt {
        user_code: val["user_code"]
            .as_str()
            .ok_or_else(|| LauncherError::Auth("响应缺少 user_code".into()))?
            .to_string(),
        verification_uri: val["verification_uri"]
            .as_str()
            .unwrap_or("https://www.microsoft.com/link")
            .to_string(),
        device_code: val["device_code"]
            .as_str()
            .ok_or_else(|| LauncherError::Auth("响应缺少 device_code".into()))?
            .to_string(),
        interval_secs: val["interval"].as_u64().unwrap_or(5).max(1),
        expires_in_secs: val["expires_in"].as_u64().unwrap_or(900),
    })
}

pub async fn poll_device_code_and_login(
    client: &reqwest::Client,
    client_id: &str,
    prompt: &DeviceCodePrompt,
) -> Result<(AccountMeta, MicrosoftTokens), LauncherError> {
    let cid = validate_client_id(client_id)?;
    let ep = MicrosoftEndpoints::production();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(prompt.expires_in_secs);
    let mut interval = Duration::from_secs(prompt.interval_secs);

    loop {
        if tokio::time::Instant::now() >= deadline {
            return Err(LauncherError::Auth("微软设备码登录已超时，请重试".into()));
        }
        tokio::time::sleep(interval).await;

        let resp = client
            .post(&ep.token_url)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", cid),
                ("device_code", prompt.device_code.as_str()),
            ])
            .send()
            .await?;
        let val: serde_json::Value = resp.json().await?;
        if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
            match err {
                "authorization_pending" => continue,
                "slow_down" => {
                    interval += Duration::from_secs(5);
                    continue;
                }
                "expired_token" => {
                    return Err(LauncherError::Auth("设备码已过期，请重新获取".into()));
                }
                "authorization_declined" => {
                    return Err(LauncherError::Auth("用户取消了微软登录授权".into()));
                }
                other => {
                    let desc = val["error_description"].as_str().unwrap_or("");
                    return Err(LauncherError::Auth(format!(
                        "微软设备码轮询错误 ({other}): {desc}"
                    )));
                }
            }
        }
        let ms_access = val["access_token"]
            .as_str()
            .ok_or_else(|| LauncherError::Auth("微软令牌响应缺少 access_token".into()))?;
        let ms_refresh = val["refresh_token"].as_str().unwrap_or("");
        return complete_mc_chain_with_endpoints(client, ms_access, ms_refresh, &ep).await;
    }
}

pub async fn accept_oauth_callback(
    listener: &TcpListener,
    callback_path: &str,
    expected_state: &str,
) -> Result<String, LauncherError> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(LauncherError::Auth("等待浏览器登录回调超时（180 秒）".into()));
        }
        let (mut socket, _) = tokio::time::timeout(remaining, listener.accept())
            .await
            .map_err(|_| LauncherError::Auth("等待浏览器登录回调超时（180 秒）".into()))??;

        let mut buf = vec![0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => continue,
        };
        let request_text = String::from_utf8_lossy(&buf[..n]);
        let first_line = request_text.lines().next().unwrap_or("");
        let target = first_line.split_whitespace().nth(1).unwrap_or("");
        let req_path = target.split('?').next().unwrap_or("");

        if req_path != callback_path {
            let not_found =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = socket.write_all(not_found.as_bytes()).await;
            let _ = socket.shutdown().await;
            continue;
        }

        let code_res = parse_oauth_callback_query(first_line, expected_state);
        let html = if code_res.is_ok() {
            "<html><body style='font-family:sans-serif;text-align:center;padding:48px'><h2>登录授权已接收</h2><p>你可以关闭此标签页并返回 MC 启动器。</p></body></html>"
        } else {
            "<html><body style='font-family:sans-serif;text-align:center;padding:48px'><h2>登录授权失败</h2><p>请返回 MC 启动器查看具体错误信息。</p></body></html>"
        };
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = socket.write_all(response.as_bytes()).await;
        let _ = socket.shutdown().await;
        return code_res;
    }
}

pub async fn login_with_auth_code_pkce<F>(
    client: &reqwest::Client,
    client_id: &str,
    redirect_uri: Option<&str>,
    open_url: F,
) -> Result<(AccountMeta, MicrosoftTokens), LauncherError>
where
    F: FnOnce(&str) -> Result<(), LauncherError>,
{
    let cid = validate_client_id(client_id)?;
    let ep = MicrosoftEndpoints::production();

    let raw_redirect = redirect_uri
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:25566/callback");
    let parsed_redirect = Url::parse(raw_redirect)
        .map_err(|e| LauncherError::InvalidInput(format!("Redirect URI 无效: {e}")))?;
    let host = parsed_redirect.host_str().unwrap_or("127.0.0.1");
    let port = parsed_redirect.port().unwrap_or(25566);
    let callback_path = parsed_redirect.path().to_string();

    let listener = TcpListener::bind((host, port))
        .await
        .map_err(|e| LauncherError::Auth(format!("绑定本地回调端口 {host}:{port} 失败: {e}")))?;
    let actual_port = listener.local_addr()?.port();
    let effective_redirect = if port == 0 {
        let mut u = parsed_redirect.clone();
        let _ = u.set_port(Some(actual_port));
        u.to_string()
    } else {
        raw_redirect.to_string()
    };

    let verifier = generate_random_urlsafe(48);
    let challenge = pkce_s256_challenge(&verifier);
    let state = generate_random_urlsafe(24);

    let mut auth_url = Url::parse(&ep.authorize_url)
        .map_err(|e| LauncherError::Internal(format!("构造授权 URL 失败: {e}")))?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", cid)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &effective_redirect)
        .append_pair("scope", MS_SCOPE)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");

    open_url(auth_url.as_str())?;

    let code = accept_oauth_callback(&listener, &callback_path, &state).await?;
    let token_resp = client
        .post(&ep.token_url)
        .form(&[
            ("client_id", cid),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", effective_redirect.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", MS_SCOPE),
        ])
        .send()
        .await?;
    if !token_resp.status().is_success() {
        let text = token_resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!("交换微软令牌失败: {text}")));
    }
    let val: serde_json::Value = token_resp.json().await?;
    let ms_access = val["access_token"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("令牌响应缺少 access_token".into()))?;
    let ms_refresh = val["refresh_token"].as_str().unwrap_or("");
    complete_mc_chain_with_endpoints(client, ms_access, ms_refresh, &ep).await
}

pub async fn refresh_session(
    client: &reqwest::Client,
    client_id: &str,
    tokens: &MicrosoftTokens,
) -> Result<(AccountMeta, MicrosoftTokens), LauncherError> {
    let cid = validate_client_id(client_id)?;
    if tokens.ms_refresh_token.is_empty() {
        return Err(LauncherError::Auth("缺少 refresh_token，请重新登录正版账号".into()));
    }
    let ep = MicrosoftEndpoints::production();
    let resp = client
        .post(&ep.token_url)
        .form(&[
            ("client_id", cid),
            ("grant_type", "refresh_token"),
            ("refresh_token", tokens.ms_refresh_token.as_str()),
            ("scope", MS_SCOPE),
        ])
        .send()
        .await?;
    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "刷新微软令牌失败，请重新登录: {text}"
        )));
    }
    let val: serde_json::Value = resp.json().await?;
    let ms_access = val["access_token"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("刷新响应缺少 access_token".into()))?;
    let ms_refresh = val["refresh_token"]
        .as_str()
        .unwrap_or(&tokens.ms_refresh_token);
    complete_mc_chain_with_endpoints(client, ms_access, ms_refresh, &ep).await
}

pub async fn complete_mc_chain_with_endpoints(
    client: &reqwest::Client,
    ms_access_token: &str,
    ms_refresh_token: &str,
    endpoints: &MicrosoftEndpoints,
) -> Result<(AccountMeta, MicrosoftTokens), LauncherError> {
    // 1. Xbox Live authenticate
    let xbl_resp = client
        .post(&endpoints.xbl_url)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={ms_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    if !xbl_resp.status().is_success() {
        let text = xbl_resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!("Xbox Live 认证失败: {text}")));
    }
    let xbl_val: serde_json::Value = xbl_resp.json().await?;
    let xbl_token = xbl_val["Token"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("Xbox Live 响应缺少 Token".into()))?;
    let uhs = xbl_val["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("Xbox Live 响应缺少 uhs".into()))?;

    // 2. XSTS authorize
    let xsts_resp = client
        .post(&endpoints.xsts_url)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    if !xsts_resp.status().is_success() {
        let text = xsts_resp.text().await.unwrap_or_default();
        if let Ok(err_json) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(xerr) = err_json.get("XErr").and_then(|v| v.as_u64()) {
                let hint = match xerr {
                    2148916233 => "该微软账号尚未创建 Xbox 档案，请先登录 xbox.com 创建",
                    2148916238 => "该账号为未成年人账号，需要家庭组家长授权",
                    _ => "XSTS 授权被拒绝",
                };
                return Err(LauncherError::Auth(format!("{hint} (XErr {xerr})")));
            }
        }
        return Err(LauncherError::Auth(format!("XSTS 授权失败: {text}")));
    }
    let xsts_val: serde_json::Value = xsts_resp.json().await?;
    let xsts_token = xsts_val["Token"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("XSTS 响应缺少 Token".into()))?;

    // 3. Minecraft Services login_with_xbox
    let mc_login_resp = client
        .post(&endpoints.mc_login_url)
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={uhs};{xsts_token}")
        }))
        .send()
        .await?;
    if mc_login_resp.status().as_u16() == 403 {
        let text = mc_login_resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "Mojang 拒绝了该应用 Client ID（HTTP 403）：你的 Azure Client ID 需要先通过 Mojang 官方白名单审核（https://aka.ms/mce-reviewappid）。详情: {text}"
        )));
    }
    if !mc_login_resp.status().is_success() {
        let text = mc_login_resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "换取 Minecraft 令牌失败: {text}"
        )));
    }
    let mc_login_val: serde_json::Value = mc_login_resp.json().await?;
    let mc_access_token = mc_login_val["access_token"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("MC 登录响应缺少 access_token".into()))?
        .to_string();
    let expires_in = mc_login_val["expires_in"].as_i64().unwrap_or(86400);
    let mc_expires_at = Utc::now().timestamp() + expires_in;

    // 4. Fetch Minecraft profile (verifies game ownership)
    let profile_resp = client
        .get(&endpoints.mc_profile_url)
        .bearer_auth(&mc_access_token)
        .send()
        .await?;
    if profile_resp.status().as_u16() == 404 {
        return Err(LauncherError::Auth(
            "该微软账号未拥有 Minecraft Java 版或尚未设置游戏角色名".into(),
        ));
    }
    if !profile_resp.status().is_success() {
        let text = profile_resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!("获取 MC 角色档案失败: {text}")));
    }
    let profile_val: serde_json::Value = profile_resp.json().await?;
    let raw_id = profile_val["id"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("MC 档案缺少 id".into()))?;
    let username = profile_val["name"]
        .as_str()
        .ok_or_else(|| LauncherError::Auth("MC 档案缺少 name".into()))?
        .to_string();
    let uuid = format_uuid_hyphenated(raw_id);
    let avatar_url = Some(format!("https://crafatar.com/avatars/{raw_id}?size=64&overlay"));

    let meta = AccountMeta {
        id: format!("microsoft:{uuid}"),
        kind: AccountKind::Official,
        username,
        uuid,
        avatar_url,
        yggdrasil_api_url: None,
        yggdrasil_server_name: None,
        custom_skin_path: None,
        custom_skin_slim: None,
    };
    let tokens = MicrosoftTokens {
        ms_access_token: ms_access_token.to_string(),
        ms_refresh_token: ms_refresh_token.to_string(),
        mc_access_token,
        mc_expires_at,
    };
    Ok((meta, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn microsoft_full_chain_mock_succeeds_and_surfaces_allowlist_403() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/xbl"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Token": "xbl-token",
                "DisplayClaims": { "xui": [{ "uhs": "uhs-123" }] }
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/xsts"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Token": "xsts-token",
                "DisplayClaims": { "xui": [{ "uhs": "uhs-123" }] }
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/mc-login"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": "mc-access-jwt",
                "expires_in": 86400
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/mc-profile"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "069a79f444e94726a5befca90e38aaf5",
                "name": "Notch"
            })))
            .mount(&server)
            .await;

        let endpoints = MicrosoftEndpoints {
            device_code_url: format!("{}/device", server.uri()),
            token_url: format!("{}/token", server.uri()),
            authorize_url: format!("{}/authorize", server.uri()),
            xbl_url: format!("{}/xbl", server.uri()),
            xsts_url: format!("{}/xsts", server.uri()),
            mc_login_url: format!("{}/mc-login", server.uri()),
            mc_profile_url: format!("{}/mc-profile", server.uri()),
        };

        let client = reqwest::Client::new();
        let (acc, toks) = complete_mc_chain_with_endpoints(&client, "ms-a", "ms-r", &endpoints)
            .await
            .unwrap();
        assert_eq!(acc.username, "Notch");
        assert_eq!(acc.uuid, "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(toks.mc_access_token, "mc-access-jwt");

        let server403 = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/xbl"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Token": "xbl-token",
                "DisplayClaims": { "xui": [{ "uhs": "uhs-123" }] }
            })))
            .mount(&server403)
            .await;
        Mock::given(method("POST"))
            .and(path("/xsts"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Token": "xsts-token",
                "DisplayClaims": { "xui": [{ "uhs": "uhs-123" }] }
            })))
            .mount(&server403)
            .await;
        Mock::given(method("POST"))
            .and(path("/mc-login"))
            .respond_with(
                ResponseTemplate::new(403).set_body_string("Invalid app registration"),
            )
            .mount(&server403)
            .await;

        let ep403 = MicrosoftEndpoints {
            xbl_url: format!("{}/xbl", server403.uri()),
            xsts_url: format!("{}/xsts", server403.uri()),
            mc_login_url: format!("{}/mc-login", server403.uri()),
            ..endpoints
        };
        let err = complete_mc_chain_with_endpoints(&client, "ms-a", "ms-r", &ep403)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("aka.ms/mce-reviewappid"),
            "403 error should mention Mojang allowlist review URL, got: {}",
            err
        );
    }

    #[test]
    fn pkce_challenge_matches_rfc7636_and_loopback_receives_code() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_s256_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let code = parse_oauth_callback_query(
            "GET /callback?code=M.C512_ABC&state=expected123 HTTP/1.1",
            "expected123",
        )
        .unwrap();
        assert_eq!(code, "M.C512_ABC");
        assert!(parse_oauth_callback_query(
            "GET /callback?code=M.C512_ABC&state=wrong HTTP/1.1",
            "expected123"
        )
        .is_err());
    }

    #[tokio::test]
    async fn loopback_ignores_favicon_and_accepts_subsequent_callback() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();

        let client_task = tokio::spawn(async move {
            let mut s1 = tokio::net::TcpStream::connect(addr).await.unwrap();
            s1.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .await
                .unwrap();
            let mut resp1 = [0u8; 64];
            let _ = s1.read(&mut resp1).await;

            let mut s2 = tokio::net::TcpStream::connect(addr).await.unwrap();
            s2.write_all(
                b"GET /callback?code=OK_CODE&state=st99 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .await
            .unwrap();
            let mut resp2 = [0u8; 128];
            let _ = s2.read(&mut resp2).await;
        });

        let code = accept_oauth_callback(&listener, "/callback", "st99")
            .await
            .unwrap();
        client_task.await.unwrap();
        assert_eq!(code, "OK_CODE");
    }
}
