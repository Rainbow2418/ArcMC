use crate::error::LauncherError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftTokens {
    pub ms_access_token: String,
    pub ms_refresh_token: String,
    pub mc_access_token: String,
    pub mc_expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilTokens {
    pub access_token: String,
    pub client_token: String,
}

pub const CURSEFORGE_API_KEY_ENTRY: &str = "__curseforge_api_key__";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeySecret {
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AccountSecret {
    Microsoft(MicrosoftTokens),
    Yggdrasil(YggdrasilTokens),
    CurseforgeApiKey(ApiKeySecret),
}

#[derive(Debug)]
pub struct SecretStore {
    path: PathBuf,
    entries: HashMap<String, AccountSecret>,
}

#[cfg(windows)]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, LauncherError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plaintext.len())
            .map_err(|_| LauncherError::Internal("凭据数据过大".into()))?,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &mut in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 {
        return Err(LauncherError::Internal(format!(
            "Windows DPAPI 加密失败: {}",
            std::io::Error::last_os_error()
        )));
    }
    let result = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }
        .to_vec();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(result)
}

#[cfg(windows)]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, LauncherError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(ciphertext.len())
            .map_err(|_| LauncherError::Internal("凭据文件损坏".into()))?,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &mut in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 {
        return Err(LauncherError::Internal(format!(
            "Windows DPAPI 解密失败: {}",
            std::io::Error::last_os_error()
        )));
    }
    let result = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }
        .to_vec();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    Ok(result)
}

#[cfg(not(windows))]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, LauncherError> {
    Ok(plaintext.to_vec())
}

#[cfg(not(windows))]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, LauncherError> {
    Ok(ciphertext.to_vec())
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<(), LauncherError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl SecretStore {
    pub fn load(path: PathBuf) -> Result<Self, LauncherError> {
        if !path.exists() {
            return Ok(Self {
                path,
                entries: HashMap::new(),
            });
        }
        let ciphertext = std::fs::read(&path)?;
        if ciphertext.is_empty() {
            return Ok(Self {
                path,
                entries: HashMap::new(),
            });
        }
        let plaintext = dpapi_unprotect(&ciphertext)?;
        let entries: HashMap<String, AccountSecret> = serde_json::from_slice(&plaintext)?;
        Ok(Self { path, entries })
    }

    pub fn get(&self, account_id: &str) -> Option<&AccountSecret> {
        self.entries.get(account_id)
    }

    pub fn set(&mut self, account_id: String, secret: AccountSecret) -> Result<(), LauncherError> {
        self.entries.insert(account_id, secret);
        self.persist()
    }

    pub fn remove(&mut self, account_id: &str) -> Result<(), LauncherError> {
        self.entries.remove(account_id);
        self.persist()
    }

    fn persist(&self) -> Result<(), LauncherError> {
        let plaintext = serde_json::to_vec(&self.entries)?;
        let ciphertext = dpapi_protect(&plaintext)?;
        atomic_write(&self.path, &ciphertext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn dpapi_secret_store_encrypts_at_rest_and_round_trips() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("secrets.bin");
        let mut store = SecretStore::load(path.clone()).unwrap();
        let secret = AccountSecret::Microsoft(MicrosoftTokens {
            ms_access_token: "ms-super-secret-token-xyz".into(),
            ms_refresh_token: "ms-refresh-secret-abc".into(),
            mc_access_token: "mc-jwt-secret-999".into(),
            mc_expires_at: 1_900_000_000,
        });
        store.set("acc-1".into(), secret.clone()).unwrap();

        let raw = std::fs::read(&path).unwrap();
        let raw_text = String::from_utf8_lossy(&raw);
        assert!(
            !raw_text.contains("ms-super-secret-token-xyz"),
            "plaintext token must never appear on disk"
        );
        assert!(
            !raw_text.contains("mc-jwt-secret-999"),
            "plaintext MC token must never appear on disk"
        );

        let reloaded = SecretStore::load(path).unwrap();
        assert_eq!(reloaded.get("acc-1"), Some(&secret));
    }

    #[test]
    fn curseforge_api_key_is_encrypted_at_rest_in_secret_store() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("secrets.bin");
        let mut store = SecretStore::load(path.clone()).unwrap();
        let secret = AccountSecret::CurseforgeApiKey(ApiKeySecret {
            api_key: "$2a$10$secret-cf-key-xyz".into(),
        });
        store
            .set(CURSEFORGE_API_KEY_ENTRY.to_string(), secret.clone())
            .unwrap();

        let raw = std::fs::read(&path).unwrap();
        let raw_text = String::from_utf8_lossy(&raw);
        assert!(!raw_text.contains("secret-cf-key-xyz"));

        let reloaded = SecretStore::load(path).unwrap();
        assert_eq!(reloaded.get(CURSEFORGE_API_KEY_ENTRY), Some(&secret));
    }
}
