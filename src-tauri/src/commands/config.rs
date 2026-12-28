use crate::commands::AppState;
use crate::config::models::AppConfig;
use crate::config::secrets::{AccountSecret, ApiKeySecret, CURSEFORGE_API_KEY_ENTRY};
use crate::config::{probe_host_memory, HostMemoryInfo};
use crate::download::proxy::{read_windows_system_proxy, SystemProxySnapshot};
use crate::error::LauncherError;
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceLatencyResult {
    pub id: String,
    pub label: String,
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Result<AppConfig, LauncherError> {
    let guard = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    Ok(guard.get())
}

#[tauri::command]
pub fn save_config(
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, LauncherError> {
    let mut guard = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    guard.save(config.clone())?;
    if let Ok(mut rt) = state.proxy_runtime.write() {
        rt.mode = config.download.proxy_mode;
        rt.custom_url = config.download.custom_proxy_url.clone();
    }
    Ok(config)
}

#[tauri::command]
pub fn get_system_proxy_status() -> SystemProxySnapshot {
    read_windows_system_proxy()
}

#[tauri::command]
pub fn set_selected_version(
    state: State<'_, AppState>,
    version_id: Option<String>,
) -> Result<AppConfig, LauncherError> {
    let mut guard = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = guard.get();
    cfg.selected_version = version_id;
    guard.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn get_host_memory() -> HostMemoryInfo {
    probe_host_memory()
}

#[tauri::command]
pub fn open_path_in_explorer(path: String) -> Result<(), LauncherError> {
    let target = Path::new(&path);
    if !target.exists() {
        std::fs::create_dir_all(target)?;
    }
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(target)
            .spawn()
            .map_err(|e| LauncherError::Internal(format!("无法打开资源管理器: {e}")))?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_curseforge_api_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<bool, LauncherError> {
    let mut secrets = state
        .secrets
        .lock()
        .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        secrets.remove(CURSEFORGE_API_KEY_ENTRY)?;
        Ok(false)
    } else {
        secrets.set(
            CURSEFORGE_API_KEY_ENTRY.to_string(),
            AccountSecret::CurseforgeApiKey(ApiKeySecret {
                api_key: trimmed.to_string(),
            }),
        )?;
        Ok(true)
    }
}

#[tauri::command]
pub fn has_curseforge_api_key(state: State<'_, AppState>) -> Result<bool, LauncherError> {
    let secrets = state
        .secrets
        .lock()
        .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
    Ok(matches!(
        secrets.get(CURSEFORGE_API_KEY_ENTRY),
        Some(AccountSecret::CurseforgeApiKey(k)) if !k.api_key.trim().is_empty()
    ))
}

async fn probe_single_source(
    client: reqwest::Client,
    id: &'static str,
    label: &'static str,
    url: &'static str,
) -> SourceLatencyResult {
    let start = Instant::now();
    match client
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => SourceLatencyResult {
            id: id.to_string(),
            label: label.to_string(),
            ok: true,
            latency_ms: Some(start.elapsed().as_millis() as u64),
            error: None,
        },
        Ok(resp) => SourceLatencyResult {
            id: id.to_string(),
            label: label.to_string(),
            ok: false,
            latency_ms: None,
            error: Some(format!("HTTP {}", resp.status().as_u16())),
        },
        Err(e) => SourceLatencyResult {
            id: id.to_string(),
            label: label.to_string(),
            ok: false,
            latency_ms: None,
            error: Some(e.to_string()),
        },
    }
}

#[tauri::command]
pub async fn benchmark_download_sources(
    state: State<'_, AppState>,
) -> Result<Vec<SourceLatencyResult>, LauncherError> {
    let client = state.client.clone();
    let (bmcl, official, github) = tokio::join!(
        probe_single_source(
            client.clone(),
            "bmclapi",
            "BMCLAPI 国内镜像",
            "https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json",
        ),
        probe_single_source(
            client.clone(),
            "official",
            "Mojang 官方源",
            "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
        ),
        probe_single_source(
            client,
            "github",
            "GitHub Releases API",
            "https://api.github.com/repos/Rainbow2418/ArcMC/releases/latest",
        ),
    );
    Ok(vec![bmcl, official, github])
}
