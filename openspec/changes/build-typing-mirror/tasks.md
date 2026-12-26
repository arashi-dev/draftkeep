# Tasks

## 1. Scaffold & Early Technical Spikes

- [x] 1.1 Initialize the Tauri v2 project skeleton (`package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` with zero network/fetch/shell/arbitrary-fs permissions, and minimal `ui/` entrypoints) and verify `cargo check` succeeds on the host platform.
- [x] 1.2 Validate static encrypted SQLite compilation (`sqlite3mc_src` with ChaCha20 wired to `rusqlite`, falling back to `rusqlite` `bundled-sqlcipher` only if cross-platform compilation proves brittle), run `SELECT sqlite3mc_version();` (or equivalent cipher probe) in a scratch test, and benchmark single-character WAL commit latency under `synchronous=FULL` vs `NORMAL` before building the full storage layer; record the chosen setup in `design.md` if the fallback is taken.
- [x] 1.3 Define the normalized `capture::types` module (`CaptureEvent`, `FocusContext`, `FieldVerification`, `BoundaryReason`, `PermissionState`, `CaptureMode`, `PlatformStatus`) and `CaptureBackend` trait free of `tauri::` imports, and verify `cargo test --lib` compiles cleanly.

## 2. Configuration & Privacy Gate

- [x] 2.1 Implement `config.rs` with versioned JSON schema (`AppConfig`: policy mode, blocklist/allowlist/fallback-allowlist rules, toggles for password managers/terminals/incognito/unverified fallback, idle timeout, shrink threshold, retention days, max DB size bytes, autostart, global hotkeys), default sensitive-app exclusions (password managers, private/incognito title patterns, common terminals across Windows/macOS/Linux), validation, and atomic write-to-temp + rename persistence; verify unit tests cover defaults, serialization round-trip, validation errors, and corrupt-file recovery.
- [x] 2.2 Implement `privacy.rs` enforcing exact rule order (self-PID exclusion, pause state, `VerifiedPassword`/`SecureInputActive`, explicit blocklist, default exclusion groups, and `Tiered` / `BlocklistOnly` / `AllowlistOnly` policy modes) with immutable `Arc<PrivacyConfig>` hot-reload support; verify unit tests cover every rule branch and spec scenario in `specs/privacy-gate/spec.md`.

## 3. Draft Sessionization Engine

- [x] 3.1 Implement `sessionizer.rs` maintaining live drafts keyed by `(app_id, window_handle_id, element_id_or_title)` with Unicode-aware hook-fallback editing (`Backspace`, printable Unicode/IME text, `Ctrl+A`+`Backspace` heuristic), single-character update output, empty/whitespace suppression, and duplicate-snapshot suppression; verify unit tests cover Latin and non-Latin/multi-byte input, normal backspacing without spurious snapshots, and deduplication.
- [x] 3.2 Add the non-empty-to-empty freeze invariant and boundary snapshot triggers (`Submit`, `ClearedOrShrunk`, `FocusSwitch`, `IdleTimeout`, plus `RecoveredOnStartup` promotion helper) to `sessionizer.rs`; verify unit tests cover send-then-clear, sudden shrink, reload, app switch, idle timeout, and `wipe_recent` in-memory buffer clearing.

## 4. Encrypted Local Storage & Retention

- [x] 4.1 Implement OS keychain management via `keyring` v3 (`windows-native`, `apple-native`, `sync-secret-service`) generating a 256-bit random key via `getrandom` on first run and returning a structured error without plaintext fallback when the keychain is unavailable; verify unit tests with an injectable key-provider trait cover first-run generation, reuse, and unavailable-keychain refusal.
- [x] 4.2 Implement `storage.rs` using the spike-validated encrypted SQLite engine with `WAL`, `secure_delete = ON`, the `entries` table, indexes, and trigger-synchronized `entries_fts` (`unicode61`), plus single-character live upsert, immutable snapshot insertion, startup live-row recovery, FTS5 search with app/window/time/pinned filters, pin/unpin, single-entry delete, and `wipe_recent` / `wipe_all` (with `wal_checkpoint(TRUNCATE)` and FTS5 rebuild); verify integration tests confirm raw DB bytes on disk do not contain test plaintext and every query/wipe scenario in `specs/encrypted-storage/spec.md` passes.
- [x] 4.3 Implement `retention.rs` performing startup and periodic (15 min) expiry sweeps (default 14 days, sparing pinned entries and active live drafts) and max DB size cap pruning of oldest unpinned non-live rows; verify unit/integration tests cover expiry cutoff, pinned exemption, and size-cap trimming.

## 5. Pipeline Worker & Cross-Platform Capture Backends

