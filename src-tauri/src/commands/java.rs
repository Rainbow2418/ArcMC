use crate::commands::AppState;
use crate::error::LauncherError;
use crate::java::{
    probe_java_executable, scan_local_javas, select_best_java, JavaInstallation, JavaMatchResult,
};
use crate::minecraft::manifest::resolve_version;
use std::path::{Path, PathBuf};
use tauri::State;

#[tauri::command]
pub async fn scan_javas(state: State<'_, AppState>) -> Result<Vec<JavaInstallation>, LauncherError> {
    let extra_paths = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let j = cfg.get().java;
        let mut all = j.extra_java_paths;
        if let Some(custom) = j.custom_java_path {
            all.push(custom);
        }
        all
    };
    tokio::task::spawn_blocking(move || scan_local_javas(&extra_paths))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn probe_java_path(path: String) -> Result<JavaInstallation, LauncherError> {
    tokio::task::spawn_blocking(move || probe_java_executable(Path::new(&path)))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn match_java_for_version(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<JavaMatchResult, LauncherError> {
    let (mc_root, extra_paths) = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let c = cfg.get();
        let mut extra = c.java.extra_java_paths;
        if let Some(custom) = c.java.custom_java_path {
            extra.push(custom);
        }
        (PathBuf::from(c.minecraft_dir), extra)
    };
    let resolved = resolve_version(&mc_root, &version_id)?;
    let required = resolved.java_major;
    let javas = tokio::task::spawn_blocking(move || scan_local_javas(&extra_paths))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?;
    Ok(select_best_java(&javas, required))
}
