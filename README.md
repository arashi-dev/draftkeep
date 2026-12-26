# Draftkeep

A local-only, encrypted cross-platform safekeeping tool for everything you type, built with **Tauri v2** and **Rust** (thin vanilla JS UI, zero outbound network permissions).

Draftkeep persists text as you type so drafts and sent messages survive app crashes, unexpected reloads, deletions right after sending, and accidental clears — without waiting for an explicit `Copy` command.

## Architecture

- **Rust Core (`src-tauri/src/`)**:
  - `capture/` — Hybrid `CaptureBackend` trait (Accessibility-first + hook fallback on Windows/macOS/X11; AT-SPI2-only on Linux Wayland v1).
  - `config.rs` — Versioned JSON configuration with atomic writes, glob validation, and corrupt-file recovery.
  - `privacy.rs` — Tiered default safety gate (self-PID exclusion, global pause, mandatory OS password/Secure Input drop, explicit blocklist, toggleable default exclusions for password managers, terminals, and incognito windows).
  - `sessionizer.rs` — Live draft tracking with the non-empty-to-empty freeze invariant and immutable snapshots on `Enter`/`Ctrl+Enter`, clear/shrink, focus switch, and configurable idle timeout.
  - `keychain.rs` — OS credential store integration (`keyring` v3: Windows Credential Manager, macOS Keychain, Linux Secret Service). Refuses plaintext fallback if unavailable.
  - `storage.rs` — Statically linked SQLite3 Multiple Ciphers (`sqlite3mc-src`, ChaCha20-Poly1305) + WAL (`synchronous = FULL`) + `secure_delete = ON` + `temp_store = MEMORY` + FTS5 (`unicode61`).
  - `retention.rs` — Automated 14-day default expiry sweep (sparing pinned entries and active live drafts) and max DB size cap pruning.
  - `pipeline.rs` — Bounded event channel and dedicated single-writer worker thread.
  - `commands.rs` — Tauri v2 IPC commands, tray management, global hotkeys, clipboard copy, and autostart.
- **Thin JS UI (`ui/`)**:
  - `overlay.html` / `overlay.css` / `overlay.js` — Compact hidden-by-default floating Quick Overlay (`Enter` copies & hides, `Escape` / blur dismisses, `Ctrl+P` pins, `Del` deletes).
  - `settings.html` / `settings.css` / `settings.js` — On-demand History & Settings window (destroyed on close to minimize idle memory).

## Local-Only Privacy Guarantees

- Zero outbound network capability: `src-tauri/capabilities/default.json` grants no HTTP, fetch, shell, or arbitrary filesystem permissions, and the WebView CSP sets `connect-src 'none'`.
- Encrypted at rest via SQLite3 Multiple Ciphers (ChaCha20) with a 256-bit random key stored in the native OS credential store.
- Self-excluded by process ID: Draftkeep never captures its own overlay or settings inputs.
- Immediate panic wipes: **Wipe Last 5 Minutes** and **Wipe All History** purge entries, clear matching in-memory buffers, rebuild FTS5 (on Wipe All), and truncate the WAL.

## Default Hotkeys

| Action | Default Shortcut |
| :--- | :--- |
| Toggle Quick Overlay | `CmdOrCtrl+Shift+M` |
| Pause / Resume Capture | `CmdOrCtrl+Shift+P` |

Both shortcuts are configurable in **History & Settings -> Storage & Hotkeys**.

## Build & Test Commands

```sh
# Run pure Rust unit & integration tests (includes encryption + WAL benchmark)
cargo test --lib --manifest-path src-tauri/Cargo.toml

# Type-check full Tauri backend
cargo check --manifest-path src-tauri/Cargo.toml

# Build desktop binary (debug)
cargo build --manifest-path src-tauri/Cargo.toml

# Launch via Tauri CLI (requires @tauri-apps/cli or cargo-tauri)
cargo tauri dev
```

## Platform Setup Notes

- **Windows**: Uses user-session UI Automation + non-blocking `WH_KEYBOARD_LL` + `ToUnicodeEx` layout-aware fallback. Unsigned binaries registering global keyboard hooks may trigger heuristic antivirus warnings; Authenticode-sign release builds.
- **macOS**: Requires Accessibility and Input Monitoring TCC permissions (and Developer ID signing + notarization for distribution). Full `AXUIElement` / `CGEventTap` implementation and runtime verification must be completed on a macOS host.
- **Linux**: Wayland v1 runs in **AT-SPI2-only** mode with zero elevated permissions or udev rules. X11 combines AT-SPI2 with X11 session detection; full XInput2/XRecord fallback loop and runtime verification must be completed on a Linux host.

See [docs/platform-notes.md](docs/platform-notes.md) for detailed checklists and measured benchmark numbers.
