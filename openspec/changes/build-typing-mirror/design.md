# Design

## Context

`typing-mirror` is a greenfield Tauri v2 desktop application (all core logic in Rust, thin JS UI, zero outbound network access). See `proposal.md` for motivation and scope boundaries.

Verified local development toolchain: `rustc 1.101.0`, `cargo 1.101.0`, `node v24.22.3`, `npm 11.19.1`, `pnpm 10.33.0`. The repository currently contains only OpenSpec configuration.

## Goals / Non-Goals

**Goals:**
- Isolate platform-specific input/accessibility code behind a single Rust `CaptureBackend` trait so privacy gating, sessionization, encryption, storage, and IPC stay 100% shared and unit-testable without a GUI.
- Guarantee single-character durability and never lose a non-empty draft when an app clears, reloads, or crashes.
- Enforce local-only encrypted storage at rest with zero-friction OS keychain unlock and working SQLite FTS5 search.
- Keep idle memory and CPU overhead low for an always-on background tray utility.

**Non-Goals:**
- Network telemetry, sync, update servers, or remote API calls (Tauri capabilities omit HTTP/network permissions).
- Opt-in `evdev` capture on Linux Wayland in v1 (AT-SPI2-only).
- Intermediate edit-revision scrubbing, auto-paste simulation, or layered user-passphrase mode in v1.

## Architecture

```text
+-----------------------------------------------------------------------+
|                         TYPING-MIRROR (Tauri)                         |
+-----------------------------------------------------------------------+

  OS Capture Layer (src-tauri/src/capture/)
  +--------------+--------------+--------------+--------------------------+
  | windows.rs   | macos.rs     | linux_x11.rs | linux_wayland.rs         |
  | UIA +        | AXUIElement  | AT-SPI2 +    | AT-SPI2 only             |
  | WH_KEYBOARD  | + CGEventTap | XInput2/XRec | (no elevated perms)      |
  +------+-------+------+-------+------+-------+------------+-------------+
         \              |              |                   /
          v             v              v                  v
                CaptureBackend -> bounded mpsc channel
                                 |
                                 v
  +-------------------------------------------------------------------+
  | Shared Rust Core (src-tauri/src/)                                 |
  |  privacy.rs     -> pause, IsPassword/SecureInput, tiered rules    |
  |  sessionizer.rs -> live draft, non-empty freeze, boundary detect  |
  |  storage.rs     -> encrypted SQLite + WAL + FTS5 (keyring key)    |
  |  retention.rs   -> expiry sweep, DB size cap, panic wipe          |
  |  config.rs      -> persisted JSON/TOML settings + hot-reload      |
  |  commands.rs    -> Tauri IPC commands & tray/hotkey orchestration |
  +--------------------------------+----------------------------------+
                                   | Tauri IPC (no network ACLs)
  +--------------------------------v----------------------------------+
  | Thin JS UI (ui/)                                                  |
  |  overlay.html/js   -> compact Quick Overlay (reused/hidden)       |
  |  settings.html/js  -> History + Settings (destroyed on close)     |
  +-------------------------------------------------------------------+
```

### Threading & Concurrency Model
- **Capture thread(s)**: Dedicated OS thread running the platform message loop / event tap (or dedicated tokio runtime thread for Linux `atspi`/`zbus`). MUST NEVER perform disk I/O or block on locks — pushes normalized `CaptureEvent` messages into a bounded `crossbeam_channel` / `std::sync::mpsc` channel (dropping stale rapid snapshots safely only if overwhelmed, while preserving boundary signals and latest state).
- **Pipeline worker thread**: Owns `PrivacyGate`, `Sessionizer`, and the single SQLite writer connection (avoiding lock contention). Receives `CaptureEvent`s, config-reload commands, idle-timeout ticks, pause toggles, and panic-wipe commands.
- **Query / IPC layer**: Read-only SQLite connection(s) (or mutex-guarded reader pool leveraging WAL concurrent readers) serve Quick Overlay search queries with low latency without blocking keystroke writes.
- **Tauri main thread**: Manages `TrayIconBuilder`, global shortcuts, window creation/hide/destroy, clipboard writes (`tauri-plugin-clipboard-manager`), and autostart (`tauri-plugin-autostart`).

## Decisions

### 1. Single Rust crate with module boundaries (not a multi-crate workspace initially)
- **Decision**: Start with cohesive modules inside `src-tauri/src/` (`capture/`, `privacy.rs`, `sessionizer.rs`, `storage.rs`, `retention.rs`, `config.rs`, `commands.rs`). Keep pure domain logic free of `tauri::` imports so `cargo test` runs all privacy, sessionization, storage, and retention tests fast on any OS without building webviews.
- **Alternative considered**: Separate workspace crates (`typing-mirror-core`, `typing-mirror-capture`, etc.). Deferred until build times or reuse justify workspace overhead.

