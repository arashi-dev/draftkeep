#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::commands::{open_settings_window, AppState};
use serde::{Deserialize, Serialize};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::time::{Duration, Instant};
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Wry;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_updater::{Update, UpdaterExt};

pub const REPO_URL: &str = "https://github.com/arashi-dev/draftkeep";
pub const RELEASES_LATEST_URL: &str = "https://github.com/arashi-dev/draftkeep/releases/latest";
pub const UPDATE_MENU_ID: &str = "check_updates";
pub const UPDATE_STATE_EVENT: &str = "update-state-changed";

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(10);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const BACKGROUND_CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(80);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateState {
    pub current_version: String,
    pub auto_check_updates: bool,
    pub self_update_supported: bool,
    pub phase: UpdatePhase,
    pub available_version: Option<String>,
    pub release_date: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub last_checked_ms: Option<i64>,
    pub error: Option<String>,
}

impl UpdateState {
    pub fn initial(current_version: String, auto_check_updates: bool) -> Self {
        Self {
            current_version,
            auto_check_updates,
            self_update_supported: is_self_update_supported(),
            phase: UpdatePhase::Idle,
            available_version: None,
            release_date: None,
            release_notes: None,
            release_url: None,
            downloaded_bytes: 0,
            total_bytes: None,
            last_checked_ms: None,
            error: None,
        }
    }
}

pub struct UpdateManager {
    state: Mutex<UpdateState>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pending_update: Mutex<Option<Update>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    last_notified_version: Mutex<Option<String>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    update_menu_item: Mutex<Option<MenuItem<Wry>>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    busy: AtomicBool,
}

impl UpdateManager {
    pub fn new(current_version: String, auto_check_updates: bool) -> Self {
        Self {
            state: Mutex::new(UpdateState::initial(current_version, auto_check_updates)),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            pending_update: Mutex::new(None),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            last_notified_version: Mutex::new(None),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            update_menu_item: Mutex::new(None),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            busy: AtomicBool::new(false),
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn set_menu_item(&self, item: MenuItem<Wry>) {
        *self.update_menu_item.lock().unwrap() = Some(item);
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    pub fn set_auto_check_flag(&self, app: &AppHandle, enabled: bool) {
        let next = {
            let mut st = self.state.lock().unwrap();
            st.auto_check_updates = enabled;
            st.clone()
        };
        let _ = app.emit(UPDATE_STATE_EVENT, next);
    }

    fn update_and_emit<F>(&self, app: &AppHandle, mutate: F) -> UpdateState
    where
        F: FnOnce(&mut UpdateState),
    {
        let snapshot = {
            let mut st = self.state.lock().unwrap();
            mutate(&mut st);
            st.clone()
        };
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.sync_tray_label(&snapshot);
        let _ = app.emit(UPDATE_STATE_EVENT, snapshot.clone());
        snapshot
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn sync_tray_label(&self, st: &UpdateState) {
        if let Some(item) = self.update_menu_item.lock().unwrap().as_ref() {
            let label = match (st.phase, st.available_version.as_deref()) {
                (UpdatePhase::Available, Some(ver)) => format!("Update Available (v{})...", ver),
                (UpdatePhase::Downloading, Some(ver)) => format!("Downloading v{}...", ver),
                (UpdatePhase::Installing, Some(ver)) => format!("Installing v{}...", ver),
                _ => "Check for Updates".to_string(),
            };
            let _ = item.set_text(label);
        }
    }
}

pub fn is_self_update_supported() -> bool {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        false
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
    #[cfg(all(
        not(target_os = "linux"),
        not(any(target_os = "android", target_os = "ios"))
    ))]
    {
        true
    }
}

pub fn release_url_for_version(version: &str) -> String {
    let cleaned = version.trim().trim_start_matches('v');
    if cleaned.is_empty() {
        RELEASES_LATEST_URL.to_string()
    } else {
        format!("{}/releases/tag/v{}", REPO_URL, cleaned)
    }
}

pub fn is_allowed_release_url(url: &str) -> bool {
    url == RELEASES_LATEST_URL || url.starts_with(&format!("{}/releases/", REPO_URL))
}

pub fn open_release_page(app: &AppHandle, url: Option<String>) -> Result<(), String> {
    let target = url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| RELEASES_LATEST_URL.to_string());
    if !is_allowed_release_url(&target) {
        return Err("Refusing to open untrusted URL outside DraftKeep GitHub releases.".to_string());
    }
    app.opener()
        .open_url(target, None::<&str>)
        .map_err(|e| format!("Failed to open release page: {}", e))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn spawn_background_checker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        std::thread::sleep(STARTUP_CHECK_DELAY);

        loop {
            let auto_enabled = app
                .state::<AppState>()
                .core
                .current_config()
                .auto_check_updates;
            if auto_enabled {
                let _ = check_for_update(app.clone(), false).await;
            }
            sleep_async(BACKGROUND_CHECK_INTERVAL).await;
        }
    });
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn spawn_background_checker(_app: AppHandle) {}

