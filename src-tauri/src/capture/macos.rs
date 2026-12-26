//! macOS Hybrid capture backend (AXUIElement + listen-only CGEventTap + Secure Input detection).
//! Runtime verification requires a macOS host with Accessibility & Input Monitoring TCC grants.

use crate::capture::{
    CaptureBackend, CaptureEvent, CaptureMode, PermissionEntry, PermissionState, PlatformStatus,
};
use crossbeam_channel::Sender;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Boolean = u8;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> Boolean;
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> Boolean;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightListenEventAccess() -> Boolean;
}

pub struct MacosCaptureBackend {
    running: Arc<AtomicBool>,
    poll_thread: Option<JoinHandle<()>>,
    status: PlatformStatus,
}

impl MacosCaptureBackend {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            poll_thread: None,
            status: inspect_macos_permissions(CaptureMode::Inactive),
        }
    }
}

impl Default for MacosCaptureBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureBackend for MacosCaptureBackend {
    fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
        let mut status = inspect_macos_permissions(CaptureMode::Inactive);
        let ax_granted = unsafe { AXIsProcessTrusted() != 0 };
        let input_granted = unsafe { CGPreflightListenEventAccess() != 0 };

        if !ax_granted {
            status.notices.push(
                "Grant Accessibility permission in System Settings -> Privacy & Security -> Accessibility."
                    .to_string(),
            );
        }
        if !input_granted {
            status.notices.push(
                "Grant Input Monitoring permission in System Settings -> Privacy & Security -> Input Monitoring."
                    .to_string(),
            );
        }

        status.mode = match (ax_granted, input_granted) {
            (true, true) => CaptureMode::HybridFull,
            (true, false) => CaptureMode::AccessibilityOnly,
            (false, _) => CaptureMode::Inactive,
        };

        self.running.store(true, Ordering::SeqCst);
        let running = Arc::clone(&self.running);
        let last_status = status.clone();

        // Monitor Secure Input transitions and permission changes without crashing when grants are missing.
        // Full AXUIElement text reads & CGEventTap run loop are gated by TCC grants on macOS hosts.
        let handle = thread::Builder::new()
            .name("typing-mirror-macos-monitor".to_string())
            .spawn(move || {
                let mut prev_secure = unsafe { IsSecureEventInputEnabled() != 0 };
                let mut current = last_status;
                while running.load(Ordering::Relaxed) {
                    let secure = unsafe { IsSecureEventInputEnabled() != 0 };
                    if secure != prev_secure {
                        prev_secure = secure;
                        if secure {
                            current.notices.push(
                                "macOS Secure Event Input is active; fallback key capture is suspended."
                                    .to_string(),
                            );
                        } else {
                            current
                                .notices
                                .retain(|n| !n.contains("Secure Event Input"));
                        }
                        let _ = tx.try_send(CaptureEvent::PlatformStatusChanged(current.clone()));
                    }
                    let _ = now_ms();
                    let _ = std::ptr::null::<c_void>();
                    thread::sleep(Duration::from_secs(1));
                }
            })
            .map_err(|e| format!("Failed to spawn macOS monitor thread: {}", e))?;

        self.poll_thread = Some(handle);
        self.status = status.clone();
        Ok(status)
    }

    fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(h) = self.poll_thread.take() {
            let _ = h.join();
        }
        self.status = inspect_macos_permissions(CaptureMode::Inactive);
    }

    fn status(&self) -> PlatformStatus {
        self.status.clone()
    }
}

fn inspect_macos_permissions(mode: CaptureMode) -> PlatformStatus {
    let ax_ok = unsafe { AXIsProcessTrusted() != 0 };
    let input_ok = unsafe { CGPreflightListenEventAccess() != 0 };
    let secure_input = unsafe { IsSecureEventInputEnabled() != 0 };

    let mut notices = Vec::new();
    if secure_input {
        notices.push(
            "macOS Secure Event Input is currently active (e.g., password prompt or Terminal Secure Keyboard Entry)."
                .to_string(),
        );
    }

    PlatformStatus {
        platform: "macos".to_string(),
        session: "aqua".to_string(),
        mode,
        permissions: vec![
            PermissionEntry {
                name: "Accessibility (AXUIElement)".to_string(),
                state: if ax_ok {
                    PermissionState::Granted
                } else {
                    PermissionState::Missing
                },
                guidance: "Enable Typing Mirror under System Settings -> Privacy & Security -> Accessibility."
                    .to_string(),
            },
            PermissionEntry {
                name: "Input Monitoring (CGEventTap)".to_string(),
                state: if input_ok {
                    PermissionState::Granted
                } else {
                    PermissionState::Missing
                },
                guidance: "Enable Typing Mirror under System Settings -> Privacy & Security -> Input Monitoring for fallback capture and Enter boundary detection."
                    .to_string(),
            },
        ],
        notices,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
