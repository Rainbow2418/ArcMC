use crate::auth::microsoft::refresh_session;
use crate::auth::yggdrasil::{discover_api_root, ensure_authlib_injector_jar, ensure_valid_session};
use crate::commands::{AppState, StartupLaunchRequest};
use crate::config::models::{
    merge_launch_options, AccountKind, InstanceOverride, PostLaunchAction,
};
use crate::config::{probe_host_memory, ConfigManager};
use crate::config::secrets::AccountSecret;
use crate::crash::{analyze_crash, find_latest_report, CrashAnalysis, CrashInput};
use crate::download::DownloadPool;
use crate::error::LauncherError;
use crate::java::download::download_java_runtime;
use crate::java::{needs_auto_download, probe_java_executable, scan_local_javas, select_best_java};
use crate::minecraft::installer::validate_version_id;
use crate::minecraft::launch::{
    build_launch_spec, resolve_game_dir, split_jvm_args, AuthlibInjection, LaunchBuildInput,
    RunningInstanceInfo,
};
use crate::minecraft::manifest::resolve_version;
use chrono::Utc;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

fn record_instance_launch(config_mutex: &Mutex<ConfigManager>, version_id: &str, now_ts: i64) {
    if let Ok(mut guard) = config_mutex.lock() {
        let mut cfg = guard.get();
        let entry = cfg.instance_stats.entry(version_id.to_string()).or_default();
        entry.launch_count = entry.launch_count.saturating_add(1);
        entry.last_played_at = Some(now_ts);
        let _ = guard.save(cfg);
    }
}

