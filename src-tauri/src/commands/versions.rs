use crate::commands::AppState;
use crate::config::models::{AppConfig, InstanceOverride};
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::java::download::download_java_runtime;
use crate::java::{needs_auto_download, scan_local_javas, select_best_java};
use crate::minecraft::installer::fabric::list_fabric_versions;
use crate::minecraft::installer::forge::{list_forge_versions, list_neoforge_versions};
use crate::minecraft::installer::{
    install_version, validate_version_id, InstallContext, LoaderSelection, LoaderVersionOption,
};
use crate::minecraft::manifest::{
    fetch_version_manifest, scan_local_versions, LocalVersionSummary, VersionManifest,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

#[tauri::command]
pub fn list_local_versions(
    state: State<'_, AppState>,
) -> Result<Vec<LocalVersionSummary>, LauncherError> {
    let mc_root = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        PathBuf::from(cfg.get().minecraft_dir)
    };
    scan_local_versions(&mc_root)
}

#[tauri::command]
pub async fn fetch_remote_versions(
    state: State<'_, AppState>,
) -> Result<VersionManifest, LauncherError> {
    let source = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        cfg.get().download.source
    };
    fetch_version_manifest(&state.client, source).await
}

#[tauri::command]
pub async fn list_loader_versions(
    state: State<'_, AppState>,
    mc_version: String,
    loader: String,
) -> Result<Vec<LoaderVersionOption>, LauncherError> {
    let source = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        cfg.get().download.source
    };
    match loader.to_ascii_lowercase().as_str() {
        "fabric" => list_fabric_versions(&state.client, &mc_version, source).await,
        "forge" => list_forge_versions(&state.client, &mc_version, source).await,
        "neoforge" => list_neoforge_versions(&state.client, &mc_version, source).await,
        other => Err(LauncherError::InvalidInput(format!(
            "不支持的加载器类型: {other}"
        ))),
    }
}

pub(crate) fn recommended_java_for_mc_version(mc_root: &std::path::Path, mc_version: &str) -> u32 {
    if let Ok(vj) = crate::minecraft::manifest::read_version_json(mc_root, mc_version) {
        if let Some(jv) = vj.java_version {
            return jv.major_version;
        }
    }
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    if parts.first() == Some(&1) {
        let minor = parts.get(1).copied().unwrap_or(0);
        let patch = parts.get(2).copied().unwrap_or(0);
        if minor >= 21 || (minor == 20 && patch >= 5) {
            return 21;
        }
        if minor >= 17 {
            return 17;
        }
        return 8;
    }
    21
}

#[tauri::command]
pub async fn install_game_version(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    mc_version: String,
    custom_version_id: String,
    loader: LoaderSelection,
) -> Result<String, LauncherError> {
    validate_version_id(&custom_version_id)?;

    let (cfg, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (guard.get(), guard.app_data_dir().to_path_buf())
    };

    let mc_root = PathBuf::from(&cfg.minecraft_dir);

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

    let app_clone = app.clone();
    let on_progress = Arc::new(move |progress| {
        let _ = app_clone.emit("download://progress", progress);
    });

    // Determine Java executable if needed for Forge/NeoForge processors (auto-download if missing)
    let java_path = if matches!(
        loader,
        LoaderSelection::Forge { .. } | LoaderSelection::NeoForge { .. }
    ) {
        if !cfg.java.auto_select {
            cfg.java.custom_java_path.as_ref().map(PathBuf::from)
        } else {
            let mut extra = cfg.java.extra_java_paths.clone();
            if let Some(custom) = &cfg.java.custom_java_path {
                extra.push(custom.clone());
            }
            let required_java = recommended_java_for_mc_version(&mc_root, &mc_version);
            let javas = match tokio::task::spawn_blocking(move || scan_local_javas(&extra)).await {
                Ok(j) => j,
                Err(e) => {
                    if let Ok(mut map) = state.downloads.lock() {
                        map.remove(&task_id);
                    }
                    return Err(LauncherError::Internal(e.to_string()));
                }
            };
            let matched = select_best_java(&javas, required_java);
            if cfg.java.auto_download && needs_auto_download(&matched) {
                let runtimes_dir = app_data_dir.join("runtimes");
                let prog = Arc::clone(&on_progress);
                match download_java_runtime(
                    &state.client,
                    &pool,
                    cfg.download.source,
                    &runtimes_dir,
                    &task_id,
                    required_java,
                    cancel.clone(),
                    move |p| prog(p),
                )
                .await
                {
                    Ok(installed) => Some(installed.path),
                    Err(e) => {
                        if let Ok(mut map) = state.downloads.lock() {
                            map.remove(&task_id);
                        }
                        return Err(e);
                    }
                }
            } else {
                matched
                    .selected
                    .or_else(|| javas.into_iter().next())
                    .map(|j| j.path)
            }
        }
    } else {
        None
    };

    let res = install_version(InstallContext {
        task_id: task_id.clone(),
        mc_root: PathBuf::from(cfg.minecraft_dir),
        mc_version,
        custom_version_id,
        loader,
        java_path,
        client: state.client.clone(),
        pool,
        source: cfg.download.source,
        cancel,
        on_progress,
    })
    .await;

    if let Ok(mut map) = state.downloads.lock() {
        map.remove(&task_id);
    }

    res
}

