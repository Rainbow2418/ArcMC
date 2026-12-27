use crate::commands::versions::recommended_java_for_mc_version;
use crate::commands::AppState;
use crate::config::models::{InstanceOverride, IsolationMode};
use crate::config::secrets::{AccountSecret, CURSEFORGE_API_KEY_ENTRY};
use crate::content::curseforge::resolve_curseforge_files_batch;
use crate::download::pool::BatchDownloadItem;
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::java::{scan_local_javas, select_best_java};
use crate::minecraft::installer::{install_version, validate_version_id, InstallContext, LoaderSelection};
use crate::minecraft::launch::resolve_game_dir;
use crate::modpack::{
    build_curseforge_manual_list, build_mrpack_download_items, build_mrpack_export,
    extract_zip_prefix_safely, inspect_modpack as inspect_pack, parse_curseforge_manifest,
    parse_mrpack_index, rollback_version_dir, safe_join_under, ManualModpackFile,
    ModpackExportResult, ModpackFormat, ModpackImportResult, ModpackPreview,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

fn read_curseforge_key(state: &State<'_, AppState>) -> Result<Option<String>, LauncherError> {
    let secrets = state
        .secrets
        .lock()
        .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
    Ok(match secrets.get(CURSEFORGE_API_KEY_ENTRY) {
        Some(AccountSecret::CurseforgeApiKey(k)) if !k.api_key.trim().is_empty() => {
            Some(k.api_key.clone())
        }
        _ => None,
    })
}

fn cleanup_rollback(state: &State<'_, AppState>, mc_root: &std::path::Path, version_id: &str) {
    rollback_version_dir(mc_root, version_id);
    if let Ok(mut guard) = state.config.lock() {
        let mut cfg = guard.get();
        if cfg.instance_overrides.remove(version_id).is_some() {
            let _ = guard.save(cfg);
        }
    }
}

#[tauri::command]
pub async fn inspect_modpack(
    state: State<'_, AppState>,
    archive_path: String,
) -> Result<ModpackPreview, LauncherError> {
    let has_key = read_curseforge_key(&state)?.is_some();
    let path = PathBuf::from(archive_path);
    tokio::task::spawn_blocking(move || inspect_pack(&path, has_key))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn import_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    archive_path: String,
    custom_version_id: String,
) -> Result<ModpackImportResult, LauncherError> {
    validate_version_id(&custom_version_id)?;
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let ver_dir = mc_root.join("versions").join(&custom_version_id);
    if ver_dir.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "本地已存在同名版本 {custom_version_id}，请换一个实例名称"
        )));
    }

    let archive_pb = PathBuf::from(&archive_path);
    // Register cancellation token immediately
    let cancel = CancellationToken::new();
    {
        let mut map = state
            .downloads
            .lock()
            .map_err(|_| LauncherError::Internal("下载队列锁异常".into()))?;
        map.insert(task_id.clone(), cancel.clone());
    }

    let result = import_modpack_with_token(
        app,
        &state,
        task_id.clone(),
        archive_pb,
        custom_version_id,
        cancel,
    )
    .await;

    if let Ok(mut map) = state.downloads.lock() {
        map.remove(&task_id);
    }

    result
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn install_remote_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    custom_version_id: String,
    download_url: String,
    file_name: String,
    sha512: Option<String>,
    sha1: Option<String>,
    file_size: Option<u64>,
) -> Result<ModpackImportResult, LauncherError> {
    validate_version_id(&custom_version_id)?;
    let trimmed_url = download_url.trim();
    if !(trimmed_url.starts_with("https://") || trimmed_url.starts_with("http://")) {
        return Err(LauncherError::InvalidInput("无效的整合包下载地址".into()));
    }

    let (cfg, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (guard.get(), guard.app_data_dir().to_path_buf())
    };

    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let ver_dir = mc_root.join("versions").join(&custom_version_id);
    if ver_dir.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "本地已存在同名版本 {custom_version_id}，请换一个实例名称"
        )));
    }

    let raw_name = file_name
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .unwrap_or("modpack.mrpack");
    let safe_file_name: String = raw_name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cache_dir = app_data_dir.join("cache").join("modpacks");
    std::fs::create_dir_all(&cache_dir)?;
    let temp_archive = cache_dir.join(format!("{task_id}_{safe_file_name}"));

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
    let dl_item = BatchDownloadItem {
        candidates: vec![trimmed_url.to_string()],
        dest: temp_archive.clone(),
        sha1,
        sha512,
        size: file_size,
        display_name: safe_file_name,
    };

    let dl_res = pool
        .download_batch_best_effort(
            &task_id,
            "下载整合包压缩包",
            vec![dl_item],
            cancel.clone(),
            move |p| {
                let _ = app_dl.emit("download://progress", p);
            },
        )
        .await;

    let result = match dl_res {
        Err(err) => Err(err),
        Ok(failed) if !failed.is_empty() => Err(LauncherError::Install(format!(
            "整合包下载失败: {}",
            failed[0].reason
        ))),
        Ok(_) => {
            import_modpack_with_token(
                app,
                &state,
                task_id.clone(),
                temp_archive.clone(),
                custom_version_id,
                cancel,
            )
            .await
        }
    };

    let _ = std::fs::remove_file(&temp_archive);
    if let Ok(mut map) = state.downloads.lock() {
        map.remove(&task_id);
    }
    result
}

