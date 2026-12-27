use crate::commands::AppState;
use crate::download::pool::BatchDownloadItem;
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::updater::{check_github_update, is_allowed_update_url, AppUpdateInfo};
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> Result<AppUpdateInfo, LauncherError> {
    check_github_update(&state.client, env!("CARGO_PKG_VERSION")).await
}

#[tauri::command]
pub async fn download_and_run_installer(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    download_url: String,
    file_name: String,
    file_size: Option<u64>,
) -> Result<String, LauncherError> {
    if !is_allowed_update_url(&download_url) {
        return Err(LauncherError::InvalidInput(
            "更新包下载地址不受信任，仅允许从 ArcMC 官方 GitHub Release 下载".into(),
        ));
    }

    let raw_name = file_name
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .ok_or_else(|| LauncherError::InvalidInput("更新包文件名无效".into()))?;
    let safe_name: String = raw_name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let lower = safe_name.to_ascii_lowercase();
    if !(lower.ends_with(".exe") || lower.ends_with(".msi")) {
        return Err(LauncherError::InvalidInput(
            "仅支持下载并运行 .exe 或 .msi 安装包".into(),
        ));
    }

    let (cfg, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (guard.get(), guard.app_data_dir().to_path_buf())
    };
    let updates_dir = app_data_dir.join("cache").join("updates");
    std::fs::create_dir_all(&updates_dir)?;
    let dest = updates_dir.join(&safe_name);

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
    let app_dl = app.clone();
    let dl_res = pool
        .download_batch_best_effort(
            &task_id,
            "下载 ArcMC 新版安装包",
            vec![BatchDownloadItem {
                candidates: vec![download_url.trim().to_string()],
                dest: dest.clone(),
                sha1: None,
                sha512: None,
                size: file_size,
                display_name: safe_name,
            }],
            cancel,
            move |p| {
                let _ = app_dl.emit("download://progress", p);
            },
        )
        .await;

    if let Ok(mut map) = state.downloads.lock() {
        map.remove(&task_id);
    }

    let failed = dl_res?;
    if !failed.is_empty() {
        return Err(LauncherError::Install(format!(
            "下载新版安装包失败: {}",
            failed[0].reason
        )));
    }

    #[cfg(target_os = "windows")]
    {
        if lower.ends_with(".msi") {
            std::process::Command::new("msiexec")
                .arg("/i")
                .arg(&dest)
                .spawn()
                .map_err(|e| LauncherError::Internal(format!("启动 MSI 安装程序失败: {e}")))?;
        } else {
            std::process::Command::new(&dest)
                .spawn()
                .map_err(|e| LauncherError::Internal(format!("启动安装程序失败: {e}")))?;
        }
    }

    Ok(dest.to_string_lossy().to_string())
}
