use crate::config::models::DownloadSource;
use crate::config::secrets::YggdrasilTokens;
use crate::download::mirror::candidate_urls;
use crate::error::LauncherError;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilProfile {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilDiscovery {
    pub api_root: String,
    pub server_name: String,
    pub prefetched_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilAuthResult {
    pub access_token: String,
    pub client_token: String,
    pub available_profiles: Vec<YggdrasilProfile>,
    pub selected_profile: Option<YggdrasilProfile>,
}

fn normalize_url(input: &str) -> Result<Url, LauncherError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(LauncherError::InvalidInput("认证服务器地址不能为空".into()));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    Url::parse(&with_scheme)
        .map_err(|e| LauncherError::InvalidInput(format!("认证服务器地址无效: {e}")))
}

pub async fn discover_api_root(
    client: &reqwest::Client,
    input_url: &str,
) -> Result<YggdrasilDiscovery, LauncherError> {
    let initial_url = normalize_url(input_url)?;
    let resp = client.get(initial_url.clone()).send().await?;
    let ali_header = resp
        .headers()
        .get("X-Authlib-Injector-API-Location")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let (api_url, body) = if let Some(loc) = ali_header {
        let resolved = initial_url
            .join(&loc)
            .map_err(|e| LauncherError::Auth(format!("解析 ALI 地址失败: {e}")))?;
        let meta_resp = client.get(resolved.clone()).send().await?;
        if !meta_resp.status().is_success() {
            return Err(LauncherError::Auth(format!(
                "获取外置登录元数据失败: HTTP {}",
                meta_resp.status()
            )));
        }
        (resolved, meta_resp.text().await?)
    } else {
        if !resp.status().is_success() {
            return Err(LauncherError::Auth(format!(
                "访问外置认证服务器失败: HTTP {}",
                resp.status()
            )));
        }
        (initial_url, resp.text().await?)
    };

    let meta_val: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| LauncherError::Auth(format!("外置服务器返回非 JSON 元数据: {e}")))?;
    let server_name = meta_val
        .get("meta")
        .and_then(|m| m.get("serverName"))
        .and_then(|n| n.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| api_url.host_str().unwrap_or("第三方认证服务器").to_string());

    let api_root = api_url.as_str().trim_end_matches('/').to_string();
    let prefetched_base64 = STANDARD.encode(body.as_bytes());
    Ok(YggdrasilDiscovery {
        api_root,
        server_name,
        prefetched_base64,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAuthResponse {
    access_token: String,
    client_token: String,
    #[serde(default)]
    available_profiles: Vec<YggdrasilProfile>,
    selected_profile: Option<YggdrasilProfile>,
}

pub async fn authenticate(
    client: &reqwest::Client,
    api_root: &str,
    username: &str,
    password: &str,
) -> Result<YggdrasilAuthResult, LauncherError> {
    let url = format!("{}/authserver/authenticate", api_root.trim_end_matches('/'));
    let client_token = Uuid::new_v4().simple().to_string();
    let payload = serde_json::json!({
        "agent": { "name": "Minecraft", "version": 1 },
        "username": username,
        "password": password,
        "clientToken": client_token,
        "requestUser": false
    });
    let resp = client.post(&url).json(&payload).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "外置登录失败 (HTTP {status}): {text}"
        )));
    }
    let parsed: RawAuthResponse = resp.json().await?;
    Ok(YggdrasilAuthResult {
        access_token: parsed.access_token,
        client_token: parsed.client_token,
        available_profiles: parsed.available_profiles,
        selected_profile: parsed.selected_profile,
    })
}

