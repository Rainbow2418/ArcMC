pub mod models;
pub mod secrets;

use crate::config::models::AppConfig;
use crate::error::LauncherError;
use serde::Serialize;
use std::path::{Path, PathBuf};
use sysinfo::System;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostMemoryInfo {
    pub total_mb: u64,
    pub available_mb: u64,
    pub recommended_max_mb: u64,
}

pub fn compute_recommended_max_mb(total_mb: u64, available_mb: u64) -> u64 {
    let quarter = total_mb / 4;
    let safe_available = (available_mb * 70) / 100;
    let raw = quarter.min(safe_available).min(6144);
    let stepped = (raw / 512) * 512;
    stepped.max(1024)
}

pub fn probe_host_memory() -> HostMemoryInfo {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_mb = sys.total_memory() / (1024 * 1024);
    let available_mb = sys.available_memory() / (1024 * 1024);
    let recommended_max_mb = compute_recommended_max_mb(total_mb, available_mb);
    HostMemoryInfo {
        total_mb,
        available_mb,
        recommended_max_mb,
    }
}

#[derive(Debug)]
pub struct ConfigManager {
    data_dir: PathBuf,
    config_path: PathBuf,
    config: AppConfig,
}

impl ConfigManager {
    pub fn load(data_dir: PathBuf) -> Result<Self, LauncherError> {
        std::fs::create_dir_all(&data_dir)?;
        let config_path = data_dir.join("config.json");
        let config = if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)?;
            match serde_json::from_str(&content) {
                Ok(cfg) => cfg,
                Err(err) => {
                    let backup = config_path.with_extension("json.bak");
                    let _ = std::fs::copy(&config_path, &backup);
                    return Err(LauncherError::InvalidInput(format!(
                        "配置文件 config.json 解析失败（已自动备份到 {}）: {err}",
                        backup.display()
                    )));
                }
            }
        } else {
            AppConfig::default()
        };
        Ok(Self {
            data_dir,
            config_path,
            config,
        })
    }

    pub fn get(&self) -> AppConfig {
        self.config.clone()
    }

    pub fn save(&mut self, cfg: AppConfig) -> Result<(), LauncherError> {
        let json = serde_json::to_vec_pretty(&cfg)?;
        let tmp = self.config_path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &self.config_path)?;
        self.config = cfg;
        Ok(())
    }

    pub fn app_data_dir(&self) -> &Path {
        &self.data_dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::models::{DownloadSource, MicrosoftOAuthMode, PostLaunchAction};
    use tempfile::tempdir;

    #[test]
    fn default_config_matches_spec_constraints() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.download.source, DownloadSource::Bmclapi);
        assert_eq!(cfg.download.concurrency, 32);
        assert!(cfg.version_isolation);
        assert!(cfg.microsoft.client_id.is_empty());
        assert_eq!(cfg.microsoft.oauth_mode, MicrosoftOAuthMode::DeviceCode);
        assert_eq!(cfg.post_launch, PostLaunchAction::KeepOpen);
    }

    #[test]
    fn config_save_and_reload_round_trip() {
        let dir = tempdir().unwrap();
        let mut mgr = ConfigManager::load(dir.path().to_path_buf()).unwrap();
        let mut cfg = mgr.get();
        cfg.version_isolation = false;
        cfg.download.concurrency = 16;
        cfg.theme.accent_color = "#10b981".into();
        mgr.save(cfg.clone()).unwrap();

        let reloaded = ConfigManager::load(dir.path().to_path_buf()).unwrap();
        assert_eq!(reloaded.get(), cfg);
    }

    #[test]
    fn recommended_memory_clamps_safely() {
        assert_eq!(compute_recommended_max_mb(16384, 10000), 4096);
        assert_eq!(compute_recommended_max_mb(4096, 1500), 1024);
        assert_eq!(compute_recommended_max_mb(32768, 24000), 6144);
    }

    #[test]
    fn corrupt_config_json_is_backed_up_and_returns_error() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("config.json"), "{ invalid json").unwrap();
        let res = ConfigManager::load(dir.path().to_path_buf());
        assert!(res.is_err());
        assert!(dir.path().join("config.json.bak").exists());
    }
}
