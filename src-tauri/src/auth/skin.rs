use crate::config::models::{AccountKind, AccountMeta};
use crate::error::LauncherError;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SKIN_CACHE_TTL_SECS: i64 = 3600;
const MAX_TEXTURE_BYTES: usize = 2 * 1024 * 1024;
const MOJANG_API_BASE: &str = "https://api.mojang.com";
const MOJANG_SESSION_BASE: &str = "https://sessionserver.mojang.com";

#[derive(Debug, Deserialize)]
struct MojangProfileLookup {
    id: String,
}

pub fn validate_minecraft_skin_png(bytes: &[u8]) -> Result<(), LauncherError> {
    if bytes.len() < 24 || bytes.len() > MAX_TEXTURE_BYTES {
        return Err(LauncherError::InvalidInput(
            "皮肤 PNG 文件大小无效（需在 24B ~ 2MB 之间）".into(),
        ));
    }
    const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes[..8] != PNG_SIG || &bytes[12..16] != b"IHDR" {
        return Err(LauncherError::InvalidInput("仅支持标准 PNG 图片文件".into()));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width < 64 || width > 1024 || !(width == height || width == height.saturating_mul(2)) {
        return Err(LauncherError::InvalidInput(format!(
            "皮肤尺寸不符合 Minecraft 规范（需为 64x64 / 64x32 或等比放大，当前为 {width}x{height}）"
        )));
    }
    Ok(())
}

pub async fn fetch_mojang_skin_by_username(
    client: &reqwest::Client,
    username: &str,
) -> Result<(Vec<u8>, bool), LauncherError> {
    fetch_mojang_skin_by_username_with_bases(
        client,
        MOJANG_API_BASE,
        MOJANG_SESSION_BASE,
        username,
    )
    .await
}

pub async fn fetch_mojang_skin_by_username_with_bases(
    client: &reqwest::Client,
    api_base: &str,
    session_base: &str,
    username: &str,
) -> Result<(Vec<u8>, bool), LauncherError> {
    let trimmed = username.trim();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(LauncherError::InvalidInput("请输入有效的正版玩家名".into()));
    }
    let lookup_url = format!(
        "{}/users/profiles/minecraft/{}",
        api_base.trim_end_matches('/'),
        trimmed
    );
    let resp = client.get(&lookup_url).send().await?;
    if resp.status().as_u16() == 404 || resp.status().as_u16() == 204 {
        return Err(LauncherError::InvalidInput(format!(
            "未找到正版玩家「{trimmed}」"
        )));
    }
    if !resp.status().is_success() {
        return Err(LauncherError::Auth(format!(
            "查询正版玩家失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let profile: MojangProfileLookup = resp.json().await?;
    let session_url = format!(
        "{}/session/minecraft/profile/{}",
        session_base.trim_end_matches('/'),
        profile.id
    );
    let s_resp = client.get(&session_url).send().await?;
    if !s_resp.status().is_success() {
        return Err(LauncherError::Auth(format!(
            "获取皮肤档案失败: HTTP {}",
            s_resp.status().as_u16()
        )));
    }
    let body: SessionProfileResponse = s_resp.json().await?;
    let tex_prop = body
        .properties
        .into_iter()
        .find(|p| p.name == "textures")
        .ok_or_else(|| LauncherError::Auth("该玩家未设置自定义皮肤".into()))?;
    let (skin_url, _cape_url, slim) = parse_textures_property(&tex_prop.value)
        .ok_or_else(|| LauncherError::Auth("解析皮肤纹理属性失败".into()))?;
    let url = skin_url.ok_or_else(|| LauncherError::Auth("该玩家当前使用默认皮肤".into()))?;
    let png_resp = client.get(&url).send().await?;
    if !png_resp.status().is_success() {
        return Err(LauncherError::Auth(format!(
            "下载皮肤图片失败: HTTP {}",
            png_resp.status().as_u16()
        )));
    }
    let bytes = png_resp.bytes().await?.to_vec();
    validate_minecraft_skin_png(&bytes)?;
    Ok((bytes, slim))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountSkinProfile {
    pub account_id: String,
    pub skin_data_url: Option<String>,
    pub cape_data_url: Option<String>,
    pub slim: bool,
    pub source: String,
    pub fetched_at: i64,
}

#[derive(Debug, Deserialize)]
struct SessionProfileResponse {
    #[serde(default)]
    properties: Vec<SessionProperty>,
}

#[derive(Debug, Deserialize)]
struct SessionProperty {
    name: String,
    value: String,
}

pub fn is_default_slim_uuid(uuid_str: &str) -> bool {
    let hex: String = uuid_str.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return false;
    }
    let Ok(raw) = u128::from_str_radix(&hex, 16) else {
        return false;
    };
    let a = ((raw >> 96) & 0xFFFF_FFFF) as u32;
    let b = ((raw >> 64) & 0xFFFF_FFFF) as u32;
    let c = ((raw >> 32) & 0xFFFF_FFFF) as u32;
    let d = (raw & 0xFFFF_FFFF) as u32;
    ((a ^ b ^ c ^ d) & 1) == 1
}

pub fn parse_textures_property(base64_value: &str) -> Option<(Option<String>, Option<String>, bool)> {
    let decoded = STANDARD.decode(base64_value.trim()).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    let textures = json.get("textures")?;
    let skin_obj = textures.get("SKIN");
    let skin_url = skin_obj
        .and_then(|s| s.get("url"))
        .and_then(|u| u.as_str())
        .map(str::to_string);
    let slim = skin_obj
        .and_then(|s| s.get("metadata"))
        .and_then(|m| m.get("model"))
        .and_then(|m| m.as_str())
        .map(|m| m.eq_ignore_ascii_case("slim"))
        .unwrap_or(false);
    let cape_url = textures
        .get("CAPE")
        .and_then(|c| c.get("url"))
        .and_then(|u| u.as_str())
        .map(str::to_string);
    Some((skin_url, cape_url, slim))
}

async fn fetch_png_data_url(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_TEXTURE_BYTES {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(&bytes)))
}

fn sanitize_cache_key(account_id: &str) -> String {
    account_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub async fn resolve_account_skin(
    client: &reqwest::Client,
    cache_dir: &Path,
    account: &AccountMeta,
    force_refresh: bool,
) -> Result<AccountSkinProfile, LauncherError> {
    resolve_account_skin_with_mojang_base(
        client,
        MOJANG_SESSION_BASE,
        cache_dir,
        account,
        force_refresh,
    )
    .await
}

pub async fn resolve_account_skin_with_mojang_base(
    client: &reqwest::Client,
    mojang_session_base: &str,
    cache_dir: &Path,
    account: &AccountMeta,
    force_refresh: bool,
) -> Result<AccountSkinProfile, LauncherError> {
    let now = Utc::now().timestamp();
    let default_slim = is_default_slim_uuid(&account.uuid);

    if account.kind == AccountKind::Offline {
        let slim = account.custom_skin_slim.unwrap_or(default_slim);
        if let Some(ref file_name) = account.custom_skin_path {
            let safe_name = crate::content::saves::validate_single_segment(file_name)
                .ok()
                .map(str::to_string);
            if let Some(name) = safe_name {
                let skin_file = cache_dir.join("custom").join(name);
                if let Ok(bytes) = std::fs::read(&skin_file) {
                    if validate_minecraft_skin_png(&bytes).is_ok() {
                        return Ok(AccountSkinProfile {
                            account_id: account.id.clone(),
                            skin_data_url: Some(format!(
                                "data:image/png;base64,{}",
                                STANDARD.encode(bytes)
                            )),
                            cape_data_url: None,
                            slim,
                            source: "custom".to_string(),
                            fetched_at: now,
                        });
                    }
                }
            }
        }
        return Ok(AccountSkinProfile {
            account_id: account.id.clone(),
            skin_data_url: None,
            cape_data_url: None,
            slim,
            source: "default".to_string(),
            fetched_at: now,
        });
    }

    std::fs::create_dir_all(cache_dir)?;
    let cache_path = cache_dir.join(format!("{}.json", sanitize_cache_key(&account.id)));
    let stale_cached: Option<AccountSkinProfile> = std::fs::read_to_string(&cache_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());

    if !force_refresh {
        if let Some(ref cached) = stale_cached {
            if now - cached.fetched_at < SKIN_CACHE_TTL_SECS {
                return Ok(cached.clone());
            }
        }
    }

    let compact_uuid: String = account.uuid.chars().filter(|c| *c != '-').collect();
    let (profile_url, source_label) = match account.kind {
        AccountKind::Official => (
            format!(
                "{}/session/minecraft/profile/{}",
                mojang_session_base.trim_end_matches('/'),
                compact_uuid
            ),
            "official".to_string(),
        ),
        AccountKind::Yggdrasil => {
            let Some(api_root) = account.yggdrasil_api_url.as_deref() else {
                return Ok(stale_cached.unwrap_or(AccountSkinProfile {
                    account_id: account.id.clone(),
                    skin_data_url: None,
                    cape_data_url: None,
                    slim: default_slim,
                    source: "default".to_string(),
                    fetched_at: now,
                }));
            };
            (
                format!(
                    "{}/sessionserver/session/minecraft/profile/{}",
                    api_root.trim_end_matches('/'),
                    compact_uuid
                ),
                "yggdrasil".to_string(),
            )
        }
        AccountKind::Offline => unreachable!(),
    };

    let fetched = async {
        let resp = client.get(&profile_url).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: SessionProfileResponse = resp.json().await.ok()?;
        let tex_prop = body.properties.into_iter().find(|p| p.name == "textures")?;
        let (skin_url, cape_url, slim) = parse_textures_property(&tex_prop.value)?;
        let skin_data_url = match skin_url {
            Some(ref u) => fetch_png_data_url(client, u).await,
            None => None,
        };
        let cape_data_url = match cape_url {
            Some(ref u) => fetch_png_data_url(client, u).await,
            None => None,
        };
        Some(AccountSkinProfile {
            account_id: account.id.clone(),
            skin_data_url,
            cape_data_url,
            slim,
            source: source_label,
            fetched_at: now,
        })
    }
    .await;

    if let Some(profile) = fetched {
        if let Ok(json_str) = serde_json::to_string(&profile) {
            let _ = std::fs::write(&cache_path, json_str);
        }
        return Ok(profile);
    }

    Ok(stale_cached.unwrap_or(AccountSkinProfile {
        account_id: account.id.clone(),
        skin_data_url: None,
        cape_data_url: None,
        slim: default_slim,
        source: "default".to_string(),
        fetched_at: now,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn parse_textures_property_extracts_slim_skin_and_cape() {
        let payload = serde_json::json!({
            "textures": {
                "SKIN": {
                    "url": "https://textures.minecraft.net/texture/skin123",
                    "metadata": { "model": "slim" }
                },
                "CAPE": {
                    "url": "https://textures.minecraft.net/texture/cape456"
                }
            }
        })
        .to_string();
        let b64 = STANDARD.encode(payload.as_bytes());
        let (skin, cape, slim) = parse_textures_property(&b64).expect("valid textures");
        assert_eq!(
            skin.as_deref(),
            Some("https://textures.minecraft.net/texture/skin123")
        );
        assert_eq!(
            cape.as_deref(),
            Some("https://textures.minecraft.net/texture/cape456")
        );
        assert!(slim);
    }

    #[test]
    fn is_default_slim_uuid_matches_minecraft_parity() {
        assert!(!is_default_slim_uuid("00000000-0000-0000-0000-000000000000"));
        assert!(is_default_slim_uuid("00000000-0000-0000-0000-000000000001"));
        assert!(!is_default_slim_uuid("invalid-uuid"));
    }

    #[tokio::test]
    async fn resolve_account_skin_fetches_from_sessionserver_and_uses_cache() {
        let server = MockServer::start().await;
        let tex_json = serde_json::json!({
            "textures": {
                "SKIN": {
                    "url": format!("{}/tex/skin.png", server.uri()),
                    "metadata": { "model": "slim" }
                },
                "CAPE": {
                    "url": format!("{}/tex/cape.png", server.uri())
                }
            }
        })
        .to_string();
        let tex_b64 = STANDARD.encode(tex_json.as_bytes());

        Mock::given(method("GET"))
            .and(path("/session/minecraft/profile/069a79f444e94726a5befca90e38aaf5"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "069a79f444e94726a5befca90e38aaf5",
                "name": "Notch",
                "properties": [{ "name": "textures", "value": tex_b64 }]
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/tex/skin.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![137, 80, 78, 71]))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/tex/cape.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![137, 80, 78, 72]))
            .expect(1)
            .mount(&server)
            .await;

        let dir = tempdir().unwrap();
        let acc = AccountMeta {
            id: "ms-1".into(),
            kind: AccountKind::Official,
            username: "Notch".into(),
            uuid: "069a79f4-44e9-4726-a5be-fca90e38aaf5".into(),
            avatar_url: None,
            yggdrasil_api_url: None,
            yggdrasil_server_name: None,
            custom_skin_path: None,
            custom_skin_slim: None,
        };
        let client = reqwest::Client::new();

        let p1 = resolve_account_skin_with_mojang_base(
            &client,
            &server.uri(),
            dir.path(),
            &acc,
            false,
        )
        .await
        .unwrap();
        assert!(p1.slim);
        assert_eq!(p1.source, "official");
        assert!(p1.skin_data_url.as_deref().unwrap().starts_with("data:image/png;base64,"));
        assert!(p1.cape_data_url.as_deref().unwrap().starts_with("data:image/png;base64,"));

        // Second call hits disk cache (mock expects 1 request total)
        let p2 = resolve_account_skin_with_mojang_base(
            &client,
            &server.uri(),
            dir.path(),
            &acc,
            false,
        )
        .await
        .unwrap();
        assert_eq!(p1.skin_data_url, p2.skin_data_url);
    }

    fn make_dummy_png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
        bytes
    }

    #[test]
    fn validate_minecraft_skin_png_accepts_64x64_and_rejects_bad_dimensions() {
        assert!(validate_minecraft_skin_png(&make_dummy_png(64, 64)).is_ok());
        assert!(validate_minecraft_skin_png(&make_dummy_png(64, 32)).is_ok());
        assert!(validate_minecraft_skin_png(&make_dummy_png(128, 128)).is_ok());
        assert!(validate_minecraft_skin_png(&make_dummy_png(32, 32)).is_err());
        assert!(validate_minecraft_skin_png(&make_dummy_png(100, 70)).is_err());
        assert!(validate_minecraft_skin_png(b"not a png").is_err());
    }

    #[tokio::test]
    async fn offline_custom_skin_and_username_import_work() {
        let server = MockServer::start().await;
        let png_bytes = make_dummy_png(64, 64);
        let tex_json = serde_json::json!({
            "textures": {
                "SKIN": {
                    "url": format!("{}/tex/alex.png", server.uri()),
                    "metadata": { "model": "slim" }
                }
            }
        })
        .to_string();

        Mock::given(method("GET"))
            .and(path("/users/profiles/minecraft/Alex"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "ec561538f3fd461daff5086b22154bce",
                "name": "Alex"
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/session/minecraft/profile/ec561538f3fd461daff5086b22154bce"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "ec561538f3fd461daff5086b22154bce",
                "name": "Alex",
                "properties": [{ "name": "textures", "value": STANDARD.encode(tex_json.as_bytes()) }]
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/tex/alex.png"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png_bytes.clone()))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let (fetched, slim) =
            fetch_mojang_skin_by_username_with_bases(&client, &server.uri(), &server.uri(), "Alex")
                .await
                .unwrap();
        assert!(slim);
        assert_eq!(fetched, png_bytes);

        let dir = tempdir().unwrap();
        let custom_dir = dir.path().join("custom");
        std::fs::create_dir_all(&custom_dir).unwrap();
        std::fs::write(custom_dir.join("offline-1.png"), &fetched).unwrap();

        let off_acc = AccountMeta {
            id: "offline-1".into(),
            kind: AccountKind::Offline,
            username: "Player1".into(),
            uuid: "00000000-0000-0000-0000-000000000000".into(),
            avatar_url: None,
            yggdrasil_api_url: None,
            yggdrasil_server_name: None,
            custom_skin_path: Some("offline-1.png".into()),
            custom_skin_slim: Some(true),
        };
        let resolved =
            resolve_account_skin_with_mojang_base(&client, &server.uri(), dir.path(), &off_acc, false)
                .await
                .unwrap();
        assert_eq!(resolved.source, "custom");
        assert!(resolved.slim);
        assert!(resolved.skin_data_url.is_some());
    }
}