### 2. Normalized `CaptureBackend` trait & Hybrid OS strategy
- **Decision**: Each platform adapter implements `CaptureBackend` (`start`, `stop`, `capabilities() -> PlatformStatus`) and emits:
  - `TextState { context: FocusContext, text: String, verification: FieldVerification, is_sensitive: bool }` (Accessibility snapshot)
  - `KeyStroke { context: FocusContext, ch: Option<char>, key: SpecialKey, verification: FieldVerification, is_sensitive: bool }` (Hook fallback & boundary keys like `Enter` / `Ctrl+Enter` / `Cmd+Enter`)
  - `FocusChanged { from: Option<FocusContext>, to: FocusContext }`
  - `BoundarySignal { context: FocusContext, reason: BoundaryReason }`
  - `PlatformStatus { mode: CaptureMode, permissions: Vec<PermissionState>, notices: Vec<String> }`
  Where `FocusContext` holds `{ app_id, process_name, window_title, window_handle_id, element_id: Option<String> }` and `FieldVerification` is `VerifiedNonPassword | VerifiedPassword | SecureInputActive | Unverified`.
- **Platform adapters**:
  - **Windows**: `WH_KEYBOARD_LL` + `ToUnicodeEx` (passing foreground thread keyboard layout via `GetKeyboardLayout` to support multi-layout & non-Latin input) + UI Automation (`IUIAutomation` `ValuePattern` / `TextPattern`, `IsPassword` property) queried on a separate non-hook worker thread so `WH_KEYBOARD_LL` returns instantly and never gets evicted by Windows `LowLevelHooksTimeout`.
  - **macOS**: `CGEventTap` (listen-only) + `AXUIElement` (`kAXValueAttribute`, `kAXRoleAttribute == AXSecureTextField`, window/app metadata) + `IsSecureEventInputEnabled()` check. Requires Accessibility and Input Monitoring TCC checks reported gracefully to UI.
  - **Linux (X11)**: `atspi` crate (`AccessibilityConnection`, `TextChangedEvent`, `TextProxy`, `ROLE_PASSWORD_TEXT`) + XInput2/XRecord fallback for non-accessible apps.
  - **Linux (Wayland, v1)**: Detect via `WAYLAND_DISPLAY` / `XDG_SESSION_TYPE`; run `atspi` only, skip global hook setup entirely, emit `CaptureMode::AccessibilityOnly`.
- **Self-exclusion**: Record our own PID and ignore any `FocusContext` matching `std::process::id()` so searches in the Quick Overlay or Settings window are never mirrored.
- **Alternative considered**: Accessibility-only on all OSes (misses terminals/canvas editors) or pure hook (cannot detect password fields reliably and drifts on mouse clicks/undo/paste).

### 3. Tiered Privacy Gate & Configuration Format
- **Decision**: Evaluate rules strictly in order before any text enters `Sessionizer`:
  1. `is_self_process` -> drop
  2. `paused` -> drop
  3. `VerifiedPassword` or `SecureInputActive` -> drop (non-overridable when OS reports password/secure input, unless user explicitly changes advanced toggle? Keep mandatory exclusion enabled by default; user configures app/title/terminal/incognito/fallback policy)
  4. `explicit_blocklist` (process/app_id/window_title glob or case-insensitive substring/regex) -> drop
  5. `default_exclusions` (individually toggleable groups: password managers, incognito/private browser title patterns, common terminal emulators) -> drop
  6. `policy_mode`:
     - `Tiered` (default): `VerifiedNonPassword` -> allow; `Unverified` -> allow only if matched by `fallback_allowlist` (or `allow_unverified_fallback` toggle enabled).
     - `BlocklistOnly`: allow all non-blocked fields (still obeying steps 1–5).
     - `AllowlistOnly`: allow only if matched by `global_allowlist`.
- **Persistence**: Store config as versioned JSON (`config.json`) in Tauri's `app_config_dir()` using atomic write-to-temp + rename. Hot-reload sends an immutable `Arc<PrivacyConfig>` snapshot to the pipeline worker thread.
- **Alternative considered**: Storing privacy config inside the encrypted DB. Kept outside so privacy rules can be inspected/recovered even if the DB keychain entry is reset or locked, while storing zero typed text in `config.json`.

