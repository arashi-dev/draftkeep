use crate::capture::BoundaryReason;
use crate::sessionizer::DraftPayload;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilters {
    pub app_id: Option<String>,
    pub pinned_only: bool,
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
}

impl Default for SearchFilters {
    fn default() -> Self {
        Self {
            app_id: None,
            pinned_only: false,
            since_ms: None,
            until_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntrySummary {
    pub id: i64,
    pub app_id: String,
    pub process_name: String,
    pub window_title: String,
    pub preview: String,
    pub char_count: usize,
    pub verification: String,
    pub is_live: bool,
    pub boundary_reason: Option<String>,
    pub is_pinned: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryDetail {
    pub id: i64,
    pub context_key: String,
    pub app_id: String,
    pub process_name: String,
    pub window_title: String,
    pub content: String,
    pub verification: String,
    pub is_live: bool,
    pub boundary_reason: Option<String>,
    pub is_pinned: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageStats {
    pub total_entries: u64,
    pub live_entries: u64,
    pub pinned_entries: u64,
    pub db_size_bytes: u64,
    pub cipher_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Normal,
    Full,
}

pub struct EncryptedStore {
    conn: Connection,
    db_path: PathBuf,
    cipher_version: String,
}

impl EncryptedStore {
    pub fn open(db_path: &Path, hex_key: &str, sync_mode: SyncMode) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create storage directory: {}", e))?;
        }

        let conn = Connection::open(db_path)
            .map_err(|e| format!("Failed to open encrypted SQLite database: {}", e))?;

        let cipher_version = Self::configure_connection(&conn, hex_key, sync_mode)?;

        let store = Self {
            conn,
            db_path: db_path.to_path_buf(),
            cipher_version,
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_readonly(db_path: &Path, hex_key: &str) -> Result<Self, String> {
        let conn = Connection::open_with_flags(
            db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .map_err(|e| format!("Failed to open read-only encrypted DB: {}", e))?;

        let cipher_version = Self::configure_key_only(&conn, hex_key)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("Failed to set busy_timeout: {}", e))?;
        Ok(Self {
            conn,
            db_path: db_path.to_path_buf(),
            cipher_version,
        })
    }

    fn configure_key_only(conn: &Connection, hex_key: &str) -> Result<String, String> {
        if !hex_key.bytes().all(|b| b.is_ascii_hexdigit()) || hex_key.len() != 64 {
            return Err("Database key must be 64 hexadecimal characters".to_string());
        }

        // Apply cipher and key FIRST before running any SQL statement — querying even a
        // scalar function like sqlite3mc_version() before keying makes SQLite read the
        // encrypted header and fail with "file is not a database" on reopen.
        conn.execute_batch(&format!(
            "PRAGMA cipher = 'chacha20';\nPRAGMA key = \"x'{}'\";",
            hex_key
        ))
        .map_err(|e| format!("Failed to apply database encryption key: {}", e))?;

        // Verify SQLite3 Multiple Ciphers is actually linked and active.
        let cipher_version: String = conn
            .query_row("SELECT sqlite3mc_version();", [], |row| row.get(0))
            .map_err(|e| format!("sqlite3mc extension not active: {}", e))?;

        // Probe sqlite_master to fail fast on wrong key / corrupted header.
        let _: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master;", [], |row| row.get(0))
            .map_err(|e| format!("Failed to decrypt database (wrong key or corrupt DB): {}", e))?;

        Ok(cipher_version)
    }

    fn configure_connection(
        conn: &Connection,
        hex_key: &str,
        sync_mode: SyncMode,
    ) -> Result<String, String> {
        let cipher_version = Self::configure_key_only(conn, hex_key)?;
        let sync_sql = match sync_mode {
            SyncMode::Normal => "NORMAL",
            SyncMode::Full => "FULL",
        };
        conn.execute_batch(&format!(
            "PRAGMA journal_mode = WAL;\n\
             PRAGMA synchronous = {};\n\
             PRAGMA secure_delete = ON;\n\
             PRAGMA temp_store = MEMORY;\n\
             PRAGMA busy_timeout = 5000;",
            sync_sql
        ))
        .map_err(|e| format!("Failed to configure SQLite PRAGMAs: {}", e))?;

        Ok(cipher_version)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS entries (
                    id              INTEGER PRIMARY KEY AUTOINCREMENT,
                    context_key     TEXT NOT NULL,
                    app_id          TEXT NOT NULL,
                    process_name    TEXT NOT NULL,
                    window_title    TEXT NOT NULL,
                    content         TEXT NOT NULL,
                    verification    TEXT NOT NULL,
                    is_live         INTEGER NOT NULL DEFAULT 0,
                    boundary_reason TEXT,
                    is_pinned       INTEGER NOT NULL DEFAULT 0,
                    created_at_ms   INTEGER NOT NULL,
                    updated_at_ms   INTEGER NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_entries_updated
                    ON entries(updated_at_ms DESC);
                CREATE INDEX IF NOT EXISTS idx_entries_app_updated
                    ON entries(app_id, updated_at_ms DESC, id DESC)
                    WHERE is_pinned = 0 AND is_live = 0;
                CREATE UNIQUE INDEX IF NOT EXISTS idx_entries_live_ctx
                    ON entries(context_key) WHERE is_live = 1;

                CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(
                    content,
                    app_id,
                    window_title,
                    content='entries',
                    content_rowid='id',
                    tokenize='unicode61'
                );

                CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON entries BEGIN
                    INSERT INTO entries_fts(rowid, content, app_id, window_title)
                    VALUES (new.id, new.content, new.app_id, new.window_title);
                END;

                CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON entries BEGIN
                    INSERT INTO entries_fts(entries_fts, rowid, content, app_id, window_title)
                    VALUES ('delete', old.id, old.content, old.app_id, old.window_title);
                END;

                CREATE TRIGGER IF NOT EXISTS entries_au AFTER UPDATE OF content, app_id, window_title ON entries BEGIN
                    INSERT INTO entries_fts(entries_fts, rowid, content, app_id, window_title)
                    VALUES ('delete', old.id, old.content, old.app_id, old.window_title);
                    INSERT INTO entries_fts(rowid, content, app_id, window_title)
                    VALUES (new.id, new.content, new.app_id, new.window_title);
                END;",
            )
            .map_err(|e| format!("Failed to initialize database schema: {}", e))?;
        Ok(())
    }

    pub fn cipher_version(&self) -> &str {
        &self.cipher_version
    }

    /// Promotes any lingering live rows from a previous crash into recoverable snapshots.
    pub fn recover_lingering_live_drafts(&self) -> Result<usize, String> {
        let count = self
            .conn
            .execute(
                "UPDATE entries
                 SET is_live = 0,
                     boundary_reason = ?1
                 WHERE is_live = 1",
                params![BoundaryReason::RecoveredOnStartup.as_storage_str()],
            )
            .map_err(|e| format!("Failed to recover live drafts on startup: {}", e))?;
        Ok(count)
    }

    pub fn upsert_live(&self, draft: &DraftPayload) -> Result<(), String> {
        let existing_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM entries WHERE context_key = ?1 AND is_live = 1",
                params![draft.context_key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("Failed to query live draft: {}", e))?;

        if let Some(id) = existing_id {
            self.conn
                .execute(
                    "UPDATE entries
                     SET app_id = ?1,
                         process_name = ?2,
                         window_title = ?3,
                         content = ?4,
                         verification = ?5,
                         updated_at_ms = ?6
                     WHERE id = ?7",
                    params![
                        draft.app_id,
                        draft.process_name,
                        draft.window_title,
                        draft.content,
                        draft.verification.as_storage_str(),
                        draft.updated_at_ms,
                        id
                    ],
                )
                .map_err(|e| format!("Failed to update live draft: {}", e))?;
        } else {
            self.conn
                .execute(
                    "INSERT INTO entries (
                        context_key, app_id, process_name, window_title,
                        content, verification, is_live, boundary_reason,
                        is_pinned, created_at_ms, updated_at_ms
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, 0, ?7, ?8)",
                    params![
                        draft.context_key,
                        draft.app_id,
                        draft.process_name,
                        draft.window_title,
                        draft.content,
                        draft.verification.as_storage_str(),
                        draft.created_at_ms,
                        draft.updated_at_ms
                    ],
                )
                .map_err(|e| format!("Failed to insert live draft: {}", e))?;
        }
        Ok(())
    }

    pub fn insert_snapshot(
        &self,
        draft: &DraftPayload,
        reason: BoundaryReason,
    ) -> Result<i64, String> {
        self.conn
            .execute(
                "INSERT INTO entries (
                    context_key, app_id, process_name, window_title,
                    content, verification, is_live, boundary_reason,
                    is_pinned, created_at_ms, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, 0, ?8, ?9)",
                params![
                    draft.context_key,
                    draft.app_id,
                    draft.process_name,
                    draft.window_title,
                    draft.content,
                    draft.verification.as_storage_str(),
                    reason.as_storage_str(),
                    draft.created_at_ms,
                    draft.updated_at_ms
                ],
            )
            .map_err(|e| format!("Failed to insert snapshot: {}", e))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn clear_live(&self, context_key: &str) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM entries WHERE context_key = ?1 AND is_live = 1",
                params![context_key],
            )
            .map_err(|e| format!("Failed to clear live draft: {}", e))?;
        Ok(())
    }

    pub fn search(
        &self,
        query: &str,
        filters: &SearchFilters,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<EntrySummary>, String> {
        let trimmed = query.trim();
        let mut results = Vec::new();
        let limit_i64 = limit.clamp(1, 500) as i64;
        let offset_i64 = offset as i64;

        if trimmed.is_empty() {
            let mut sql = String::from(
                "SELECT id, app_id, process_name, window_title, content,
                        verification, is_live, boundary_reason, is_pinned,
                        created_at_ms, updated_at_ms
                 FROM entries
                 WHERE 1 = 1",
            );
            let mut values: Vec<rusqlite::types::Value> = Vec::new();
            append_filter_clauses(&mut sql, &mut values, filters, "");
            sql.push_str(" ORDER BY is_pinned DESC, updated_at_ms DESC LIMIT ? OFFSET ?");
            values.push(limit_i64.into());
            values.push(offset_i64.into());

            let mut stmt = self
                .conn
                .prepare(&sql)
                .map_err(|e| format!("Failed to prepare search query: {}", e))?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(values), map_summary_row)
                .map_err(|e| format!("Failed to execute search query: {}", e))?;
            for row in rows {
                results.push(row.map_err(|e| format!("Failed to read row: {}", e))?);
            }
        } else {
            let fts_query = build_fts_query(trimmed);
            let mut sql = String::from(
                "SELECT e.id, e.app_id, e.process_name, e.window_title, e.content,
                        e.verification, e.is_live, e.boundary_reason, e.is_pinned,
                        e.created_at_ms, e.updated_at_ms
                 FROM entries_fts f
                 JOIN entries e ON e.id = f.rowid
                 WHERE entries_fts MATCH ?",
            );
            let mut values: Vec<rusqlite::types::Value> = vec![fts_query.into()];
            append_filter_clauses(&mut sql, &mut values, filters, "e.");
            sql.push_str(" ORDER BY e.is_pinned DESC, e.updated_at_ms DESC LIMIT ? OFFSET ?");
            values.push(limit_i64.into());
            values.push(offset_i64.into());

            let mut stmt = self
                .conn
                .prepare(&sql)
                .map_err(|e| format!("Failed to prepare FTS search query: {}", e))?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(values), map_summary_row)
                .map_err(|e| format!("Failed to execute FTS search query: {}", e))?;
            for row in rows {
                results.push(row.map_err(|e| format!("Failed to read FTS row: {}", e))?);
            }
        }

        Ok(results)
    }

    pub fn get_entry(&self, id: i64) -> Result<Option<EntryDetail>, String> {
        self.conn
            .query_row(
                "SELECT id, context_key, app_id, process_name, window_title, content,
                        verification, is_live, boundary_reason, is_pinned,
                        created_at_ms, updated_at_ms
                 FROM entries
                 WHERE id = ?1",
                params![id],
                |row| {
                    Ok(EntryDetail {
                        id: row.get(0)?,
                        context_key: row.get(1)?,
                        app_id: row.get(2)?,
                        process_name: row.get(3)?,
                        window_title: row.get(4)?,
                        content: row.get(5)?,
                        verification: row.get(6)?,
                        is_live: row.get::<_, i64>(7)? != 0,
                        boundary_reason: row.get(8)?,
                        is_pinned: row.get::<_, i64>(9)? != 0,
                        created_at_ms: row.get(10)?,
                        updated_at_ms: row.get(11)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("Failed to fetch entry {}: {}", id, e))
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> Result<bool, String> {
        let updated = self
            .conn
            .execute(
                "UPDATE entries SET is_pinned = ?1 WHERE id = ?2",
                params![if pinned { 1 } else { 0 }, id],
            )
            .map_err(|e| format!("Failed to update pin state: {}", e))?;
        Ok(updated > 0)
    }

    pub fn delete_entry(&self, id: i64) -> Result<bool, String> {
        let deleted = self
            .conn
            .execute("DELETE FROM entries WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete entry {}: {}", id, e))?;
        Ok(deleted > 0)
    }

    pub fn wipe_since(&self, cutoff_ms: i64) -> Result<u64, String> {
        let deleted = self
            .conn
            .execute(
                "DELETE FROM entries WHERE updated_at_ms >= ?1",
                params![cutoff_ms],
            )
            .map_err(|e| format!("Failed to wipe recent entries: {}", e))?;
        self.checkpoint_truncate()?;
        Ok(deleted as u64)
    }

    pub fn wipe_app(&self, app_id: &str) -> Result<u64, String> {
        let deleted = self
            .conn
            .execute("DELETE FROM entries WHERE app_id = ?1", params![app_id])
            .map_err(|e| format!("Failed to wipe entries for app '{}': {}", app_id, e))?;
        if deleted > 0 {
            self.checkpoint_truncate()?;
        }
        Ok(deleted as u64)
    }

    pub fn wipe_all(&self) -> Result<u64, String> {
        let deleted = self
            .conn
            .execute("DELETE FROM entries", [])
            .map_err(|e| format!("Failed to wipe all entries: {}", e))?;
        self.conn
            .execute_batch(
                "INSERT INTO entries_fts(entries_fts) VALUES('rebuild');\n\
                 VACUUM;",
            )
            .map_err(|e| format!("Failed to rebuild FTS and vacuum after wipe: {}", e))?;
        self.checkpoint_truncate()?;
        Ok(deleted as u64)
    }

    pub fn prune_expired(&self, cutoff_ms: i64) -> Result<u64, String> {
        let deleted = self
            .conn
            .execute(
                "DELETE FROM entries
                 WHERE is_pinned = 0 AND is_live = 0 AND updated_at_ms < ?1",
                params![cutoff_ms],
            )
            .map_err(|e| format!("Failed to prune expired entries: {}", e))?;
        if deleted > 0 {
            self.checkpoint_truncate()?;
        }
        Ok(deleted as u64)
    }

    pub fn prune_per_app(&self, max_per_app: u32) -> Result<u64, String> {
        if max_per_app == 0 {
            return Ok(0);
        }
        let deleted = self
            .conn
            .execute(
                "DELETE FROM entries
                 WHERE id IN (
                     SELECT id FROM (
                         SELECT id,
                                ROW_NUMBER() OVER (
                                    PARTITION BY app_id
                                    ORDER BY updated_at_ms DESC, id DESC
                                ) AS rn
                         FROM entries
                         WHERE is_pinned = 0 AND is_live = 0
                     )
                     WHERE rn > ?1
                 )",
                params![i64::from(max_per_app)],
            )
            .map_err(|e| format!("Failed to prune entries per app: {}", e))?;
        if deleted > 0 {
            self.checkpoint_truncate()?;
        }
        Ok(deleted as u64)
    }

    pub fn prune_to_size_cap(&self, max_bytes: u64) -> Result<u64, String> {
        let mut total_deleted = 0u64;
        loop {
            let size = self.db_size_bytes()?;
            if size <= max_bytes {
                break;
            }
            // Delete oldest batch of unpinned snapshots to converge quickly.
            let deleted = self
                .conn
                .execute(
                    "DELETE FROM entries
                     WHERE id IN (
                         SELECT id FROM entries
                         WHERE is_pinned = 0 AND is_live = 0
                         ORDER BY updated_at_ms ASC
                         LIMIT 50
                     )",
                    [],
                )
                .map_err(|e| format!("Failed to prune entries for size cap: {}", e))?;
            if deleted == 0 {
                break;
            }
            total_deleted += deleted as u64;
            let _ = self
                .conn
                .execute_batch("PRAGMA incremental_vacuum; VACUUM;");
            self.checkpoint_truncate()?;
        }
        Ok(total_deleted)
    }

    pub fn db_size_bytes(&self) -> Result<u64, String> {
        let page_count = self
            .conn
            .query_row("PRAGMA page_count;", [], |row| row.get::<_, i64>(0))
            .map_err(|e| format!("Failed to read page_count: {}", e))?
            .max(0) as u64;
        let page_size = self
            .conn
            .query_row("PRAGMA page_size;", [], |row| row.get::<_, i64>(0))
            .map_err(|e| format!("Failed to read page_size: {}", e))?
            .max(0) as u64;
        let wal_bytes = std::fs::metadata(self.wal_path())
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(page_count.saturating_mul(page_size).saturating_add(wal_bytes))
    }

    pub fn stats(&self) -> Result<StorageStats, String> {
        let total_entries = self
            .conn
            .query_row("SELECT count(*) FROM entries", [], |r| r.get::<_, i64>(0))
            .map_err(|e| format!("Failed to count entries: {}", e))?
            .max(0) as u64;
        let live_entries = self
            .conn
            .query_row(
                "SELECT count(*) FROM entries WHERE is_live = 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| format!("Failed to count live entries: {}", e))?
            .max(0) as u64;
        let pinned_entries = self
            .conn
            .query_row(
                "SELECT count(*) FROM entries WHERE is_pinned = 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| format!("Failed to count pinned entries: {}", e))?
            .max(0) as u64;
        Ok(StorageStats {
            total_entries,
            live_entries,
            pinned_entries,
            db_size_bytes: self.db_size_bytes()?,
            cipher_version: self.cipher_version.clone(),
        })
    }

    pub fn checkpoint_truncate(&self) -> Result<(), String> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| format!("Failed to truncate WAL checkpoint: {}", e))?;
        Ok(())
    }

    fn wal_path(&self) -> PathBuf {
        let mut os = self.db_path.as_os_str().to_os_string();
        os.push("-wal");
        PathBuf::from(os)
    }
}

fn append_filter_clauses(
    sql: &mut String,
    values: &mut Vec<rusqlite::types::Value>,
    filters: &SearchFilters,
    prefix: &str,
) {
    if let Some(app_id) = filters.app_id.as_deref().filter(|s| !s.trim().is_empty()) {
        sql.push_str(&format!(" AND {}app_id = ?", prefix));
        values.push(app_id.to_string().into());
    }
    if filters.pinned_only {
        sql.push_str(&format!(" AND {}is_pinned = 1", prefix));
    }
    if let Some(since_ms) = filters.since_ms {
        sql.push_str(&format!(" AND {}updated_at_ms >= ?", prefix));
        values.push(since_ms.into());
    }
    if let Some(until_ms) = filters.until_ms {
        sql.push_str(&format!(" AND {}updated_at_ms <= ?", prefix));
        values.push(until_ms.into());
    }
}

fn map_summary_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EntrySummary> {
    let content: String = row.get(4)?;
    let char_count = content.chars().count();
    let preview: String = if char_count > 160 {
        let mut p: String = content.chars().take(160).collect();
        p.push_str("...");
        p
    } else {
        content
    };
    Ok(EntrySummary {
        id: row.get(0)?,
        app_id: row.get(1)?,
        process_name: row.get(2)?,
        window_title: row.get(3)?,
        preview,
        char_count,
        verification: row.get(5)?,
        is_live: row.get::<_, i64>(6)? != 0,
        boundary_reason: row.get(7)?,
        is_pinned: row.get::<_, i64>(8)? != 0,
        created_at_ms: row.get(9)?,
        updated_at_ms: row.get(10)?,
    })
}

/// Safely quotes each whitespace-delimited term as an FTS5 prefix token so user input never triggers syntax errors.
fn build_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|tok| format!("\"{}\"*", tok.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
pub(crate) fn test_hex_key() -> String {
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::FieldVerification;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn temp_db(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("draftkeep-db-{}-{}-{}", label, std::process::id(), nanos))
            .join("draftkeep.db")
    }

    fn sample_draft(ctx_key: &str, app: &str, title: &str, content: &str, ts: i64) -> DraftPayload {
        DraftPayload {
            context_key: ctx_key.to_string(),
            app_id: app.to_string(),
            process_name: format!("{}.exe", app),
            window_title: title.to_string(),
            content: content.to_string(),
            verification: FieldVerification::VerifiedNonPassword,
            created_at_ms: ts,
            updated_at_ms: ts,
        }
    }

    #[test]
    fn sqlite3mc_encrypts_file_on_disk_and_supports_fts5() {
        let path = temp_db("encrypt-fts");
        let secret = "UNIQUE_PLAINTEXT_SENTINEL_948271 deploy friday";
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Normal).unwrap();
        assert!(!store.cipher_version().is_empty(), "sqlite3mc version should be reported");

        let d = sample_draft("telegram|1|box", "telegram", "Engineering Chat", secret, 1000);
        store.insert_snapshot(&d, BoundaryReason::Submit).unwrap();
        store.checkpoint_truncate().unwrap();

        // Raw bytes on disk must NOT contain the plaintext sentinel
        let raw_bytes = std::fs::read(&path).unwrap();
        assert!(
            !raw_bytes
                .windows("UNIQUE_PLAINTEXT_SENTINEL_948271".len())
                .any(|w| w == b"UNIQUE_PLAINTEXT_SENTINEL_948271"),
            "plaintext leaked to encrypted DB file"
        );

        // Wrong key must fail
        let wrong_key = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
        assert!(EncryptedStore::open(&path, wrong_key, SyncMode::Normal).is_err());

        // Right key searches via FTS5 across content, app, and title
        let hits = store
            .search("SENTINEL", &SearchFilters::default(), 20, 0)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].app_id, "telegram");

        let app_hits = store
            .search("Engineering", &SearchFilters::default(), 20, 0)
            .unwrap();
        assert_eq!(app_hits.len(), 1);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn live_upsert_recovery_pin_delete_and_wipes() {
        let path = temp_db("ops");
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Normal).unwrap();

        let live = sample_draft("slack|2|box", "slack", "#ops", "in-progress draft", 1000);
        store.upsert_live(&live).unwrap();
        let mut live2 = live.clone();
        live2.content = "in-progress draft updated".to_string();
        live2.updated_at_ms = 2000;
        store.upsert_live(&live2).unwrap();

        assert_eq!(store.stats().unwrap().live_entries, 1);
        let recovered = store.recover_lingering_live_drafts().unwrap();
        assert_eq!(recovered, 1);

        let snap_id = store
            .insert_snapshot(
                &sample_draft("chrome|3|tab", "chrome", "Docs", "pinned important note", 3000),
                BoundaryReason::FocusSwitch,
            )
            .unwrap();
        assert!(store.set_pinned(snap_id, true).unwrap());
        assert_eq!(store.prune_expired(10_000).unwrap(), 1); // unpinned recovered row pruned; pinned spared
        assert_eq!(store.stats().unwrap().total_entries, 1);

        store
            .insert_snapshot(
                &sample_draft("chrome|4|tab", "chrome", "Temp", "recent temp message", 20_000),
                BoundaryReason::Submit,
            )
            .unwrap();
        assert_eq!(store.wipe_since(15_000).unwrap(), 1);
        assert_eq!(
            store
                .search("recent", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );

        assert_eq!(store.wipe_all().unwrap(), 1);
        assert_eq!(store.stats().unwrap().total_entries, 0);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn wipe_app_deletes_only_matching_app_and_updates_fts() {
        let path = temp_db("wipe-app");
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Full).unwrap();

        let tg_live = sample_draft("tg|1|box", "org.telegram.messenger", "Telegram", "tg live draft", 1000);
        let tg_snap = sample_draft("tg|1|box", "org.telegram.messenger", "Telegram", "tg pinned note", 1100);
        let wa_snap = sample_draft("wa|1|box", "com.whatsapp", "WhatsApp", "wa keep safe", 1200);

        store.upsert_live(&tg_live).unwrap();
        let tg_id = store.insert_snapshot(&tg_snap, BoundaryReason::Submit).unwrap();
        store.set_pinned(tg_id, true).unwrap();
        store.insert_snapshot(&wa_snap, BoundaryReason::Submit).unwrap();

        let deleted = store.wipe_app("org.telegram.messenger").unwrap();
        assert_eq!(deleted, 2);
        assert_eq!(
            store
                .search("tg", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );
        let remaining = store
            .search("wa", &SearchFilters::default(), 10, 0)
            .unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].app_id, "com.whatsapp");
        assert_eq!(store.stats().unwrap().total_entries, 1);
        assert_eq!(store.wipe_app("org.telegram.messenger").unwrap(), 0);

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn prune_per_app_enforces_limit_spares_pinned_live_and_updates_fts() {
        let path = temp_db("prune-per-app");
        let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Normal).unwrap();

        // App A: 1 live draft + 2 older pinned snapshots + 5 unpinned snapshots
        store
            .upsert_live(&sample_draft("a|live|1", "app_a", "A", "a_live_keep", 5))
            .unwrap();
        let pin1 = store
            .insert_snapshot(
                &sample_draft("a|p1|1", "app_a", "A", "a_pin_keep_1", 10),
                BoundaryReason::Submit,
            )
            .unwrap();
        let pin2 = store
            .insert_snapshot(
                &sample_draft("a|p2|1", "app_a", "A", "a_pin_keep_2", 20),
                BoundaryReason::Submit,
            )
            .unwrap();
        store.set_pinned(pin1, true).unwrap();
        store.set_pinned(pin2, true).unwrap();
        for i in 1..=5i64 {
            store
                .insert_snapshot(
                    &sample_draft(
                        &format!("a|s{}|1", i),
                        "app_a",
                        "A",
                        &format!("alpha_entry_{}", i),
                        i * 100,
                    ),
                    BoundaryReason::Submit,
                )
                .unwrap();
        }

        // App B: 2 unpinned snapshots (below limit)
        for i in 1..=2i64 {
            store
                .insert_snapshot(
                    &sample_draft(
                        &format!("b|s{}|1", i),
                        "app_b",
                        "B",
                        &format!("beta_entry_{}", i),
                        i * 50,
                    ),
                    BoundaryReason::Submit,
                )
                .unwrap();
        }

        // Zero disables per-app pruning
        assert_eq!(store.prune_per_app(0).unwrap(), 0);
        assert_eq!(store.stats().unwrap().total_entries, 10);

        // Keep newest 3 unpinned per app; pinned and live do not count toward or lose to cap
        assert_eq!(store.prune_per_app(3).unwrap(), 2);
        assert_eq!(store.stats().unwrap().total_entries, 8);
        assert_eq!(store.stats().unwrap().pinned_entries, 2);
        assert_eq!(store.stats().unwrap().live_entries, 1);

        // Deleted entries are removed from FTS5; surviving entries stay searchable
        assert_eq!(
            store
                .search("alpha_entry_1", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            store
                .search("alpha_entry_2", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            store
                .search("alpha_entry_3", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            store
                .search("beta_entry_1", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            1
        );

        // Timestamp ties break deterministically by higher entry ID
        for i in 1..=4i64 {
            store
                .insert_snapshot(
                    &sample_draft(
                        &format!("c|t{}|1", i),
                        "app_c",
                        "C",
                        &format!("tie_token_{}", i),
                        900,
                    ),
                    BoundaryReason::Submit,
                )
                .unwrap();
        }
        assert_eq!(store.prune_per_app(3).unwrap(), 1);
        assert_eq!(
            store
                .search("tie_token_1", &SearchFilters::default(), 10, 0)
                .unwrap()
                .len(),
            0
        );
        for kept in ["tie_token_2", "tie_token_3", "tie_token_4"] {
            assert_eq!(
                store
                    .search(kept, &SearchFilters::default(), 10, 0)
                    .unwrap()
                    .len(),
                1
            );
        }

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn reopens_encrypted_db_and_preserves_data() {
        let path = temp_db("reopen");
        {
            let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Full).unwrap();
            let d = sample_draft("a|1|b", "app", "title", "persist across reopen", 1000);
            store.insert_snapshot(&d, BoundaryReason::Submit).unwrap();
        }
        {
            let store = EncryptedStore::open(&path, &test_hex_key(), SyncMode::Full).unwrap();
            let hits = store
                .search("persist", &SearchFilters::default(), 10, 0)
                .unwrap();
            assert_eq!(hits.len(), 1);
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn benchmark_single_char_wal_commit_latency() {
        for (name, mode) in [("NORMAL", SyncMode::Normal), ("FULL", SyncMode::Full)] {
            let path = temp_db(&format!("bench-{}", name));
            let store = EncryptedStore::open(&path, &test_hex_key(), mode).unwrap();
            let mut text = String::new();
            let start = Instant::now();
            for i in 0..100i64 {
                text.push('a');
                let d = sample_draft("bench|1|box", "bench", "Bench", &text, 1000 + i);
                store.upsert_live(&d).unwrap();
            }
            let elapsed = start.elapsed();
            let per_char_us = elapsed.as_micros() / 100;
            println!(
                "sqlite3mc WAL synchronous={} -> 100 single-char upserts in {:?} ({} us/char)",
                name, elapsed, per_char_us
            );
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
        }
    }
}
