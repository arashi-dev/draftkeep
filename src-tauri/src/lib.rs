pub mod capture;
pub mod commands;
pub mod config;
pub mod keychain;
pub mod pipeline;
pub mod privacy;
pub mod retention;
pub mod sessionizer;
pub mod storage;
pub mod updater;

use commands::{
    apply_native_theme, build_app_status, check_for_update, copy_entry, delete_entry, get_config,
    get_entry, get_status, get_update_state, install_update, open_release_page,
    open_settings_updates, open_settings_window, register_hotkeys, search_entries,
    set_entry_pinned, set_paused, set_theme, take_pending_settings_tab, toggle_overlay,
    update_config, update_tray_visuals, wipe_all, wipe_recent, AppState, TRAY_ID,
};
use config::AppConfig;
use keychain::{get_or_create_db_key, OsKeyringStore};
use pipeline::PipelineHandle;
use std::sync::{Arc, Mutex};
use storage::SyncMode;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .map_err(|e| format!("Failed to resolve app_config_dir: {}", e))?;
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app_data_dir: {}", e))?;
            let config_path = config_dir.join("config.json");
            let db_path = data_dir.join("draftkeep.db");

            let loaded = AppConfig::load_or_default(&config_path);
            let initial_cfg = Arc::new(loaded.config);

            let key_store = OsKeyringStore::default_app();
            let key_result = get_or_create_db_key(&key_store).map_err(|e| e.to_string());

            let backend = capture::create_platform_backend();
            let pipeline = PipelineHandle::start(
                backend,
                db_path,
                key_result,
                Arc::clone(&initial_cfg),
                loaded.notice,
                std::process::id(),
                // Benchmark verified 0.61 ms/char with FULL durability on host Windows machine.
                SyncMode::Full,
            );

            let active_icon =
                Image::from_bytes(include_bytes!("../icons/tray-active.png"))?.to_owned();
            let paused_icon =
                Image::from_bytes(include_bytes!("../icons/tray-paused.png"))?.to_owned();

            let starts_paused = pipeline.snapshot_state().paused;

            let current_version = app.package_info().version.to_string();
            let update_mgr = updater::UpdateManager::new(
                current_version,
                initial_cfg.auto_check_updates,
            );
            app.manage(update_mgr);

            app.manage(AppState {
                pipeline,
                config: Mutex::new(Arc::clone(&initial_cfg)),
                config_path,
                hotkey_notice: Mutex::new(None),
                pending_settings_tab: Mutex::new(None),
                active_icon: active_icon.clone(),
                paused_icon: paused_icon.clone(),
            });

            apply_native_theme(app.handle(), initial_cfg.theme);

            // Build system tray menu
            let mi_overlay =
                MenuItem::with_id(app, "open_overlay", "Quick Overlay", true, None::<&str>)?;
            let mi_settings = MenuItem::with_id(
                app,
                "open_settings",
                "History & Settings",
                true,
                None::<&str>,
            )?;
            let mi_pause =
                MenuItem::with_id(app, "toggle_pause", "Pause / Resume", true, None::<&str>)?;
            let mi_wipe = MenuItem::with_id(
                app,
                "wipe_recent",
                "Wipe Last 5 Minutes",
                true,
                None::<&str>,
            )?;
            let mi_updates = MenuItem::with_id(
                app,
                updater::UPDATE_MENU_ID,
                "Check for Updates",
                true,
                None::<&str>,
            )?;
            app.state::<updater::UpdateManager>()
                .set_menu_item(mi_updates.clone());
            let sep = PredefinedMenuItem::separator(app)?;
            let mi_quit = MenuItem::with_id(app, "quit", "Quit Draftkeep", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &mi_overlay,
                    &mi_settings,
                    &mi_pause,
                    &mi_wipe,
                    &mi_updates,
                    &sep,
                    &mi_quit,
                ],
            )?;

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(if starts_paused {
                    paused_icon
                } else {
                    active_icon
                })
                .tooltip(if starts_paused {
                    "Draftkeep (Paused)"
                } else {
                    "Draftkeep (Active)"
                })
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_overlay(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open_overlay" => toggle_overlay(app),
                    "open_settings" => open_settings_window(app, None),
                    updater::UPDATE_MENU_ID => updater::open_updates_in_settings(app),
                    "toggle_pause" => {
                        let state = app.state::<AppState>();
                        let currently_paused = state.pipeline.snapshot_state().paused;
                        if let Ok(next) = state.pipeline.set_paused(!currently_paused) {
                            update_tray_visuals(app, &state, next);
                        }
                    }
                    "wipe_recent" => {
                        let state = app.state::<AppState>();
                        let _ = state.pipeline.wipe_recent(5);
                        let _ = app.emit("status-changed", build_app_status(&state));
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            if let Err(err) = register_hotkeys(app.handle(), &initial_cfg) {
                *app.state::<AppState>().hotkey_notice.lock().unwrap() = Some(err);
            }

            updater::spawn_background_checker(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep the hidden overlay window alive for instant hotkey summon; let Settings destroy on close.
            if window.label() == commands::OVERLAY_LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            search_entries,
            get_entry,
            copy_entry,
            set_entry_pinned,
            delete_entry,
            wipe_recent,
            wipe_all,
            get_status,
            set_paused,
            set_theme,
            get_config,
            update_config,
            get_update_state,
            check_for_update,
            install_update,
            open_release_page,
            open_settings_updates,
            take_pending_settings_tab,
        ])
        .run(tauri::generate_context!())
        .expect("error while running draftkeep application");
}
