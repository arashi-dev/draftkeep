use crate::capture::{FieldVerification, FocusContext};
use crate::config::{MatchField, PolicyMode, PrivacyConfig, RulePattern};
use globset::GlobMatcher;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision {
    Allow,
    Drop(DropReason),
}

impl GateDecision {
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allow)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    SelfProcess,
    Paused,
    SensitiveField,
    ExplicitBlocklist,
    PasswordManager,
    Terminal,
    IncognitoWindow,
    UnverifiedNotAllowed,
    NotInAllowlist,
}

struct CompiledRule {
    field: MatchField,
    matcher: GlobMatcher,
}

impl CompiledRule {
    fn compile_all(rules: &[RulePattern]) -> Result<Vec<Self>, String> {
        rules
            .iter()
            .map(|r| {
                Ok(Self {
                    field: r.field,
                    matcher: r.compile()?,
                })
            })
            .collect()
    }

    fn matches(&self, ctx: &FocusContext) -> bool {
        match self.field {
            MatchField::AppId => self.matcher.is_match(&ctx.app_id),
            MatchField::ProcessName => self.matcher.is_match(&ctx.process_name),
            MatchField::WindowTitle => self.matcher.is_match(&ctx.window_title),
            MatchField::Any => {
                self.matcher.is_match(&ctx.app_id)
                    || self.matcher.is_match(&ctx.process_name)
                    || self.matcher.is_match(&ctx.window_title)
            }
        }
    }
}

struct CompiledPrivacyRules {
    config: Arc<PrivacyConfig>,
    explicit_blocklist: Vec<CompiledRule>,
    fallback_allowlist: Vec<CompiledRule>,
    global_allowlist: Vec<CompiledRule>,
    password_managers: Vec<CompiledRule>,
    terminals: Vec<CompiledRule>,
    incognito: Vec<CompiledRule>,
}

impl CompiledPrivacyRules {
    fn build(config: Arc<PrivacyConfig>) -> Result<Self, String> {
        Ok(Self {
            explicit_blocklist: CompiledRule::compile_all(&config.explicit_blocklist)?,
            fallback_allowlist: CompiledRule::compile_all(&config.fallback_allowlist)?,
            global_allowlist: CompiledRule::compile_all(&config.global_allowlist)?,
            password_managers: CompiledRule::compile_all(&config.password_manager_rules)?,
            terminals: CompiledRule::compile_all(&config.terminal_rules)?,
            incognito: CompiledRule::compile_all(&config.incognito_rules)?,
            config,
        })
    }
}

pub struct PrivacyGate {
    self_pid: u32,
    self_app_id: Option<String>,
    paused: bool,
    rules: CompiledPrivacyRules,
}

impl PrivacyGate {
    pub fn new(config: Arc<PrivacyConfig>, self_pid: u32) -> Result<Self, String> {
        Ok(Self {
            self_pid,
            self_app_id: None,
            paused: false,
            rules: CompiledPrivacyRules::build(config)?,
        })
    }

