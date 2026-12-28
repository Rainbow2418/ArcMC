use crate::config::models::{AccountKind, AccountMeta};
use crate::error::LauncherError;
use md5::{Digest, Md5};
use uuid::Uuid;

pub fn offline_uuid(username: &str) -> String {
    let mut hash = Md5::digest(format!("OfflinePlayer:{username}").as_bytes());
    hash[6] = (hash[6] & 0x0f) | 0x30; // version 3
    hash[8] = (hash[8] & 0x3f) | 0x80; // variant RFC 4122
    let bytes: [u8; 16] = hash.into();
    Uuid::from_bytes(bytes).hyphenated().to_string()
}

pub fn create_offline_account(username: &str) -> Result<AccountMeta, LauncherError> {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        return Err(LauncherError::InvalidInput("离线用户名不能为空".into()));
    }
    if trimmed.len() > 32 {
        return Err(LauncherError::InvalidInput("离线用户名不能超过 32 个字符".into()));
    }
    let uuid = offline_uuid(trimmed);
    Ok(AccountMeta {
        id: format!("offline:{}", uuid),
        kind: AccountKind::Offline,
        username: trimmed.to_string(),
        uuid,
        avatar_url: None,
        yggdrasil_api_url: None,
        yggdrasil_server_name: None,
        custom_skin_path: None,
        custom_skin_slim: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_minecraft_standard() {
        assert_eq!(
            offline_uuid("Notch"),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
        assert!(create_offline_account("").is_err());
        assert!(create_offline_account("   ").is_err());
        let acc = create_offline_account("Steve").unwrap();
        assert_eq!(acc.username, "Steve");
        assert_eq!(acc.uuid, offline_uuid("Steve"));
    }
}
