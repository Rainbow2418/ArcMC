use crate::commands::AppState;
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::java::download::download_java_runtime as dl_java_runtime;
use crate::java::{
    probe_java_executable, scan_local_javas, select_best_java, JavaInstallation, JavaMatchResult,
};
use crate::minecraft::manifest::resolve_version;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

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
    crate::minecraft::installer::validate_version_id(&version_id)?;
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let resolved = resolve_version(&mc_root, &version_id)?;
    let required = resolved.java_major;

    let override_java = cfg
        .instance_overrides
        .get(&version_id)
        .and_then(|o| o.java_path.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if !cfg.java.auto_select {
                cfg.java.custom_java_path.clone().filter(|s| !s.is_empty())
            } else {
                None
            }
        });

    if let Some(manual_path) = override_java {
        let probed = tokio::task::spawn_blocking(move || probe_java_executable(Path::new(&manual_path)))
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))??;
        let warning = if probed.major_version != required {
            Some(format!(
                "已手动指定 Java {}，但该版本推荐 Java {required}",
                probed.major_version
            ))
        } else {
            None
        };
        return Ok(JavaMatchResult {
            selected: Some(probed),
            required_major: required,
            warning,
        });
    }

    let mut extra_paths = cfg.java.extra_java_paths;
    if let Some(custom) = cfg.java.custom_java_path {
        extra_paths.push(custom);
    }
    let javas = tokio::task::spawn_blocking(move || scan_local_javas(&extra_paths))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?;
    Ok(select_best_java(&javas, required))
}

#[tauri::command]
pub async fn download_java_runtime(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    major_version: u32,
) -> Result<JavaInstallation, LauncherError> {
    let (cfg, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (guard.get(), guard.app_data_dir().to_path_buf())
    };

    let cancel = CancellationToken::new();
    {
        let mut map = state
            .downloads
            .lock()
            .map_err(|_| LauncherError::Internal("下载队列锁异常".into()))?;
        map.insert(task_id.clone(), cancel.clone());
    }

    let pool = DownloadPool::new(
        state.client.clone(),
        cfg.download.concurrency,
        cfg.download.source,
        cfg.download.max_retries,
    );
    let runtimes_dir = app_data_dir.join("runtimes");
    let app_clone = app.clone();
    let res = dl_java_runtime(
        &state.client,
        &pool,
        cfg.download.source,
        &runtimes_dir,
        &task_id,
        major_version,
        cancel,
        move |progress| {
            let _ = app_clone.emit("download://progress", progress);
        },
    )
    .await;

    if let Ok(mut map) = state.downloads.lock() {
        map.remove(&task_id);
    }

    res
}