    pub fn with_self_app_id(mut self, app_id: impl Into<String>) -> Self {
        self.self_app_id = Some(app_id.into());
        self
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn reload_config(&mut self, config: Arc<PrivacyConfig>) -> Result<(), String> {
        self.rules = CompiledPrivacyRules::build(config)?;
        Ok(())
    }

    /// Checks whether a context itself (ignoring field sensitivity) should be suppressed.
    /// Used by the Android floating pill so overlay visibility mirrors capture privacy rules.
    pub fn is_context_blocked(&self, ctx: &FocusContext) -> bool {
        !self
            .evaluate(ctx, FieldVerification::VerifiedNonPassword, false)
            .is_allowed()
    }

    /// Evaluates rules strictly in documented privacy order before any text enters sessionization.
    pub fn evaluate(
        &self,
        ctx: &FocusContext,
        verification: FieldVerification,
        is_sensitive: bool,
    ) -> GateDecision {
        // 1. Self-process / self-package exclusion
        if ctx.process_id == Some(self.self_pid)
            || self
                .self_app_id
                .as_deref()
                .map(|id| ctx.app_id.eq_ignore_ascii_case(id))
                .unwrap_or(false)
        {
            return GateDecision::Drop(DropReason::SelfProcess);
        }

        // 2. Global pause
        if self.paused {
            return GateDecision::Drop(DropReason::Paused);
        }

        // 3. Mandatory OS password-field / Secure Input exclusion
        if is_sensitive || verification.is_sensitive() {
            return GateDecision::Drop(DropReason::SensitiveField);
        }

        // 4. Explicit user blocklist
        if any_match(&self.rules.explicit_blocklist, ctx) {
            return GateDecision::Drop(DropReason::ExplicitBlocklist);
        }

        // 5. Default exclusion groups (individually toggleable)
        let cfg = &self.rules.config;
        if cfg.exclude_password_managers && any_match(&self.rules.password_managers, ctx) {
            return GateDecision::Drop(DropReason::PasswordManager);
        }
        if cfg.exclude_terminals && any_match(&self.rules.terminals, ctx) {
            return GateDecision::Drop(DropReason::Terminal);
        }
        if cfg.exclude_incognito_windows && any_match(&self.rules.incognito, ctx) {
            return GateDecision::Drop(DropReason::IncognitoWindow);
        }

        // 6. Policy mode evaluation
        match cfg.policy_mode {
            PolicyMode::Tiered => match verification {
                FieldVerification::VerifiedNonPassword => GateDecision::Allow,
                FieldVerification::Unverified => {
                    if cfg.allow_unverified_fallback
                        || any_match(&self.rules.fallback_allowlist, ctx)
                    {
                        GateDecision::Allow
                    } else {
                        GateDecision::Drop(DropReason::UnverifiedNotAllowed)
                    }
                }
                FieldVerification::VerifiedPassword | FieldVerification::SecureInputActive => {
                    GateDecision::Drop(DropReason::SensitiveField)
                }
            },
            PolicyMode::BlocklistOnly => GateDecision::Allow,
            PolicyMode::AllowlistOnly => {
                if any_match(&self.rules.global_allowlist, ctx) {
                    GateDecision::Allow
                } else {
                    GateDecision::Drop(DropReason::NotInAllowlist)
                }
            }
        }
    }
}

fn any_match(rules: &[CompiledRule], ctx: &FocusContext) -> bool {
    rules.iter().any(|r| r.matches(ctx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(app_id: &str, proc_name: &str, title: &str, pid: u32) -> FocusContext {
        FocusContext {
            app_id: app_id.to_string(),
            process_name: proc_name.to_string(),
            window_title: title.to_string(),
            window_handle_id: 1,
            element_id: Some("input-1".to_string()),
            process_id: Some(pid),
        }
    }

    #[test]
    fn self_pid_and_pause_drop_first() {
        let gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 999).unwrap();
        assert_eq!(
            gate.evaluate(
                &ctx("draftkeep", "draftkeep.exe", "Search", 999),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::SelfProcess)
        );

        let mut paused_gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 999).unwrap();
        paused_gate.set_paused(true);
        assert_eq!(
            paused_gate.evaluate(
                &ctx("slack", "slack.exe", "#general", 10),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::Paused)
        );
    }

    #[test]
    fn sensitive_fields_always_dropped() {
        let mut cfg = PrivacyConfig::default();
        cfg.policy_mode = PolicyMode::BlocklistOnly;
        cfg.allow_unverified_fallback = true;
        let gate = PrivacyGate::new(Arc::new(cfg), 1).unwrap();

        assert_eq!(
            gate.evaluate(
                &ctx("chrome", "chrome.exe", "Login", 2),
                FieldVerification::VerifiedPassword,
                false
            ),
            GateDecision::Drop(DropReason::SensitiveField)
        );
        assert_eq!(
            gate.evaluate(
                &ctx("safari", "safari", "Login", 2),
                FieldVerification::SecureInputActive,
                false
            ),
            GateDecision::Drop(DropReason::SensitiveField)
        );
        assert_eq!(
            gate.evaluate(
                &ctx("custom", "custom.exe", "Secret", 2),
                FieldVerification::VerifiedNonPassword,
                true
            ),
            GateDecision::Drop(DropReason::SensitiveField)
        );
    }

    #[test]
    fn tiered_default_allows_verified_and_blocks_unverified_unless_allowlisted() {
        let mut gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 1).unwrap();
        let chat = ctx("telegram", "telegram.exe", "Alice", 2);
        let canvas = ctx("figma", "figma.exe", "Mockup", 3);

        assert_eq!(
            gate.evaluate(&chat, FieldVerification::VerifiedNonPassword, false),
            GateDecision::Allow
        );
        assert_eq!(
            gate.evaluate(&canvas, FieldVerification::Unverified, false),
            GateDecision::Drop(DropReason::UnverifiedNotAllowed)
        );

        let mut updated = PrivacyConfig::default();
        updated
            .fallback_allowlist
            .push(RulePattern::process("figma.exe"));
        gate.reload_config(Arc::new(updated)).unwrap();

        assert_eq!(
            gate.evaluate(&canvas, FieldVerification::Unverified, false),
            GateDecision::Allow
        );
    }

