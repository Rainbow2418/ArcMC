use crate::commands::AppState;
use crate::config::models::{AppConfig, InstanceOverride};
use crate::content::saves::calc_dir_size_bytes;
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
use serde::Serialize;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceStorageEntry {
    pub version_id: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageOverview {
    pub instances: Vec<InstanceStorageEntry>,
    pub updates_cache_bytes: u64,
    pub skins_cache_bytes: u64,
    pub logs_and_crashes_bytes: u64,
    pub runtimes_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanStorageResult {
    pub freed_bytes: u64,
    pub removed_files: usize,
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), LauncherError> {
    if !dst.exists() {
        std::fs::create_dir_all(dst)?;
    }
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&src_path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let dst_path = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else if meta.is_file() {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn rewrite_version_json_id(ver_dir: &Path, old_id: &str, new_id: &str) -> Result<(), LauncherError> {
    let old_json = ver_dir.join(format!("{old_id}.json"));
    let new_json = ver_dir.join(format!("{new_id}.json"));
    if old_json.is_file() && old_json != new_json {
        std::fs::rename(&old_json, &new_json)?;
    }
    if new_json.is_file() {
        let text = std::fs::read_to_string(&new_json)?;
        if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("id".to_string(), serde_json::Value::String(new_id.to_string()));
            }
            std::fs::write(&new_json, serde_json::to_string_pretty(&val)?)?;
        }
    }
    let old_jar = ver_dir.join(format!("{old_id}.jar"));
    let new_jar = ver_dir.join(format!("{new_id}.jar"));
    if old_jar.is_file() && old_jar != new_jar && !new_jar.exists() {
        std::fs::rename(&old_jar, &new_jar)?;
    }
    Ok(())
}

fn clone_version_fs(
    mc_root: &Path,
    source_id: &str,
    new_id: &str,
) -> Result<(), LauncherError> {
    let versions_dir = mc_root.join("versions");
    let src_dir = versions_dir.join(source_id);
    let dst_dir = versions_dir.join(new_id);
    if !src_dir.is_dir() {
        return Err(LauncherError::InvalidInput(format!(
            "源版本目录不存在: {source_id}"
        )));
    }
    if dst_dir.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "目标版本已存在: {new_id}"
        )));
    }
    if let Err(e) = copy_dir_recursive(&src_dir, &dst_dir) {
        let _ = std::fs::remove_dir_all(&dst_dir);
        return Err(e);
    }
    if let Err(e) = rewrite_version_json_id(&dst_dir, source_id, new_id) {
        let _ = std::fs::remove_dir_all(&dst_dir);
        return Err(e);
    }
    Ok(())
}

fn rename_version_fs(
    mc_root: &Path,
    old_id: &str,
    new_id: &str,
) -> Result<(), LauncherError> {
    let versions_dir = mc_root.join("versions");
    let old_dir = versions_dir.join(old_id);
    let new_dir = versions_dir.join(new_id);
    if !old_dir.is_dir() {
        return Err(LauncherError::InvalidInput(format!(
            "源版本目录不存在: {old_id}"
        )));
    }
    if new_dir.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "目标版本已存在: {new_id}"
        )));
    }
    std::fs::rename(&old_dir, &new_dir)?;
    rewrite_version_json_id(&new_dir, old_id, new_id)?;
    Ok(())
}

