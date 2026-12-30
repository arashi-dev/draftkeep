#[cfg(target_os = "android")]
pub mod android_jni;
pub mod capture;
pub mod commands;
pub mod config;
pub mod keychain;
pub mod pipeline;
pub mod privacy;
pub mod retention;
pub mod runtime;
pub mod sessionizer;
pub mod storage;
pub mod updater;

use commands::{
    check_for_update, copy_entry, delete_entry, get_config, get_entry, get_platform_capabilities,
    get_status, get_update_state, install_update, open_accessibility_settings,
    open_app_details_settings, open_battery_settings, open_release_page, open_settings_updates,
    search_entries, set_entry_pinned, set_paused, set_theme, take_pending_settings_tab,
    take_pending_shared_text, update_config, AppState, wipe_all, wipe_recent,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use commands::{
    apply_native_theme, build_app_status, open_settings_window, register_hotkeys, toggle_overlay,
    update_tray_visuals, TRAY_ID,
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use keychain::{get_or_create_db_key, OsKeyringStore};
use runtime::CoreRuntime;
use std::sync::Mutex;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::image::Image;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Emitter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let autostart_builder = tauri_plugin_autostart::Builder::new().app_name("DraftKeep");
        #[cfg(target_os = "macos")]
        let autostart_builder =
            autostart_builder.macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent);

        builder = builder
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_global_shortcut::Builder::new().build())
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(autostart_builder.build());
    }

    #[cfg(debug_assertions)]
    {
        builder = builder.plugin(
            tauri_plugin_mcp_bridge::Builder::new()
                .bind_address("127.0.0.1")
                .build(),
        );
    }

    builder
        .setup(|app| {
            #[cfg(all(
                not(any(target_os = "android", target_os = "ios")),
                not(debug_assertions)
            ))]
            let config_existed = app
                .path()
                .app_config_dir()
                .map(|d| d.join("config.json").exists())
                .unwrap_or(true);

            let core = init_core_for_platform(app)?;

            // Register OS autostart once on first release launch only so later
            // Task Manager / Login Items disables are never overwritten.
            #[cfg(all(
                not(any(target_os = "android", target_os = "ios")),
                not(debug_assertions)
            ))]
            if !config_existed {
                use tauri_plugin_autostart::ManagerExt as AutostartExt;
                let mut first_cfg = core.current_config().as_ref().clone();
                first_cfg.autostart = app.autolaunch().enable().is_ok();
                let _ = core.save_and_reload_config(first_cfg);
            }

            let initial_cfg = core.current_config();

            let current_version = app.package_info().version.to_string();
            let update_mgr = updater::UpdateManager::new(
                current_version,
                initial_cfg.auto_check_updates,
            );
            app.manage(update_mgr);

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let active_icon =
                    Image::from_bytes(include_bytes!("../icons/tray-active.png"))?.to_owned();
                let paused_icon =
                    Image::from_bytes(include_bytes!("../icons/tray-paused.png"))?.to_owned();

                let starts_paused = core.is_paused();

                app.manage(AppState {
                    core: core.clone(),
                    hotkey_notice: Mutex::new(None),
                    pending_settings_tab: Mutex::new(None),
                    settings_creating: std::sync::atomic::AtomicBool::new(false),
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
                let mi_quit = MenuItem::with_id(app, "quit", "Quit DraftKeep", true, None::<&str>)?;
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
                        "DraftKeep (Paused)"
                    } else {
                        "DraftKeep (Active)"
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
                            let currently_paused = state.core.is_paused();
                            if let Ok(next) = state.core.set_paused(!currently_paused) {
                                update_tray_visuals(app, &state, next);
                            }
                        }
                        "wipe_recent" => {
                            let state = app.state::<AppState>();
                            let _ = state.core.wipe_recent(5);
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
            }

            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                app.manage(AppState {
                    core,
                    hotkey_notice: Mutex::new(None),
                    pending_settings_tab: Mutex::new(None),
                });
                #[cfg(target_os = "android")]
                android_jni::register_app_handle(app.handle().clone());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep the hidden desktop overlay window alive for instant hotkey summon; let Settings destroy on close.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if window.label() == commands::OVERLAY_LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            get_platform_capabilities,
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
            take_pending_shared_text,
            open_accessibility_settings,
            open_app_details_settings,
            open_battery_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running draftkeep application");
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn init_core_for_platform(app: &mut tauri::App) -> Result<std::sync::Arc<CoreRuntime>, Box<dyn std::error::Error>> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Failed to resolve app_config_dir: {}", e))?;
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {}", e))?;
    let key_store = OsKeyringStore::default_app();
    let key_result = get_or_create_db_key(&key_store).map_err(|e| e.to_string());
    let backend = capture::create_platform_backend();
    Ok(CoreRuntime::init_or_get(
        config_dir,
        data_dir,
        key_result,
        backend,
        None,
        None,
    ))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn init_core_for_platform(app: &mut tauri::App) -> Result<std::sync::Arc<CoreRuntime>, Box<dyn std::error::Error>> {
    if let Some(existing) = CoreRuntime::get() {
        return Ok(existing);
    }
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Failed to resolve app_config_dir: {}", e))?;
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app_data_dir: {}", e))?;
    let sink = capture::android::AndroidEventSink::new();
    let backend = Box::new(capture::android::AndroidCaptureBackend::new(sink.clone()));
    // Fail closed if Android native layer has not initialized the Keystore-backed runtime first.
    let key_result = Err("Android Keystore bridge not initialized yet".to_string());
    Ok(CoreRuntime::init_or_get(
        config_dir,
        data_dir,
        key_result,
        backend,
        Some(capture::android::ANDROID_APP_ID.to_string()),
        Some(sink),
    ))
}
