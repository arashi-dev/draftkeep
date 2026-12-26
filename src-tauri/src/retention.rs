use crate::storage::EncryptedStore;

pub const DEFAULT_SWEEP_INTERVAL_SECS: u64 = 15 * 60;
const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;
const BYTES_PER_MB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub retention_days: u32,
    pub max_db_size_mb: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SweepReport {
    pub expired_deleted: u64,
    pub cap_deleted: u64,
}

/// Runs retention expiry and storage-cap pruning on unpinned non-live entries.
pub fn run_sweep(
    store: &EncryptedStore,
    policy: RetentionPolicy,
    now_ms: i64,
) -> Result<SweepReport, String> {
    let cutoff_ms = now_ms.saturating_sub((policy.retention_days as i64).saturating_mul(MS_PER_DAY));
    let expired_deleted = store.prune_expired(cutoff_ms)?;
    let max_bytes = policy.max_db_size_mb.saturating_mul(BYTES_PER_MB);
    let cap_deleted = store.prune_to_size_cap(max_bytes)?;
    Ok(SweepReport {
        expired_deleted,
        cap_deleted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{BoundaryReason, FieldVerification};
    use crate::sessionizer::DraftPayload;
    use crate::storage::{test_hex_key, SearchFilters, SyncMode};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_db(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("typing-mirror-ret-{}-{}-{}", label, std::process::id(), nanos))
            .join("mirror.db")
    }

    fn snap(ctx: &str, content: &str, ts: i64) -> DraftPayload {
        DraftPayload {
            context_key: ctx.to_string(),
            app_id: "notes".to_string(),
            process_name: "notes.exe".to_string(),
            window_title: "Notes".to_string(),
            content: content.to_string(),
            verification: FieldVerification::VerifiedNonPassword,
            created_at_ms: ts,
            updated_at_ms: ts,
        }
    }

    #[test]
    fn expiry_sweep_spares_pinned_and_live_entries() {
        let path = temp_db("expiry");
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Normal).unwrap();

        let now = 20 * MS_PER_DAY;
        let old = now - (15 * MS_PER_DAY);
        let fresh = now - (2 * MS_PER_DAY);

        // Old unpinned snapshot -> should be deleted
        store
            .insert_snapshot(&snap("ctx1", "old unpinned", old), BoundaryReason::Submit)
            .unwrap();
        // Old pinned snapshot -> should survive
        let pinned_id = store
            .insert_snapshot(&snap("ctx2", "old pinned", old), BoundaryReason::Submit)
            .unwrap();
        store.set_pinned(pinned_id, true).unwrap();
        // Old active live draft -> should survive
        store.upsert_live(&snap("ctx3", "old live", old)).unwrap();
        // Fresh snapshot -> should survive
        store
            .insert_snapshot(&snap("ctx4", "fresh snap", fresh), BoundaryReason::Submit)
            .unwrap();

        let report = run_sweep(
            &store,
            RetentionPolicy {
                retention_days: 14,
                max_db_size_mb: 250,
            },
            now,
        )
        .unwrap();
        assert_eq!(report.expired_deleted, 1);
        assert_eq!(report.cap_deleted, 0);

        let remaining = store
            .search("", &SearchFilters::default(), 50, 0)
            .unwrap();
        assert_eq!(remaining.len(), 3);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn size_cap_prunes_oldest_unpinned_entries() {
        let path = temp_db("cap");
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Normal).unwrap();

        // Populate enough entries to exceed a tiny byte cap directly via prune_to_size_cap
        let big = "x".repeat(4000);
        for i in 0..80i64 {
            store
                .insert_snapshot(
                    &snap(&format!("ctx-{}", i), &big, 1000 + i),
                    BoundaryReason::Submit,
                )
                .unwrap();
        }
        let initial_size = store.db_size_bytes().unwrap();
        assert!(initial_size > 200_000, "expected DB > 200KB, got {}", initial_size);

        let deleted = store.prune_to_size_cap(initial_size / 2).unwrap();
        assert!(deleted > 0, "expected oldest entries to be pruned under size cap");

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
