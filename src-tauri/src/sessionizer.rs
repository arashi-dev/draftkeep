use crate::capture::{BoundaryReason, FieldVerification, FocusContext, SpecialKey};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPayload {
    pub context_key: String,
    pub app_id: String,
    pub process_name: String,
    pub window_title: String,
    pub content: String,
    pub verification: FieldVerification,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAction {
    UpsertLive(DraftPayload),
    FreezeSnapshot {
        draft: DraftPayload,
        reason: BoundaryReason,
    },
    ClearLive {
        context_key: String,
    },
}

#[derive(Debug, Clone)]
struct LiveDraft {
    context: FocusContext,
    content: String,
    verification: FieldVerification,
    created_at_ms: i64,
    updated_at_ms: i64,
    select_all_armed: bool,
    frozen_since_edit: bool,
}

impl LiveDraft {
    fn to_payload(&self, context_key: &str) -> DraftPayload {
        DraftPayload {
            context_key: context_key.to_string(),
            app_id: self.context.app_id.clone(),
            process_name: self.context.process_name.clone(),
            window_title: self.context.window_title.clone(),
            content: self.content.clone(),
            verification: self.verification,
            created_at_ms: self.created_at_ms,
            updated_at_ms: self.updated_at_ms,
        }
    }
}

pub struct Sessionizer {
    idle_timeout_ms: i64,
    shrink_min_chars: usize,
    shrink_ratio_percent: u8,
    active_key: Option<String>,
    live_drafts: HashMap<String, LiveDraft>,
    last_frozen: HashMap<String, String>,
}

impl Sessionizer {
    pub fn new(idle_timeout_secs: u64, shrink_min_chars: usize, shrink_ratio_percent: u8) -> Self {
        Self {
            idle_timeout_ms: (idle_timeout_secs as i64).saturating_mul(1000),
            shrink_min_chars,
            shrink_ratio_percent,
            active_key: None,
            live_drafts: HashMap::new(),
            last_frozen: HashMap::new(),
        }
    }

    pub fn update_tuning(
        &mut self,
        idle_timeout_secs: u64,
        shrink_min_chars: usize,
        shrink_ratio_percent: u8,
    ) {
        self.idle_timeout_ms = (idle_timeout_secs as i64).saturating_mul(1000);
        self.shrink_min_chars = shrink_min_chars;
        self.shrink_ratio_percent = shrink_ratio_percent;
    }

    /// Processes an authoritative accessibility text snapshot.
    /// Enforces the non-empty-to-empty / sudden-shrink freeze invariant.
    pub fn on_text_state(
        &mut self,
        context: FocusContext,
        text: String,
        verification: FieldVerification,
        timestamp_ms: i64,
    ) -> Vec<SessionAction> {
        let key = context.context_key();
        let mut actions = Vec::new();

        if self.active_key.as_deref() != Some(key.as_str()) {
            if let Some(prev_key) = self.active_key.take() {
                if let Some(frozen) = self.freeze_if_needed(&prev_key, BoundaryReason::FocusSwitch)
                {
                    actions.push(frozen);
                    actions.push(SessionAction::ClearLive {
                        context_key: prev_key,
                    });
                }
            }
            self.active_key = Some(key.clone());
        }

        let is_new_blank = text.trim().is_empty();

        if let Some(existing) = self.live_drafts.get(&key) {
            let prev_len = existing.content.chars().count();
            let new_len = text.chars().count();
            let dropped = prev_len.saturating_sub(new_len);
            let cleared_or_shrunk = !existing.content.trim().is_empty()
                && (is_new_blank || self.is_sudden_shrink(prev_len, dropped));

            if cleared_or_shrunk {
                if let Some(frozen) =
                    self.freeze_if_needed(&key, BoundaryReason::ClearedOrShrunk)
                {
                    actions.push(frozen);
                }
                if is_new_blank {
                    self.live_drafts.remove(&key);
                    actions.push(SessionAction::ClearLive { context_key: key });
                    return actions;
                }
                // New non-empty text replaces the draft after freezing the old one.
                let fresh = LiveDraft {
                    context,
                    content: text,
                    verification,
                    created_at_ms: timestamp_ms,
                    updated_at_ms: timestamp_ms,
                    select_all_armed: false,
                    frozen_since_edit: false,
                };
                actions.push(SessionAction::UpsertLive(fresh.to_payload(&key)));
                self.live_drafts.insert(key, fresh);
                return actions;
            }
        }

        if is_new_blank {
            return actions;
        }

        if let Some(existing) = self.live_drafts.get_mut(&key) {
            if existing.content == text {
                existing.context = context;
                existing.select_all_armed = false;
                return actions;
            }
            existing.context = context;
            existing.content = text;
            existing.verification = verification;
            existing.updated_at_ms = timestamp_ms;
            existing.select_all_armed = false;
            existing.frozen_since_edit = false;
            actions.push(SessionAction::UpsertLive(existing.to_payload(&key)));
        } else {
            let fresh = LiveDraft {
                context,
                content: text,
                verification,
                created_at_ms: timestamp_ms,
                updated_at_ms: timestamp_ms,
                select_all_armed: false,
                frozen_since_edit: false,
            };
            actions.push(SessionAction::UpsertLive(fresh.to_payload(&key)));
            self.live_drafts.insert(key, fresh);
        }

        actions
    }

    /// Processes a hook-fallback keystroke (also handles Enter/Submit boundaries for all modes).
    pub fn on_keystroke(
        &mut self,
        context: FocusContext,
        ch: Option<char>,
        key_kind: SpecialKey,
        verification: FieldVerification,
        timestamp_ms: i64,
        apply_char_to_buffer: bool,
    ) -> Vec<SessionAction> {
        let key = context.context_key();
        let mut actions = Vec::new();

        if self.active_key.as_deref() != Some(key.as_str()) {
            if let Some(prev_key) = self.active_key.take() {
                if let Some(frozen) = self.freeze_if_needed(&prev_key, BoundaryReason::FocusSwitch)
                {
                    actions.push(frozen);
                    actions.push(SessionAction::ClearLive {
                        context_key: prev_key,
                    });
                }
            }
            self.active_key = Some(key.clone());
        }

        match key_kind {
            SpecialKey::Enter | SpecialKey::SubmitShortcut => {
                if let Some(frozen) = self.freeze_if_needed(&key, BoundaryReason::Submit) {
                    actions.push(frozen);
                    self.live_drafts.remove(&key);
                    actions.push(SessionAction::ClearLive { context_key: key });
                }
                return actions;
            }
            SpecialKey::SelectAll => {
                if let Some(existing) = self.live_drafts.get_mut(&key) {
                    existing.select_all_armed = true;
                }
                return actions;
            }
            SpecialKey::Backspace | SpecialKey::Delete => {
                if !apply_char_to_buffer {
                    return actions;
                }
                let armed = self
                    .live_drafts
                    .get(&key)
                    .map(|d| d.select_all_armed)
                    .unwrap_or(false);
                if armed {
                    if let Some(frozen) =
                        self.freeze_if_needed(&key, BoundaryReason::ClearedOrShrunk)
                    {
                        actions.push(frozen);
                    }
                    self.live_drafts.remove(&key);
                    actions.push(SessionAction::ClearLive { context_key: key });
                    return actions;
                }
                if let Some(existing) = self.live_drafts.get_mut(&key) {
                    if let Some(last_grapheme_idx) =
                        existing.content.grapheme_indices(true).next_back().map(|(i, _)| i)
                    {
                        existing.content.truncate(last_grapheme_idx);
                    }
                    if existing.content.trim().is_empty() {
                        self.live_drafts.remove(&key);
                        actions.push(SessionAction::ClearLive { context_key: key });
                    } else {
                        existing.context = context;
                        existing.updated_at_ms = timestamp_ms;
                        existing.frozen_since_edit = false;
                        actions.push(SessionAction::UpsertLive(existing.to_payload(&key)));
                    }
                }
                return actions;
            }
            SpecialKey::Navigation | SpecialKey::Escape | SpecialKey::ModifierOrOther => {
                if let Some(existing) = self.live_drafts.get_mut(&key) {
                    existing.select_all_armed = false;
                }
                return actions;
            }
            SpecialKey::Tab => {
                if let Some(frozen) = self.freeze_if_needed(&key, BoundaryReason::FocusSwitch) {
                    actions.push(frozen);
                    self.live_drafts.remove(&key);
                    actions.push(SessionAction::ClearLive { context_key: key });
                }
                return actions;
            }
            SpecialKey::None => {}
        }

        if !apply_char_to_buffer {
            return actions;
        }

        let Some(c) = ch else {
            return actions;
        };
        if c.is_control() {
            return actions;
        }

        let armed = self
            .live_drafts
            .get(&key)
            .map(|d| d.select_all_armed)
            .unwrap_or(false);
        if armed {
            if let Some(frozen) = self.freeze_if_needed(&key, BoundaryReason::ClearedOrShrunk) {
                actions.push(frozen);
            }
            let mut content = String::new();
            content.push(c);
            if content.trim().is_empty() {
                self.live_drafts.remove(&key);
                actions.push(SessionAction::ClearLive { context_key: key });
                return actions;
            }
            let fresh = LiveDraft {
                context,
                content,
                verification,
                created_at_ms: timestamp_ms,
                updated_at_ms: timestamp_ms,
                select_all_armed: false,
                frozen_since_edit: false,
            };
            actions.push(SessionAction::UpsertLive(fresh.to_payload(&key)));
            self.live_drafts.insert(key, fresh);
            return actions;
        }

        if let Some(existing) = self.live_drafts.get_mut(&key) {
            existing.content.push(c);
            existing.context = context;
            existing.verification = verification;
            existing.updated_at_ms = timestamp_ms;
            existing.select_all_armed = false;
            existing.frozen_since_edit = false;
            if !existing.content.trim().is_empty() {
                actions.push(SessionAction::UpsertLive(existing.to_payload(&key)));
            }
        } else {
            let mut content = String::new();
            content.push(c);
            if content.trim().is_empty() {
                return actions;
            }
            let fresh = LiveDraft {
                context,
                content,
                verification,
                created_at_ms: timestamp_ms,
                updated_at_ms: timestamp_ms,
                select_all_armed: false,
                frozen_since_edit: false,
            };
            actions.push(SessionAction::UpsertLive(fresh.to_payload(&key)));
            self.live_drafts.insert(key, fresh);
        }

        actions
    }

    pub fn on_focus_changed(
        &mut self,
        from: Option<&FocusContext>,
        to: &FocusContext,
    ) -> Vec<SessionAction> {
        let mut actions = Vec::new();
        let to_key = to.context_key();

        let prev_key = from
            .map(FocusContext::context_key)
            .or_else(|| self.active_key.clone());

        if let Some(departing) = prev_key {
            if departing != to_key {
                if let Some(frozen) = self.freeze_if_needed(&departing, BoundaryReason::FocusSwitch)
                {
                    actions.push(frozen);
                    self.live_drafts.remove(&departing);
                    actions.push(SessionAction::ClearLive {
                        context_key: departing,
                    });
                }
            }
        }

        self.active_key = Some(to_key);
        actions
    }

    pub fn on_boundary_signal(
        &mut self,
        context: &FocusContext,
        reason: BoundaryReason,
    ) -> Vec<SessionAction> {
        let key = context.context_key();
        let mut actions = Vec::new();
        if let Some(frozen) = self.freeze_if_needed(&key, reason) {
            actions.push(frozen);
            if matches!(
                reason,
                BoundaryReason::Submit
                    | BoundaryReason::ClearedOrShrunk
                    | BoundaryReason::FocusSwitch
            ) {
                self.live_drafts.remove(&key);
                actions.push(SessionAction::ClearLive { context_key: key });
            }
        }
        actions
    }

    pub fn tick(&mut self, now_ms: i64) -> Vec<SessionAction> {
        let mut due_keys = Vec::new();
        for (key, draft) in &self.live_drafts {
            if !draft.frozen_since_edit
                && !draft.content.trim().is_empty()
                && now_ms.saturating_sub(draft.updated_at_ms) >= self.idle_timeout_ms
            {
                due_keys.push(key.clone());
            }
        }
        let mut actions = Vec::new();
        for key in due_keys {
            if let Some(frozen) = self.freeze_if_needed(&key, BoundaryReason::IdleTimeout) {
                actions.push(frozen);
            }
        }
        actions
    }

    /// Drops any in-memory drafts updated at or after `cutoff_ms` (used by `wipe_recent`).
    pub fn wipe_since(&mut self, cutoff_ms: i64) {
        let keys_to_drop: Vec<String> = self
            .live_drafts
            .iter()
            .filter(|(_, d)| d.updated_at_ms >= cutoff_ms)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys_to_drop {
            self.live_drafts.remove(&k);
            self.last_frozen.remove(&k);
            if self.active_key.as_deref() == Some(k.as_str()) {
                self.active_key = None;
            }
        }
    }

    /// Drops any in-memory drafts belonging to `app_id` (used by `wipe_app`).
    pub fn wipe_app(&mut self, app_id: &str) {
        let keys_to_drop: Vec<String> = self
            .live_drafts
            .iter()
            .filter(|(_, d)| d.context.app_id == app_id)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys_to_drop {
            self.live_drafts.remove(&k);
            self.last_frozen.remove(&k);
            if self.active_key.as_deref() == Some(k.as_str()) {
                self.active_key = None;
            }
        }
        let app_prefix = format!("{}|", app_id);
        self.last_frozen
            .retain(|k, _| !k.starts_with(&app_prefix));
    }

    pub fn wipe_all(&mut self) {
        self.live_drafts.clear();
        self.last_frozen.clear();
        self.active_key = None;
    }

    fn is_sudden_shrink(&self, prev_len: usize, dropped: usize) -> bool {
        if dropped < self.shrink_min_chars || prev_len == 0 {
            return false;
        }
        let ratio_percent = (dropped.saturating_mul(100)) / prev_len;
        ratio_percent >= self.shrink_ratio_percent as usize
    }

    fn freeze_if_needed(&mut self, key: &str, reason: BoundaryReason) -> Option<SessionAction> {
        let draft = self.live_drafts.get_mut(key)?;
        if draft.content.trim().is_empty() {
            return None;
        }
        let normalized = draft.content.trim().to_string();
        if self.last_frozen.get(key).map(|s| s.as_str()) == Some(normalized.as_str()) {
            draft.frozen_since_edit = true;
            return None;
        }
        let payload = draft.to_payload(key);
        draft.frozen_since_edit = true;
        self.last_frozen.insert(key.to_string(), normalized);
        Some(SessionAction::FreezeSnapshot {
            draft: payload,
            reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(app: &str, title: &str, handle: u64) -> FocusContext {
        FocusContext {
            app_id: app.to_string(),
            process_name: format!("{}.exe", app),
            window_title: title.to_string(),
            window_handle_id: handle,
            element_id: Some("composer".to_string()),
            process_id: Some(42),
        }
    }

    #[test]
    fn non_empty_to_empty_freezes_before_clearing() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("telegram", "Team", 1);

        let a1 = s.on_text_state(
            c.clone(),
            "Hello team, move deploy to 4pm?".to_string(),
            FieldVerification::VerifiedNonPassword,
            1000,
        );
        assert!(matches!(a1.as_slice(), [SessionAction::UpsertLive(_)]));

        let a2 = s.on_text_state(
            c,
            "".to_string(),
            FieldVerification::VerifiedNonPassword,
            2000,
        );
        assert_eq!(a2.len(), 2);
        match &a2[0] {
            SessionAction::FreezeSnapshot { draft, reason } => {
                assert_eq!(draft.content, "Hello team, move deploy to 4pm?");
                assert_eq!(*reason, BoundaryReason::ClearedOrShrunk);
            }
            other => panic!("expected FreezeSnapshot, got {:?}", other),
        }
        assert!(matches!(a2[1], SessionAction::ClearLive { .. }));
    }

    #[test]
    fn normal_backspace_updates_in_place_without_snapshot() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("slack", "#dev", 2);

        s.on_text_state(
            c.clone(),
            "This is a longer sentence".to_string(),
            FieldVerification::VerifiedNonPassword,
            1000,
        );
        let a = s.on_text_state(
            c,
            "This is a longer sentenc".to_string(),
            FieldVerification::VerifiedNonPassword,
            1100,
        );
        assert!(matches!(a.as_slice(), [SessionAction::UpsertLive(_)]));
    }

    #[test]
    fn sudden_shrink_freezes_pre_change_text() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("chrome", "Gmail", 3);

        s.on_text_state(
            c.clone(),
            "A full email draft that took several minutes to write out.".to_string(),
            FieldVerification::VerifiedNonPassword,
            1000,
        );
        let a = s.on_text_state(
            c,
            "Hi".to_string(),
            FieldVerification::VerifiedNonPassword,
            2000,
        );
        assert!(matches!(
            a[0],
            SessionAction::FreezeSnapshot {
                reason: BoundaryReason::ClearedOrShrunk,
                ..
            }
        ));
        assert!(matches!(a[1], SessionAction::UpsertLive(_)));
    }

    #[test]
    fn unicode_fallback_editing_and_submit_boundary() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("notepad", "Draft", 4);

        for (i, ch) in "سلام 👋".chars().enumerate() {
            s.on_keystroke(
                c.clone(),
                Some(ch),
                SpecialKey::None,
                FieldVerification::Unverified,
                1000 + i as i64 * 10,
                true,
            );
        }
        // Backspace removes the emoji grapheme cleanly
        let bs = s.on_keystroke(
            c.clone(),
            None,
            SpecialKey::Backspace,
            FieldVerification::Unverified,
            1200,
            true,
        );
        match &bs[0] {
            SessionAction::UpsertLive(p) => assert_eq!(p.content, "سلام "),
            other => panic!("expected UpsertLive, got {:?}", other),
        }

        let enter = s.on_keystroke(
            c,
            None,
            SpecialKey::Enter,
            FieldVerification::Unverified,
            1300,
            true,
        );
        match &enter[0] {
            SessionAction::FreezeSnapshot { draft, reason } => {
                assert_eq!(draft.content, "سلام ");
                assert_eq!(*reason, BoundaryReason::Submit);
            }
            other => panic!("expected FreezeSnapshot, got {:?}", other),
        }
    }

    #[test]
    fn ctrl_a_backspace_freezes_draft() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("editor", "Note", 5);

        for ch in "keep me safe".chars() {
            s.on_keystroke(
                c.clone(),
                Some(ch),
                SpecialKey::None,
                FieldVerification::Unverified,
                1000,
                true,
            );
        }
        s.on_keystroke(
            c.clone(),
            None,
            SpecialKey::SelectAll,
            FieldVerification::Unverified,
            1100,
            true,
        );
        let del = s.on_keystroke(
            c,
            None,
            SpecialKey::Backspace,
            FieldVerification::Unverified,
            1200,
            true,
        );
        assert!(matches!(
            del[0],
            SessionAction::FreezeSnapshot {
                reason: BoundaryReason::ClearedOrShrunk,
                ..
            }
        ));
    }

    #[test]
    fn focus_switch_idle_timeout_and_dedup() {
        let mut s = Sessionizer::new(10, 10, 50);
        let c1 = ctx("slack", "#a", 1);
        let c2 = ctx("chrome", "Docs", 2);

        s.on_text_state(
            c1.clone(),
            "Draft one".to_string(),
            FieldVerification::VerifiedNonPassword,
            1000,
        );
        // Idle timeout fires once at t=11_000
        let t1 = s.tick(11_000);
        assert_eq!(t1.len(), 1);
        assert!(matches!(
            t1[0],
            SessionAction::FreezeSnapshot {
                reason: BoundaryReason::IdleTimeout,
                ..
            }
        ));
        // Second tick without edits produces no duplicate
        assert!(s.tick(25_000).is_empty());

        // Switching focus with unchanged already-frozen text produces no duplicate snapshot
        assert!(s.on_focus_changed(Some(&c1), &c2).is_empty());

        // Typing whitespace only is suppressed
        assert!(s
            .on_text_state(
                c2,
                "   \n  ".to_string(),
                FieldVerification::VerifiedNonPassword,
                30_000
            )
            .is_empty());
    }

    #[test]
    fn wipe_app_clears_only_matching_in_memory_drafts() {
        let mut s = Sessionizer::new(45, 10, 50);
        let tg = ctx("org.telegram.messenger", "Telegram", 1);
        let wa = ctx("com.whatsapp", "WhatsApp", 2);

        s.on_text_state(
            tg.clone(),
            "Telegram secret".to_string(),
            FieldVerification::VerifiedNonPassword,
            5000,
        );
        s.on_text_state(
            wa.clone(),
            "WhatsApp keep".to_string(),
            FieldVerification::VerifiedNonPassword,
            5100,
        );
        s.wipe_app("org.telegram.messenger");

        // Departing Telegram produces nothing because its draft was wiped.
        assert!(s.on_focus_changed(Some(&tg), &ctx("other", "B", 3)).is_empty());
        // Departing WhatsApp still freezes its live draft.
        let wa_frozen = s.on_focus_changed(Some(&wa), &ctx("other", "B", 3));
        assert!(matches!(
            wa_frozen.first(),
            Some(SessionAction::FreezeSnapshot { draft, .. }) if draft.content == "WhatsApp keep"
        ));
    }

    #[test]
    fn wipe_since_clears_matching_in_memory_drafts() {
        let mut s = Sessionizer::new(45, 10, 50);
        let c = ctx("slack", "#a", 1);
        s.on_text_state(
            c.clone(),
            "Secret recent text".to_string(),
            FieldVerification::VerifiedNonPassword,
            5000,
        );
        s.wipe_since(4000);
        assert!(s.on_focus_changed(Some(&c), &ctx("other", "B", 2)).is_empty());
    }
}
