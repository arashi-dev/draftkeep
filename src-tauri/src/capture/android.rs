//! Android AccessibilityService capture backend and cross-thread event sink.
//!
//! Unlike desktop backends that spawn their own OS event loops, Android owns the
//! `DraftkeepAccessibilityService` lifecycle. Kotlin forwards events into `AndroidEventSink`
//! over JNI, which writes non-blockingly into the shared `PipelineHandle` channel.

use crate::capture::{
    CaptureBackend, CaptureEvent, CaptureMode, PermissionEntry, PermissionState, PlatformStatus,
};
use crossbeam_channel::Sender;
use std::sync::{Arc, Mutex};

pub const ANDROID_APP_ID: &str = "com.draftkeep.app";

#[derive(Clone, Default)]
pub struct AndroidEventSink {
    tx: Arc<Mutex<Option<Sender<CaptureEvent>>>>,
    connected: Arc<Mutex<bool>>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl AndroidEventSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach(&self, tx: Sender<CaptureEvent>) {
        *self.tx.lock().unwrap() = Some(tx);
    }

    pub fn detach(&self) {
        *self.tx.lock().unwrap() = None;
        *self.connected.lock().unwrap() = false;
    }

    pub fn is_connected(&self) -> bool {
        *self.connected.lock().unwrap()
    }

    pub fn set_service_connected(&self, connected: bool, notice: Option<String>) {
        *self.connected.lock().unwrap() = connected;
        *self.last_error.lock().unwrap() = notice.clone();
        let status = android_status(connected, notice);
        self.send_event(CaptureEvent::PlatformStatusChanged(status));
    }

    /// Sends a capture event non-blockingly into the pipeline worker channel.
    /// Returns `false` if the sink is detached or the bounded channel is full.
    pub fn send_event(&self, event: CaptureEvent) -> bool {
        let guard = self.tx.lock().unwrap();
        let Some(ref tx) = *guard else {
            return false;
        };
        tx.try_send(event).is_ok()
    }

    pub fn current_status(&self) -> PlatformStatus {
        let connected = *self.connected.lock().unwrap();
        let notice = self.last_error.lock().unwrap().clone();
        android_status(connected, notice)
    }
}

pub fn android_status(service_connected: bool, extra_notice: Option<String>) -> PlatformStatus {
    let mut notices = vec![
        "Android captures editable non-password text via DraftKeep's Accessibility Service (no custom keyboard required).".to_string(),
        "For sideloaded APKs on Android 13+, open App Info -> menu (⋮) -> Allow restricted settings before enabling Accessibility.".to_string(),
        "Apps that mark fields with accessibilityDataSensitive (Android 14+) are hidden by the OS and respected automatically.".to_string(),
    ];
    if let Some(note) = extra_notice.filter(|s| !s.trim().is_empty()) {
        notices.insert(0, note);
    }

    let perm_state = if service_connected {
        PermissionState::Granted
    } else {
        PermissionState::Missing
    };
    let mode = if service_connected {
        CaptureMode::AccessibilityOnly
    } else {
        CaptureMode::Inactive
    };

    PlatformStatus {
        platform: "android".to_string(),
        session: "accessibility_service".to_string(),
        mode,
        permissions: vec![PermissionEntry {
            name: "Accessibility Service".to_string(),
            state: perm_state,
            guidance: if service_connected {
                "DraftKeep Accessibility Service is enabled and connected.".to_string()
            } else {
                "Enable DraftKeep in Android Settings -> Accessibility. For sideloaded APKs, allow restricted settings in App Info first.".to_string()
            },
        }],
        notices,
    }
}

pub struct AndroidCaptureBackend {
    sink: AndroidEventSink,
}

impl AndroidCaptureBackend {
    pub fn new(sink: AndroidEventSink) -> Self {
        Self { sink }
    }
}

impl CaptureBackend for AndroidCaptureBackend {
    fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
        self.sink.attach(tx);
        Ok(self.sink.current_status())
    }

    fn stop(&mut self) {
        self.sink.detach();
    }

    fn status(&self) -> PlatformStatus {
        self.sink.current_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{FieldVerification, FocusContext};
    use crossbeam_channel::bounded;

    #[test]
    fn sink_forwards_events_and_tracks_connection_state() {
        let sink = AndroidEventSink::new();
        let mut backend = AndroidCaptureBackend::new(sink.clone());
        let (tx, rx) = bounded(8);

        let initial = backend.start(tx).unwrap();
        assert_eq!(initial.platform, "android");
        assert_eq!(initial.mode, CaptureMode::Inactive);
        assert_eq!(initial.permissions[0].state, PermissionState::Missing);

        sink.set_service_connected(true, None);
        let status_ev = rx.recv().unwrap();
        match status_ev {
            CaptureEvent::PlatformStatusChanged(st) => {
                assert_eq!(st.mode, CaptureMode::AccessibilityOnly);
                assert_eq!(st.permissions[0].state, PermissionState::Granted);
            }
            other => panic!("unexpected event: {:?}", other),
        }

        let sent = sink.send_event(CaptureEvent::TextState {
            context: FocusContext {
                app_id: "org.telegram.messenger".to_string(),
                process_name: "org.telegram.messenger".to_string(),
                window_title: "Telegram".to_string(),
                window_handle_id: 7,
                element_id: Some("chat_input".to_string()),
                process_id: None,
            },
            text: "hello android".to_string(),
            verification: FieldVerification::VerifiedNonPassword,
            is_sensitive: false,
            timestamp_ms: 1234,
        });
        assert!(sent);
        assert!(matches!(rx.recv().unwrap(), CaptureEvent::TextState { .. }));

        backend.stop();
        assert!(!sink.is_connected());
        assert!(!sink.send_event(CaptureEvent::PlatformStatusChanged(android_status(false, None))));
    }
}
