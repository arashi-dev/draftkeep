//! Linux Wayland v1 capture backend: AT-SPI2-only, requiring zero elevated permissions.

use crate::capture::{
    CaptureBackend, CaptureEvent, CaptureMode, FieldVerification, FocusContext, PermissionEntry,
    PermissionState, PlatformStatus,
};
use atspi::events::object::TextChangedEvent;
use atspi::events::EventInterfaces;
use atspi::proxy::accessible::AccessibleProxy;
use atspi::proxy::text::TextProxy;
use atspi::{AccessibilityConnection, Event, Role, State};
use crossbeam_channel::Sender;
use futures_util::StreamExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct WaylandCaptureBackend {
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    status: PlatformStatus,
}

impl WaylandCaptureBackend {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            thread: None,
            status: wayland_status(CaptureMode::Inactive),
        }
    }
}

impl Default for WaylandCaptureBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureBackend for WaylandCaptureBackend {
    fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
        self.running.store(true, Ordering::SeqCst);
        let running = Arc::clone(&self.running);
        let thread = thread::Builder::new()
            .name("typing-mirror-atspi-wayland".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                if let Ok(rt) = rt {
                    rt.block_on(run_atspi_loop(tx, running));
                }
            })
            .map_err(|e| format!("Failed to spawn AT-SPI2 Wayland thread: {}", e))?;

        self.thread = Some(thread);
        self.status = wayland_status(CaptureMode::AccessibilityOnly);
        Ok(self.status.clone())
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
        self.status = wayland_status(CaptureMode::Inactive);
    }

    fn status(&self) -> PlatformStatus {
        self.status.clone()
    }
}

pub(crate) async fn run_atspi_loop(tx: Sender<CaptureEvent>, running: Arc<AtomicBool>) {
    let conn = match AccessibilityConnection::new().await {
        Ok(c) => c,
        Err(e) => {
            let mut st = wayland_status(CaptureMode::Inactive);
            st.notices
                .push(format!("Could not connect to AT-SPI2 bus: {}", e));
            let _ = tx.try_send(CaptureEvent::PlatformStatusChanged(st));
            return;
        }
    };

    let _ = conn.register_event::<TextChangedEvent>().await;
    let mut events = conn.event_stream();
    let zbus_conn = conn.connection();

    while running.load(Ordering::Relaxed) {
        let Some(next) = events.next().await else {
            break;
        };
        let Ok(Event::Object(obj)) = next else {
            continue;
        };
        let Ok(text_ev) = TextChangedEvent::try_from(obj) else {
            continue;
        };
        let item = text_ev.item();
        let Ok(accessible) = AccessibleProxy::builder(zbus_conn)
            .destination(item.name.clone())
            .and_then(|b| b.path(item.path.clone()))
            .map(|b| b.build())
        else {
            continue;
        };
        let Ok(accessible) = accessible.await else {
            continue;
        };

        let role = accessible.get_role().await.ok();
        let states = accessible.get_state().await.ok();
        let is_password = role == Some(Role::PasswordText)
            || states
                .map(|s| s.contains(State::Protected))
                .unwrap_or(false);

        let app_name = accessible
            .name()
            .await
            .unwrap_or_else(|_| item.name.to_string());

        let ctx = FocusContext {
            app_id: item.name.to_string().to_lowercase(),
            process_name: item.name.to_string(),
            window_title: app_name,
            window_handle_id: 0,
            element_id: Some(item.path.to_string()),
            process_id: None,
        };

        if is_password {
            let _ = tx.try_send(CaptureEvent::TextState {
                context: ctx,
                text: String::new(),
                verification: FieldVerification::VerifiedPassword,
                is_sensitive: true,
                timestamp_ms: now_ms(),
            });
            continue;
        }

        let text = match TextProxy::builder(zbus_conn)
            .destination(item.name.clone())
            .and_then(|b| b.path(item.path.clone()))
        {
            Ok(builder) => match builder.build().await {
                Ok(tp) => {
                    let count = tp.character_count().await.unwrap_or(0).min(256 * 1024);
                    tp.get_text(0, count).await.ok()
                }
                Err(_) => None,
            },
            Err(_) => None,
        };

        if let Some(content) = text {
            let _ = tx.try_send(CaptureEvent::TextState {
                context: ctx,
                text: content,
                verification: FieldVerification::VerifiedNonPassword,
                is_sensitive: false,
                timestamp_ms: now_ms(),
            });
        }
    }
}

fn wayland_status(mode: CaptureMode) -> PlatformStatus {
    PlatformStatus {
        platform: "linux".to_string(),
        session: "wayland".to_string(),
        mode,
        permissions: vec![PermissionEntry {
            name: "AT-SPI2 Accessibility Bus".to_string(),
            state: PermissionState::NotRequired,
            guidance: "Running in Wayland accessibility-only mode. No elevated privileges or udev rules are required.".to_string(),
        }],
        notices: vec![
            "Linux Wayland v1 runs in AT-SPI2-only mode without global hook fallback. Non-accessible apps may not be captured."
                .to_string(),
        ],
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
