use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 45;
pub const DEFAULT_RETENTION_DAYS: u32 = 7;
pub const DEFAULT_MAX_ENTRIES_PER_APP: u32 = 500;
pub const DEFAULT_MAX_DB_SIZE_MB: u64 = 250;
pub const DEFAULT_SHRINK_MIN_CHARS: usize = 10;
pub const DEFAULT_SHRINK_RATIO_PERCENT: u8 = 50;
pub const DEFAULT_SUMMON_HOTKEY: &str = "CmdOrCtrl+Shift+M";
pub const DEFAULT_PAUSE_HOTKEY: &str = "CmdOrCtrl+Shift+P";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    Tiered,
    BlocklistOnly,
    AllowlistOnly,
}

impl Default for PolicyMode {
    fn default() -> Self {
        Self::Tiered
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchField {
    AppId,
    ProcessName,
    WindowTitle,
    Any,
}

impl Default for MatchField {
    fn default() -> Self {
        Self::Any
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulePattern {
    #[serde(default)]
    pub field: MatchField,
    /// Case-insensitive glob pattern (e.g. `*bitwarden*`, `*incognito*`, `windowsterminal.exe`).
    pub pattern: String,
}

impl RulePattern {
    pub fn any(pattern: impl Into<String>) -> Self {
        Self {
            field: MatchField::Any,
            pattern: pattern.into(),
        }
    }

    pub fn title(pattern: impl Into<String>) -> Self {
        Self {
            field: MatchField::WindowTitle,
            pattern: pattern.into(),
        }
    }

    pub fn process(pattern: impl Into<String>) -> Self {
        Self {
            field: MatchField::ProcessName,
            pattern: pattern.into(),
        }
    }

    pub fn compile(&self) -> Result<GlobMatcher, String> {
        let trimmed = self.pattern.trim();
        if trimmed.is_empty() {
            return Err("Rule pattern must not be empty".to_string());
        }
        GlobBuilder::new(trimmed)
            .case_insensitive(true)
            .build()
            .map(|g| g.compile_matcher())
            .map_err(|e| format!("Invalid glob pattern '{}': {}", trimmed, e))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyConfig {
    #[serde(default)]
    pub policy_mode: PolicyMode,
    #[serde(default = "default_true")]
    pub exclude_password_managers: bool,
    #[serde(default = "default_true")]
    pub exclude_terminals: bool,
    #[serde(default = "default_true")]
    pub exclude_incognito_windows: bool,
    #[serde(default)]
    pub allow_unverified_fallback: bool,
    #[serde(default)]
    pub explicit_blocklist: Vec<RulePattern>,
    #[serde(default)]
    pub fallback_allowlist: Vec<RulePattern>,
    #[serde(default)]
    pub global_allowlist: Vec<RulePattern>,
    #[serde(default = "default_password_managers")]
    pub password_manager_rules: Vec<RulePattern>,
    #[serde(default = "default_terminals")]
    pub terminal_rules: Vec<RulePattern>,
    #[serde(default = "default_incognito_patterns")]
    pub incognito_rules: Vec<RulePattern>,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            policy_mode: PolicyMode::Tiered,
            exclude_password_managers: true,
            exclude_terminals: true,
            exclude_incognito_windows: true,
            allow_unverified_fallback: false,
            explicit_blocklist: Vec::new(),
            fallback_allowlist: Vec::new(),
            global_allowlist: Vec::new(),
            password_manager_rules: default_password_managers(),
            terminal_rules: default_terminals(),
            incognito_rules: default_incognito_patterns(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub privacy: PrivacyConfig,
    #[serde(default = "default_idle_timeout_secs")]
    pub idle_timeout_secs: u64,
    #[serde(default = "default_shrink_min_chars")]
    pub shrink_min_chars: usize,
    #[serde(default = "default_shrink_ratio_percent")]
    pub shrink_ratio_percent: u8,
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
    #[serde(default = "default_max_entries_per_app")]
    pub max_entries_per_app: u32,
    #[serde(default = "default_max_db_size_mb")]
    pub max_db_size_mb: u64,
    #[serde(default = "default_true")]
    pub autostart: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_summon_hotkey")]
    pub summon_hotkey: String,
    #[serde(default = "default_pause_hotkey")]
    pub pause_hotkey: String,
    #[serde(default = "default_true")]
    pub android_floating_pill_enabled: bool,
    #[serde(default)]
    pub android_pill_excluded_apps: Vec<RulePattern>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            theme: ThemeMode::default(),
            privacy: PrivacyConfig::default(),
            idle_timeout_secs: DEFAULT_IDLE_TIMEOUT_SECS,
            shrink_min_chars: DEFAULT_SHRINK_MIN_CHARS,
            shrink_ratio_percent: DEFAULT_SHRINK_RATIO_PERCENT,
            retention_days: DEFAULT_RETENTION_DAYS,
            max_entries_per_app: DEFAULT_MAX_ENTRIES_PER_APP,
            max_db_size_mb: DEFAULT_MAX_DB_SIZE_MB,
            autostart: true,
            auto_check_updates: true,
            summon_hotkey: DEFAULT_SUMMON_HOTKEY.to_string(),
            pause_hotkey: DEFAULT_PAUSE_HOTKEY.to_string(),
            android_floating_pill_enabled: true,
            android_pill_excluded_apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationError {
    pub field: String,
    pub message: String,
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

impl std::error::Error for ValidationError {}

#[derive(Debug, Clone)]
pub struct LoadOutcome {
    pub config: AppConfig,
    pub notice: Option<String>,
}

fn default_version() -> u32 {
    CONFIG_VERSION
}
fn default_true() -> bool {
    true
}
fn default_idle_timeout_secs() -> u64 {
    DEFAULT_IDLE_TIMEOUT_SECS
}
fn default_shrink_min_chars() -> usize {
    DEFAULT_SHRINK_MIN_CHARS
}
fn default_shrink_ratio_percent() -> u8 {
    DEFAULT_SHRINK_RATIO_PERCENT
}
fn default_retention_days() -> u32 {
    DEFAULT_RETENTION_DAYS
}
fn default_max_entries_per_app() -> u32 {
    DEFAULT_MAX_ENTRIES_PER_APP
}
fn default_max_db_size_mb() -> u64 {
    DEFAULT_MAX_DB_SIZE_MB
}
fn default_summon_hotkey() -> String {
    DEFAULT_SUMMON_HOTKEY.to_string()
}
fn default_pause_hotkey() -> String {
    DEFAULT_PAUSE_HOTKEY.to_string()
}

pub fn default_password_managers() -> Vec<RulePattern> {
    [
        "*bitwarden*",
        "*1password*",
        "*keepass*",
        "*lastpass*",
        "*dashlane*",
        "*proton*pass*",
        "*enpass*",
        "*roboform*",
        "*keychain access*",
        "*gnome-keyring*",
        "*kwallet*",
        "*seahorse*",
        "com.agilebits.*",
        "com.onepassword.*",
        "com.keepersecurity.*",
        "proton.android.pass*",
    ]
    .into_iter()
    .map(RulePattern::any)
    .collect()
}

pub fn default_terminals() -> Vec<RulePattern> {
    [
        "windowsterminal*",
        "wt.exe",
        "powershell*",
        "pwsh*",
        "cmd.exe",
        "conemu*",
        "mintty*",
        "alacritty*",
        "kitty*",
        "wezterm*",
        "hyper*",
        "warp*",
        "terminal",
        "terminal.app",
        "iterm2*",
        "iterm*",
        "gnome-terminal*",
        "konsole*",
        "xterm*",
        "foot",
        "tilix*",
        "terminator*",
        "rio*",
        "ghostty*",
        "com.termux*",
        "com.server.auditor.ssh.client*",
        "org.connectbot*",
        "com.sonelli.juicessh*",
        "jackpal.androidterm*",
    ]
    .into_iter()
    .map(RulePattern::process)
    .collect()
}

pub fn default_incognito_patterns() -> Vec<RulePattern> {
    [
        "*incognito*",
        "*inprivate*",
        "*private browsing*",
        "*private window*",
        "*tor browser*",
        "*guest - google chrome*",
        "*private — mozilla firefox*",
        "*private - mozilla firefox*",
    ]
    .into_iter()
    .map(RulePattern::title)
    .collect()
}

impl AppConfig {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.idle_timeout_secs < 5 || self.idle_timeout_secs > 3600 {
            return Err(ValidationError {
                field: "idle_timeout_secs".to_string(),
                message: "Idle timeout must be between 5 and 3600 seconds".to_string(),
            });
        }
        if self.shrink_min_chars < 3 || self.shrink_min_chars > 5000 {
            return Err(ValidationError {
                field: "shrink_min_chars".to_string(),
                message: "Shrink minimum characters must be between 3 and 5000".to_string(),
            });
        }
        if self.shrink_ratio_percent < 10 || self.shrink_ratio_percent > 100 {
            return Err(ValidationError {
                field: "shrink_ratio_percent".to_string(),
                message: "Shrink ratio percent must be between 10 and 100".to_string(),
            });
        }
        if self.retention_days > 3650 {
            return Err(ValidationError {
                field: "retention_days".to_string(),
                message: "Retention days must be between 0 (never expire) and 3650".to_string(),
            });
        }
        if self.max_entries_per_app > 100_000 {
            return Err(ValidationError {
                field: "max_entries_per_app".to_string(),
                message: "Max entries per app must be between 0 (unlimited) and 100,000"
                    .to_string(),
            });
        }
        if self.max_db_size_mb < 10 || self.max_db_size_mb > 50_000 {
            return Err(ValidationError {
                field: "max_db_size_mb".to_string(),
                message: "Max DB size must be between 10 MB and 50,000 MB".to_string(),
            });
        }
        let summon = self.summon_hotkey.trim();
        let pause = self.pause_hotkey.trim();
        if summon.is_empty() {
            return Err(ValidationError {
                field: "summon_hotkey".to_string(),
                message: "Summon hotkey must not be empty".to_string(),
            });
        }
        if pause.is_empty() {
            return Err(ValidationError {
                field: "pause_hotkey".to_string(),
                message: "Pause hotkey must not be empty".to_string(),
            });
        }
        if summon.eq_ignore_ascii_case(pause) {
            return Err(ValidationError {
                field: "pause_hotkey".to_string(),
                message: "Summon and pause hotkeys must be different".to_string(),
            });
        }

        let rule_groups = [
            ("privacy.explicit_blocklist", &self.privacy.explicit_blocklist),
            ("privacy.fallback_allowlist", &self.privacy.fallback_allowlist),
            ("privacy.global_allowlist", &self.privacy.global_allowlist),
            (
                "privacy.password_manager_rules",
                &self.privacy.password_manager_rules,
            ),
            ("privacy.terminal_rules", &self.privacy.terminal_rules),
            ("privacy.incognito_rules", &self.privacy.incognito_rules),
            ("android_pill_excluded_apps", &self.android_pill_excluded_apps),
        ];
        for (field, rules) in rule_groups {
            for rule in rules {
                if let Err(msg) = rule.compile() {
                    return Err(ValidationError {
                        field: field.to_string(),
                        message: msg,
                    });
                }
            }
        }
        Ok(())
    }

    pub fn load_or_default(path: &Path) -> LoadOutcome {
        if !path.exists() {
            return LoadOutcome {
                config: Self::default(),
                notice: None,
            };
        }

        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                return LoadOutcome {
                    config: Self::default(),
                    notice: Some(format!(
                        "Could not read config file ({}); using safe defaults.",
                        e
                    )),
                };
            }
        };

        let parsed: AppConfig = match serde_json::from_str(&raw) {
            Ok(cfg) => cfg,
            Err(e) => {
                let backup = backup_corrupt_file(path);
                let backup_note = backup
                    .map(|p| format!(" Backed up to {}.", p.display()))
                    .unwrap_or_default();
                return LoadOutcome {
                    config: Self::default(),
                    notice: Some(format!(
                        "Config file was corrupted ({}); restored safe defaults.{}",
                        e, backup_note
                    )),
                };
            }
        };

        if let Err(e) = parsed.validate() {
            let backup = backup_corrupt_file(path);
            let backup_note = backup
                .map(|p| format!(" Backed up to {}.", p.display()))
                .unwrap_or_default();
            return LoadOutcome {
                config: Self::default(),
                notice: Some(format!(
                    "Config validation failed ({}); restored safe defaults.{}",
                    e, backup_note
                )),
            };
        }

        LoadOutcome {
            config: parsed,
            notice: None,
        }
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        self.validate().map_err(|e| e.to_string())?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {}", e))?;
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;

        let tmp_name = format!(
            ".{}.tmp-{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.json"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);

        {
            let mut file = fs::File::create(&tmp_path)
                .map_err(|e| format!("Failed to create temp config file: {}", e))?;
            file.write_all(json.as_bytes())
                .map_err(|e| format!("Failed to write temp config file: {}", e))?;
            file.sync_all()
                .map_err(|e| format!("Failed to sync temp config file: {}", e))?;
        }

        // On Windows, rename fails if target already exists; remove first after temp is synced.
        #[cfg(windows)]
        if path.exists() {
            let _ = fs::remove_file(path);
        }

        fs::rename(&tmp_path, path)
            .map_err(|e| format!("Failed to atomically replace config file: {}", e))?;

        Ok(())
    }
}

fn backup_corrupt_file(path: &Path) -> Option<PathBuf> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = format!(
        "{}.corrupt-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.json"),
        ts
    );
    let dest = path.with_file_name(name);
    fs::rename(path, &dest).ok().map(|_| dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("draftkeep-cfg-{}-{}-{}", label, std::process::id(), nanos))
            .join("config.json")
    }

    #[test]
    fn defaults_are_valid_and_safe() {
        let cfg = AppConfig::default();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.privacy.policy_mode, PolicyMode::Tiered);
        assert!(cfg.privacy.exclude_password_managers);
        assert!(cfg.privacy.exclude_terminals);
        assert!(cfg.privacy.exclude_incognito_windows);
        assert!(!cfg.privacy.allow_unverified_fallback);
        assert_eq!(cfg.theme, ThemeMode::System);
        assert!(cfg.autostart);
        assert!(cfg.auto_check_updates);
        assert_eq!(cfg.retention_days, 7);
        assert_eq!(cfg.max_entries_per_app, 500);
        assert_eq!(cfg.max_db_size_mb, 250);
    }

    #[test]
    fn retention_defaults_preserve_legacy_days_and_allow_zero_bounds() {
        let path = temp_config_path("legacy-retention");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let legacy_json = r#"{"version":1,"retention_days":14}"#;
        fs::write(&path, legacy_json).unwrap();

        let loaded = AppConfig::load_or_default(&path);
        assert!(loaded.notice.is_none());
        assert_eq!(loaded.config.retention_days, 14);
        assert_eq!(loaded.config.max_entries_per_app, 500);

        let mut cfg = AppConfig::default();
        cfg.retention_days = 0;
        cfg.max_entries_per_app = 0;
        assert!(cfg.validate().is_ok());
        cfg.save_atomic(&path).unwrap();

        let reloaded = AppConfig::load_or_default(&path);
        assert!(reloaded.notice.is_none());
        assert_eq!(reloaded.config.retention_days, 0);
        assert_eq!(reloaded.config.max_entries_per_app, 0);

        let mut too_many_days = AppConfig::default();
        too_many_days.retention_days = 3651;
        assert_eq!(too_many_days.validate().unwrap_err().field, "retention_days");

        let mut too_many_entries = AppConfig::default();
        too_many_entries.max_entries_per_app = 100_001;
        assert_eq!(
            too_many_entries.validate().unwrap_err().field,
            "max_entries_per_app"
        );

        assert!(serde_json::from_str::<AppConfig>(r#"{"retention_days":-1}"#).is_err());
        assert!(serde_json::from_str::<AppConfig>(r#"{"max_entries_per_app":-1}"#).is_err());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn autostart_defaults_true_for_legacy_json_and_false_round_trips() {
        let path = temp_config_path("legacy-autostart");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let legacy_json = r#"{"version":1,"retention_days":14}"#;
        fs::write(&path, legacy_json).unwrap();

        let loaded = AppConfig::load_or_default(&path);
        assert!(loaded.notice.is_none());
        assert!(loaded.config.autostart);

        let mut cfg = AppConfig::default();
        cfg.autostart = false;
        cfg.save_atomic(&path).unwrap();
        let reloaded = AppConfig::load_or_default(&path);
        assert!(reloaded.notice.is_none());
        assert!(!reloaded.config.autostart);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn auto_check_updates_defaults_true_for_legacy_json_and_round_trips() {
        let path = temp_config_path("legacy-updates");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let legacy_json = r#"{"version":1,"retention_days":14}"#;
        fs::write(&path, legacy_json).unwrap();

        let loaded = AppConfig::load_or_default(&path);
        assert!(loaded.notice.is_none());
        assert!(loaded.config.auto_check_updates);

        let mut cfg = AppConfig::default();
        cfg.auto_check_updates = false;
        cfg.save_atomic(&path).unwrap();
        let reloaded = AppConfig::load_or_default(&path);
        assert!(reloaded.notice.is_none());
        assert!(!reloaded.config.auto_check_updates);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn theme_mode_defaults_for_legacy_json_and_round_trips() {
        let legacy_path = temp_config_path("legacy-theme");
        fs::create_dir_all(legacy_path.parent().unwrap()).unwrap();
        let legacy_json = r#"{"version":1,"retention_days":21}"#;
        fs::write(&legacy_path, legacy_json).unwrap();

        let loaded_legacy = AppConfig::load_or_default(&legacy_path);
        assert!(loaded_legacy.notice.is_none());
        assert_eq!(loaded_legacy.config.theme, ThemeMode::System);
        assert_eq!(loaded_legacy.config.retention_days, 21);

        for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System] {
            let mut cfg = AppConfig::default();
            cfg.theme = mode;
            cfg.save_atomic(&legacy_path).unwrap();
            let reloaded = AppConfig::load_or_default(&legacy_path);
            assert!(reloaded.notice.is_none());
            assert_eq!(reloaded.config.theme, mode);
        }

        let _ = fs::remove_dir_all(legacy_path.parent().unwrap());
    }

    #[test]
    fn atomic_save_and_round_trip() {
        let path = temp_config_path("roundtrip");
        let mut cfg = AppConfig::default();
        cfg.retention_days = 30;
        cfg.privacy.explicit_blocklist.push(RulePattern::title("*bank*"));
        cfg.save_atomic(&path).unwrap();

        let loaded = AppConfig::load_or_default(&path);
        assert!(loaded.notice.is_none());
        assert_eq!(loaded.config, cfg);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn validation_rejects_bad_values_and_patterns() {
        let mut cfg = AppConfig::default();
        cfg.idle_timeout_secs = 0;
        assert_eq!(cfg.validate().unwrap_err().field, "idle_timeout_secs");

        let mut cfg = AppConfig::default();
        cfg.pause_hotkey = cfg.summon_hotkey.clone();
        assert_eq!(cfg.validate().unwrap_err().field, "pause_hotkey");

        let mut cfg = AppConfig::default();
        cfg.privacy
            .explicit_blocklist
            .push(RulePattern::any("[unclosed"));
        assert_eq!(
            cfg.validate().unwrap_err().field,
            "privacy.explicit_blocklist"
        );
    }

    #[test]
    fn corrupt_file_recovers_to_defaults_with_backup() {
        let path = temp_config_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{not valid json").unwrap();

        let outcome = AppConfig::load_or_default(&path);
        assert_eq!(outcome.config, AppConfig::default());
        assert!(outcome.notice.is_some());

        let entries: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(entries
            .iter()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-")));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn android_fields_default_cleanly_for_desktop_json_and_round_trip() {
        let path = temp_config_path("legacy-android");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let desktop_json = r#"{"version":1,"retention_days":7,"autostart":true}"#;
        fs::write(&path, desktop_json).unwrap();

        let loaded = AppConfig::load_or_default(&path);
        assert!(loaded.notice.is_none());
        assert!(loaded.config.android_floating_pill_enabled);
        assert!(loaded.config.android_pill_excluded_apps.is_empty());
        assert!(loaded.config.autostart);
        assert_eq!(loaded.config.retention_days, 7);

        let mut cfg = AppConfig::default();
        cfg.android_floating_pill_enabled = false;
        cfg.android_pill_excluded_apps
            .push(RulePattern::any("com.example.game"));
        cfg.save_atomic(&path).unwrap();

        let reloaded = AppConfig::load_or_default(&path);
        assert!(reloaded.notice.is_none());
        assert!(!reloaded.config.android_floating_pill_enabled);
        assert_eq!(
            reloaded.config.android_pill_excluded_apps,
            vec![RulePattern::any("com.example.game")]
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
