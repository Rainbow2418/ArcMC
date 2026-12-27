use crate::commands::AppState;
use crate::config::models::AppConfig;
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