- [x] 5.1 Implement `pipeline.rs` wiring the bounded event channel from `CaptureBackend` through `PrivacyGate`, `Sessionizer`, `Storage`, and `Retention` on a dedicated worker thread with periodic idle ticks, config hot-reload, pause toggle, and panic-wipe commands; verify integration tests using a mock `CaptureBackend` prove end-to-end flow (verified allow, password drop, fallback allowlist gate, pause drop, boundary freeze, crash recovery, and wipe clearing live buffers).
- [ ] 5.2 Implement `capture/windows.rs` with non-blocking `WH_KEYBOARD_LL` hook enqueueing raw events off-hook, `ToUnicodeEx` layout-aware translation via `GetKeyboardLayout`, and off-hook Windows UI Automation (`ValuePattern`/`TextPattern`, `IsPassword`, active process/window metadata) with Chromium/Electron lazy-tree check; verify on Windows against Notepad, Chrome, Discord/Slack/VS Code, a password box, and Windows Terminal (default-excluded) plus document AV/hook observations in `docs/platform-notes.md`.
- [ ] 5.3 Implement `capture/macos.rs` with listen-only `CGEventTap`, `AXUIElement` text/role inspection (`AXSecureTextField`), `IsSecureEventInputEnabled()` detection, and TCC Accessibility/Input Monitoring status checks; verify compilation under macOS cfg/CI target and document manual macOS verification steps (TCC prompts, Secure Input, TextEdit/browser/password field) in `docs/platform-notes.md`.
- [ ] 5.4 Implement `capture/linux_wayland.rs` (AT-SPI2-only via `atspi`, `TextChangedEvent` + `TextProxy` + `ROLE_PASSWORD_TEXT`, reporting `CaptureMode::AccessibilityOnly` with no elevated permissions) and `capture/linux_x11.rs` (AT-SPI2 + XInput2/XRecord fallback), selected cleanly at runtime via `WAYLAND_DISPLAY` / `XDG_SESSION_TYPE`; verify compilation under Linux cfg/CI target and document manual X11/Wayland verification steps in `docs/platform-notes.md`.

## 6. Tauri Integration & Thin JS Recovery UI

- [x] 6.1 Wire Tauri v2 backend orchestration in `src-tauri/src/lib.rs` and `commands.rs`: core `TrayIconBuilder` with distinct active/paused icons and tray menu (`Quick Overlay`, `History & Settings`, `Pause/Resume`, `Wipe last 5 min`, `Quit`), `tauri-plugin-global-shortcut` (configurable summon and pause hotkeys with conflict validation), `tauri-plugin-clipboard-manager` (copy-only), `tauri-plugin-autostart`, self-PID exclusion, and all IPC commands (`search_entries`, `get_entry`, `copy_entry`, `set_entry_pinned`, `delete_entry`, `wipe_recent`, `wipe_all`, `get_status`, `set_paused`, `get_config`, `update_config`); verify `cargo check` and `cargo test` pass and hotkeys/tray/IPC errors return clean user-facing errors.
- [ ] 6.2 Build the compact Quick Overlay (`ui/overlay.html`, `ui/overlay.css`, `ui/overlay.js`) pre-created hidden and toggled via global hotkey: instant search input, keyboard navigation (`Up`/`Down`/`Enter`/`Escape`), preview snippet, pin/delete controls, copy-to-clipboard + auto-hide on `Enter`, hide on blur/`Escape` without touching clipboard; verify overlay summoning, searching, copying, pinning, deleting, and self-exclusion manually on the running app.
- [ ] 6.3 Build the on-demand Settings & Full History window (`ui/settings.html`, `ui/settings.css`, `ui/settings.js`) destroyed on close: browsable/filterable full history with preview and copy/pin/delete, panic-wipe actions (with confirmation for `Wipe all`), full privacy configurator (policy mode, rule lists, default-exclusion toggles, hot-reload), retention/cap/idle/autostart/hotkey settings with inline validation, and permission/keychain/degraded-mode diagnostic banners; verify closing frees the webview while background capture continues and changes persist across restart.

## 7. Integration Verification & Packaging Docs

- [ ] 7.1 Run end-to-end manual acceptance tests on the host OS covering: crash recovery (kill process mid-sentence and verify recovered draft on restart), send-and-delete recovery, reload recovery, password-field non-persistence, terminal default exclusion, incognito exclusion, unverified fallback allowlist opt-in, global pause hotkey, `Wipe last 5 min`, `Wipe all`, and confirming zero outbound network connections (process network inspection + ACL review).
- [x] 7.2 Add `README.md` summarizing architecture, local-only privacy guarantees, build/test commands, platform permission setup (Windows AV/signing note, macOS TCC + notarization note, Linux Wayland AT-SPI2-only note), and default hotkey usage; verify commands in `README.md` run cleanly on a fresh checkout.

## Workflow follow-up

- Run cross-platform CI matrix checks (Windows, macOS, Linux) when repository hosting is configured.
- Archive the change with `/openspec-archive-change` after implementation and review pass.
