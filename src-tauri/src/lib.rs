pub mod auth;
pub mod commands;
pub mod config;
pub mod content;
pub mod crash;
pub mod download;
pub mod error;
pub mod java;
pub mod minecraft;
pub mod modpack;
pub mod multiplayer;

use crate::commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::initialize().expect("failed to initialize MC Launcher state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::config::get_config,
            commands::config::save_config,
            commands::config::set_selected_version,
            commands::config::get_host_memory,
            commands::config::open_path_in_explorer,
            commands::config::set_curseforge_api_key,
            commands::config::has_curseforge_api_key,
            commands::auth::add_offline_account,
            commands::auth::discover_yggdrasil,
            commands::auth::authenticate_yggdrasil,
            commands::auth::save_yggdrasil_account,
            commands::auth::start_microsoft_device_code,
            commands::auth::complete_microsoft_device_code,
            commands::auth::login_microsoft_auth_code,
            commands::auth::set_active_account,
            commands::auth::delete_account,
            commands::java::scan_javas,
            commands::java::probe_java_path,
            commands::java::match_java_for_version,
            commands::versions::list_local_versions,
            commands::versions::fetch_remote_versions,
            commands::versions::list_loader_versions,
            commands::versions::install_game_version,
            commands::versions::cancel_download_task,
            commands::versions::delete_local_version,
            commands::versions::save_instance_override,
            commands::launch::launch_game,
            commands::launch::kill_game_instance,
            commands::launch::list_running_games,
            commands::launch::analyze_latest_crash,
            commands::theme::import_theme_wallpaper,
            commands::theme::clear_theme_wallpaper,
            commands::content::list_local_content,
            commands::content::toggle_local_content,
            commands::content::delete_local_content,
            commands::content::import_local_content_files,
            commands::content::search_remote_content,
            commands::content::list_remote_content_versions,
            commands::content::install_remote_content,
            commands::content::check_content_updates,
            commands::content::apply_content_update,
            commands::content::get_zh_dict_status,
            commands::content::refresh_zh_dict,
            commands::modpack::inspect_modpack,
            commands::modpack::import_modpack,
            commands::modpack::export_modpack,
            commands::multiplayer::get_multiplayer_status,
            commands::multiplayer::download_multiplayer_core,
            commands::multiplayer::import_multiplayer_core,
            commands::multiplayer::start_multiplayer_host,
            commands::multiplayer::join_multiplayer_room,
            commands::multiplayer::stop_multiplayer_session,
            commands::multiplayer::get_multiplayer_logs,
            commands::multiplayer::shutdown_multiplayer_core,
        ])
        .build(tauri::generate_context!())
        .expect("error while building MC Launcher")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app_handle.state::<AppState>();
                state.multiplayer.shutdown();
            }
        });
}