#[tauri::command]
pub async fn clone_local_version(
    state: State<'_, AppState>,
    source_version_id: String,
    new_version_id: String,
) -> Result<AppConfig, LauncherError> {
    validate_version_id(&source_version_id)?;
    validate_version_id(&new_version_id)?;
    if source_version_id == new_version_id {
        return Err(LauncherError::InvalidInput("新版本名称不能与原版本相同".into()));
    }
    let mc_root = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        PathBuf::from(guard.get().minecraft_dir)
    };
    let src_clone = source_version_id.clone();
    let dst_clone = new_version_id.clone();
    tokio::task::spawn_blocking(move || clone_version_fs(&mc_root, &src_clone, &dst_clone))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    if let Some(ov) = cfg.instance_overrides.get(&source_version_id).cloned() {
        cfg.instance_overrides.insert(new_version_id, ov);
    }
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn rename_local_version(
    state: State<'_, AppState>,
    old_version_id: String,
    new_version_id: String,
) -> Result<AppConfig, LauncherError> {
    validate_version_id(&old_version_id)?;
    validate_version_id(&new_version_id)?;
    if old_version_id == new_version_id {
        return Err(LauncherError::InvalidInput("新版本名称不能与原版本相同".into()));
    }
    if state
        .processes
        .list_running()
        .iter()
        .any(|r| r.version_id == old_version_id)
    {
        return Err(LauncherError::InvalidInput(
            "该版本正在运行中，请先退出游戏后再重命名".into(),
        ));
    }

    let mc_root = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        PathBuf::from(guard.get().minecraft_dir)
    };
    let old_clone = old_version_id.clone();
    let new_clone = new_version_id.clone();
    tokio::task::spawn_blocking(move || rename_version_fs(&mc_root, &old_clone, &new_clone))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    if let Some(ov) = cfg.instance_overrides.remove(&old_version_id) {
        cfg.instance_overrides.insert(new_version_id.clone(), ov);
    }
    if let Some(st) = cfg.instance_stats.remove(&old_version_id) {
        cfg.instance_stats.insert(new_version_id.clone(), st);
    }
    if cfg.selected_version.as_deref() == Some(&old_version_id) {
        cfg.selected_version = Some(new_version_id.clone());
    }
    for srv in &mut cfg.saved_servers {
        if srv.preferred_version_id.as_deref() == Some(&old_version_id) {
            srv.preferred_version_id = Some(new_version_id.clone());
        }
    }
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

fn collect_log_and_crash_dirs(mc_root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![mc_root.join("logs"), mc_root.join("crash-reports")];
    let versions_dir = mc_root.join("versions");
    if let Ok(entries) = std::fs::read_dir(&versions_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                dirs.push(p.join("logs"));
                dirs.push(p.join("crash-reports"));
            }
        }
    }
    dirs
}

fn top_level_files_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

fn compute_storage_overview(mc_root: &Path, app_data_dir: &Path) -> StorageOverview {
    let mut instances = Vec::new();
    let versions_dir = mc_root.join("versions");
    if let Ok(entries) = std::fs::read_dir(&versions_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let id = entry.file_name().to_string_lossy().to_string();
                let size_bytes = calc_dir_size_bytes(&p);
                instances.push(InstanceStorageEntry {
                    version_id: id,
                    size_bytes,
                });
            }
        }
    }
    instances.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));

    let updates_cache_bytes = calc_dir_size_bytes(&app_data_dir.join("cache").join("updates"));
    let skins_cache_bytes = top_level_files_size(&app_data_dir.join("cache").join("skins"));
    let logs_and_crashes_bytes = collect_log_and_crash_dirs(mc_root)
        .into_iter()
        .map(|d| calc_dir_size_bytes(&d))
        .fold(0u64, |acc, x| acc.saturating_add(x));
    let runtimes_bytes = calc_dir_size_bytes(&app_data_dir.join("runtimes"));

    StorageOverview {
        instances,
        updates_cache_bytes,
        skins_cache_bytes,
        logs_and_crashes_bytes,
        runtimes_bytes,
    }
}

fn clean_dir_contents(dir: &Path, recursive: bool) -> (u64, usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut freed = 0u64;
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            let sz = meta.len();
            if std::fs::remove_file(&p).is_ok() {
                freed = freed.saturating_add(sz);
                removed += 1;
            }
        } else if recursive && meta.is_dir() {
            let sz = calc_dir_size_bytes(&p);
            if std::fs::remove_dir_all(&p).is_ok() {
                freed = freed.saturating_add(sz);
                removed += 1;
            }
        }
    }
    (freed, removed)
}

fn clean_storage_targets(
    mc_root: &Path,
    app_data_dir: &Path,
    targets: &[String],
) -> CleanStorageResult {
    let mut freed_bytes = 0u64;
    let mut removed_files = 0usize;
    for t in targets {
        match t.as_str() {
            "updates_cache" => {
                let (f, r) = clean_dir_contents(&app_data_dir.join("cache").join("updates"), true);
                freed_bytes = freed_bytes.saturating_add(f);
                removed_files += r;
            }
            "skins_cache" => {
                // Only remove top-level cached JSON files, preserving custom/ offline skins
                let (f, r) = clean_dir_contents(&app_data_dir.join("cache").join("skins"), false);
                freed_bytes = freed_bytes.saturating_add(f);
                removed_files += r;
            }
            "logs_and_crashes" => {
                for dir in collect_log_and_crash_dirs(mc_root) {
                    let (f, r) = clean_dir_contents(&dir, true);
                    freed_bytes = freed_bytes.saturating_add(f);
                    removed_files += r;
                }
            }
            _ => {}
        }
    }
    CleanStorageResult {
        freed_bytes,
        removed_files,
    }
}

