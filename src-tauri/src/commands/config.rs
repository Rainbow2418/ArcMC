use crate::commands::AppState;
use crate::config::models::AppConfig;
use crate::config::secrets::{AccountSecret, ApiKeySecret, CURSEFORGE_API_KEY_ENTRY};
use crate::config::{probe_host_memory, HostMemoryInfo};
use crate::error::LauncherError;
use std::path::Path;
use std::process::Command;
use tauri::State;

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
    Ok(config)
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
