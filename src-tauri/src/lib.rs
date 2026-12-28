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
pub mod server;
pub mod updater;

use crate::commands::AppState;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::initialize().expect("failed to initialize ArcMC state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(|app| {
            #[cfg(target_os = "windows")]
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.with_webview(|webview| {
                        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
                        use windows_core::Interface;

                        unsafe {
                            let controller = webview.controller();
                            if let Ok(core) = controller.CoreWebView2() {
                                if let Ok(settings) = core.Settings() {
                                    let allow_devtools = std::env::var("MC_LAUNCHER_DEVTOOLS")
                                        .as_deref()
                                        == Ok("1");
                                    if !allow_devtools {
                                        let _ = settings.SetAreDevToolsEnabled(false);
                                    }
                                    let _ = settings.SetIsZoomControlEnabled(false);
                                    let _ = settings.SetIsStatusBarEnabled(false);
                                    let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                                    if let Ok(s3) = settings.cast::<ICoreWebView2Settings3>() {
                                        let _ = s3.SetAreBrowserAcceleratorKeysEnabled(false);
                                    }
                                }
                            }
                        }
                    });
                }
            }

            let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let console_item =
                MenuItem::with_id(app, "console", "打开实时日志", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 ArcMC", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_item, &console_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .tooltip("ArcMC")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                    "console" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                        let _ = app.emit("tray://open-console", ());
                    }
                    "quit" => {
                        app.state::<AppState>().multiplayer.shutdown();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                            let _ = win.set_focus();
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::config::get_config,
            commands::config::save_config,
            commands::config::set_selected_version,
            commands::config::get_host_memory,
            commands::config::open_path_in_explorer,
            commands::config::set_curseforge_api_key,
            commands::config::has_curseforge_api_key,
            commands::config::benchmark_download_sources,
            commands::config::get_system_proxy_status,
            commands::auth::add_offline_account,
            commands::auth::discover_yggdrasil,
            commands::auth::authenticate_yggdrasil,
            commands::auth::save_yggdrasil_account,
            commands::auth::start_microsoft_device_code,
            commands::auth::complete_microsoft_device_code,
            commands::auth::login_microsoft_auth_code,
            commands::auth::set_active_account,
            commands::auth::delete_account,
            commands::auth::fetch_account_skin,
            commands::auth::set_offline_account_skin_file,
            commands::auth::import_offline_skin_from_username,
            commands::auth::set_offline_account_skin_model,
            commands::auth::clear_offline_account_skin,
            commands::java::scan_javas,
            commands::java::probe_java_path,
            commands::java::match_java_for_version,
            commands::java::download_java_runtime,
            commands::versions::list_local_versions,
            commands::versions::fetch_remote_versions,
            commands::versions::list_loader_versions,
            commands::versions::install_game_version,
            commands::versions::cancel_download_task,
            commands::versions::delete_local_version,
            commands::versions::clone_local_version,
            commands::versions::rename_local_version,
            commands::versions::get_storage_overview,
            commands::versions::clean_launcher_storage,
            commands::versions::save_instance_override,
            commands::versions::create_instance_shortcut,
            commands::launch::launch_game,
            commands::launch::kill_game_instance,
            commands::launch::list_running_games,
            commands::launch::take_pending_startup_launch,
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
            commands::content::list_world_saves,
            commands::content::list_save_backups,
            commands::content::backup_world_save,
            commands::content::restore_world_save_backup,
            commands::content::export_world_save,
            commands::content::delete_world_save,
            commands::content::delete_save_backup,
            commands::content::list_instance_screenshots,
            commands::content::read_instance_screenshot,
            commands::content::delete_instance_screenshot,
            commands::modpack::inspect_modpack,
            commands::modpack::import_modpack,
            commands::modpack::install_remote_modpack,
            commands::modpack::export_modpack,
            commands::multiplayer::get_multiplayer_status,
            commands::multiplayer::download_multiplayer_core,
            commands::multiplayer::import_multiplayer_core,
            commands::multiplayer::start_multiplayer_host,
            commands::multiplayer::join_multiplayer_room,
            commands::multiplayer::stop_multiplayer_session,
            commands::multiplayer::get_multiplayer_logs,
            commands::multiplayer::shutdown_multiplayer_core,
            commands::server::ping_minecraft_server,
            commands::server::save_server,
            commands::server::delete_server,
            commands::updater::check_app_update,
            commands::updater::download_and_run_installer,
        ])
        .build(tauri::generate_context!())
        .expect("error while building ArcMC")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app_handle.state::<AppState>();
                state.multiplayer.shutdown();
            }
        });
}
