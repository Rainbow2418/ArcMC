use crate::commands::AppState;
use crate::config::models::InstanceOverride;
use crate::config::secrets::{AccountSecret, CURSEFORGE_API_KEY_ENTRY};
use crate::content::curseforge::{list_curseforge_files, search_curseforge};
use crate::content::local::{
    content_dir, delete_local_content as local_delete, import_local_content_files as local_import,
    list_local_content as local_list, toggle_local_content as local_toggle,
    validate_single_filename,
};
use crate::content::modrinth::{
    check_modrinth_updates, fetch_modrinth_projects_by_slugs, list_modrinth_versions,
    resolve_modrinth_install_targets, search_modrinth,
};
use crate::content::saves::{
    backup_world_save as save_backup_world, delete_instance_screenshot as save_delete_screenshot,
    delete_save_backup as save_delete_backup, delete_world_save as save_delete_world,
    export_world_save_zip as save_export_world_zip,
    list_instance_screenshots as save_list_screenshots, list_save_backups as save_list_backups,
    list_world_saves as save_list_worlds, read_instance_screenshot as save_read_screenshot,
    restore_world_save_backup as save_restore_world, SaveBackupEntry, ScreenshotEntry,
    WorldSaveSummary,
};
use crate::content::zh_dict::contains_cjk;
use crate::content::{
    ContentKind, ContentUpdateCandidate, InstallContentResult, LocalContentItem, RemoteContentHit,
    RemoteContentSource, RemoteContentVersion, RemoteSortBy, ZhDictStatus,
};
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::minecraft::installer::validate_version_id;
use crate::minecraft::launch::resolve_game_dir;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tauri::State;
use tokio_util::sync::CancellationToken;

fn resolve_instance_game_dir(
    state: &State<'_, AppState>,
    version_id: &str,
) -> Result<PathBuf, LauncherError> {
    validate_version_id(version_id)?;
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let inst_override = cfg
        .instance_overrides
        .get(version_id)
        .cloned()
        .unwrap_or_else(InstanceOverride::default);
    Ok(resolve_game_dir(
        &PathBuf::from(&cfg.minecraft_dir),
        version_id,
        cfg.version_isolation,
        inst_override.isolation,
    ))
}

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

#[tauri::command]
pub async fn list_local_content(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
) -> Result<Vec<LocalContentItem>, LauncherError> {
    state
        .zh_dict
        .maybe_spawn_background_sync(state.client.clone());
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let mut items = tokio::task::spawn_blocking(move || local_list(&game_dir, kind))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;
    state.zh_dict.snapshot().annotate_local_items(&mut items);
    Ok(items)
}

#[tauri::command]
pub async fn toggle_local_content(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    file_name: String,
    enabled: bool,
) -> Result<LocalContentItem, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let mut item =
        tokio::task::spawn_blocking(move || local_toggle(&game_dir, kind, &file_name, enabled))
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))??;
    state
        .zh_dict
        .snapshot()
        .annotate_local_items(std::slice::from_mut(&mut item));
    Ok(item)
}

#[tauri::command]
pub async fn delete_local_content(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    file_name: String,
) -> Result<(), LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || local_delete(&game_dir, kind, &file_name))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn import_local_content_files(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    source_paths: Vec<String>,
) -> Result<usize, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let paths: Vec<PathBuf> = source_paths.into_iter().map(PathBuf::from).collect();
    tokio::task::spawn_blocking(move || local_import(&game_dir, kind, &paths))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

fn merge_chinese_hits(
    direct_hits: Vec<RemoteContentHit>,
    fallback_hits: Vec<RemoteContentHit>,
    pinned_slugs: &[String],
    limit: usize,
) -> Vec<RemoteContentHit> {
    let author_by_id: HashMap<String, String> = fallback_hits
        .iter()
        .filter(|h| !h.author.trim().is_empty())
        .map(|h| (h.project_id.clone(), h.author.clone()))
        .collect();

    let mut merged: Vec<RemoteContentHit> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for mut hit in direct_hits {
        if hit.author.trim().is_empty() {
            if let Some(a) = author_by_id.get(&hit.project_id) {
                hit.author = a.clone();
            }
        }
        if seen.insert(hit.project_id.clone()) {
            merged.push(hit);
        }
    }

    if !pinned_slugs.is_empty() {
        let rank_map: HashMap<String, usize> = pinned_slugs
            .iter()
            .enumerate()
            .map(|(i, s)| (s.to_ascii_lowercase(), i))
            .collect();
        let mut pinned: Vec<(usize, RemoteContentHit)> = Vec::new();
        let mut rest: Vec<RemoteContentHit> = Vec::new();
        for hit in fallback_hits {
            if !seen.insert(hit.project_id.clone()) {
                continue;
            }
            if let Some(&rank) = rank_map.get(&hit.slug.to_ascii_lowercase()) {
                pinned.push((rank, hit));
            } else {
                rest.push(hit);
            }
        }
        pinned.sort_by_key(|(rank, _)| *rank);
        merged.extend(pinned.into_iter().map(|(_, h)| h));
        merged.extend(rest);
    } else {
        for hit in fallback_hits {
            if seen.insert(hit.project_id.clone()) {
                merged.push(hit);
            }
        }
    }

    merged.truncate(limit.clamp(1, 50));
    merged
}

