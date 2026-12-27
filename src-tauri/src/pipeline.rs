use crate::capture::{CaptureBackend, CaptureEvent, FocusContext, PlatformStatus};
use crate::config::AppConfig;
use crate::privacy::PrivacyGate;
use crate::retention::{run_sweep, RetentionPolicy, DEFAULT_SWEEP_INTERVAL_SECS};
use crate::sessionizer::{SessionAction, Sessionizer};
use crate::storage::{EncryptedStore, EntryDetail, EntrySummary, SearchFilters, StorageStats, SyncMode};
use crossbeam_channel::{bounded, select, tick, Receiver, Sender};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EVENT_CHANNEL_CAPACITY: usize = 2048;
const IDLE_TICK_SECS: u64 = 1;

#[derive(Debug, Clone)]
pub struct PipelineSharedState {
    pub paused: bool,
    pub platform_status: PlatformStatus,
    pub storage_error: Option<String>,
    pub startup_recovered: usize,
    pub config_notice: Option<String>,
    #[cfg(test)]
    pub sweep_runs: u64,
}

pub enum PipelineCommand {
    SetPaused(bool, Sender<Result<bool, String>>),
    ReloadConfig(Arc<AppConfig>, Sender<Result<(), String>>),
    WipeSince(i64, Sender<Result<u64, String>>),
    WipeApp(String, Sender<Result<u64, String>>),
    WipeAll(Sender<Result<u64, String>>),
    SetPinned(i64, bool, Sender<Result<bool, String>>),
    DeleteEntry(i64, Sender<Result<bool, String>>),
    Search {
        query: String,
        filters: SearchFilters,
        limit: usize,
        offset: usize,
        reply: Sender<Result<Vec<EntrySummary>, String>>,
    },
    GetEntry {
        id: i64,
        reply: Sender<Result<Option<EntryDetail>, String>>,
    },
    GetStats {
        reply: Sender<Result<StorageStats, String>>,
    },
    Shutdown,
}

