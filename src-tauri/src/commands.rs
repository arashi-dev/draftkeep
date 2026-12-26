use crate::capture::PlatformStatus;
use crate::config::{AppConfig, ThemeMode};
use crate::pipeline::PipelineHandle;
use crate::storage::{EntryDetail, EntrySummary, SearchFilters, StorageStats};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const TRAY_ID: &str = "draftkeep-tray";
pub const OVERLAY_LABEL: &str = "overlay";
pub const SETTINGS_LABEL: &str = "settings";

pub struct AppState {
    pub pipeline: PipelineHandle,
    pub config: Mutex<Arc<AppConfig>>,
    pub config_path: PathBuf,
    pub hotkey_notice: Mutex<Option<String>>,
    pub pending_settings_tab: Mutex<Option<String>>,
    pub active_icon: Image<'static>,
    pub paused_icon: Image<'static>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatus {
    pub paused: bool,
    pub platform_status: PlatformStatus,
    pub storage_error: Option<String>,
    pub config_notice: Option<String>,
    pub startup_recovered: usize,
    pub stats: Option<StorageStats>,
}

pub fn build_app_status(state: &AppState) -> AppStatus {
    let shared = state.pipeline.snapshot_state();
    let stats = if shared.storage_error.is_none() {
        state.pipeline.stats().ok()
    } else {
        None
    };
    let mut platform_status = shared.platform_status;
    if let Some(hk_note) = state.hotkey_notice.lock().unwrap().clone() {
        platform_status.notices.push(hk_note);
    }
    AppStatus {
        paused: shared.paused,
        platform_status,
        storage_error: shared.storage_error,
        config_notice: shared.config_notice,
        startup_recovered: shared.startup_recovered,
        stats,
    }
}

pub fn update_tray_visuals(app: &AppHandle, state: &AppState, paused: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = if paused {
            state.paused_icon.clone()
        } else {
            state.active_icon.clone()
        };
        let _ = tray.set_icon(Some(icon));
        let tooltip = if paused {
            "Draftkeep (Paused)"
        } else {
            "Draftkeep (Active)"
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
    let _ = app.emit("status-changed", build_app_status(state));
}

pub fn to_tauri_theme(mode: ThemeMode) -> Option<Theme> {
    match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(Theme::Light),
        ThemeMode::Dark => Some(Theme::Dark),
    }
}

pub fn apply_native_theme(app: &AppHandle, mode: ThemeMode) {
    let native = to_tauri_theme(mode);
    for label in [OVERLAY_LABEL, SETTINGS_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.set_theme(native);
        }
    }
}

pub fn toggle_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
            let _ = win.emit("overlay-opened", ());
        }
    }
}

pub fn open_settings_window(app: &AppHandle, initial_tab: Option<&str>) {
    let state = app.state::<AppState>();
    let theme = state.config.lock().unwrap().theme;
    let native = to_tauri_theme(theme);
    if let Some(tab) = initial_tab {
        *state.pending_settings_tab.lock().unwrap() = Some(tab.to_string());
    }
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.set_theme(native);
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(tab) = initial_tab {
            let _ = win.emit("settings-navigate", tab.to_string());
        }
        return;
    }
    if let Ok(win) =
        WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App("settings.html".into()))
            .title("Draftkeep — History & Settings")
            .inner_size(960.0, 660.0)
            .min_inner_size(760.0, 520.0)
            .theme(native)
            .center()
            .build()
    {
        let _ = win.set_theme(native);
    }
}

pub fn register_hotkeys(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let summon = config.summon_hotkey.clone();
    let pause = config.pause_hotkey.clone();

    gs.on_shortcut(summon.as_str(), move |app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            toggle_overlay(app);
        }
    })
    .map_err(|e| format!("Could not register summon hotkey '{}': {}", summon, e))?;

    if let Err(e) = gs.on_shortcut(pause.as_str(), move |app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            let state = app.state::<AppState>();
            let currently_paused = state.pipeline.snapshot_state().paused;
            if let Ok(next) = state.pipeline.set_paused(!currently_paused) {
                update_tray_visuals(app, &state, next);
            }
        }
    }) {
        let _ = gs.unregister(summon.as_str());
        return Err(format!("Could not register pause hotkey '{}': {}", pause, e));
    }

    Ok(())
}

#[tauri::command]
pub fn search_entries(
    state: State<'_, AppState>,
    query: String,
    filters: SearchFilters,
    limit: usize,
    offset: usize,
) -> Result<Vec<EntrySummary>, String> {
    state.pipeline.search(query, filters, limit, offset)
}