/// Sleep on a lightweight background timer thread without requiring a direct `tokio` dependency
/// on Windows/macOS.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn sleep_async(duration: Duration) {
    let (tx, rx) = crossbeam_channel::bounded::<()>(1);
    let _ = std::thread::Builder::new()
        .name("draftkeep-update-timer".to_string())
        .spawn(move || {
            std::thread::sleep(duration);
            let _ = tx.send(());
        });
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = rx.recv();
    })
    .await;
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn check_for_update(app: AppHandle, is_manual: bool) -> Result<UpdateState, String> {
    let mgr = app.state::<UpdateManager>();
    let snapshot = mgr.update_and_emit(&app, |st| {
        st.self_update_supported = false;
        st.phase = UpdatePhase::Idle;
        st.release_url = Some(RELEASES_LATEST_URL.to_string());
        st.last_checked_ms = Some(now_ms());
        st.error = None;
    });
    if is_manual {
        open_release_page(&app, Some(RELEASES_LATEST_URL.to_string()))?;
    }
    Ok(snapshot)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub async fn install_update(app: AppHandle) -> Result<UpdateState, String> {
    let mgr = app.state::<UpdateManager>();
    let snapshot = mgr.snapshot();
    open_release_page(&app, snapshot.release_url.clone())?;
    Ok(snapshot)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn check_for_update(app: AppHandle, is_manual: bool) -> Result<UpdateState, String> {
    let mgr = app.state::<UpdateManager>();
    if mgr
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(mgr.snapshot());
    }

    struct BusyGuard<'a>(&'a AtomicBool);
    impl Drop for BusyGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _guard = BusyGuard(&mgr.busy);

    mgr.update_and_emit(&app, |st| {
        st.phase = UpdatePhase::Checking;
        st.error = None;
        st.downloaded_bytes = 0;
        st.total_bytes = None;
    });

    let app_for_exit = app.clone();
    let updater = match app
        .updater_builder()
        .restart_after_install(true)
        .on_before_exit(move || {
            app_for_exit.state::<AppState>().core.pipeline.shutdown();
        })
        .build()
    {
        Ok(u) => u,
        Err(err) => {
            let msg = format!("Updater initialization failed: {}", err);
            let st = mgr.update_and_emit(&app, |s| {
                s.phase = UpdatePhase::Error;
                s.error = Some(msg.clone());
                s.last_checked_ms = Some(now_ms());
            });
            return if is_manual { Err(msg) } else { Ok(st) };
        }
    };

    match updater.check().await {
        Ok(Some(update)) => {
            let version = update.version.clone();
            let date = update.date.map(|d| d.to_string());
            let notes = update.body.clone();
            let release_url = release_url_for_version(&version);

            *mgr.pending_update.lock().unwrap() = Some(update);

            let snapshot = mgr.update_and_emit(&app, |st| {
                st.phase = UpdatePhase::Available;
                st.available_version = Some(version.clone());
                st.release_date = date;
                st.release_notes = notes;
                st.release_url = Some(release_url);
                st.downloaded_bytes = 0;
                st.total_bytes = None;
                st.last_checked_ms = Some(now_ms());
                st.error = None;
            });

            notify_once_for_version(&app, &mgr, &version);
            Ok(snapshot)
        }
        Ok(None) => {
            *mgr.pending_update.lock().unwrap() = None;
            let snapshot = mgr.update_and_emit(&app, |st| {
                st.phase = UpdatePhase::UpToDate;
                st.available_version = None;
                st.release_date = None;
                st.release_notes = None;
                st.release_url = None;
                st.downloaded_bytes = 0;
                st.total_bytes = None;
                st.last_checked_ms = Some(now_ms());
                st.error = None;
            });
            Ok(snapshot)
        }
        Err(err) => {
            let msg = format_update_error(&err.to_string());
            let snapshot = mgr.update_and_emit(&app, |st| {
                // Keep a previously discovered update visible when a background re-check fails offline.
                if !is_manual && st.available_version.is_some() {
                    st.phase = UpdatePhase::Available;
                    return;
                }
                st.phase = UpdatePhase::Error;
                st.error = Some(msg.clone());
                st.last_checked_ms = Some(now_ms());
            });
            if is_manual {
                Err(msg)
            } else {
                Ok(snapshot)
            }
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn install_update(app: AppHandle) -> Result<UpdateState, String> {
    let mgr = app.state::<UpdateManager>();
    let snapshot = mgr.snapshot();

    if !snapshot.self_update_supported {
        open_release_page(&app, snapshot.release_url.clone())?;
        return Ok(snapshot);
    }

    if mgr
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Another update operation is already in progress.".to_string());
    }

    struct BusyGuard<'a>(&'a AtomicBool);
    impl Drop for BusyGuard<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _guard = BusyGuard(&mgr.busy);

    let update = mgr
        .pending_update
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "No update is currently available. Check for updates first.".to_string())?;

    let target_version = update.version.clone();
    mgr.update_and_emit(&app, |st| {
        st.phase = UpdatePhase::Downloading;
        st.available_version = Some(target_version.clone());
        st.downloaded_bytes = 0;
        st.total_bytes = None;
        st.error = None;
    });

    let downloaded = Arc::new(Mutex::new(0u64));
    let last_emit = Arc::new(Mutex::new(Instant::now() - PROGRESS_EMIT_INTERVAL));

    let dl_counter = Arc::clone(&downloaded);
    let dl_emit = Arc::clone(&last_emit);
    let dl_app = app.clone();

    let finish_counter = Arc::clone(&downloaded);
    let finish_app = app.clone();

    let bytes = match update
        .download(
            move |chunk_len, content_length| {
                let total_so_far = {
                    let mut guard = dl_counter.lock().unwrap();
                    *guard = guard.saturating_add(chunk_len as u64);
                    *guard
                };
                let should_emit = {
                    let mut prev = dl_emit.lock().unwrap();
                    if prev.elapsed() >= PROGRESS_EMIT_INTERVAL {
                        *prev = Instant::now();
                        true
                    } else {
                        false
                    }
                };
                if should_emit {
                    let mgr = dl_app.state::<UpdateManager>();
                    mgr.update_and_emit(&dl_app, |st| {
                        st.phase = UpdatePhase::Downloading;
                        st.downloaded_bytes = total_so_far;
                        st.total_bytes = content_length;
                    });
                }
            },
            move || {
                let final_bytes = *finish_counter.lock().unwrap();
                let mgr = finish_app.state::<UpdateManager>();
                mgr.update_and_emit(&finish_app, |st| {
                    st.downloaded_bytes = final_bytes;
                    if st.total_bytes.is_none() {
                        st.total_bytes = Some(final_bytes);
                    }
                });
            },
        )
        .await
    {
        Ok(b) => b,
        Err(err) => {
            let msg = format!("Failed to download update: {}", err);
            mgr.update_and_emit(&app, |st| {
                st.phase = UpdatePhase::Error;
                st.error = Some(msg.clone());
            });
            return Err(msg);
        }
    };

    let _installing_state = mgr.update_and_emit(&app, |st| {
        st.phase = UpdatePhase::Installing;
        st.error = None;
    });

    // Brief yield so the UI renders the "Installing..." state before handing off to the installer.
    sleep_async(Duration::from_millis(120)).await;

    // On Windows, `update.install(&bytes)` verifies the payload, runs `on_before_exit`
    // (stopping capture + flushing SQLite WAL), launches NSIS with `/P /UPDATE /R`, and calls `exit(0)`.
    // On macOS and Linux AppImage, `update.install(&bytes)` replaces the bundle/AppImage and returns Ok(()).
    if let Err(err) = update.install(&bytes) {
        let msg = format!("Failed to install update: {}", err);
        mgr.update_and_emit(&app, |st| {
            st.phase = UpdatePhase::Error;
            st.error = Some(msg.clone());
        });
        return Err(msg);
    }

    // Flush and stop the capture pipeline before restarting on Unix platforms.
    app.state::<AppState>().core.pipeline.shutdown();
    app.restart();

    #[allow(unreachable_code)]
    Ok(_installing_state)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn open_updates_in_settings(app: &AppHandle) {
    open_settings_window(app, Some("updates"));
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn open_updates_in_settings(app: &AppHandle) {
    let state = app.state::<crate::commands::AppState>();
    *state.pending_settings_tab.lock().unwrap() = Some("updates".to_string());
    let _ = app.emit("settings-navigate", "updates".to_string());
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn notify_once_for_version(app: &AppHandle, mgr: &UpdateManager, version: &str) {
    let should_notify = {
        let mut last = mgr.last_notified_version.lock().unwrap();
        if last.as_deref() == Some(version) {
            false
        } else {
            *last = Some(version.to_string());
            true
        }
    };
    if !should_notify {
        return;
    }

    let _ = app
        .notification()
        .builder()
        .title(format!("DraftKeep v{} is available", version))
        .body("Open History & Settings -> Updates to download and install.")
        .show();
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn format_update_error(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("404") || lower.contains("not found") || lower.contains("could not fetch a valid release") {
        "No published release found yet on GitHub Releases.".to_string()
    } else if lower.contains("error sending request") || lower.contains("dns") || lower.contains("timeout") {
        "Could not reach GitHub Releases. Check your internet connection and try again.".to_string()
    } else {
        raw.to_string()
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_url_validation_restricts_to_draftkeep_releases() {
        assert_eq!(
            release_url_for_version("0.2.0"),
            "https://github.com/arashi-dev/draftkeep/releases/tag/v0.2.0"
        );
        assert_eq!(
            release_url_for_version("v1.0.0"),
            "https://github.com/arashi-dev/draftkeep/releases/tag/v1.0.0"
        );
        assert!(is_allowed_release_url(RELEASES_LATEST_URL));
        assert!(is_allowed_release_url(
            "https://github.com/arashi-dev/draftkeep/releases/tag/v0.2.0"
        ));
        assert!(!is_allowed_release_url("https://evil.example/payload"));
        assert!(!is_allowed_release_url("file:///etc/passwd"));
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn update_error_formatting_handles_common_cases() {
        assert!(format_update_error("HTTP 404 Not Found").contains("No published release"));
        assert!(format_update_error("error sending request for url").contains("internet connection"));
    }
}
