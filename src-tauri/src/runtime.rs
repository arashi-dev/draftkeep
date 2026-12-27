use crate::capture::android::{AndroidEventSink, ANDROID_APP_ID};
use crate::capture::{CaptureBackend, FocusContext, PlatformStatus};
use crate::config::AppConfig;
use crate::pipeline::PipelineHandle;
use crate::privacy::PrivacyGate;
use crate::storage::{EntryDetail, EntrySummary, SearchFilters, StorageStats, SyncMode};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatus {
    pub paused: bool,
    pub platform_status: PlatformStatus,
    pub storage_error: Option<String>,
    pub config_notice: Option<String>,
    pub startup_recovered: usize,
    pub stats: Option<StorageStats>,
}

pub struct CoreRuntime {
    pub pipeline: PipelineHandle,
    pub config: Mutex<Arc<AppConfig>>,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
    pub self_app_id: Option<String>,
    pub android_sink: Option<AndroidEventSink>,
    pub pending_shared_text: Mutex<Option<String>>,
}

static CORE_RUNTIME: OnceLock<Arc<CoreRuntime>> = OnceLock::new();

impl CoreRuntime {
    /// Returns the existing process-singleton runtime if initialized.
    pub fn get() -> Option<Arc<CoreRuntime>> {
        CORE_RUNTIME.get().cloned()
    }

    /// Initializes the process-singleton runtime once; subsequent calls return the existing instance.
    pub fn init_or_get(
        config_dir: PathBuf,
        data_dir: PathBuf,
        hex_key_result: Result<String, String>,
        backend: Box<dyn CaptureBackend>,
        self_app_id: Option<String>,
        android_sink: Option<AndroidEventSink>,
    ) -> Arc<CoreRuntime> {
        CORE_RUNTIME
            .get_or_init(|| {
                let config_path = config_dir.join("config.json");
                let db_path = data_dir.join("draftkeep.db");
                let loaded = AppConfig::load_or_default(&config_path);
                let initial_cfg = Arc::new(loaded.config);

                let pipeline = PipelineHandle::start_with_self_app_id(
                    backend,
                    db_path.clone(),
                    hex_key_result,
                    Arc::clone(&initial_cfg),
                    loaded.notice,
                    std::process::id(),
                    self_app_id.clone(),
                    // Benchmark verified 0.61 ms/char with FULL durability on host Windows machine.
                    SyncMode::Full,
                );

                Arc::new(CoreRuntime {
                    pipeline,
                    config: Mutex::new(initial_cfg),
                    config_path,
                    db_path,
                    self_app_id,
                    android_sink,
                    pending_shared_text: Mutex::new(None),
                })
            })
            .clone()
    }

    pub fn build_status(&self, hotkey_notice: Option<String>) -> AppStatus {
        let shared = self.pipeline.snapshot_state();
        let stats = if shared.storage_error.is_none() {
            self.pipeline.stats().ok()
        } else {
            None
        };
        let mut platform_status = shared.platform_status;
        if let Some(hk_note) = hotkey_notice {
            platform_status.notices.push(hk_note);
        }
        AppStatus {
            paused: shared.paused,
            platform_status,
            storage_error: shared.storage_error,
            config_notice: shared.config_notice,
            startup_recovered: shared.startup_recovered,
            stats,
        }
    }

    pub fn current_config(&self) -> Arc<AppConfig> {
        self.config.lock().unwrap().clone()
    }

    pub fn is_paused(&self) -> bool {
        self.pipeline.snapshot_state().paused
    }

    pub fn set_paused(&self, paused: bool) -> Result<bool, String> {
        self.pipeline.set_paused(paused)
    }

    pub fn save_and_reload_config(&self, config: AppConfig) -> Result<Arc<AppConfig>, String> {
        config.save_atomic(&self.config_path)?;
        let arc_cfg = Arc::new(config);
        self.pipeline.reload_config(Arc::clone(&arc_cfg))?;
        *self.config.lock().unwrap() = Arc::clone(&arc_cfg);
        Ok(arc_cfg)
    }

    pub fn search_entries(
        &self,
        query: String,
        filters: SearchFilters,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<EntrySummary>, String> {
        self.pipeline.search(query, filters, limit, offset)
    }

    pub fn get_entry(&self, id: i64) -> Result<Option<EntryDetail>, String> {
        self.pipeline.get_entry(id)
    }

    pub fn set_entry_pinned(&self, id: i64, pinned: bool) -> Result<bool, String> {
        self.pipeline.set_pinned(id, pinned)
    }

    pub fn delete_entry(&self, id: i64) -> Result<bool, String> {
        self.pipeline.delete_entry(id)
    }

    pub fn wipe_recent(&self, minutes: u64) -> Result<u64, String> {
        self.pipeline.wipe_recent(minutes.max(1))
    }

    pub fn wipe_app(&self, app_id: String) -> Result<u64, String> {
        self.pipeline.wipe_app(app_id)
    }

    pub fn wipe_all(&self) -> Result<u64, String> {
        self.pipeline.wipe_all()
    }

    pub fn set_pending_shared_text(&self, text: String) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            *self.pending_shared_text.lock().unwrap() = Some(text);
        }
    }

    pub fn take_pending_shared_text(&self) -> Option<String> {
        self.pending_shared_text.lock().unwrap().take()
    }

    /// Evaluates whether the Android contextual floating pill may appear for the given package.
    pub fn is_pill_enabled_for_app(&self, app_id: &str, window_title: &str) -> bool {
        if self.is_paused() {
            return false;
        }
        let cfg = self.current_config();
        if !cfg.android_floating_pill_enabled {
            return false;
        }
        if app_id.trim().is_empty() || app_id.eq_ignore_ascii_case(ANDROID_APP_ID) {
            return false;
        }

        let ctx = FocusContext {
            app_id: app_id.to_string(),
            process_name: app_id.to_string(),
            window_title: window_title.to_string(),
            window_handle_id: 0,
            element_id: None,
            process_id: None,
        };

        for rule in &cfg.android_pill_excluded_apps {
            if let Ok(matcher) = rule.compile() {
                let matched = match rule.field {
                    crate::config::MatchField::AppId => matcher.is_match(&ctx.app_id),
                    crate::config::MatchField::ProcessName => matcher.is_match(&ctx.process_name),
                    crate::config::MatchField::WindowTitle => matcher.is_match(&ctx.window_title),
                    crate::config::MatchField::Any => {
                        matcher.is_match(&ctx.app_id)
                            || matcher.is_match(&ctx.process_name)
                            || matcher.is_match(&ctx.window_title)
                    }
                };
                if matched {
                    return false;
                }
            }
        }

        let self_app = self
            .self_app_id
            .clone()
            .unwrap_or_else(|| ANDROID_APP_ID.to_string());
        let gate = match PrivacyGate::new(Arc::new(cfg.privacy.clone()), std::process::id()) {
            Ok(g) => g.with_self_app_id(self_app),
            Err(_) => return false,
        };
        !gate.is_context_blocked(&ctx)
    }
}
