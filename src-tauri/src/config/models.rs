use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AccountKind {
    Official,
    Offline,
    Yggdrasil,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountMeta {
    pub id: String,
    pub kind: AccountKind,
    pub username: String,
    pub uuid: String,
    pub avatar_url: Option<String>,
    pub yggdrasil_api_url: Option<String>,
    pub yggdrasil_server_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MicrosoftOAuthMode {
    DeviceCode,
    AuthCodePkce,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftSettings {
    pub client_id: String,
    pub oauth_mode: MicrosoftOAuthMode,
    pub redirect_uri: String,
}

impl Default for MicrosoftSettings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            oauth_mode: MicrosoftOAuthMode::DeviceCode,
            redirect_uri: "http://127.0.0.1:25566/callback".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DownloadSource {
    Bmclapi,
    Official,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSettings {
    pub source: DownloadSource,
    pub concurrency: usize,
    pub max_retries: usize,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            source: DownloadSource::Bmclapi,
            concurrency: 32,
            max_retries: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JavaSettings {
    pub auto_select: bool,
    pub custom_java_path: Option<String>,
    pub extra_java_paths: Vec<String>,
}

impl Default for JavaSettings {
    fn default() -> Self {
        Self {
            auto_select: true,
            custom_java_path: None,
            extra_java_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemorySettings {
    pub auto_allocate: bool,
    pub min_mb: u64,
    pub max_mb: u64,
    pub extra_jvm_args: String,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            auto_allocate: true,
            min_mb: 1024,
            max_mb: 4096,
            extra_jvm_args: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum IsolationMode {
    #[default]
    Inherit,
    Isolated,
    Shared,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstanceOverride {
    pub isolation: IsolationMode,
    pub java_path: Option<String>,
    pub min_memory_mb: Option<u64>,
    pub max_memory_mb: Option<u64>,
    pub extra_jvm_args: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PostLaunchAction {
    KeepOpen,
    Minimize,
    HideUntilExit,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeConfig {
    pub preset_id: String,
    pub mode: ThemeMode,
    pub accent_color: String,
    pub background_image: Option<String>,
    pub background_blur: u32,
    pub background_dim: f32,
    pub surface_alpha: f32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            preset_id: "midnight".to_string(),
            mode: ThemeMode::Dark,
            accent_color: "#38bdf8".to_string(),
            background_image: None,
            background_blur: 12,
            background_dim: 0.55,
            surface_alpha: 0.78,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub minecraft_dir: String,
    pub version_isolation: bool,
    pub selected_version: Option<String>,
    pub active_account_id: Option<String>,
    pub accounts: Vec<AccountMeta>,
    pub download: DownloadSettings,
    pub java: JavaSettings,
    pub memory: MemorySettings,
    pub microsoft: MicrosoftSettings,
    pub post_launch: PostLaunchAction,
    pub theme: ThemeConfig,
    pub instance_overrides: HashMap<String, InstanceOverride>,
}

pub fn default_minecraft_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join(".minecraft");
    }
    PathBuf::from(".minecraft")
}

pub fn default_app_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("mc-launcher");
    }
    PathBuf::from(".mc-launcher")
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            minecraft_dir: default_minecraft_dir().to_string_lossy().to_string(),
            version_isolation: true,
            selected_version: None,
            active_account_id: None,
            accounts: Vec::new(),
            download: DownloadSettings::default(),
            java: JavaSettings::default(),
            memory: MemorySettings::default(),
            microsoft: MicrosoftSettings::default(),
            post_launch: PostLaunchAction::KeepOpen,
            theme: ThemeConfig::default(),
            instance_overrides: HashMap::new(),
        }
    }
}