#[tauri::command]
pub fn get_entry(state: State<'_, AppState>, id: i64) -> Result<Option<EntryDetail>, String> {
    state.pipeline.get_entry(id)
}

#[tauri::command]
pub fn copy_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let entry = state
        .pipeline
        .get_entry(id)?
        .ok_or_else(|| "Entry not found".to_string())?;
    app.clipboard()
        .write_text(entry.content)
        .map_err(|e| format!("Failed to copy to clipboard: {}", e))
}

#[tauri::command]
pub fn set_entry_pinned(
    state: State<'_, AppState>,
    id: i64,
    pinned: bool,
) -> Result<bool, String> {
    state.pipeline.set_pinned(id, pinned)
}

#[tauri::command]
pub fn delete_entry(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.pipeline.delete_entry(id)
}

#[tauri::command]
pub fn wipe_recent(state: State<'_, AppState>, minutes: u64) -> Result<u64, String> {
    state.pipeline.wipe_recent(minutes.max(1))
}

#[tauri::command]
pub fn wipe_all(state: State<'_, AppState>) -> Result<u64, String> {
    state.pipeline.wipe_all()
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> AppStatus {
    build_app_status(&state)
}

#[tauri::command]
pub fn set_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<AppStatus, String> {
    let next = state.pipeline.set_paused(paused)?;
    update_tray_visuals(&app, &state, next);
    Ok(build_app_status(&state))
}

#[tauri::command]
pub fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    theme: ThemeMode,
) -> Result<ThemeMode, String> {
    let mut updated = state.config.lock().unwrap().as_ref().clone();
    updated.theme = theme;
    updated.save_atomic(&state.config_path)?;
    *state.config.lock().unwrap() = Arc::new(updated);
    apply_native_theme(&app, theme);
    let _ = app.emit("theme-changed", theme);
    Ok(theme)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().unwrap().as_ref().clone()
}

#[tauri::command]
pub fn update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    config.validate().map_err(|e| e.to_string())?;

    let prev = state.config.lock().unwrap().clone();
    let hotkeys_changed = prev.summon_hotkey != config.summon_hotkey
        || prev.pause_hotkey != config.pause_hotkey;

    if hotkeys_changed {
        if let Err(err) = register_hotkeys(&app, &config) {
            let _ = register_hotkeys(&app, &prev);
            return Err(err);
        }
    }

    if prev.autostart != config.autostart {
        let mgr = app.autolaunch();
        let res = if config.autostart {
            mgr.enable()
        } else {
            mgr.disable()
        };
        if let Err(err) = res {
            if hotkeys_changed {
                let _ = register_hotkeys(&app, &prev);
            }
            return Err(format!("Failed to update autostart setting: {}", err));
        }
    }

    let theme_changed = prev.theme != config.theme;
    let auto_check_changed = prev.auto_check_updates != config.auto_check_updates;
    config.save_atomic(&state.config_path)?;
    let arc_cfg = Arc::new(config.clone());
    state.pipeline.reload_config(Arc::clone(&arc_cfg))?;
    *state.config.lock().unwrap() = arc_cfg;
    if theme_changed {
        apply_native_theme(&app, config.theme);
        let _ = app.emit("theme-changed", config.theme);
    }
    if auto_check_changed {
        app.state::<crate::updater::UpdateManager>()
            .set_auto_check_flag(&app, config.auto_check_updates);
    }
    if hotkeys_changed {
        *state.hotkey_notice.lock().unwrap() = None;
    }

    Ok(config)
}

#[tauri::command]
pub fn get_update_state(state: State<'_, crate::updater::UpdateManager>) -> crate::updater::UpdateState {
    state.snapshot()
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<crate::updater::UpdateState, String> {
    crate::updater::check_for_update(app, true).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<crate::updater::UpdateState, String> {
    crate::updater::install_update(app).await
}

#[tauri::command]
pub fn open_release_page(app: AppHandle, url: Option<String>) -> Result<(), String> {
    crate::updater::open_release_page(&app, url)
}

#[tauri::command]
pub fn open_settings_updates(app: AppHandle) {
    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = overlay.hide();
    }
    crate::updater::open_updates_in_settings(&app);
}

#[tauri::command]
pub fn take_pending_settings_tab(state: State<'_, AppState>) -> Option<String> {
    state.pending_settings_tab.lock().unwrap().take()
}

// Keep TrayIcon imported cleanly for consumers checking tray handle type.
#[allow(dead_code)]
fn _assert_tray_type(_: &TrayIcon) {}