fn record_instance_playtime(
    config_mutex: &Mutex<ConfigManager>,
    version_id: &str,
    elapsed_secs: u64,
    ended_ts: i64,
) {
    if let Ok(mut guard) = config_mutex.lock() {
        let mut cfg = guard.get();
        let entry = cfg.instance_stats.entry(version_id.to_string()).or_default();
        entry.total_play_seconds = entry.total_play_seconds.saturating_add(elapsed_secs);
        entry.last_played_at = Some(ended_ts);
        let _ = guard.save(cfg);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResponse {
    pub instance: RunningInstanceInfo,
    pub java_warning: Option<String>,
}

#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    override_server_address: Option<String>,
) -> Result<LaunchResponse, LauncherError> {
    validate_version_id(&version_id)?;
    let (cfg, app_data_dir) = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        (guard.get(), guard.app_data_dir().to_path_buf())
    };

    let active_id = cfg
        .active_account_id
        .clone()
        .ok_or_else(|| LauncherError::Auth("请先添加并选择一个游戏账号".into()))?;
    let mut account = cfg
        .accounts
        .iter()
        .find(|a| a.id == active_id)
        .cloned()
        .ok_or_else(|| LauncherError::Auth("当前选中的账号不存在".into()))?;

    let mc_root = PathBuf::from(&cfg.minecraft_dir);
    let resolved = resolve_version(&mc_root, &version_id)?;
    let inst_override = cfg
        .instance_overrides
        .get(&version_id)
        .cloned()
        .unwrap_or_else(InstanceOverride::default);

    // 1. Resolve access token & refresh if needed
    let mut authlib: Option<AuthlibInjection> = None;
    let access_token = match account.kind {
        AccountKind::Offline => "0".to_string(),
        AccountKind::Official => {
            let stored = {
                let secrets = state
                    .secrets
                    .lock()
                    .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
                match secrets.get(&account.id) {
                    Some(AccountSecret::Microsoft(t)) => t.clone(),
                    _ => {
                        return Err(LauncherError::Auth(
                            "未找到正版账号令牌，请重新登录微软账号".into(),
                        ))
                    }
                }
            };
            let now = Utc::now().timestamp();
            if stored.mc_expires_at - now < 300 {
                let (updated_acc, updated_toks) =
                    refresh_session(&state.client, &cfg.microsoft.client_id, &stored).await?;
                account = updated_acc;
                let mut secrets = state
                    .secrets
                    .lock()
                    .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
                secrets.set(account.id.clone(), AccountSecret::Microsoft(updated_toks.clone()))?;
                updated_toks.mc_access_token
            } else {
                stored.mc_access_token
            }
        }
        AccountKind::Yggdrasil => {
            let api_url = account
                .yggdrasil_api_url
                .clone()
                .ok_or_else(|| LauncherError::Auth("外置账号缺少认证服务器地址".into()))?;
            let stored = {
                let secrets = state
                    .secrets
                    .lock()
                    .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
                match secrets.get(&account.id) {
                    Some(AccountSecret::Yggdrasil(t)) => t.clone(),
                    _ => {
                        return Err(LauncherError::Auth(
                            "未找到外置账号令牌，请重新登录".into(),
                        ))
                    }
                }
            };
            let valid = ensure_valid_session(&state.client, &api_url, &stored).await?;
            if valid != stored {
                let mut secrets = state
                    .secrets
                    .lock()
                    .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
                secrets.set(account.id.clone(), AccountSecret::Yggdrasil(valid.clone()))?;
            }

            let jar_path = ensure_authlib_injector_jar(
                &state.client,
                &app_data_dir.join("cache"),
                cfg.download.source,
            )
            .await?;

            let cached_b64 = state
                .yggdrasil_prefetched
                .lock()
                .ok()
                .and_then(|m| m.get(&api_url).cloned());
            let prefetched_base64 = match cached_b64 {
                Some(b) => Some(b),
                None => discover_api_root(&state.client, &api_url)
                    .await
                    .ok()
                    .map(|d| d.prefetched_base64),
            };

            authlib = Some(AuthlibInjection {
                jar_path,
                api_url,
                prefetched_base64,
            });
            valid.access_token
        }
    };

    // 2. Resolve Java executable & collect compatibility warning
    let mut java_warning: Option<String> = None;
    let java_path = if let Some(override_java) =
        inst_override.java_path.as_deref().filter(|s| !s.is_empty())
    {
        let p_str = override_java.to_string();
        if let Ok(Ok(info)) =
            tokio::task::spawn_blocking(move || probe_java_executable(Path::new(&p_str))).await
        {
            if info.major_version != resolved.java_major {
                java_warning = Some(format!(
                    "当前版本独立指定的 Java {} 与推荐 Java {} 不一致",
                    info.major_version, resolved.java_major
                ));
            }
        }
        PathBuf::from(override_java)
    } else if !cfg.java.auto_select {
        let custom = cfg
            .java
            .custom_java_path
            .clone()
            .ok_or_else(|| LauncherError::Java("请在设置中指定 Java 路径或开启自动选择".into()))?;
        let p_str = custom.clone();
        if let Ok(Ok(info)) =
            tokio::task::spawn_blocking(move || probe_java_executable(Path::new(&p_str))).await
        {
            if info.major_version != resolved.java_major {
                java_warning = Some(format!(
                    "全局指定的 Java {} 与推荐 Java {} 不一致",
                    info.major_version, resolved.java_major
                ));
            }
        }
        PathBuf::from(custom)
    } else {
        let mut extra = cfg.java.extra_java_paths.clone();
        if let Some(custom) = &cfg.java.custom_java_path {
            extra.push(custom.clone());
        }
        let javas = tokio::task::spawn_blocking(move || scan_local_javas(&extra))
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))?;
        let matched = select_best_java(&javas, resolved.java_major);
        if cfg.java.auto_download && needs_auto_download(&matched) {
            let task_id = format!(
                "java-auto-{}-{}",
                resolved.java_major,
                uuid::Uuid::new_v4().simple()
            );
            let cancel = tokio_util::sync::CancellationToken::new();
            {
                let mut map = state
                    .downloads
                    .lock()
                    .map_err(|_| LauncherError::Internal("下载队列锁异常".into()))?;
                map.insert(task_id.clone(), cancel.clone());
            }
            let _ = app.emit(
                "java://auto-download",
                serde_json::json!({
                    "taskId": task_id,
                    "majorVersion": resolved.java_major,
                    "status": "running",
                }),
            );
            let pool = DownloadPool::new(
                state.client.clone(),
                cfg.download.concurrency,
                cfg.download.source,
                cfg.download.max_retries,
            );
            let runtimes_dir = app_data_dir.join("runtimes");
            let app_dl = app.clone();
            let dl_res = download_java_runtime(
                &state.client,
                &pool,
                cfg.download.source,
                &runtimes_dir,
                &task_id,
                resolved.java_major,
                cancel,
                move |progress| {
                    let _ = app_dl.emit("download://progress", progress);
                },
            )
            .await;

            if let Ok(mut map) = state.downloads.lock() {
                map.remove(&task_id);
            }

            match dl_res {
                Ok(installed) => {
                    let _ = app.emit(
                        "java://auto-download",
                        serde_json::json!({
                            "taskId": task_id,
                            "majorVersion": resolved.java_major,
                            "status": "done",
                        }),
                    );
                    java_warning = None;
                    installed.path
                }
                Err(err) => {
                    let status_str = if matches!(err, LauncherError::Cancelled) {
                        "cancelled"
                    } else {
                        "error"
                    };
                    let _ = app.emit(
                        "java://auto-download",
                        serde_json::json!({
                            "taskId": task_id,
                            "majorVersion": resolved.java_major,
                            "status": status_str,
                            "errorMessage": err.to_string(),
                        }),
                    );
                    return Err(err);
                }
            }
        } else {
            java_warning = matched.warning.clone();
            matched
                .selected
                .ok_or_else(|| {
                    LauncherError::Java(
                        matched
                            .warning
                            .unwrap_or_else(|| "未找到可用 Java 运行时".into()),
                    )
                })?
                .path
        }
    };

    // 3. Resolve memory & extra JVM args
    let (min_memory_mb, max_memory_mb) = match (inst_override.min_memory_mb, inst_override.max_memory_mb) {
        (Some(min), Some(max)) => (min, max),
        (min_opt, max_opt) => {
            let (g_min, g_max) = if cfg.memory.auto_allocate {
                let host = probe_host_memory();
                (512u64.min(host.recommended_max_mb), host.recommended_max_mb)
            } else {
                (cfg.memory.min_mb, cfg.memory.max_mb)
            };
            (min_opt.unwrap_or(g_min), max_opt.unwrap_or(g_max))
        }
    };
    let raw_extra = inst_override
        .extra_jvm_args
        .as_deref()
        .unwrap_or(&cfg.memory.extra_jvm_args);
    let extra_jvm_args = split_jvm_args(raw_extra);
    let mut launch_options = merge_launch_options(&cfg.launch, inst_override.launch.as_ref());
    if let Some(addr) = override_server_address
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        launch_options.server_address = Some(addr.to_string());
    }

    let required_java_major = resolved.java_major;
    let spec = build_launch_spec(LaunchBuildInput {
        mc_root,
        version: resolved,
        account: account.clone(),
        access_token,
        java_path,
        global_isolation: cfg.version_isolation,
        isolation_override: inst_override.isolation,
        min_memory_mb,
        max_memory_mb,
        extra_jvm_args,
        authlib,
        launch_options,
    })?;

    // Keep the launcher window accessible while in an active multiplayer session
    let post_launch = if state.multiplayer.is_in_session()
        && cfg.post_launch == PostLaunchAction::HideUntilExit
    {
        PostLaunchAction::KeepOpen
    } else {
        cfg.post_launch
    };
    let app_log = app.clone();
    let app_exit = app.clone();
    let version_id_launch = version_id.clone();
    let version_id_exit = version_id.clone();

    let info = state
        .processes
        .spawn_game(
            spec,
            version_id,
            account.username,
            move |ev| {
                let _ = app_log.emit("game://log", ev);
            },
            move |mut details| {
                let elapsed_secs = details
                    .started_at
                    .elapsed()
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let ended_ts = Utc::now().timestamp();
                if let Some(st) = app_exit.try_state::<AppState>() {
                    record_instance_playtime(&st.config, &version_id_exit, elapsed_secs, ended_ts);
                }

                if post_launch == PostLaunchAction::HideUntilExit {
                    if let Some(win) = app_exit.get_webview_window("main") {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
                if details.event.crashed {
                    let app_clone = app_exit.clone();
                    tokio::spawn(async move {
                        let exit_code = details.event.exit_code;
                        let analysis = tokio::task::spawn_blocking(move || {
                            analyze_crash(&CrashInput {
                                game_dir: details.game_dir,
                                started_at: Some(details.started_at),
                                tail_lines: details.tail_lines,
                                required_java_major,
                                max_memory_mb,
                                exit_code,
                            })
                        })
                        .await
                        .ok();
                        details.event.crash_report = analysis;
                        let _ = app_clone.emit("game://exit", details.event);
                    });
                } else {
                    let _ = app_exit.emit("game://exit", details.event);
                }
            },
        )
        .await?;

    record_instance_launch(&state.config, &version_id_launch, Utc::now().timestamp());

    if let Some(win) = app.get_webview_window("main") {
        match post_launch {
            PostLaunchAction::KeepOpen => {}
            PostLaunchAction::Minimize => {
                let _ = win.minimize();
            }
            PostLaunchAction::HideUntilExit => {
                let _ = win.hide();
            }
        }
    }

    Ok(LaunchResponse {
        instance: info,
        java_warning,
    })
}

#[tauri::command]
pub fn kill_game_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<(), LauncherError> {
    state.processes.kill_game(&instance_id)
}

#[tauri::command]
pub fn list_running_games(state: State<'_, AppState>) -> Vec<RunningInstanceInfo> {
    state.processes.list_running()
}

#[tauri::command]
pub fn take_pending_startup_launch(state: State<'_, AppState>) -> Option<StartupLaunchRequest> {
    state
        .pending_startup_launch
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[tauri::command]
pub async fn analyze_latest_crash(
    state: State<'_, AppState>,
    version_id: String,
) -> Result<Option<CrashAnalysis>, LauncherError> {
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
    let required_java_major = resolve_version(&mc_root, &version_id)
        .map(|v| v.java_major)
        .unwrap_or(21);
    let max_memory_mb = inst_override.max_memory_mb.unwrap_or(cfg.memory.max_mb);

    tokio::task::spawn_blocking(move || {
        let has_report = find_latest_report(&game_dir, None).is_some();
        let has_latest_log = game_dir.join("logs").join("latest.log").exists();
        if !has_report && !has_latest_log {
            return None;
        }
        Some(analyze_crash(&CrashInput {
            game_dir,
            started_at: None,
            tail_lines: Vec::new(),
            required_java_major,
            max_memory_mb,
            exit_code: None,
        }))
    })
    .await
    .map_err(|e| LauncherError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn record_launch_and_playtime_persists_across_sessions() {
        let dir = tempdir().expect("tempdir");
        let mgr = ConfigManager::load(dir.path().to_path_buf()).expect("config init");
        let mutex = Mutex::new(mgr);

        record_instance_launch(&mutex, "1.20.1-Fabric", 1000);
        record_instance_playtime(&mutex, "1.20.1-Fabric", 125, 1125);
        record_instance_launch(&mutex, "1.20.1-Fabric", 2000);
        record_instance_playtime(&mutex, "1.20.1-Fabric", 75, 2075);

        let reloaded = ConfigManager::load(dir.path().to_path_buf()).expect("reload");
        let stats = reloaded
            .get()
            .instance_stats
            .get("1.20.1-Fabric")
            .cloned()
            .expect("instance stats present");
        assert_eq!(stats.launch_count, 2);
        assert_eq!(stats.total_play_seconds, 200);
        assert_eq!(stats.last_played_at, Some(2075));
    }
}
