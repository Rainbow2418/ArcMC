use crate::commands::AppState;
use crate::error::LauncherError;
use crate::multiplayer::MultiplayerStatus;
use std::path::PathBuf;
use tauri::State;

fn resolve_player_and_nodes(state: &State<'_, AppState>) -> Result<(String, Vec<String>), LauncherError> {
    let cfg = {
        let guard = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        guard.get()
    };
    let player_name = cfg
        .active_account_id
        .as_deref()
        .and_then(|aid| cfg.accounts.iter().find(|a| a.id == aid))
        .map(|a| a.username.clone())
        .unwrap_or_else(|| "Player".to_string());
    Ok((player_name, cfg.multiplayer_custom_nodes))
}

#[tauri::command]
pub async fn get_multiplayer_status(
    state: State<'_, AppState>,
) -> Result<MultiplayerStatus, LauncherError> {
    state.multiplayer.poll_status(&state.client).await
}

#[tauri::command]
pub async fn download_multiplayer_core(
    state: State<'_, AppState>,
) -> Result<MultiplayerStatus, LauncherError> {
    state.multiplayer.download_and_install(&state.client).await
}

#[tauri::command]
pub async fn import_multiplayer_core(
    state: State<'_, AppState>,
    archive_path: String,
) -> Result<MultiplayerStatus, LauncherError> {
    state
        .multiplayer
        .import_local_archive(&PathBuf::from(archive_path))
        .await
}

#[tauri::command]
pub async fn start_multiplayer_host(
    state: State<'_, AppState>,
) -> Result<MultiplayerStatus, LauncherError> {
    let (player_name, custom_nodes) = resolve_player_and_nodes(&state)?;
    state
        .multiplayer
        .start_hosting(&state.client, &player_name, &custom_nodes)
        .await
}

#[tauri::command]
pub async fn join_multiplayer_room(
    state: State<'_, AppState>,
    room_code: String,
) -> Result<MultiplayerStatus, LauncherError> {
    let (player_name, custom_nodes) = resolve_player_and_nodes(&state)?;
    state
        .multiplayer
        .join_room(&state.client, &room_code, &player_name, &custom_nodes)
        .await
}

#[tauri::command]
pub async fn stop_multiplayer_session(
    state: State<'_, AppState>,
) -> Result<MultiplayerStatus, LauncherError> {
    state.multiplayer.stop_session(&state.client).await
}

#[tauri::command]
pub async fn get_multiplayer_logs(state: State<'_, AppState>) -> Result<String, LauncherError> {
    state.multiplayer.fetch_logs(&state.client).await
}

#[tauri::command]
pub async fn shutdown_multiplayer_core(state: State<'_, AppState>) -> Result<(), LauncherError> {
    let _ = state.multiplayer.stop_session(&state.client).await;
    state.multiplayer.shutdown();
    Ok(())
}
