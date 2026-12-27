pub mod auth;
pub mod config;
pub mod content;
pub mod java;
pub mod launch;
pub mod modpack;
pub mod multiplayer;
pub mod server;
pub mod theme;
pub mod versions;

use crate::config::models::default_app_data_dir;
use crate::config::secrets::SecretStore;
use crate::config::ConfigManager;
use crate::content::zh_dict::ZhDictManager;
use crate::error::LauncherError;
use crate::minecraft::launch::ProcessManager;
use crate::multiplayer::MultiplayerManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct AppState {
    pub config: Mutex<ConfigManager>,
    pub secrets: Mutex<SecretStore>,
    pub client: reqwest::Client,
    pub downloads: Mutex<HashMap<String, CancellationToken>>,
    pub processes: ProcessManager,
    pub yggdrasil_prefetched: Mutex<HashMap<String, String>>,
    pub zh_dict: Arc<ZhDictManager>,
    pub multiplayer: Arc<MultiplayerManager>,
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
        let client = reqwest::Client::builder()
            .user_agent("ArcMC/0.1.0 (Tauri)")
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
        })
    }
}
