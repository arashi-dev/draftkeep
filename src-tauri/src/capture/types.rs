use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FocusContext {
    pub app_id: String,
    pub process_name: String,
    pub window_title: String,
    pub window_handle_id: u64,
    pub element_id: Option<String>,
    pub process_id: Option<u32>,
}

impl FocusContext {
    /// Stable sessionization key separating different apps, windows, and tabs/fields.
    pub fn context_key(&self) -> String {
        let field_part = self
            .element_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(self.window_title.as_str());
        format!("{}|{}|{}", self.app_id, self.window_handle_id, field_part)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldVerification {
    VerifiedNonPassword,
    VerifiedPassword,
    SecureInputActive,
    Unverified,
}

impl FieldVerification {
    pub fn is_sensitive(self) -> bool {
        matches!(self, Self::VerifiedPassword | Self::SecureInputActive)
    }

    pub fn is_verified(self) -> bool {
        matches!(self, Self::VerifiedNonPassword | Self::VerifiedPassword)
    }

    pub fn as_storage_str(self) -> &'static str {
        match self {
            Self::VerifiedNonPassword => "verified",
            Self::Unverified => "unverified",
            Self::VerifiedPassword | Self::SecureInputActive => "sensitive",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecialKey {
    None,
    Enter,
    SubmitShortcut, // Ctrl+Enter or Cmd+Enter
    Backspace,
    Delete,
    SelectAll, // Ctrl+A or Cmd+A
    Escape,
    Tab,
    Navigation, // Arrows, Home, End, PageUp/Down
    ModifierOrOther,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryReason {
    Submit,
    ClearedOrShrunk,
    FocusSwitch,
    IdleTimeout,
    RecoveredOnStartup,
}

impl BoundaryReason {
    pub fn as_storage_str(self) -> &'static str {
        match self {
            Self::Submit => "submit",
            Self::ClearedOrShrunk => "cleared",
            Self::FocusSwitch => "focus",
            Self::IdleTimeout => "idle",
            Self::RecoveredOnStartup => "recovered",
        }
    }

    pub fn from_storage_str(s: &str) -> Option<Self> {
        match s {
            "submit" => Some(Self::Submit),
            "cleared" => Some(Self::ClearedOrShrunk),
            "focus" => Some(Self::FocusSwitch),
            "idle" => Some(Self::IdleTimeout),
            "recovered" => Some(Self::RecoveredOnStartup),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureEvent {
    TextState {
        context: FocusContext,
        text: String,
        verification: FieldVerification,
        is_sensitive: bool,
        timestamp_ms: i64,
    },
    KeyStroke {
        context: FocusContext,
        ch: Option<char>,
        key: SpecialKey,
        verification: FieldVerification,
        is_sensitive: bool,
        timestamp_ms: i64,
    },
    FocusChanged {
        from: Option<FocusContext>,
        to: FocusContext,
        timestamp_ms: i64,
    },
    BoundarySignal {
        context: FocusContext,
        reason: BoundaryReason,
        timestamp_ms: i64,
    },
    PlatformStatusChanged(PlatformStatus),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    HybridFull,
    AccessibilityOnly,
    Inactive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Granted,
    Missing,
    NotRequired,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionEntry {
    pub name: String,
    pub state: PermissionState,
    pub guidance: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformStatus {
    pub platform: String,
    pub session: String,
    pub mode: CaptureMode,
    pub permissions: Vec<PermissionEntry>,
    pub notices: Vec<String>,
}

impl Default for PlatformStatus {
    fn default() -> Self {
        Self {
            platform: std::env::consts::OS.to_string(),
            session: "unknown".to_string(),
            mode: CaptureMode::Inactive,
            permissions: Vec::new(),
            notices: Vec::new(),
        }
    }
}

pub trait CaptureBackend: Send {
    fn start(
        &mut self,
        tx: crossbeam_channel::Sender<CaptureEvent>,
    ) -> Result<PlatformStatus, String>;
    fn stop(&mut self);
    fn status(&self) -> PlatformStatus;
}
