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
    #[serde(default)]
    pub custom_skin_path: Option<String>,
    #[serde(default)]
    pub custom_skin_slim: Option<bool>,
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    #[default]
    System,
    Manual,
    Direct,
}

fn default_update_mirror_url() -> String {
    "https://gh-proxy.com/".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSettings {
    pub source: DownloadSource,
    pub concurrency: usize,
    pub max_retries: usize,
    #[serde(default)]
    pub use_update_mirror: bool,
    #[serde(default = "default_update_mirror_url")]
    pub update_mirror_url: String,
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    #[serde(default)]
    pub custom_proxy_url: String,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            source: DownloadSource::Bmclapi,
            concurrency: 32,
            max_retries: 3,
            use_update_mirror: false,
            update_mirror_url: default_update_mirror_url(),
            proxy_mode: ProxyMode::System,
            custom_proxy_url: String::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JavaSettings {
    pub auto_select: bool,
    #[serde(default = "default_true")]
    pub auto_download: bool,
    pub custom_java_path: Option<String>,
    pub extra_java_paths: Vec<String>,
}

impl Default for JavaSettings {
    fn default() -> Self {
        Self {
            auto_select: true,
            auto_download: true,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedServer {
    pub id: String,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub preferred_version_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub fullscreen: bool,
    pub server_address: Option<String>,
    pub custom_window_title: Option<String>,
    pub prefer_dedicated_gpu: bool,
    pub custom_env: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptionsOverride {
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub fullscreen: Option<bool>,
    pub server_address: Option<String>,
    pub custom_window_title: Option<String>,
    pub prefer_dedicated_gpu: Option<bool>,
    pub custom_env: HashMap<String, String>,
}

pub fn merge_launch_options(
    global: &LaunchOptions,
    ov: Option<&LaunchOptionsOverride>,
) -> LaunchOptions {
    let Some(ov) = ov else {
        return global.clone();
    };
    let resolve_opt_str = |g: &Option<String>, o: &Option<String>| -> Option<String> {
        match o {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim().to_string()),
            None => g.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        }
    };
    let mut custom_env = global.custom_env.clone();
    for (k, v) in &ov.custom_env {
        let key = k.trim();
        if !key.is_empty() {
            custom_env.insert(key.to_string(), v.clone());
        }
    }
    LaunchOptions {
        window_width: ov.window_width.or(global.window_width),
        window_height: ov.window_height.or(global.window_height),
        fullscreen: ov.fullscreen.unwrap_or(global.fullscreen),
        server_address: resolve_opt_str(&global.server_address, &ov.server_address),
        custom_window_title: resolve_opt_str(&global.custom_window_title, &ov.custom_window_title),
        prefer_dedicated_gpu: ov.prefer_dedicated_gpu.unwrap_or(global.prefer_dedicated_gpu),
        custom_env,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstanceOverride {
    pub isolation: IsolationMode,
    pub java_path: Option<String>,
    pub min_memory_mb: Option<u64>,
    pub max_memory_mb: Option<u64>,
    pub extra_jvm_args: Option<String>,
    #[serde(default)]
    pub launch: Option<LaunchOptionsOverride>,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct InstanceStats {
    pub total_play_seconds: u64,
    pub last_played_at: Option<i64>,
    pub launch_count: u32,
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
    #[serde(default)]
    pub minimize_to_tray: bool,
    pub theme: ThemeConfig,
    #[serde(default)]
    pub launch: LaunchOptions,
    #[serde(default)]
    pub multiplayer_custom_nodes: Vec<String>,
    pub instance_overrides: HashMap<String, InstanceOverride>,
    #[serde(default)]
    pub instance_stats: HashMap<String, InstanceStats>,
    #[serde(default)]
    pub saved_servers: Vec<SavedServer>,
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
            minimize_to_tray: false,
            theme: ThemeConfig::default(),
            launch: LaunchOptions::default(),
            multiplayer_custom_nodes: Vec::new(),
            instance_overrides: HashMap::new(),
            instance_stats: HashMap::new(),
            saved_servers: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_config_json_without_launch_field_loads_with_defaults() {
        let legacy_json = r##"{
            "minecraftDir": "C:\\mc",
            "versionIsolation": true,
            "selectedVersion": "1.21.4",
            "activeAccountId": null,
            "accounts": [],
            "download": { "source": "bmclapi", "concurrency": 32, "maxRetries": 3 },
            "java": { "autoSelect": true, "customJavaPath": null, "extraJavaPaths": [] },
            "memory": { "autoAllocate": true, "minMb": 1024, "maxMb": 4096, "extraJvmArgs": "" },
            "microsoft": { "clientId": "", "oauthMode": "deviceCode", "redirectUri": "http://127.0.0.1:25566/callback" },
            "postLaunch": "keepOpen",
            "theme": {
                "presetId": "midnight",
                "mode": "dark",
                "accentColor": "#38bdf8",
                "backgroundImage": null,
                "backgroundBlur": 12,
                "backgroundDim": 0.55,
                "surfaceAlpha": 0.78
            },
            "instanceOverrides": {
                "1.21.4": { "isolation": "isolated" }
            }
        }"##;

        let parsed: AppConfig = serde_json::from_str(legacy_json).expect("legacy config must deserialize");
        assert_eq!(parsed.launch, LaunchOptions::default());
        assert_eq!(parsed.instance_overrides["1.21.4"].launch, None);
    }

    #[test]
    fn merge_launch_options_handles_tristate_clear_and_env_override() {
        let mut global_env = HashMap::new();
        global_env.insert("A".to_string(), "1".to_string());
        global_env.insert("B".to_string(), "2".to_string());
        let global = LaunchOptions {
            window_width: Some(1280),
            window_height: Some(720),
            fullscreen: true,
            server_address: Some("play.example.com:25565".to_string()),
            custom_window_title: Some("Global Title".to_string()),
            prefer_dedicated_gpu: true,
            custom_env: global_env,
        };

        let mut ov_env = HashMap::new();
        ov_env.insert("B".to_string(), "9".to_string());
        ov_env.insert("C".to_string(), "3".to_string());
        let ov = LaunchOptionsOverride {
            window_width: Some(1600),
            window_height: None,
            fullscreen: Some(false),
            server_address: Some("".to_string()),
            custom_window_title: None,
            prefer_dedicated_gpu: None,
            custom_env: ov_env,
        };

        let merged = merge_launch_options(&global, Some(&ov));
        assert_eq!(merged.window_width, Some(1600));
        assert_eq!(merged.window_height, Some(720));
        assert!(!merged.fullscreen);
        assert_eq!(merged.server_address, None);
        assert_eq!(merged.custom_window_title.as_deref(), Some("Global Title"));
        assert!(merged.prefer_dedicated_gpu);
        assert_eq!(merged.custom_env.get("A").map(String::as_str), Some("1"));
        assert_eq!(merged.custom_env.get("B").map(String::as_str), Some("9"));
        assert_eq!(merged.custom_env.get("C").map(String::as_str), Some("3"));
    }

    #[test]
    fn instance_stats_serializes_camel_case_and_defaults_on_legacy_config() {
        let stats = InstanceStats {
            total_play_seconds: 3725,
            last_played_at: Some(1798386000),
            launch_count: 4,
        };
        let json = serde_json::to_value(&stats).expect("serialize stats");
        assert_eq!(json["totalPlaySeconds"], 3725);
        assert_eq!(json["lastPlayedAt"], 1798386000);
        assert_eq!(json["launchCount"], 4);

        let cfg_json = serde_json::json!({
            "minecraftDir": "C:\\mc",
            "versionIsolation": true,
            "selectedVersion": null,
            "activeAccountId": null,
            "accounts": [],
            "download": { "source": "bmclapi", "concurrency": 32, "maxRetries": 3 },
            "java": { "autoSelect": true, "customJavaPath": null, "extraJavaPaths": [] },
            "memory": { "autoAllocate": true, "minMb": 1024, "maxMb": 4096, "extraJvmArgs": "" },
            "microsoft": { "clientId": "", "oauthMode": "deviceCode", "redirectUri": "http://127.0.0.1:25566/callback" },
            "postLaunch": "keepOpen",
            "theme": {
                "presetId": "midnight",
                "mode": "dark",
                "accentColor": "#38bdf8",
                "backgroundImage": null,
                "backgroundBlur": 12,
                "backgroundDim": 0.55,
                "surfaceAlpha": 0.78
            },
            "instanceOverrides": {}
        });
        let cfg: AppConfig = serde_json::from_value(cfg_json).expect("legacy config without instanceStats");
        assert!(cfg.instance_stats.is_empty());
    }
}