### 4. Sessionization State Machine & Boundary Invariants
- **Decision**: Key active drafts by `(app_id, window_handle_id, element_id_or_title)` so switching tabs inside the same browser window produces clean boundaries.
  - **Live update**: Upsert the active `is_live = 1` row on every permitted character change.
  - **Non-empty-to-empty / sudden shrink invariant**: When an Accessibility snapshot drops from length `L_prev` to `0` (or shrinks by more than a configurable threshold, e.g., `max(10 chars, 50% of L_prev)`), freeze the `prev` text as an immutable snapshot (`is_live = 0`, `boundary_reason = ClearedOrShrunk`) *before* resetting the live draft. Normal small backspaces update the live draft in place.
  - **Hook-fallback virtual buffer**: Supports printable Unicode insertion, `Backspace` (Unicode scalar / grapheme-aware pop), `Enter` (freeze snapshot), and `Ctrl+A`+`Backspace` heuristic detection.
  - **Other boundaries**: `Submit` (`Enter` / `Ctrl+Enter` / `Cmd+Enter`), `FocusSwitch`, and `IdleTimeout` (default 45s, configurable).
  - **Deduplication**: Skip empty/whitespace-only drafts and skip freezing if `(context_key, normalized_text)` matches the last frozen snapshot for that context.
  - **Crash recovery**: On startup, any lingering `is_live = 1` rows from a prior crashed session are promoted to recoverable drafts (`boundary_reason = RecoveredOnStartup`) so they appear immediately in search.

### 5. Encrypted SQLite Storage & OS Keychain
- **Decision**: Use SQLite3 Multiple Ciphers (`sqlite3mc_src`, ChaCha20 cipher) compiled statically with `rusqlite` / `libsqlite3-sys` to avoid OpenSSL build fragility on Windows, with `rusqlite` `bundled-sqlcipher` kept as the documented fallback if the early build spike hits friction.
  - Generate a 256-bit random key via `getrandom` on first run; hex-encode and store via `keyring` v3 (`windows-native`, `apple-native`, `sync-secret-service`). Never write a plaintext fallback DB if the keychain fails.
  - Immediately after opening the DB, issue cipher/key PRAGMAs and verify with a schema/version probe query (e.g. `sqlite3mc_version()`).
  - Set `PRAGMA journal_mode = WAL;` and `PRAGMA synchronous = NORMAL;` (or `FULL` — benchmark during the spike to verify single-character latency < 2ms; `FULL` guarantees OS-power-loss durability if latency stays negligible, `NORMAL` guarantees process-crash durability).
  - Note on FTS5 + encryption: because the entire DB file (including WAL and FTS5 shadow tables) is page-encrypted by SQLite3 Multiple Ciphers, FTS5 indexing works natively with zero plaintext leaking to disk.
- **Schema sketch**:
  ```sql
  CREATE TABLE entries (
      id              INTEGER PRIMARY KEY AUTOINCREMENT,
      context_key     TEXT NOT NULL,
      app_id          TEXT NOT NULL,
      process_name    TEXT NOT NULL,
      window_title    TEXT NOT NULL,
      content         TEXT NOT NULL,
      verification    TEXT NOT NULL, -- 'verified' | 'unverified'
      is_live         INTEGER NOT NULL DEFAULT 0,
      boundary_reason TEXT,          -- 'submit' | 'cleared' | 'focus' | 'idle' | 'recovered'
      is_pinned       INTEGER NOT NULL DEFAULT 0,
      created_at_ms   INTEGER NOT NULL,
      updated_at_ms   INTEGER NOT NULL
  );

  CREATE INDEX idx_entries_updated ON entries(updated_at_ms DESC);
  CREATE INDEX idx_entries_live_ctx ON entries(context_key) WHERE is_live = 1;

  CREATE VIRTUAL TABLE entries_fts USING fts5(
      content,
      app_id,
      window_title,
      content='entries',
      content_rowid='id',
      tokenize='unicode61'
  );
  -- Triggers keep entries_fts synchronized on INSERT, UPDATE, DELETE
  ```
- **Retention & panic wipe**:
  - Periodic sweep (on startup + every 15 min): delete rows where `is_pinned = 0 AND is_live = 0 AND updated_at_ms < now - retention_ms` (default 14 days).
  - Size cap enforcement: check `page_count * page_size` (or DB + WAL size); delete oldest unpinned non-live rows until under cap.
  - `Wipe last 5 min`: delete all rows (live or snapshot) where `updated_at_ms >= now - 300_000`, clear matching in-memory `Sessionizer` buffers, and run `PRAGMA wal_checkpoint(TRUNCATE);` so deleted pages aren't lingering in the WAL.
  - `Wipe all`: delete all rows (including pinned), reset `Sessionizer`, rebuild FTS5 (`INSERT INTO entries_fts(entries_fts) VALUES('rebuild')`), `VACUUM` + `wal_checkpoint(TRUNCATE)`.
