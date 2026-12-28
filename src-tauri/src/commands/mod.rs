pub mod auth;
pub mod config;
pub mod content;
pub mod java;
pub mod launch;
pub mod modpack;
pub mod multiplayer;
pub mod server;
pub mod theme;
pub mod updater;
pub mod versions;

use crate::config::models::default_app_data_dir;
use crate::config::secrets::SecretStore;
use crate::config::ConfigManager;
use crate::content::zh_dict::ZhDictManager;
use crate::download::proxy::{build_dynamic_proxy, ProxyRuntimeConfig};
use crate::error::LauncherError;
use crate::minecraft::launch::ProcessManager;
use crate::multiplayer::MultiplayerManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StartupLaunchRequest {
    pub version_id: String,
    pub server_address: Option<String>,
}

pub fn parse_startup_launch_args<I, S>(args: I) -> Option<StartupLaunchRequest>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter().skip(1);
    let mut version_id: Option<String> = None;
    let mut server_address: Option<String> = None;
    while let Some(arg) = iter.next() {
        let a = arg.as_ref();
        if a == "--launch" {
            if let Some(v) = iter.next() {
                let trimmed = v.as_ref().trim();
                if !trimmed.is_empty() {
                    version_id = Some(trimmed.to_string());
                }
            }
        } else if let Some(v) = a.strip_prefix("--launch=") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                version_id = Some(trimmed.to_string());
            }
        } else if a == "--server" {
            if let Some(s) = iter.next() {
                let trimmed = s.as_ref().trim();
                if !trimmed.is_empty() {
                    server_address = Some(trimmed.to_string());
                }
            }
        } else if let Some(s) = a.strip_prefix("--server=") {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                server_address = Some(trimmed.to_string());
            }
        }
    }
    version_id.map(|version_id| StartupLaunchRequest {
        version_id,
        server_address,
    })
}

pub struct AppState {
    pub config: Mutex<ConfigManager>,
    pub secrets: Mutex<SecretStore>,
    pub client: reqwest::Client,
    pub downloads: Mutex<HashMap<String, CancellationToken>>,
    pub processes: ProcessManager,
    pub yggdrasil_prefetched: Mutex<HashMap<String, String>>,
    pub zh_dict: Arc<ZhDictManager>,
    pub multiplayer: Arc<MultiplayerManager>,
    pub pending_startup_launch: Mutex<Option<StartupLaunchRequest>>,
    pub proxy_runtime: Arc<RwLock<ProxyRuntimeConfig>>,
}

impl AppState {
    pub fn initialize() -> Result<Self, LauncherError> {
        let data_dir = default_app_data_dir();
        std::fs::create_dir_all(&data_dir)?;
        let config = ConfigManager::load(data_dir.clone())?;
        let secrets = SecretStore::load(data_dir.join("secrets.bin"))?;
        let zh_dict = Arc::new(ZhDictManager::load_initial(
            data_dir.join("cache").join("mod_dict_zh.csv"),
        ));
        let multiplayer = Arc::new(MultiplayerManager::new(&data_dir));
        let dl_cfg = config.get().download;
        let proxy_runtime = Arc::new(RwLock::new(ProxyRuntimeConfig {
            mode: dl_cfg.proxy_mode,
            custom_url: dl_cfg.custom_proxy_url,
        }));
        let client = reqwest::Client::builder()
            .user_agent(concat!("ArcMC/", env!("CARGO_PKG_VERSION"), " (Tauri)"))
            .proxy(build_dynamic_proxy(Arc::clone(&proxy_runtime)))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()?;

        Ok(Self {
            config: Mutex::new(config),
            secrets: Mutex::new(secrets),
            client,
            downloads: Mutex::new(HashMap::new()),
            processes: ProcessManager::new(),
            yggdrasil_prefetched: Mutex::new(HashMap::new()),
            zh_dict,
            multiplayer,
            pending_startup_launch: Mutex::new(parse_startup_launch_args(std::env::args())),
            proxy_runtime,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_startup_launch_args_extracts_version_and_optional_server() {
        assert_eq!(
            parse_startup_launch_args(["ArcMC.exe", "--launch", "1.20.1-Fabric"]),
            Some(StartupLaunchRequest {
                version_id: "1.20.1-Fabric".into(),
                server_address: None,
            })
        );
        assert_eq!(
            parse_startup_launch_args([
                "ArcMC.exe",
                "--launch=1.21.4",
                "--server",
                "play.example.com:25565",
            ]),
            Some(StartupLaunchRequest {
                version_id: "1.21.4".into(),
                server_address: Some("play.example.com:25565".into()),
            })
        );
        assert_eq!(parse_startup_launch_args(["ArcMC.exe"]), None);
    }
}
