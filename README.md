# Draftkeep

A local-only, encrypted cross-platform safekeeping tool for everything you type, built with **Tauri v2**, **Rust**, and **React**.

Draftkeep persists text as you type so drafts and sent messages survive app crashes, unexpected reloads, deletions right after sending, and accidental clears — without waiting for an explicit `Copy` command.

## Architecture

- **Rust Core (`src-tauri/src/`)**:
  - `capture/` — Hybrid `CaptureBackend` trait (Accessibility-first + hook fallback on Windows/macOS/X11; AT-SPI2-only on Linux Wayland v1).
  - `config.rs` — Versioned JSON configuration with atomic writes, glob validation, and corrupt-file recovery.
  - `privacy.rs` — Tiered default safety gate (self-PID exclusion, global pause, mandatory OS password/Secure Input drop, explicit blocklist, toggleable default exclusions for password managers, terminals, and incognito windows).
  - `sessionizer.rs` — Live draft tracking with the non-empty-to-empty freeze invariant and immutable snapshots on `Enter`/`Ctrl+Enter`, clear/shrink, focus switch, and configurable idle timeout.
  - `keychain.rs` — OS credential store integration (`keyring` v3: Windows Credential Manager, macOS Keychain, Linux Secret Service). Refuses plaintext fallback if unavailable.
  - `storage.rs` — Statically linked SQLite3 Multiple Ciphers (`sqlite3mc-src`, ChaCha20-Poly1305) + WAL (`synchronous = FULL`) + `secure_delete = ON` + `temp_store = MEMORY` + FTS5 (`unicode61`).
  - `retention.rs` — Automated 7-day (1 week) default expiry sweep and 500-entries-per-app cap (`0` = unlimited for either, sparing pinned entries and active live drafts), plus max DB size cap pruning.
  - `pipeline.rs` — Bounded event channel and dedicated single-writer worker thread.
  - `commands.rs` — Tauri v2 IPC commands, tray management, global hotkeys, clipboard copy, and autostart.
- **Thin JS UI (`ui/`)**:
  - `overlay.html` / `overlay.css` / `overlay.js` — Compact hidden-by-default floating Quick Overlay (`Enter` copies & hides, `Escape` / blur dismisses, `Ctrl+P` pins, `Del` deletes).
  - `settings.html` / `settings.css` / `settings.js` — On-demand History & Settings window (destroyed on close to minimize idle memory).

## Local-Only Privacy Guarantees

- **Local-first privacy**:
  - Typing data, drafts, and configuration never leave your device.
  - `src-tauri/capabilities/default.json` grants no HTTP, fetch, shell, or arbitrary filesystem permissions to the WebView, and the WebView CSP keeps `connect-src 'none'`.
  - The Rust backend optionally performs signed update checks against GitHub Releases (toggleable under **History & Settings -> Updates**).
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

# Launch via Tauri CLI (uses local @tauri-apps/cli)
npm run dev
```

## Releases, Versioning & Auto-Updates

All desktop platforms are built via GitHub Actions:
- `.github/workflows/ci.yml` — runs frontend typecheck/build plus Rust unit tests and `cargo check` across Windows, macOS, and Linux on pushes/PRs to `main`.
- `.github/workflows/release.yml` — triggered on `v*` tags (or manual dispatch), verifies the tag matches all version manifests, builds signed installers for Windows x64 (NSIS + MSI), macOS ARM64 & x64, and Linux x64 (AppImage, `.deb`, `.rpm`), and publishes `latest.json` for `tauri-plugin-updater`.

To cut a new release (requires `TAURI_SIGNING_PRIVATE_KEY` and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in GitHub repository secrets):

```sh
# Bump package.json, package-lock.json, src-tauri/tauri.conf.json, Cargo.toml, and Cargo.lock
npm run release:bump -- 0.2.0

# Commit, tag, and push to trigger the release workflow
git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "chore(release): bump version to 0.2.0"
git tag v0.2.0
git push origin main --tags
```

Verify manifest sync at any time with:

```sh
npm run release:check -- v0.1.0
```

> **Note:** On Linux, in-app self-update works for **AppImage** builds; `.deb` and `.rpm` installs direct users to the GitHub Release page. OS code signing (Windows Authenticode / macOS notarization) is not yet enabled for `v0.1.0`.

## Platform Setup Notes

- **Windows**: Uses user-session UI Automation + non-blocking `WH_KEYBOARD_LL` + `ToUnicodeEx` layout-aware fallback. Unsigned binaries registering global keyboard hooks may trigger heuristic antivirus warnings; Authenticode-sign release builds.
- **macOS**: Requires Accessibility and Input Monitoring TCC permissions (and Developer ID signing + notarization for distribution). Full `AXUIElement` / `CGEventTap` implementation and runtime verification must be completed on a macOS host.
- **Linux**: Wayland v1 runs in **AT-SPI2-only** mode with zero elevated permissions or udev rules. X11 combines AT-SPI2 with X11 session detection; full XInput2/XRecord fallback loop and runtime verification must be completed on a Linux host.

See [docs/platform-notes.md](docs/platform-notes.md) for detailed checklists and measured benchmark numbers.
