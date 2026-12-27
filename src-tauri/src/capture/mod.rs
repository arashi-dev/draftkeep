pub mod android;
pub mod types;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux_wayland;

#[cfg(target_os = "linux")]
pub mod linux_x11;

pub use types::{
    BoundaryReason, CaptureBackend, CaptureEvent, CaptureMode, FieldVerification, FocusContext,
    PermissionEntry, PermissionState, PlatformStatus, SpecialKey,
};

pub fn create_platform_backend() -> Box<dyn CaptureBackend> {
    #[cfg(target_os = "windows")]
    {
        return Box::new(windows::WindowsCaptureBackend::new());
    }
    #[cfg(target_os = "macos")]
    {
        return Box::new(macos::MacosCaptureBackend::new());
    }
    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("WAYLAND_DISPLAY")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
            || std::env::var("XDG_SESSION_TYPE")
                .map(|v| v.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false);
        if is_wayland {
            return Box::new(linux_wayland::WaylandCaptureBackend::new());
        } else {
            return Box::new(linux_x11::X11CaptureBackend::new());
        }
    }
    #[allow(unreachable_code)]
    {
        struct UnsupportedBackend;
        impl CaptureBackend for UnsupportedBackend {
            fn start(
                &mut self,
                _tx: crossbeam_channel::Sender<CaptureEvent>,
            ) -> Result<PlatformStatus, String> {
                Ok(PlatformStatus {
                    notices: vec!["Unsupported operating system for input capture.".to_string()],
                    ..PlatformStatus::default()
                })
            }
            fn stop(&mut self) {}
            fn status(&self) -> PlatformStatus {
                PlatformStatus::default()
            }
        }
        Box::new(UnsupportedBackend)
    }
}