    #[test]
    fn default_exclusions_block_terminals_incognito_and_password_managers() {
        let gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 1).unwrap();
        assert_eq!(
            gate.evaluate(
                &ctx("wt", "WindowsTerminal.exe", "PowerShell", 10),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::Terminal)
        );
        assert_eq!(
            gate.evaluate(
                &ctx("chrome", "chrome.exe", "Search - Incognito", 11),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::IncognitoWindow)
        );
        assert_eq!(
            gate.evaluate(
                &ctx("bitwarden", "Bitwarden.exe", "Vault", 12),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::PasswordManager)
        );
    }

    #[test]
    fn hot_reload_switches_modes_and_toggles() {
        let mut gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 1).unwrap();
        let term = ctx("wt", "WindowsTerminal.exe", "PowerShell", 10);
        let notes = ctx("notepad", "notepad.exe", "Notes", 11);

        let mut cfg = PrivacyConfig::default();
        cfg.exclude_terminals = false;
        cfg.policy_mode = PolicyMode::BlocklistOnly;
        cfg.explicit_blocklist
            .push(RulePattern::title("*secret*"));
        gate.reload_config(Arc::new(cfg)).unwrap();

        assert_eq!(
            gate.evaluate(&term, FieldVerification::Unverified, false),
            GateDecision::Allow
        );
        assert_eq!(
            gate.evaluate(
                &ctx("notepad", "notepad.exe", "My Secret Doc", 12),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::ExplicitBlocklist)
        );

        let mut allow_only = PrivacyConfig::default();
        allow_only.policy_mode = PolicyMode::AllowlistOnly;
        allow_only
            .global_allowlist
            .push(RulePattern::process("notepad.exe"));
        gate.reload_config(Arc::new(allow_only)).unwrap();

        assert_eq!(
            gate.evaluate(&notes, FieldVerification::VerifiedNonPassword, false),
            GateDecision::Allow
        );
        assert_eq!(
            gate.evaluate(
                &ctx("discord", "discord.exe", "#chat", 13),
                FieldVerification::VerifiedNonPassword,
                false
            ),
            GateDecision::Drop(DropReason::NotInAllowlist)
        );
    }

    #[test]
    fn self_app_id_excludes_draftkeep_without_matching_pid() {
        let gate = PrivacyGate::new(Arc::new(PrivacyConfig::default()), 999)
            .unwrap()
            .with_self_app_id("com.draftkeep.app");

        let android_self = FocusContext {
            app_id: "com.draftkeep.app".to_string(),
            process_name: "com.draftkeep.app".to_string(),
            window_title: "DraftKeep".to_string(),
            window_handle_id: 1,
            element_id: Some("search_input".to_string()),
            process_id: None,
        };
        assert_eq!(
            gate.evaluate(&android_self, FieldVerification::VerifiedNonPassword, false),
            GateDecision::Drop(DropReason::SelfProcess)
        );
        assert!(gate.is_context_blocked(&android_self));

        let termux = FocusContext {
            app_id: "com.termux".to_string(),
            process_name: "com.termux".to_string(),
            window_title: "Termux".to_string(),
            window_handle_id: 2,
            element_id: None,
            process_id: None,
        };
        assert_eq!(
            gate.evaluate(&termux, FieldVerification::VerifiedNonPassword, false),
            GateDecision::Drop(DropReason::Terminal)
        );

        let bitwarden = FocusContext {
            app_id: "com.x8bit.bitwarden".to_string(),
            process_name: "com.x8bit.bitwarden".to_string(),
            window_title: "Bitwarden".to_string(),
            window_handle_id: 3,
            element_id: None,
            process_id: None,
        };
        assert_eq!(
            gate.evaluate(&bitwarden, FieldVerification::VerifiedNonPassword, false),
            GateDecision::Drop(DropReason::PasswordManager)
        );
    }
}