#[tauri::command]
pub fn cancel_download_task(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), LauncherError> {
    let map = state
        .downloads
        .lock()
        .map_err(|_| LauncherError::Internal("下载队列锁异常".into()))?;
    if let Some(tok) = map.get(&task_id) {
        tok.cancel();
    }
    Ok(())
}

#[tauri::command]
pub fn delete_local_version(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<(), LauncherError> {
    validate_version_id(&version_id)?;
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    let ver_dir = PathBuf::from(&cfg.minecraft_dir)
        .join("versions")
        .join(&version_id);
    if ver_dir.exists() {
        std::fs::remove_dir_all(&ver_dir)?;
    }
    cfg.instance_overrides.remove(&version_id);
    if cfg.selected_version.as_deref() == Some(&version_id) {
        cfg.selected_version = None;
    }
    cfg_mgr.save(cfg)?;
    Ok(())
}

#[tauri::command]
pub fn save_instance_override(
    state: State<'_, AppState>,
    version_id: String,
    override_cfg: InstanceOverride,
) -> Result<AppConfig, LauncherError> {
    validate_version_id(&version_id)?;
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    cfg.instance_overrides.insert(version_id, override_cfg);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

pub fn build_shortcut_args(version_id: &str, server_address: Option<&str>) -> String {
    let mut args = format!("--launch \"{}\"", version_id.replace('"', ""));
    if let Some(addr) = server_address.map(str::trim).filter(|s| !s.is_empty()) {
        args.push_str(&format!(" --server \"{}\"", addr.replace('"', "")));
    }
    args
}

#[tauri::command]
pub fn create_instance_shortcut(
    version_id: String,
    server_address: Option<String>,
) -> Result<String, LauncherError> {
    validate_version_id(&version_id)?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let exe_path = std::env::current_exe()
            .map_err(|e| LauncherError::Internal(format!("无法定位启动器可执行文件: {e}")))?;
        let workdir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let target_str = exe_path.to_string_lossy().to_string();
        let lnk_name = format!("ArcMC - {version_id}.lnk");
        let args = build_shortcut_args(&version_id, server_address.as_deref());
        let desc = format!("使用 ArcMC 直接启动 {version_id}");

        let ps_script = r#"
$desktop = [Environment]::GetFolderPath('Desktop')
$lnkPath = Join-Path $desktop $env:ARCMC_LNK_NAME
$ws = New-Object -ComObject WScript.Shell
$sc = $ws.CreateShortcut($lnkPath)
$sc.TargetPath = $env:ARCMC_LNK_TARGET
$sc.Arguments = $env:ARCMC_LNK_ARGS
$sc.WorkingDirectory = $env:ARCMC_LNK_WORKDIR
$sc.Description = $env:ARCMC_LNK_DESC
$sc.IconLocation = "$env:ARCMC_LNK_TARGET,0"
$sc.Save()
Write-Output $lnkPath
"#;

        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_script])
            .env("ARCMC_LNK_NAME", lnk_name)
            .env("ARCMC_LNK_TARGET", target_str)
            .env("ARCMC_LNK_ARGS", args)
            .env("ARCMC_LNK_WORKDIR", workdir)
            .env("ARCMC_LNK_DESC", desc)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| LauncherError::Internal(format!("创建桌面快捷方式失败: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(LauncherError::Internal(format!(
                "创建桌面快捷方式失败: {stderr}"
            )));
        }
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = server_address;
        Err(LauncherError::Internal("桌面快捷方式仅支持 Windows".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_shortcut_args_formats_launch_and_optional_server() {
        assert_eq!(
            build_shortcut_args("1.21.4-Fabric", None),
            "--launch \"1.21.4-Fabric\""
        );
        assert_eq!(
            build_shortcut_args("1.20.1", Some("play.example.com:25565")),
            "--launch \"1.20.1\" --server \"play.example.com:25565\""
        );
    }
}