#[tauri::command]
pub async fn get_zh_dict_status(state: State<'_, AppState>) -> Result<ZhDictStatus, LauncherError> {
    state
        .zh_dict
        .maybe_spawn_background_sync(state.client.clone());
    Ok(state.zh_dict.status())
}

#[tauri::command]
pub async fn refresh_zh_dict(state: State<'_, AppState>) -> Result<ZhDictStatus, LauncherError> {
    state.zh_dict.refresh_from_remote(&state.client).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn search_remote_content(
    state: State<'_, AppState>,
    source: RemoteContentSource,
    query: String,
    kind: ContentKind,
    mc_version: String,
    loader: Option<String>,
    sort_by: Option<RemoteSortBy>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    state
        .zh_dict
        .maybe_spawn_background_sync(state.client.clone());

    let sort_by = sort_by.unwrap_or(RemoteSortBy::Downloads);
    let offset = offset.unwrap_or(0);
    let limit = limit.unwrap_or(20);
    let dict = state.zh_dict.snapshot();

    let mut hits = if !contains_cjk(&query) {
        match source {
            RemoteContentSource::Modrinth => {
                search_modrinth(
                    &state.client,
                    &query,
                    kind,
                    &mc_version,
                    loader.as_deref(),
                    sort_by,
                    offset,
                    limit,
                )
                .await?
            }
            RemoteContentSource::Curseforge => {
                let api_key = read_curseforge_key(&state)?.ok_or_else(|| {
                    LauncherError::InvalidInput(
                        "尚未配置 CurseForge API Key，请前往「全局设置」填写后再搜索 CurseForge"
                            .into(),
                    )
                })?;
                search_curseforge(
                    &state.client,
                    &api_key,
                    &query,
                    kind,
                    &mc_version,
                    loader.as_deref(),
                    sort_by,
                    offset,
                    limit,
                )
                .await?
            }
        }
    } else {
        let plan = dict.plan_chinese_query(&query, source);
        let effective_queries: Vec<String> = if plan.fallback_queries.is_empty() {
            vec![query.clone()]
        } else {
            plan.fallback_queries.clone()
        };

        match source {
            RemoteContentSource::Modrinth => {
                if offset == 0 {
                    let direct_hits = if !plan.direct_slugs.is_empty() {
                        fetch_modrinth_projects_by_slugs(
                            &state.client,
                            &plan.direct_slugs,
                            kind,
                            &mc_version,
                            loader.as_deref(),
                        )
                        .await
                        .unwrap_or_default()
                    } else {
                        Vec::new()
                    };

                    let mut fallback_hits = Vec::new();
                    let mut last_err: Option<LauncherError> = None;
                    for fq in &effective_queries {
                        match search_modrinth(
                            &state.client,
                            fq,
                            kind,
                            &mc_version,
                            loader.as_deref(),
                            sort_by,
                            0,
                            limit,
                        )
                        .await
                        {
                            Ok(part) => fallback_hits.extend(part),
                            Err(e) => last_err = Some(e),
                        }
                    }
                    if direct_hits.is_empty() && fallback_hits.is_empty() {
                        if let Some(e) = last_err {
                            return Err(e);
                        }
                    }
                    merge_chinese_hits(direct_hits, fallback_hits, &plan.direct_slugs, limit)
                } else {
                    let primary_q = effective_queries
                        .first()
                        .map(String::as_str)
                        .unwrap_or(query.as_str());
                    search_modrinth(
                        &state.client,
                        primary_q,
                        kind,
                        &mc_version,
                        loader.as_deref(),
                        sort_by,
                        offset,
                        limit,
                    )
                    .await?
                }
            }
            RemoteContentSource::Curseforge => {
                let api_key = read_curseforge_key(&state)?.ok_or_else(|| {
                    LauncherError::InvalidInput(
                        "尚未配置 CurseForge API Key，请前往「全局设置」填写后再搜索 CurseForge"
                            .into(),
                    )
                })?;
                if offset == 0 {
                    let mut fallback_hits = Vec::new();
                    let mut last_err: Option<LauncherError> = None;
                    for fq in &effective_queries {
                        match search_curseforge(
                            &state.client,
                            &api_key,
                            fq,
                            kind,
                            &mc_version,
                            loader.as_deref(),
                            sort_by,
                            0,
                            limit,
                        )
                        .await
                        {
                            Ok(part) => fallback_hits.extend(part),
                            Err(e) => last_err = Some(e),
                        }
                    }
                    if fallback_hits.is_empty() {
                        if let Some(e) = last_err {
                            return Err(e);
                        }
                    }
                    merge_chinese_hits(Vec::new(), fallback_hits, &plan.direct_slugs, limit)
                } else {
                    let primary_q = effective_queries
                        .first()
                        .map(String::as_str)
                        .unwrap_or(query.as_str());
                    search_curseforge(
                        &state.client,
                        &api_key,
                        primary_q,
                        kind,
                        &mc_version,
                        loader.as_deref(),
                        sort_by,
                        offset,
                        limit,
                    )
                    .await?
                }
            }
        }
    };

    dict.annotate_remote_hits(&mut hits);
    Ok(hits)
}

#[tauri::command]
pub async fn list_remote_content_versions(
    state: State<'_, AppState>,
    source: RemoteContentSource,
    project_id: String,
    kind: ContentKind,
    mc_version: String,
    loader: Option<String>,
) -> Result<Vec<RemoteContentVersion>, LauncherError> {
    match source {
        RemoteContentSource::Modrinth => {
            list_modrinth_versions(
                &state.client,
                &project_id,
                kind,
                &mc_version,
                loader.as_deref(),
            )
            .await
        }
        RemoteContentSource::Curseforge => {
            let api_key = read_curseforge_key(&state)?.ok_or_else(|| {
                LauncherError::InvalidInput("尚未配置 CurseForge API Key".into())
            })?;
            list_curseforge_files(
                &state.client,
                &api_key,
                &project_id,
                kind,
                &mc_version,
                loader.as_deref(),
            )
            .await
        }
    }
}

#[tauri::command]
pub async fn install_remote_content(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    mc_version: String,
    loader: Option<String>,
    remote_version: RemoteContentVersion,
) -> Result<InstallContentResult, LauncherError> {
    validate_single_filename(&remote_version.file_name)?;
    let download_url = remote_version.download_url.clone().ok_or_else(|| {
        let manual = remote_version
            .manual_url
            .as_deref()
            .unwrap_or("https://www.curseforge.com");
        LauncherError::Install(format!(
            "该作者禁用了第三方直接下载，请手动前往下载: {manual}"
        ))
    })?;

    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let target_dir = content_dir(&game_dir, kind);
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let pool = DownloadPool::new(
        state.client.clone(),
        cfg.download.concurrency,
        cfg.download.source,
        cfg.download.max_retries,
    );

    let gdir_clone = game_dir.clone();
    let local_items = tokio::task::spawn_blocking(move || local_list(&gdir_clone, kind))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

    let plan = if remote_version.source == RemoteContentSource::Modrinth {
        resolve_modrinth_install_targets(
            &state.client,
            &remote_version,
            &local_items,
            kind,
            &mc_version,
            loader.as_deref(),
        )
        .await?
    } else {
        crate::content::modrinth::ModrinthInstallPlan {
            files_to_replace: Vec::new(),
            dependencies: Vec::new(),
        }
    };

    let cancel = CancellationToken::new();
    let dest = target_dir.join(&remote_version.file_name);
    pool.download_item_with_hashes(
        &[download_url],
        &dest,
        remote_version.sha1.as_deref(),
        remote_version.sha512.as_deref(),
        &cancel,
    )
    .await?;

    // Remove superseded old files ONLY after new file succeeded verification
    let mut replaced_files = Vec::new();
    for old_name in plan.files_to_replace {
        if validate_single_filename(&old_name).is_ok() {
            let old_path = target_dir.join(&old_name);
            if old_path.exists() && std::fs::remove_file(&old_path).is_ok() {
                replaced_files.push(old_name);
            }
        }
    }

    let mut installed_dependencies = Vec::new();
    for dep in plan.dependencies {
        if validate_single_filename(&dep.file_name).is_err() {
            continue;
        }
        let Some(dep_url) = dep.download_url else {
            continue;
        };
        let dep_dest = target_dir.join(&dep.file_name);
        if pool
            .download_item_with_hashes(
                &[dep_url],
                &dep_dest,
                dep.sha1.as_deref(),
                dep.sha512.as_deref(),
                &cancel,
            )
            .await
            .is_ok()
        {
            installed_dependencies.push(dep.file_name);
        }
    }

    Ok(InstallContentResult {
        installed_file_name: remote_version.file_name,
        installed_dependencies,
        replaced_files,
    })
}

#[tauri::command]
pub async fn check_content_updates(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    mc_version: String,
    loader: Option<String>,
) -> Result<Vec<ContentUpdateCandidate>, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let local_items = tokio::task::spawn_blocking(move || local_list(&game_dir, kind))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;
    check_modrinth_updates(
        &state.client,
        &local_items,
        kind,
        &mc_version,
        loader.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn apply_content_update(
    state: State<'_, AppState>,
    version_id: String,
    kind: ContentKind,
    candidate: ContentUpdateCandidate,
) -> Result<String, LauncherError> {
    validate_single_filename(&candidate.local_file_name)?;
    validate_single_filename(&candidate.latest_file_name)?;

    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let target_dir = content_dir(&game_dir, kind);
    let was_disabled = candidate
        .local_file_name
        .to_ascii_lowercase()
        .ends_with(".disabled");
    let final_name = if was_disabled {
        format!("{}.disabled", candidate.latest_file_name)
    } else {
        candidate.latest_file_name.clone()
    };

    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let pool = DownloadPool::new(
        state.client.clone(),
        cfg.download.concurrency,
        cfg.download.source,
        cfg.download.max_retries,
    );
    let dest = target_dir.join(&final_name);
    pool.download_item_with_hashes(
        &[candidate.download_url],
        &dest,
        candidate.sha1.as_deref(),
        candidate.sha512.as_deref(),
        &CancellationToken::new(),
    )
    .await?;

    if candidate.local_file_name != final_name {
        let old_path = target_dir.join(&candidate.local_file_name);
        if old_path.exists() {
            let _ = std::fs::remove_file(&old_path);
        }
    }

    Ok(final_name)
}

#[tauri::command]
pub async fn list_world_saves(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<Vec<WorldSaveSummary>, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_list_worlds(&game_dir))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn list_save_backups(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
) -> Result<Vec<SaveBackupEntry>, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_list_backups(&game_dir, &world_folder))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn backup_world_save(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
) -> Result<SaveBackupEntry, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_backup_world(&game_dir, &world_folder))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn restore_world_save_backup(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
    backup_file_name: String,
) -> Result<(), LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || {
        save_restore_world(&game_dir, &world_folder, &backup_file_name)
    })
    .await
    .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn export_world_save(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
    dest_path: String,
) -> Result<String, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    let dest = PathBuf::from(dest_path);
    tokio::task::spawn_blocking(move || save_export_world_zip(&game_dir, &world_folder, &dest))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn delete_world_save(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
) -> Result<(), LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_delete_world(&game_dir, &world_folder))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn delete_save_backup(
    state: State<'_, AppState>,
    version_id: String,
    world_folder: String,
    backup_file_name: String,
) -> Result<(), LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || {
        save_delete_backup(&game_dir, &world_folder, &backup_file_name)
    })
    .await
    .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn list_instance_screenshots(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<Vec<ScreenshotEntry>, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_list_screenshots(&game_dir))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn read_instance_screenshot(
    state: State<'_, AppState>,
    version_id: String,
    file_name: String,
) -> Result<String, LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_read_screenshot(&game_dir, &file_name))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn delete_instance_screenshot(
    state: State<'_, AppState>,
    version_id: String,
    file_name: String,
) -> Result<(), LauncherError> {
    let game_dir = resolve_instance_game_dir(&state, &version_id)?;
    tokio::task::spawn_blocking(move || save_delete_screenshot(&game_dir, &file_name))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_hit(id: &str, slug: &str, author: &str) -> RemoteContentHit {
        RemoteContentHit {
            source: RemoteContentSource::Modrinth,
            project_id: id.into(),
            slug: slug.into(),
            title: slug.into(),
            zh_title: None,
            description: String::new(),
            icon_url: None,
            author: author.into(),
            downloads: 100,
            categories: Vec::new(),
        }
    }

    #[test]
    fn merge_chinese_hits_pins_direct_and_backfills_author() {
        let direct = vec![mk_hit("P1", "create", "")];
        let fallback = vec![
            mk_hit("P2", "create-addon", "addon_dev"),
            mk_hit("P1", "create", "simibubi"),
            mk_hit("P3", "create-fabric", "fabric_dev"),
        ];
        let merged = merge_chinese_hits(
            direct,
            fallback,
            &["create".into(), "create-fabric".into()],
            20,
        );
        let ids: Vec<&str> = merged.iter().map(|h| h.project_id.as_str()).collect();
        assert_eq!(ids, vec!["P1", "P3", "P2"]);
        assert_eq!(merged[0].author, "simibubi");
    }
}