- **Alternative considered**: Per-entry AES-GCM encryption in plain SQLite (breaks native FTS5 without loading all decrypted text into RAM). Plain SQLite (unacceptable for a "safe" typing mirror).

### 6. Thin JS UI & Tauri v2 Capabilities
- **Decision**: Zero frontend build framework required (plain HTML/CSS/ES modules, or minimal Vite bundle — prefer zero-framework vanilla ES modules so JS stays truly thin and fast). All logic, filtering, validation, and config persistence execute in Rust via `#[tauri::command]`.
- **Window lifecycle**:
  - `overlay`: Frameless, always-on-top, skip-taskbar compact window pre-created hidden for instant global-hotkey summon; hides on `Escape`, blur, or `Enter` (after clipboard copy via `tauri-plugin-clipboard-manager`).
  - `settings`: Standard window created lazily on tray/menu request and destroyed on close to free WebView2/WebKit/WebKitGTK memory.
- **Tray & plugins**:
  - Built-in Tauri v2 `tauri::tray::TrayIconBuilder` with distinct active/paused icons.
  - `tauri-plugin-global-shortcut` (default summon + pause hotkeys, user-configurable, conflict-checked).
  - `tauri-plugin-clipboard-manager` (copy-only in v1).
  - `tauri-plugin-autostart` (optional launch at login).
- **Capability ACL**: `src-tauri/capabilities/default.json` grants only required local IPC, tray, shortcut, clipboard-write, and autostart permissions — zero `http` / `fetch` / `shell` / `fs` arbitrary-path permissions.
- **IPC Command Surface**:
  - `search_entries(query, filters, limit, offset) -> Vec<EntrySummary>`
  - `get_entry(id) -> EntryDetail`
  - `copy_entry(id) -> ()`
  - `set_entry_pinned(id, pinned) -> ()`
  - `delete_entry(id) -> ()`
  - `wipe_recent(minutes) -> u64`
  - `wipe_all() -> u64`
  - `get_status() -> AppStatus` (paused, platform capture mode, permissions, DB stats, notices)
  - `set_paused(paused) -> AppStatus`
  - `get_config() -> AppConfig`
  - `update_config(config) -> Result<AppConfig, ValidationError>`

## Risks / Trade-offs

- **[Windows AV heuristics on unsigned `WH_KEYBOARD_LL` binaries]** -> Document honestly in README/packaging, test early against Windows Defender, minimize suspicious patterns (no network permissions, clean manifest), and plan code signing for release builds.
- **[Windows `LowLevelHooksTimeout` evicting slow hooks]** -> Keep `WH_KEYBOARD_LL` callback strictly non-blocking (enqueue raw event and return immediately); run all UIA COM queries and `ToUnicodeEx` / focus lookup off-hook.
- **[Chromium / Electron lazy accessibility trees]** -> Run an early spike against Chrome, Discord/Slack, and VS Code to measure UIA / AT-SPI2 activation latency and confirm text reads work reliably without freezing target apps.
- **[`sqlite3mc_src` integration complexity with `rusqlite`]** -> Execute a dedicated early build spike on Windows (plus CI matrix check for macOS/Linux) before writing full storage logic; fall back to `rusqlite` `bundled-sqlcipher` if `sqlite3mc_src` binding proves brittle.
- **[Terminals expose `sudo`/SSH prompts as ordinary text]** -> Ship common terminal emulators in the default-enabled exclusion list (Windows Terminal, PowerShell, cmd, ConEmu, Alacritty, Kitty, WezTerm, Terminal.app, iTerm2, GNOME Terminal, Konsole) and keep it user-editable.
- **[macOS Secure Input stuck on by third-party apps / missing TCC grants]** -> Detect `IsSecureEventInputEnabled()` and TCC status continuously; surface non-alarming status banners in Settings and tray tooltip rather than silently recording nothing.
- **[Deleted text lingering in SQLite WAL/freelist]** -> Run `PRAGMA wal_checkpoint(TRUNCATE);` and enable `PRAGMA secure_delete = ON;` so deleted and panic-wiped pages are zeroed promptly.
- **[Single-character `synchronous=FULL` latency on slow disks]** -> Benchmark per-character commit time during the storage spike; use `NORMAL` + periodic checkpoint if `FULL` exceeds acceptable latency on spinning/busy disks, documenting process-crash vs power-loss guarantees.

## Open Questions

- Exact shrink-ratio heuristic (`max(10 chars, 50% of prior length)` vs absolute threshold) — safe to tune once tested against real chat apps, Gmail, and Notion/docs editors during implementation.
- Code-signing certificate / release distribution pipeline (Windows Authenticode + macOS Apple Developer ID notarization) — needed before public release, does not block v1 architecture or local builds.