async fn import_modpack_with_token(
    app: AppHandle,
    state: &State<'_, AppState>,
    task_id: String,
    archive_pb: PathBuf,
    custom_version_id: String,
    cancel: CancellationToken,
) -> Result<ModpackImportResult, LauncherError> {
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let cf_key = read_curseforge_key(state)?;
    let preview = {
        let p = archive_pb.clone();
        let has_key = cf_key.is_some();
        tokio::task::spawn_blocking(move || inspect_pack(&p, has_key))
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))??
    };

    // Force isolated mode for imported modpack
    {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let mut next_cfg = guard.get();
        let entry = next_cfg
            .instance_overrides
            .entry(custom_version_id.clone())
            .or_default();
        entry.isolation = IsolationMode::Isolated;
        guard.save(next_cfg)?;
    }

    let java_path = if matches!(
        preview.loader,
        LoaderSelection::Forge { .. } | LoaderSelection::NeoForge { .. }
    ) {
        if !cfg.java.auto_select {
            cfg.java.custom_java_path.as_ref().map(PathBuf::from)
        } else {
            let mut extra = cfg.java.extra_java_paths.clone();
            if let Some(custom) = &cfg.java.custom_java_path {
                extra.push(custom.clone());
            }
            let required_java = recommended_java_for_mc_version(&mc_root, &preview.mc_version);
            let javas = tokio::task::spawn_blocking(move || scan_local_javas(&extra))
                .await
                .map_err(|e| LauncherError::Internal(e.to_string()))?;
            select_best_java(&javas, required_java)
                .selected
                .or_else(|| javas.into_iter().next())
                .map(|j| j.path)
        }
    } else {
        None
    };

    let pool = DownloadPool::new(
        state.client.clone(),
        cfg.download.concurrency,
        cfg.download.source,
        cfg.download.max_retries,
    );
    let app_clone = app.clone();
    let on_progress: Arc<dyn Fn(crate::download::DownloadProgress) + Send + Sync> =
        Arc::new(move |progress| {
            let _ = app_clone.emit("download://progress", progress);
        });

    // Step 1: Install base MC + mod loader
    let install_res = install_version(InstallContext {
        task_id: task_id.clone(),
        mc_root: mc_root.clone(),
        mc_version: preview.mc_version.clone(),
        custom_version_id: custom_version_id.clone(),
        loader: preview.loader.clone(),
        java_path,
        client: state.client.clone(),
        pool: pool.clone(),
        source: cfg.download.source,
        cancel: cancel.clone(),
        on_progress: Arc::clone(&on_progress),
    })
    .await;

    if let Err(err) = install_res {
        cleanup_rollback(state, &mc_root, &custom_version_id);
        return Err(err);
    }

    // Step 2: Download modpack files & extract overrides
    let game_dir = mc_root.join("versions").join(&custom_version_id);
    let result: Result<ModpackImportResult, LauncherError> = async {
        match preview.format {
            ModpackFormat::Mrpack => {
                let p = archive_pb.clone();
                let index = tokio::task::spawn_blocking(move || parse_mrpack_index(&p))
                    .await
                    .map_err(|e| LauncherError::Internal(e.to_string()))??;
                let items = build_mrpack_download_items(&index, &game_dir)?;
                let total_dl = items.len();
                let prog_cb = Arc::clone(&on_progress);
                let failed = pool
                    .download_batch_best_effort(
                        &task_id,
                        "下载整合包文件",
                        items,
                        cancel.clone(),
                        move |p| prog_cb(p),
                    )
                    .await?;
                let p_ov = archive_pb.clone();
                let gd_ov = game_dir.clone();
                let extracted = tokio::task::spawn_blocking(move || -> Result<usize, LauncherError> {
                    let a = extract_zip_prefix_safely(&p_ov, "overrides", &gd_ov)?;
                    let b = extract_zip_prefix_safely(&p_ov, "client-overrides", &gd_ov)?;
                    Ok(a + b)
                })
                .await
                .map_err(|e| LauncherError::Internal(e.to_string()))??;
                Ok(ModpackImportResult {
                    version_id: custom_version_id.clone(),
                    installed_files: total_dl.saturating_sub(failed.len()) + extracted,
                    failed_files: failed,
                    manual_files: Vec::new(),
                })
            }
            ModpackFormat::CurseforgeZip => {
                let p = archive_pb.clone();
                let manifest = tokio::task::spawn_blocking(move || parse_curseforge_manifest(&p))
                    .await
                    .map_err(|e| LauncherError::Internal(e.to_string()))??;
                let ov_dir = manifest.overrides.clone();
                let p_ov = archive_pb.clone();
                let gd_ov = game_dir.clone();
                let extracted = tokio::task::spawn_blocking(move || {
                    extract_zip_prefix_safely(&p_ov, &ov_dir, &gd_ov)
                })
                .await
                .map_err(|e| LauncherError::Internal(e.to_string()))??;

                let Some(api_key) = cf_key else {
                    let manual = build_curseforge_manual_list(&manifest);
                    return Ok(ModpackImportResult {
                        version_id: custom_version_id.clone(),
                        installed_files: extracted,
                        failed_files: Vec::new(),
                        manual_files: manual,
                    });
                };

                let file_ids: Vec<u64> = manifest.files.iter().map(|f| f.file_id).collect();
                let resolved = resolve_curseforge_files_batch(&state.client, &api_key, &file_ids).await?;
                let mut dl_items = Vec::new();
                let mut manual_files = Vec::new();
                for rf in resolved {
                    if let Some(url) = rf.download_url {
                        let rel = format!("mods/{}", rf.file_name);
                        let dest = safe_join_under(&game_dir, &rel)?;
                        dl_items.push(BatchDownloadItem {
                            candidates: vec![url],
                            dest,
                            sha1: rf.sha1,
                            sha512: None,
                            size: Some(rf.file_size),
                            display_name: rf.file_name,
                        });
                    } else {
                        manual_files.push(ManualModpackFile {
                            project_id: rf.mod_id,
                            file_id: rf.file_id,
                            file_name: Some(rf.file_name),
                            url: rf.manual_url,
                            reason: "作者禁用了 CurseForge 第三方直接下载".into(),
                        });
                    }
                }
                let total_dl = dl_items.len();
                let prog_cb = Arc::clone(&on_progress);
                let failed = pool
                    .download_batch_best_effort(
                        &task_id,
                        "下载 CurseForge 整合包 Mod",
                        dl_items,
                        cancel.clone(),
                        move |p| prog_cb(p),
                    )
                    .await?;
                Ok(ModpackImportResult {
                    version_id: custom_version_id.clone(),
                    installed_files: total_dl.saturating_sub(failed.len()) + extracted,
                    failed_files: failed,
                    manual_files,
                })
            }
        }
    }
    .await;

    if result.is_err() {
        cleanup_rollback(state, &mc_root, &custom_version_id);
    }

    result
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn export_modpack(
    state: State<'_, AppState>,
    version_id: String,
    output_path: String,
    pack_name: String,
    pack_version: String,
    summary: String,
    include_entries: Vec<String>,
) -> Result<ModpackExportResult, LauncherError> {
    validate_version_id(&version_id)?;
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let inst_override = cfg
        .instance_overrides
        .get(&version_id)
        .cloned()
        .unwrap_or_else(InstanceOverride::default);
    let game_dir = resolve_game_dir(
        &mc_root,
        &version_id,
        cfg.version_isolation,
        inst_override.isolation,
    );
    let out_pb = PathBuf::from(&output_path);

    build_mrpack_export(
        &state.client,
        &mc_root,
        &version_id,
        &game_dir,
        &out_pb,
        &pack_name,
        &pack_version,
        &summary,
        &include_entries,
    )
    .await
}
