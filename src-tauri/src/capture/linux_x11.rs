//! Linux X11 capture backend: AT-SPI2 accessibility stream plus X11 fallback placeholder hook.
//! Runtime verification requires a Linux X11 session.

use crate::capture::linux_wayland::run_atspi_loop;
use crate::capture::{
    CaptureBackend, CaptureEvent, CaptureMode, PermissionEntry, PermissionState, PlatformStatus,
};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

pub struct X11CaptureBackend {
    running: Arc<AtomicBool>,
    atspi_thread: Option<JoinHandle<()>>,
    status: PlatformStatus,
}

impl X11CaptureBackend {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            atspi_thread: None,
            status: x11_status(CaptureMode::Inactive),
        }
    }
}

impl Default for X11CaptureBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureBackend for X11CaptureBackend {
    fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
        let x11_ok = x11rb::connect(None).is_ok();
        self.running.store(true, Ordering::SeqCst);
        let running = Arc::clone(&self.running);
        let handle = thread::Builder::new()
            .name("typing-mirror-atspi-x11".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                if let Ok(rt) = rt {
                    rt.block_on(run_atspi_loop(tx, running));
                }
            })
            .map_err(|e| format!("Failed to spawn AT-SPI2 X11 thread: {}", e))?;

        let mut st = x11_status(if x11_ok {
            CaptureMode::HybridFull
        } else {
            CaptureMode::AccessibilityOnly
        });
        if !x11_ok {
            st.notices
                .push("Could not connect to X11 display; falling back to AT-SPI2 only.".to_string());
        }
        self.atspi_thread = Some(handle);
        self.status = st.clone();
        Ok(st)
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.atspi_thread.take() {
            let _ = h.join();
        }
        self.status = x11_status(CaptureMode::Inactive);
    }

    fn status(&self) -> PlatformStatus {
        self.status.clone()
    }
}

fn x11_status(mode: CaptureMode) -> PlatformStatus {
    PlatformStatus {
        platform: "linux".to_string(),
        session: "x11".to_string(),
        mode,
        permissions: vec![PermissionEntry {
            name: "AT-SPI2 + X11 Session".to_string(),
            state: PermissionState::NotRequired,
            guidance: "X11 user sessions support AT-SPI2 and XInput2/XRecord without elevated permissions."
                .to_string(),
        }],
        notices: Vec::new(),
    }
}
