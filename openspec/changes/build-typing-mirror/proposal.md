# Proposal

## Why

People routinely lose text they typed into desktop apps and browsers because of app crashes, unexpected page reloads, messages deleted immediately after sending, accidental clears, or simply forgetting what they sent. Unlike a clipboard manager (which waits for an explicit Copy command), a safe, local-only typing mirror continuously persists typed text on every character so drafts and sent messages remain recoverable without leaving the user's machine.

## What Changes

- Scaffold a new cross-platform Tauri v2 desktop application (`typing-mirror`) with all capture, privacy, sessionization, encryption, and storage logic in Rust and a thin JS UI.
- Introduce hybrid OS input capture behind a platform-agnostic Rust `CaptureBackend` trait: OS Accessibility-first (Windows UI Automation, macOS `AXUIElement`, Linux AT-SPI2) with low-level key-hook fallback (Windows `WH_KEYBOARD_LL` + `ToUnicodeEx`, macOS `CGEventTap`, Linux X11 XInput2/XRecord), and AT-SPI2-only mode on Linux Wayland for v1.
- Introduce a tiered, fully user-configurable privacy gate that pauses globally on demand, blocks OS-identified password fields and macOS Secure Input, excludes password managers, incognito/private windows, and terminals by default, and treats unverified hook-fallback apps as allowlist-only by default.
- Introduce live draft persistence with boundary snapshots: updates the active draft on every character, never overwrites non-empty text with empty, and freezes immutable snapshots on submit keys (`Enter` / `Ctrl+Enter` / `Cmd+Enter`), sudden clears/large shrinks, focus/window/tab switches, and configurable idle timeouts.
- Introduce local-only encrypted SQLite storage (WAL mode + FTS5 full-text search) keyed via the OS keychain, with configurable retention (default 14 days), DB size cap, pin/delete controls, and panic actions ("Wipe last 5 min" and "Wipe all"), with zero network permissions/capabilities.
- Introduce a tray-first recovery UI: active/paused tray icon and menu, global pause/resume hotkey, compact Quick Overlay popup (search, preview, `Enter` copies to clipboard and hides, pin/delete), and an on-demand Settings & Full History window whose webview is destroyed when closed.

### Out of Scope for v1

- Opt-in `evdev` + `xkbcommon` fallback on Linux Wayland (and compositor-specific focus adapters).
- Full intermediate edit-revision timeline / scrubbing inside an active draft.
- Auto-pasting recovered text directly back into the previously focused application (copy-only in v1).
- User-passphrase lock mode layered on top of OS keychain encryption.

## Capabilities

### New Capabilities

- `input-capture`: Cross-platform hybrid text capture (Accessibility-first + hook fallback on Windows/macOS/X11; AT-SPI2-only on Linux Wayland) behind a shared Rust `CaptureBackend` trait, emitting normalized single-character text updates, focus/window metadata, boundary signals, and OS permission status.
- `privacy-gate`: Configurable safety filtering pipeline enforcing pause state, OS password-field/Secure Input exclusion, tiered defaults (blocklist for verified fields, allowlist for unverified hook-fallback fields), and default/custom app and window-title rules (including terminals and incognito/private windows).
- `draft-sessionization`: Stateful Rust engine maintaining live single-character drafts per focused context, enforcing the non-empty-to-empty freeze invariant, and emitting immutable snapshots on submit, clear/shrink, focus switch, and idle boundaries.
- `encrypted-storage`: Local-only encrypted SQLite + WAL + FTS5 persistence unlocked via the OS keychain, supporting single-character durability, search, pinning, deletion, configurable retention/size caps, and panic wipes.
- `recovery-ui`: Thin JS Tauri v2 frontend backed by Rust IPC commands: system tray state and menu, global hotkeys, Quick Overlay search/copy picker, on-demand Settings & Full History window, and platform permission/degraded-mode guidance.

### Modified Capabilities

<!-- None: greenfield repository with no existing specs. -->

## Impact

- **New project structure**: Root Tauri v2 workspace (`src-tauri/` Rust crates/modules + lightweight JS frontend, zero network capabilities in Tauri ACLs).
- **Key Rust dependencies**: `tauri` v2 (with built-in tray API), `tauri-plugin-global-shortcut`, `tauri-plugin-autostart`, `tauri-plugin-clipboard-manager`, `rusqlite` paired with SQLite3 Multiple Ciphers (`sqlite3mc_src`, or SQLCipher fallback validated via early spike), `keyring` (Windows Credential Manager, macOS Keychain, Linux Secret Service), `atspi` (Linux), and platform bindings (`windows`, macOS CoreGraphics/Accessibility bindings, X11 bindings).
- **OS security & packaging considerations**: Windows unsigned global-hook binaries may trigger heuristic AV warnings; macOS requires Accessibility and Input Monitoring TCC permissions (plus notarization/signing for distribution); Linux Wayland v1 operates without elevated permissions in AT-SPI2-only mode.
