use crate::config::{AppConfig, ThemeMode};
pub use crate::runtime::{AppStatus, CoreRuntime};
use crate::storage::{EntryDetail, EntrySummary, SearchFilters};
use serde::{Deserialize, Serialize};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::image::Image;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::tray::TrayIcon;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{Theme, WebviewUrl, WebviewWindowBuilder};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_clipboard_manager::ClipboardExt;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const TRAY_ID: &str = "draftkeep-tray";
pub const OVERLAY_LABEL: &str = "overlay";
pub const SETTINGS_LABEL: &str = "settings";
pub const MAIN_LABEL: &str = "main";

pub struct AppState {
    pub core: Arc<CoreRuntime>,
    pub hotkey_notice: Mutex<Option<String>>,
    pub pending_settings_tab: Mutex<Option<String>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub settings_creating: AtomicBool,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub active_icon: Image<'static>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub paused_icon: Image<'static>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub is_mobile: bool,
    pub platform: String,
    pub supports_hotkeys: bool,
    pub supports_autostart: bool,
    pub supports_tray: bool,
    pub supports_floating_pill: bool,
    pub supports_self_update: bool,
}

pub fn build_app_status(state: &AppState) -> AppStatus {
    let hk_note = state.hotkey_notice.lock().unwrap().clone();
    state.core.build_status(hk_note)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn update_tray_visuals(app: &AppHandle, state: &AppState, paused: bool) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = if paused {
            state.paused_icon.clone()
        } else {
            state.active_icon.clone()
        };
        let _ = tray.set_icon(Some(icon));
        let tooltip = if paused {
            "DraftKeep (Paused)"
        } else {
            "DraftKeep (Active)"
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
    let _ = app.emit("status-changed", build_app_status(state));
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn to_tauri_theme(mode: ThemeMode) -> Option<Theme> {
    match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(Theme::Light),
        ThemeMode::Dark => Some(Theme::Dark),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn apply_native_theme(app: &AppHandle, mode: ThemeMode) {
    let native = to_tauri_theme(mode);
    for label in [OVERLAY_LABEL, SETTINGS_LABEL] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.set_theme(native);
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn apply_native_theme(_app: &AppHandle, _mode: ThemeMode) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsOpenAction {
    FocusExisting,
    Create,
    AlreadyCreating,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn plan_settings_open(window_exists: bool, creating_flag: &AtomicBool) -> SettingsOpenAction {
    if window_exists {
        return SettingsOpenAction::FocusExisting;
    }
    if creating_flag
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        SettingsOpenAction::Create
    } else {
        SettingsOpenAction::AlreadyCreating
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct CreatingGuard<'a>(&'a AtomicBool);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Drop for CreatingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn open_settings_window(app: &AppHandle, initial_tab: Option<&str>) {
    let state = app.state::<AppState>();
    let theme = state.core.current_config().theme;
    let native = to_tauri_theme(theme);
    if let Some(tab) = initial_tab {
        *state.pending_settings_tab.lock().unwrap() = Some(tab.to_string());
    }
    let existing = app.get_webview_window(SETTINGS_LABEL);
    match plan_settings_open(existing.is_some(), &state.settings_creating) {
        SettingsOpenAction::FocusExisting => {
            if let Some(win) = existing {
                let _ = win.set_theme(native);
                let _ = win.show();
                let _ = win.set_focus();
                if let Some(tab) = initial_tab {
                    let _ = win.emit("settings-navigate", tab.to_string());
                }
            }
        }
        SettingsOpenAction::AlreadyCreating => {}
        SettingsOpenAction::Create => {
            let app_handle = app.clone();
            if let Err(err) = std::thread::Builder::new()
                .name("draftkeep-settings-win".to_string())
                .spawn(move || {
                    let state = app_handle.state::<AppState>();
                    let _creating_guard = CreatingGuard(&state.settings_creating);

                    match WebviewWindowBuilder::new(
                        &app_handle,
                        SETTINGS_LABEL,
                        WebviewUrl::App("settings.html".into()),
                    )
                    .title("DraftKeep — History & Settings")
                    .inner_size(960.0, 660.0)
                    .min_inner_size(760.0, 520.0)
                    .theme(native)
                    .visible(false)
                    .center()
                    .build()
                    {
                        Ok(win) => {
                            let _ = win.show();
                            let _ = win.set_focus();
                            let pending = state.pending_settings_tab.lock().unwrap().clone();
                            if let Some(tab) = pending {
                                let _ = win.emit("settings-navigate", tab);
                            }
                        }
                        Err(err) => {
                            eprintln!("[draftkeep] Failed to create settings window: {}", err);
                        }
                    }
                })
            {
                state.settings_creating.store(false, Ordering::SeqCst);
                eprintln!("[draftkeep] Failed to spawn settings window thread: {}", err);
            }
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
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
            let currently_paused = state.core.is_paused();
            if let Ok(next) = state.core.set_paused(!currently_paused) {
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
pub fn get_platform_capabilities() -> PlatformCapabilities {
    let is_mobile = cfg!(any(target_os = "android", target_os = "ios"));
    let is_android = cfg!(target_os = "android");
    PlatformCapabilities {
        is_mobile,
        platform: std::env::consts::OS.to_string(),
        supports_hotkeys: !is_mobile,
        supports_autostart: !cfg!(target_os = "ios"),
        supports_tray: !is_mobile,
        supports_floating_pill: is_android,
        supports_self_update: crate::updater::is_self_update_supported(),
    }
}

#[tauri::command]
pub fn search_entries(
    state: State<'_, AppState>,
    query: String,
    filters: SearchFilters,
    limit: usize,
    offset: usize,
) -> Result<Vec<EntrySummary>, String> {
    state.core.search_entries(query, filters, limit, offset)
}

#[tauri::command]
pub fn get_entry(state: State<'_, AppState>, id: i64) -> Result<Option<EntryDetail>, String> {
    state.core.get_entry(id)
}

#[tauri::command]
pub fn copy_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let entry = state
        .core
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
    state.core.set_entry_pinned(id, pinned)
}

#[tauri::command]
pub fn delete_entry(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.core.delete_entry(id)
}

#[tauri::command]
pub fn wipe_recent(state: State<'_, AppState>, minutes: u64) -> Result<u64, String> {
    state.core.wipe_recent(minutes.max(1))
}

#[tauri::command]
pub fn wipe_all(state: State<'_, AppState>) -> Result<u64, String> {
    state.core.wipe_all()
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
    let next = state.core.set_paused(paused)?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    update_tray_visuals(&app, &state, next);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        #[cfg(target_os = "android")]
        crate::android_jni::notify_pause_state_changed(next);
        let _ = app.emit("status-changed", build_app_status(&state));
    }
    Ok(build_app_status(&state))
}

#[tauri::command]
pub fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    theme: ThemeMode,
) -> Result<ThemeMode, String> {
    let mut updated = state.core.current_config().as_ref().clone();
    updated.theme = theme;
    state.core.save_and_reload_config(updated)?;
    apply_native_theme(&app, theme);
    let _ = app.emit("theme-changed", theme);
    #[cfg(target_os = "android")]
    crate::android_jni::notify_config_changed();
    Ok(theme)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn effective_autostart(app: &AppHandle, stored: bool) -> bool {
    app.autolaunch().is_enabled().unwrap_or(stored)
}

#[tauri::command]
pub fn get_config(app: AppHandle, state: State<'_, AppState>) -> AppConfig {
    let cfg = state.core.current_config().as_ref().clone();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let mut cfg = cfg;
        cfg.autostart = effective_autostart(&app, cfg.autostart);
        cfg
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        cfg
    }
}

#[tauri::command]
pub fn update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    config.validate().map_err(|e| e.to_string())?;

    let prev = state.core.current_config();

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let hotkeys_changed = prev.summon_hotkey != config.summon_hotkey
        || prev.pause_hotkey != config.pause_hotkey;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if hotkeys_changed {
        if let Err(err) = register_hotkeys(&app, &config) {
            let _ = register_hotkeys(&app, &prev);
            return Err(err);
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let os_autostart_enabled = effective_autostart(&app, prev.autostart);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if os_autostart_enabled != config.autostart {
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
    let saved = state.core.save_and_reload_config(config.clone())?;

    if theme_changed {
        apply_native_theme(&app, saved.theme);
        let _ = app.emit("theme-changed", saved.theme);
    }
    if auto_check_changed {
        app.state::<crate::updater::UpdateManager>()
            .set_auto_check_flag(&app, saved.auto_check_updates);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if hotkeys_changed {
        *state.hotkey_notice.lock().unwrap() = None;
    }

    #[cfg(target_os = "android")]
    crate::android_jni::notify_config_changed();

    Ok(config)
}

#[tauri::command]
pub fn get_update_state(
    state: State<'_, crate::updater::UpdateManager>,
) -> crate::updater::UpdateState {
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
pub async fn open_settings_updates(app: AppHandle) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = overlay.hide();
    }
    crate::updater::open_updates_in_settings(&app);
}

#[tauri::command]
pub fn take_pending_settings_tab(state: State<'_, AppState>) -> Option<String> {
    state.pending_settings_tab.lock().unwrap().take()
}

#[tauri::command]
pub fn take_pending_shared_text(state: State<'_, AppState>) -> Option<String> {
    state.core.take_pending_shared_text()
}

#[tauri::command]
pub fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        return crate::android_jni::open_system_settings("accessibility");
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Accessibility settings shortcut is only supported on Android.".to_string())
    }
}

#[tauri::command]
pub fn open_app_details_settings() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        return crate::android_jni::open_system_settings("app_details");
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("App info shortcut is only supported on Android.".to_string())
    }
}

#[tauri::command]
pub fn open_battery_settings() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        return crate::android_jni::open_system_settings("battery");
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Battery settings shortcut is only supported on Android.".to_string())
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[allow(dead_code)]
fn _assert_tray_type(_: &TrayIcon) {}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn settings_open_plan_focuses_existing_without_acquiring_guard() {
        let creating = AtomicBool::new(false);
        assert_eq!(
            plan_settings_open(true, &creating),
            SettingsOpenAction::FocusExisting
        );
        assert!(!creating.load(Ordering::SeqCst));

        creating.store(true, Ordering::SeqCst);
        assert_eq!(
            plan_settings_open(true, &creating),
            SettingsOpenAction::FocusExisting
        );
        assert!(creating.load(Ordering::SeqCst));
    }

    #[test]
    fn settings_open_plan_enforces_single_flight_and_resets_on_drop() {
        let creating = AtomicBool::new(false);
        assert_eq!(
            plan_settings_open(false, &creating),
            SettingsOpenAction::Create
        );
        assert!(creating.load(Ordering::SeqCst));

        {
            let _guard = CreatingGuard(&creating);
            assert_eq!(
                plan_settings_open(false, &creating),
                SettingsOpenAction::AlreadyCreating
            );
        }

        assert!(!creating.load(Ordering::SeqCst));
        assert_eq!(
            plan_settings_open(false, &creating),
            SettingsOpenAction::Create
        );
    }

    #[test]
    fn creating_guard_resets_flag_on_panic() {
        let creating = AtomicBool::new(true);
        let result = catch_unwind(AssertUnwindSafe(|| {
            let _guard = CreatingGuard(&creating);
            panic!("simulated build panic");
        }));
        assert!(result.is_err());
        assert!(!creating.load(Ordering::SeqCst));
    }
}
