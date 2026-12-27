use crate::config::models::{AccountKind, AccountMeta};
use crate::error::LauncherError;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

const SKIN_CACHE_TTL_SECS: i64 = 3600;
const MAX_TEXTURE_BYTES: usize = 2 * 1024 * 1024;
const MOJANG_SESSION_BASE: &str = "https://sessionserver.mojang.com";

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
        return Ok(AccountSkinProfile {
            account_id: account.id.clone(),
            skin_data_url: None,
            cape_data_url: None,
            slim: default_slim,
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
}
