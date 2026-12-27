use crate::commands::AppState;
use crate::config::models::{AppConfig, SavedServer};
use crate::error::LauncherError;
use crate::server::{parse_server_address, ping_server, ServerPingResult};
use tauri::State;

#[tauri::command]
pub async fn ping_minecraft_server(address: String) -> Result<ServerPingResult, LauncherError> {
    Ok(ping_server(&address).await)
}

#[tauri::command]
pub fn save_server(
    state: State<'_, AppState>,
    mut server: SavedServer,
) -> Result<AppConfig, LauncherError> {
    server.name = server.name.trim().to_string();
    if server.name.is_empty() {
        return Err(LauncherError::InvalidInput("服务器名称不能为空".into()));
    }
    server.address = server.address.trim().to_string();
    parse_server_address(&server.address)?;
    server.preferred_version_id = server
        .preferred_version_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if server.id.trim().is_empty() {
        server.id = uuid::Uuid::new_v4().to_string();
    }

    let mut guard = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = guard.get();
    if let Some(existing) = cfg.saved_servers.iter_mut().find(|s| s.id == server.id) {
        *existing = server;
    } else {
        cfg.saved_servers.push(server);
    }
    guard.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn delete_server(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<AppConfig, LauncherError> {
    let mut guard = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = guard.get();
    cfg.saved_servers.retain(|s| s.id != server_id);
    guard.save(cfg.clone())?;
    Ok(cfg)
}