#[tauri::command]
pub async fn get_storage_overview(
    state: State<'_, AppState>,
) -> Result<StorageOverview, LauncherError> {
    let (mc_root, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (
            PathBuf::from(guard.get().minecraft_dir),
            guard.app_data_dir().to_path_buf(),
        )
    };
    tokio::task::spawn_blocking(move || compute_storage_overview(&mc_root, &app_data_dir))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn clean_launcher_storage(
    state: State<'_, AppState>,
    targets: Vec<String>,
) -> Result<CleanStorageResult, LauncherError> {
    let (mc_root, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (
            PathBuf::from(guard.get().minecraft_dir),
            guard.app_data_dir().to_path_buf(),
        )
    };
    tokio::task::spawn_blocking(move || clean_storage_targets(&mc_root, &app_data_dir, &targets))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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

    #[test]
    fn clone_and_rename_version_updates_json_id_and_jars() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path();
        let src_dir = mc_root.join("versions").join("1.20.1-Fabric");
        std::fs::create_dir_all(src_dir.join("mods")).unwrap();
        std::fs::write(
            src_dir.join("1.20.1-Fabric.json"),
            r#"{"id":"1.20.1-Fabric","type":"release"}"#,
        )
        .unwrap();
        std::fs::write(src_dir.join("1.20.1-Fabric.jar"), b"jar-bytes").unwrap();
        std::fs::write(src_dir.join("mods").join("sodium.jar"), b"mod-bytes").unwrap();

        clone_version_fs(mc_root, "1.20.1-Fabric", "1.20.1-Test").unwrap();
        let cloned_dir = mc_root.join("versions").join("1.20.1-Test");
        assert!(cloned_dir.join("1.20.1-Test.jar").is_file());
        assert!(cloned_dir.join("mods").join("sodium.jar").is_file());
        let cloned_json: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(cloned_dir.join("1.20.1-Test.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(cloned_json["id"], "1.20.1-Test");

        rename_version_fs(mc_root, "1.20.1-Test", "1.20.1-Renamed").unwrap();
        assert!(!cloned_dir.exists());
        let renamed_dir = mc_root.join("versions").join("1.20.1-Renamed");
        assert!(renamed_dir.join("1.20.1-Renamed.jar").is_file());
        let renamed_json: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(renamed_dir.join("1.20.1-Renamed.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(renamed_json["id"], "1.20.1-Renamed");
    }

    #[test]
    fn storage_cleanup_frees_caches_and_preserves_custom_offline_skins() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().join("mc");
        let app_data = dir.path().join("appdata");
        std::fs::create_dir_all(app_data.join("cache").join("updates")).unwrap();
        std::fs::create_dir_all(app_data.join("cache").join("skins").join("custom")).unwrap();
        std::fs::create_dir_all(mc_root.join("logs")).unwrap();
        std::fs::create_dir_all(mc_root.join("versions").join("v1").join("crash-reports")).unwrap();

        std::fs::write(app_data.join("cache").join("updates").join("old.exe"), b"12345").unwrap();
        std::fs::write(app_data.join("cache").join("skins").join("ms.json"), b"{}").unwrap();
        std::fs::write(
            app_data.join("cache").join("skins").join("custom").join("offline.png"),
            b"keep-me",
        )
        .unwrap();
        std::fs::write(mc_root.join("logs").join("latest.log"), b"logline").unwrap();
        std::fs::write(
            mc_root.join("versions").join("v1").join("crash-reports").join("crash.txt"),
            b"boom",
        )
        .unwrap();

        let overview = compute_storage_overview(&mc_root, &app_data);
        assert_eq!(overview.updates_cache_bytes, 5);
        assert_eq!(overview.skins_cache_bytes, 2);
        assert_eq!(overview.logs_and_crashes_bytes, 11);

        let res = clean_storage_targets(
            &mc_root,
            &app_data,
            &[
                "updates_cache".into(),
                "skins_cache".into(),
                "logs_and_crashes".into(),
            ],
        );
        assert_eq!(res.freed_bytes, 18);
        assert!(app_data
            .join("cache")
            .join("skins")
            .join("custom")
            .join("offline.png")
            .is_file());
    }
}