pub async fn bind_profile(
    client: &reqwest::Client,
    api_root: &str,
    tokens: &YggdrasilTokens,
    profile: &YggdrasilProfile,
) -> Result<YggdrasilTokens, LauncherError> {
    let base = api_root.trim_end_matches('/');
    let resp = client
        .post(format!("{base}/authserver/refresh"))
        .json(&serde_json::json!({
            "accessToken": tokens.access_token,
            "clientToken": tokens.client_token,
            "selectedProfile": {
                "id": profile.id,
                "name": profile.name,
            },
            "requestUser": false
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(LauncherError::Auth(format!(
            "绑定外置角色失败 (HTTP {status}): {text}"
        )));
    }
    let val: serde_json::Value = resp.json().await?;
    let access_token = val
        .get("accessToken")
        .and_then(|v| v.as_str())
        .ok_or_else(|| LauncherError::Auth("绑定角色响应缺少 accessToken".into()))?
        .to_string();
    let client_token = val
        .get("clientToken")
        .and_then(|v| v.as_str())
        .unwrap_or(&tokens.client_token)
        .to_string();
    Ok(YggdrasilTokens {
        access_token,
        client_token,
    })
}

pub async fn ensure_valid_session(
    client: &reqwest::Client,
    api_root: &str,
    tokens: &YggdrasilTokens,
) -> Result<YggdrasilTokens, LauncherError> {
    let base = api_root.trim_end_matches('/');
    let validate_resp = client
        .post(format!("{base}/authserver/validate"))
        .json(&serde_json::json!({
            "accessToken": tokens.access_token,
            "clientToken": tokens.client_token,
        }))
        .send()
        .await?;
    if validate_resp.status().is_success() {
        return Ok(tokens.clone());
    }

    let refresh_resp = client
        .post(format!("{base}/authserver/refresh"))
        .json(&serde_json::json!({
            "accessToken": tokens.access_token,
            "clientToken": tokens.client_token,
        }))
        .send()
        .await?;
    if !refresh_resp.status().is_success() {
        return Err(LauncherError::Auth(
            "外置登录令牌已过期且刷新失败，请重新登录".into(),
        ));
    }
    let val: serde_json::Value = refresh_resp.json().await?;
    let access_token = val
        .get("accessToken")
        .and_then(|v| v.as_str())
        .ok_or_else(|| LauncherError::Auth("外置刷新响应缺少 accessToken".into()))?
        .to_string();
    let client_token = val
        .get("clientToken")
        .and_then(|v| v.as_str())
        .unwrap_or(&tokens.client_token)
        .to_string();
    Ok(YggdrasilTokens {
        access_token,
        client_token,
    })
}

#[derive(Deserialize)]
struct AuthlibArtifactMeta {
    download_url: String,
    checksums: Option<AuthlibChecksums>,
}

#[derive(Deserialize)]
struct AuthlibChecksums {
    sha256: Option<String>,
}

fn verify_sha256(path: &Path, expected: &str) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    hex::encode(Sha256::digest(&bytes)).eq_ignore_ascii_case(expected)
}

pub async fn ensure_authlib_injector_jar(
    client: &reqwest::Client,
    cache_dir: &Path,
    source: DownloadSource,
) -> Result<PathBuf, LauncherError> {
    std::fs::create_dir_all(cache_dir)?;
    let jar_path = cache_dir.join("authlib-injector.jar");

    let meta_candidates = candidate_urls(
        "https://authlib-injector.yushi.moe/artifact/latest.json",
        source,
    );
    let mut meta: Option<AuthlibArtifactMeta> = None;
    for url in &meta_candidates {
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<AuthlibArtifactMeta>().await {
                    meta = Some(parsed);
                    break;
                }
            }
        }
    }

    let Some(meta) = meta else {
        if jar_path.exists() {
            return Ok(jar_path);
        }
        return Err(LauncherError::Auth(
            "无法获取 authlib-injector 最新版本信息".into(),
        ));
    };

    let expected_sha256 = meta.checksums.and_then(|c| c.sha256);
    if let Some(ref expected) = expected_sha256 {
        if verify_sha256(&jar_path, expected) {
            return Ok(jar_path);
        }
    } else if jar_path.exists() {
        return Ok(jar_path);
    }

    let dl_candidates = candidate_urls(&meta.download_url, source);
    for url in dl_candidates {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                let Ok(bytes) = resp.bytes().await else {
                    continue;
                };
                if let Some(ref expected) = expected_sha256 {
                    let actual = hex::encode(Sha256::digest(&bytes));
                    if !actual.eq_ignore_ascii_case(expected) {
                        continue;
                    }
                }
                let tmp = jar_path.with_extension("jar.part");
                std::fs::write(&tmp, &bytes)?;
                std::fs::rename(&tmp, &jar_path)?;
                return Ok(jar_path);
            }
        }
    }

    Err(LauncherError::Auth("下载 authlib-injector.jar 失败".into()))
}

pub fn format_uuid_hyphenated(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| *c != '-').collect();
    if clean.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &clean[0..8],
            &clean[8..12],
            &clean[12..16],
            &clean[16..20],
            &clean[20..32]
        )
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn yggdrasil_follows_ali_header_and_authenticates_multi_profile() {
        let server = MockServer::start().await;
        let meta_json = r#"{"meta":{"serverName":"LittleSkin Test"}}"#;

        Mock::given(method("GET"))
            .and(path("/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("X-Authlib-Injector-API-Location", "/api/yggdrasil"),
            )
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/api/yggdrasil"))
            .respond_with(ResponseTemplate::new(200).set_body_string(meta_json))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/yggdrasil/authserver/authenticate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "ygg-tok-1",
                "clientToken": "ygg-cli-1",
                "availableProfiles": [
                    { "id": "11111111111111111111111111111111", "name": "Alice" },
                    { "id": "22222222222222222222222222222222", "name": "Bob" }
                ]
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/yggdrasil/authserver/validate"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/yggdrasil/authserver/refresh"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "ygg-tok-refreshed",
                "clientToken": "ygg-cli-1"
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let disc = discover_api_root(&client, &server.uri()).await.unwrap();
        assert_eq!(disc.api_root, format!("{}/api/yggdrasil", server.uri()));
        assert_eq!(disc.server_name, "LittleSkin Test");
        assert_eq!(
            String::from_utf8(STANDARD.decode(&disc.prefetched_base64).unwrap()).unwrap(),
            meta_json
        );

        let auth = authenticate(&client, &disc.api_root, "u@example.com", "secret")
            .await
            .unwrap();
        assert_eq!(auth.available_profiles.len(), 2);

        let refreshed = ensure_valid_session(
            &client,
            &disc.api_root,
            &YggdrasilTokens {
                access_token: auth.access_token,
                client_token: auth.client_token,
            },
        )
        .await
        .unwrap();
        assert_eq!(refreshed.access_token, "ygg-tok-refreshed");
    }

    #[tokio::test]
    async fn yggdrasil_bind_profile_calls_refresh_with_selected_profile() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/authserver/refresh"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "accessToken": "bound-tok",
                "clientToken": "cli-1",
                "selectedProfile": { "id": "22222222222222222222222222222222", "name": "Bob" }
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let bound = bind_profile(
            &client,
            &server.uri(),
            &YggdrasilTokens {
                access_token: "unbound-tok".into(),
                client_token: "cli-1".into(),
            },
            &YggdrasilProfile {
                id: "22222222222222222222222222222222".into(),
                name: "Bob".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(bound.access_token, "bound-tok");
    }
}