pub struct PipelineHandle {
    cmd_tx: Sender<PipelineCommand>,
    state: Arc<Mutex<PipelineSharedState>>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl PipelineHandle {
    pub fn start(
        backend: Box<dyn CaptureBackend>,
        db_path: PathBuf,
        hex_key_result: Result<String, String>,
        initial_config: Arc<AppConfig>,
        config_notice: Option<String>,
        self_pid: u32,
        sync_mode: SyncMode,
    ) -> Self {
        Self::start_with_self_app_id(
            backend,
            db_path,
            hex_key_result,
            initial_config,
            config_notice,
            self_pid,
            None,
            sync_mode,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_with_self_app_id(
        mut backend: Box<dyn CaptureBackend>,
        db_path: PathBuf,
        hex_key_result: Result<String, String>,
        initial_config: Arc<AppConfig>,
        config_notice: Option<String>,
        self_pid: u32,
        self_app_id: Option<String>,
        sync_mode: SyncMode,
    ) -> Self {
        let (event_tx, event_rx) = bounded::<CaptureEvent>(EVENT_CHANNEL_CAPACITY);
        let (cmd_tx, cmd_rx) = bounded::<PipelineCommand>(64);

        let (store, storage_error, startup_recovered) = match hex_key_result {
            Ok(ref key) => match EncryptedStore::open(&db_path, key, sync_mode) {
                Ok(store) => {
                    let recovered = store.recover_lingering_live_drafts().unwrap_or(0);
                    let policy = RetentionPolicy::from_config(&initial_config);
                    let _ = run_sweep(&store, policy, now_ms());
                    (Some(store), None, recovered)
                }
                Err(err) => (None, Some(err), 0),
            },
            Err(err) => (None, Some(err), 0),
        };

        let initial_paused = storage_error.is_some();
        let platform_status = match backend.start(event_tx) {
            Ok(st) => st,
            Err(err) => {
                let mut st = backend.status();
                st.notices.push(format!("Capture backend failed to start: {}", err));
                st
            }
        };

        let state = Arc::new(Mutex::new(PipelineSharedState {
            paused: initial_paused,
            platform_status,
            storage_error,
            startup_recovered,
            config_notice,
            #[cfg(test)]
            sweep_runs: 0,
        }));

        let worker_state = Arc::clone(&state);
        let join = thread::Builder::new()
            .name("draftkeep-pipeline".to_string())
            .spawn(move || {
                let mut gate = PrivacyGate::new(Arc::new(initial_config.privacy.clone()), self_pid)
                    .expect("validated initial privacy config must compile");
                if let Some(app_id) = self_app_id {
                    gate = gate.with_self_app_id(app_id);
                }
                gate.set_paused(initial_paused);

                let sessionizer = Sessionizer::new(
                    initial_config.idle_timeout_secs,
                    initial_config.shrink_min_chars,
                    initial_config.shrink_ratio_percent,
                );

                let mut worker = PipelineWorker {
                    gate,
                    sessionizer,
                    store,
                    config: initial_config,
                    state: worker_state,
                    allowed_contexts: std::collections::HashSet::new(),
                    last_verification: std::collections::HashMap::new(),
                };

                worker.run(event_rx, cmd_rx);
                backend.stop();
            })
            .expect("failed to spawn pipeline worker thread");

        Self {
            cmd_tx,
            state,
            join: Mutex::new(Some(join)),
        }
    }

    pub fn snapshot_state(&self) -> PipelineSharedState {
        self.state.lock().unwrap().clone()
    }

    pub fn set_platform_status(&self, status: PlatformStatus) {
        self.state.lock().unwrap().platform_status = status;
    }

    pub fn set_paused(&self, paused: bool) -> Result<bool, String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::SetPaused(paused, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn reload_config(&self, config: Arc<AppConfig>) -> Result<(), String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::ReloadConfig(config, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn wipe_recent(&self, minutes: u64) -> Result<u64, String> {
        let cutoff = now_ms().saturating_sub((minutes as i64).saturating_mul(60_000));
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::WipeSince(cutoff, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn wipe_app(&self, app_id: String) -> Result<u64, String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::WipeApp(app_id, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn wipe_all(&self) -> Result<u64, String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::WipeAll(tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> Result<bool, String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::SetPinned(id, pinned, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn delete_entry(&self, id: i64) -> Result<bool, String> {
        let (tx, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::DeleteEntry(id, tx))
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn search(
        &self,
        query: String,
        filters: SearchFilters,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<EntrySummary>, String> {
        let (reply, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::Search {
                query,
                filters,
                limit,
                offset,
                reply,
            })
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn get_entry(&self, id: i64) -> Result<Option<EntryDetail>, String> {
        let (reply, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::GetEntry { id, reply })
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn stats(&self) -> Result<StorageStats, String> {
        let (reply, rx) = bounded(1);
        self.cmd_tx
            .send(PipelineCommand::GetStats { reply })
            .map_err(|_| "Pipeline worker is stopped".to_string())?;
        rx.recv()
            .map_err(|_| "Pipeline worker dropped reply".to_string())?
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(PipelineCommand::Shutdown);
        let handle = self.join.lock().unwrap().take();
        if let Some(join) = handle {
            let _ = join.join();
        }
    }
}

impl Drop for PipelineHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct PipelineWorker {
    gate: PrivacyGate,
    sessionizer: Sessionizer,
    store: Option<EncryptedStore>,
    config: Arc<AppConfig>,
    state: Arc<Mutex<PipelineSharedState>>,
    allowed_contexts: std::collections::HashSet<String>,
    last_verification: std::collections::HashMap<String, crate::capture::FieldVerification>,
}

impl PipelineWorker {
    fn run(&mut self, event_rx: Receiver<CaptureEvent>, cmd_rx: Receiver<PipelineCommand>) {
        let idle_tick = tick(Duration::from_secs(IDLE_TICK_SECS));
        let sweep_tick = tick(Duration::from_secs(DEFAULT_SWEEP_INTERVAL_SECS));

        loop {
            select! {
                recv(cmd_rx) -> cmd => {
                    match cmd {
                        Ok(PipelineCommand::Shutdown) | Err(_) => break,
                        Ok(other) => {
                            if matches!(
                                other,
                                PipelineCommand::Search { .. }
                                    | PipelineCommand::GetEntry { .. }
                                    | PipelineCommand::GetStats { .. }
                            ) {
                                self.drain_pending_events(&event_rx, 256);
                            }
                            self.handle_command(other);
                        }
                    }
                }
                recv(event_rx) -> ev => {
                    match ev {
                        Ok(event) => self.handle_event(event),
                        Err(_) => {
                            // Capture backend disconnected; continue serving UI commands.
                        }
                    }
                }
                recv(idle_tick) -> _ => {
                    let actions = self.sessionizer.tick(now_ms());
                    self.apply_actions(actions);
                }
                recv(sweep_tick) -> _ => {
                    if let Some(ref store) = self.store {
                        let policy = RetentionPolicy::from_config(&self.config);
                        let _ = run_sweep(store, policy, now_ms());
                    }
                }
            }
        }
    }

    fn drain_pending_events(&mut self, event_rx: &Receiver<CaptureEvent>, max_items: usize) {
        for _ in 0..max_items {
            match event_rx.try_recv() {
                Ok(ev) => self.handle_event(ev),
                Err(_) => break,
            }
        }
    }

    fn handle_command(&mut self, cmd: PipelineCommand) {
        match cmd {
            PipelineCommand::SetPaused(paused, reply) => {
                if !paused && self.store.is_none() {
                    let msg = self
                        .state
                        .lock()
                        .unwrap()
                        .storage_error
                        .clone()
                        .unwrap_or_else(|| "Encrypted storage is unavailable".to_string());
                    let _ = reply.send(Err(msg));
                    return;
                }
                self.gate.set_paused(paused);
                self.state.lock().unwrap().paused = paused;
                let _ = reply.send(Ok(paused));
            }
            PipelineCommand::ReloadConfig(cfg, reply) => {
                let prev_policy = RetentionPolicy::from_config(&self.config);
                let next_policy = RetentionPolicy::from_config(&cfg);
                let res = self
                    .gate
                    .reload_config(Arc::new(cfg.privacy.clone()))
                    .map(|()| {
                        self.sessionizer.update_tuning(
                            cfg.idle_timeout_secs,
                            cfg.shrink_min_chars,
                            cfg.shrink_ratio_percent,
                        );
                        self.config = cfg;
                        self.allowed_contexts.clear();
                        if prev_policy != next_policy {
                            if let Some(ref store) = self.store {
                                let _ = run_sweep(store, next_policy, now_ms());
                                #[cfg(test)]
                                {
                                    self.state.lock().unwrap().sweep_runs += 1;
                                }
                            }
                        }
                    });
                let _ = reply.send(res);
            }
            PipelineCommand::WipeSince(cutoff_ms, reply) => {
                self.sessionizer.wipe_since(cutoff_ms);
                let res = match self.store {
                    Some(ref store) => store.wipe_since(cutoff_ms),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::WipeApp(app_id, reply) => {
                self.sessionizer.wipe_app(&app_id);
                let res = match self.store {
                    Some(ref store) => store.wipe_app(&app_id),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::WipeAll(reply) => {
                self.sessionizer.wipe_all();
                self.allowed_contexts.clear();
                let res = match self.store {
                    Some(ref store) => store.wipe_all(),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::SetPinned(id, pinned, reply) => {
                let res = match self.store {
                    Some(ref store) => store.set_pinned(id, pinned),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::DeleteEntry(id, reply) => {
                let res = match self.store {
                    Some(ref store) => store.delete_entry(id),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::Search {
                query,
                filters,
                limit,
                offset,
                reply,
            } => {
                let res = match self.store {
                    Some(ref store) => store.search(&query, &filters, limit, offset),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::GetEntry { id, reply } => {
                let res = match self.store {
                    Some(ref store) => store.get_entry(id),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::GetStats { reply } => {
                let res = match self.store {
                    Some(ref store) => store.stats(),
                    None => Err("Encrypted storage is unavailable".to_string()),
                };
                let _ = reply.send(res);
            }
            PipelineCommand::Shutdown => {}
        }
    }

    fn handle_event(&mut self, event: CaptureEvent) {
        match event {
            CaptureEvent::TextState {
                context,
                text,
                verification,
                is_sensitive,
                timestamp_ms,
            } => {
                let ctx_key = context.context_key();
                let decision = self.gate.evaluate(&context, verification, is_sensitive);
                if !decision.is_allowed() {
                    self.allowed_contexts.remove(&ctx_key);
                    self.last_verification.remove(&ctx_key);
                    return;
                }
                self.allowed_contexts.insert(ctx_key.clone());
                self.last_verification.insert(ctx_key, verification);
                let actions = self
                    .sessionizer
                    .on_text_state(context, text, verification, timestamp_ms);
                self.apply_actions(actions);
            }
            CaptureEvent::KeyStroke {
                context,
                ch,
                key,
                verification,
                is_sensitive,
                timestamp_ms,
            } => {
                let ctx_key = context.context_key();
                let decision = self.gate.evaluate(&context, verification, is_sensitive);
                if !decision.is_allowed() {
                    return;
                }
                // If accessibility already provides authoritative snapshots for this context,
                // only process boundary keys (Enter/Submit/Tab), not duplicate character writes.
                let apply_char = !matches!(
                    self.last_verification.get(&ctx_key),
                    Some(crate::capture::FieldVerification::VerifiedNonPassword)
                );
                let actions = self.sessionizer.on_keystroke(
                    context,
                    ch,
                    key,
                    verification,
                    timestamp_ms,
                    apply_char,
                );
                self.apply_actions(actions);
            }
            CaptureEvent::FocusChanged { from, to, .. } => {
                let departing_allowed = from
                    .as_ref()
                    .map(|c| self.allowed_contexts.contains(&c.context_key()))
                    .unwrap_or(true);
                if departing_allowed {
                    let actions = self.sessionizer.on_focus_changed(from.as_ref(), &to);
                    self.apply_actions(actions);
                }
            }
            CaptureEvent::BoundarySignal {
                context, reason, ..
            } => {
                if self.allowed_contexts.contains(&context.context_key()) {
                    let actions = self.sessionizer.on_boundary_signal(&context, reason);
                    self.apply_actions(actions);
                }
            }
            CaptureEvent::PlatformStatusChanged(status) => {
                self.state.lock().unwrap().platform_status = status;
            }
        }
    }

    fn apply_actions(&mut self, actions: Vec<SessionAction>) {
        let Some(ref store) = self.store else {
            return;
        };
        for action in actions {
            match action {
                SessionAction::UpsertLive(draft) => {
                    let _ = store.upsert_live(&draft);
                }
                SessionAction::FreezeSnapshot { draft, reason } => {
                    let _ = store.insert_snapshot(&draft, reason);
                }
                SessionAction::ClearLive { context_key } => {
                    let _ = store.clear_live(&context_key);
                }
            }
        }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn is_context_sensitive(_ctx: &FocusContext) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{BoundaryReason, CaptureMode, FieldVerification, SpecialKey};
    use crate::config::RulePattern;
    use crate::storage::test_hex_key;

    struct MockBackend {
        tx: Option<Sender<CaptureEvent>>,
    }

    impl CaptureBackend for MockBackend {
        fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
            self.tx = Some(tx);
            Ok(PlatformStatus {
                platform: "mock".to_string(),
                session: "test".to_string(),
                mode: CaptureMode::HybridFull,
                permissions: Vec::new(),
                notices: Vec::new(),
            })
        }
        fn stop(&mut self) {
            self.tx = None;
        }
        fn status(&self) -> PlatformStatus {
            PlatformStatus::default()
        }
    }

    fn temp_db(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("draftkeep-pipe-{}-{}-{}", label, std::process::id(), nanos))
            .join("draftkeep.db")
    }

    fn ctx(app: &str, title: &str, pid: u32) -> FocusContext {
        FocusContext {
            app_id: app.to_string(),
            process_name: format!("{}.exe", app),
            window_title: title.to_string(),
            window_handle_id: pid as u64,
            element_id: Some("field".to_string()),
            process_id: Some(pid),
        }
    }

    #[test]
    fn end_to_end_pipeline_filters_persists_freezes_and_wipes() {
        let db = temp_db("e2e");
        let (tx_share, rx_share) = bounded(1);
        struct SharedMock(Sender<Sender<CaptureEvent>>);
        impl CaptureBackend for SharedMock {
            fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
                let _ = self.0.send(tx);
                Ok(PlatformStatus {
                    platform: "mock".to_string(),
                    session: "test".to_string(),
                    mode: CaptureMode::HybridFull,
                    permissions: Vec::new(),
                    notices: Vec::new(),
                })
            }
            fn stop(&mut self) {}
            fn status(&self) -> PlatformStatus {
                PlatformStatus::default()
            }
        }

        let handle = PipelineHandle::start(
            Box::new(SharedMock(tx_share)),
            db.clone(),
            Ok(test_hex_key()),
            Arc::new(AppConfig::default()),
            None,
            9999,
            SyncMode::Normal,
        );
        let tx = rx_share.recv().unwrap();

        let chat = ctx("telegram", "Team", 10);
        let pw = ctx("chrome", "Login", 11);
        let canvas = ctx("figma", "Design", 12);

        // Verified allowed text
        tx.send(CaptureEvent::TextState {
            context: chat.clone(),
            text: "Hello before send".to_string(),
            verification: FieldVerification::VerifiedNonPassword,
            is_sensitive: false,
            timestamp_ms: now_ms(),
        })
        .unwrap();
        // Password dropped
        tx.send(CaptureEvent::TextState {
            context: pw,
            text: "super-secret-password".to_string(),
            verification: FieldVerification::VerifiedPassword,
            is_sensitive: true,
            timestamp_ms: now_ms(),
        })
        .unwrap();
        // Unverified fallback dropped under tiered defaults
        tx.send(CaptureEvent::KeyStroke {
            context: canvas.clone(),
            ch: Some('Z'),
            key: SpecialKey::None,
            verification: FieldVerification::Unverified,
            is_sensitive: false,
            timestamp_ms: now_ms(),
        })
        .unwrap();
        // Send boundary freezes snapshot before clear
        tx.send(CaptureEvent::KeyStroke {
            context: chat.clone(),
            ch: None,
            key: SpecialKey::Enter,
            verification: FieldVerification::VerifiedNonPassword,
            is_sensitive: false,
            timestamp_ms: now_ms(),
        })
        .unwrap();

        // Synchronize via query command
        let all = handle
            .search("".to_string(), SearchFilters::default(), 20, 0)
            .unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].preview, "Hello before send");
        assert_eq!(
            all[0].boundary_reason.as_deref(),
            Some(BoundaryReason::Submit.as_storage_str())
        );
        assert!(!all[0].is_live);

        // Pause drops further input
        assert!(handle.set_paused(true).unwrap());
        tx.send(CaptureEvent::TextState {
            context: chat.clone(),
            text: "while paused".to_string(),
            verification: FieldVerification::VerifiedNonPassword,
            is_sensitive: false,
            timestamp_ms: now_ms(),
        })
        .unwrap();
        assert_eq!(
            handle
                .search("paused".to_string(), SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );

        // Resume and allowlist fallback app
        assert!(!handle.set_paused(false).unwrap());
        let mut cfg = AppConfig::default();
        cfg.privacy
            .fallback_allowlist
            .push(RulePattern::process("figma.exe"));
        handle.reload_config(Arc::new(cfg)).unwrap();

        tx.send(CaptureEvent::KeyStroke {
            context: canvas,
            ch: Some('X'),
            key: SpecialKey::None,
            verification: FieldVerification::Unverified,
            is_sensitive: false,
            timestamp_ms: now_ms(),
        })
        .unwrap();
        assert_eq!(
            handle
                .search("X".to_string(), SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            1
        );

        // Wipe recent removes entries and clears live buffers
        assert!(handle.wipe_recent(5).unwrap() >= 2);
        assert_eq!(handle.stats().unwrap().total_entries, 0);

        drop(handle);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn unavailable_keychain_starts_paused_and_refuses_resume() {
        let db = temp_db("nokey");
        let handle = PipelineHandle::start(
            Box::new(MockBackend { tx: None }),
            db.clone(),
            Err("keychain locked".to_string()),
            Arc::new(AppConfig::default()),
            None,
            9999,
            SyncMode::Normal,
        );
        let st = handle.snapshot_state();
        assert!(st.paused);
        assert!(st.storage_error.is_some());
        assert!(handle.set_paused(false).is_err());
        drop(handle);
    }

    #[test]
    fn reload_config_sweeps_only_when_retention_policy_changes() {
        let db = temp_db("reload-retention");
        let (tx_share, rx_share) = bounded(1);
        struct SharedMock(Sender<Sender<CaptureEvent>>);
        impl CaptureBackend for SharedMock {
            fn start(&mut self, tx: Sender<CaptureEvent>) -> Result<PlatformStatus, String> {
                let _ = self.0.send(tx);
                Ok(PlatformStatus {
                    platform: "mock".to_string(),
                    session: "test".to_string(),
                    mode: CaptureMode::HybridFull,
                    permissions: Vec::new(),
                    notices: Vec::new(),
                })
            }
            fn stop(&mut self) {}
            fn status(&self) -> PlatformStatus {
                PlatformStatus::default()
            }
        }

        let mut cfg = AppConfig::default();
        cfg.retention_days = 0;
        cfg.max_entries_per_app = 0;

        let handle = PipelineHandle::start(
            Box::new(SharedMock(tx_share)),
            db.clone(),
            Ok(test_hex_key()),
            Arc::new(cfg.clone()),
            None,
            9999,
            SyncMode::Normal,
        );
        let tx = rx_share.recv().unwrap();

        let ms_per_day = 24 * 60 * 60 * 1000i64;
        let now = now_ms();
        let insert_snap = |pid: u32, text: &str, ts: i64| {
            let c = ctx("notes", "Notes", pid);
            tx.send(CaptureEvent::TextState {
                context: c.clone(),
                text: text.to_string(),
                verification: FieldVerification::VerifiedNonPassword,
                is_sensitive: false,
                timestamp_ms: ts,
            })
            .unwrap();
            tx.send(CaptureEvent::BoundarySignal {
                context: c,
                reason: BoundaryReason::Submit,
                timestamp_ms: ts,
            })
            .unwrap();
        };

        insert_snap(1, "old_entry_one", now - 10 * ms_per_day);
        for i in 1..=5u32 {
            insert_snap(
                10 + i,
                &format!("fresh_entry_{}", i),
                now - (6 - i as i64) * 60_000,
            );
        }
        assert_eq!(handle.stats().unwrap().total_entries, 6);

        // Unrelated config change (theme) must not trigger a retention sweep.
        let sweeps_before = handle.snapshot_state().sweep_runs;
        cfg.theme = crate::config::ThemeMode::Dark;
        handle.reload_config(Arc::new(cfg.clone())).unwrap();
        assert_eq!(handle.snapshot_state().sweep_runs, sweeps_before);
        assert_eq!(handle.stats().unwrap().total_entries, 6);

        // Lowering max_entries_per_app runs sweep immediately.
        cfg.max_entries_per_app = 4;
        handle.reload_config(Arc::new(cfg.clone())).unwrap();
        assert_eq!(handle.snapshot_state().sweep_runs, sweeps_before + 1);
        assert_eq!(handle.stats().unwrap().total_entries, 4);
        assert_eq!(
            handle
                .search("old_entry_one".to_string(), SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            handle
                .search("fresh_entry_1".to_string(), SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );

        // Switching retention_days from 0 to 7 immediately expires 10-day-old snapshots.
        insert_snap(99, "old_entry_two", now - 10 * ms_per_day);
        assert_eq!(handle.stats().unwrap().total_entries, 5);
        cfg.retention_days = 7;
        handle.reload_config(Arc::new(cfg)).unwrap();
        assert_eq!(handle.snapshot_state().sweep_runs, sweeps_before + 2);
        assert_eq!(handle.stats().unwrap().total_entries, 4);
        assert_eq!(
            handle
                .search("old_entry_two".to_string(), SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );

        drop(handle);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }
}
