# Platform Notes & Verification Guide

## Windows (Verified Host Build)
- **Capture backend**: `src-tauri/src/capture/windows.rs` (`WH_KEYBOARD_LL` + `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` on a dedicated non-blocking hook thread; `IUIAutomation` `ValuePattern` / `TextPattern` + `CurrentIsPassword()` + `ToUnicodeEx` layout-aware fallback on an off-hook MTA worker thread).
- **Permissions**: Standard user-session APIs; no elevation required.
- **Antivirus / Code Signing**: Unsigned binaries registering `WH_KEYBOARD_LL` may trigger heuristic AV alerts (e.g., Windows Defender). Release builds should be Authenticode-signed.
- **Encrypted SQLite (`sqlite3mc-src`)**: Compiles statically via `cc` with ChaCha20-Poly1305, FTS5, WAL, `secure_delete = ON`, and `temp_store = MEMORY` — zero OpenSSL or Perl requirement on Windows.
- **Measured WAL commit latency** (debug build on host):
  - `synchronous = NORMAL`: `0.24 ms/char`
  - `synchronous = FULL`: `0.61 ms/char` (chosen default for power-loss durability)
- **Chromium / Electron lazy accessibility**: Reading `TextPattern` / `ValuePattern` on Chromium/Electron controls may incur initial lazy-tree activation latency on the first query. Verify Notepad, Chrome, Discord/Slack/VS Code, a password input, and Windows Terminal (default-excluded).

## macOS (Requires macOS Host / CI Runner)
- **Capture backend**: `src-tauri/src/capture/macos.rs` (permission checks for `AXIsProcessTrusted()` and `CGPreflightListenEventAccess()`, plus `IsSecureEventInputEnabled()` monitoring).
- **Remaining platform implementation**: Full `AXUIElement` text/role inspection (`AXSecureTextField`) and listen-only `CGEventTap` event loop must be completed and compile/runtime-verified on a macOS host.
- **Manual verification checklist (on macOS)**:
  1. First launch prompts/reports missing Accessibility and Input Monitoring TCC grants gracefully without crashing.
  2. Granting both switches status to `hybrid_full`.
  3. Password prompts / Terminal Secure Keyboard Entry trigger Secure Input notice and suppress capture.
  4. Test TextEdit, Safari/Chrome, a password field, and Terminal.app (default-excluded).
- **Distribution**: Requires Apple Developer ID signing and notarization.

## Linux (Requires Linux Host / CI Runner)
- **Wayland (`src-tauri/src/capture/linux_wayland.rs`)**: AT-SPI2-only via pure-Rust `atspi` (`TextChangedEvent`, `TextProxy`, `Role::PasswordText`, `State::Protected`). Reports `CaptureMode::AccessibilityOnly`. Requires zero elevated permissions or udev rules.
- **X11 (`src-tauri/src/capture/linux_x11.rs`)**: Reuses the AT-SPI2 stream and connects to X11 via `x11rb`. Full XInput2/XRecord fallback event loop remains to be completed and compile/runtime-verified on an X11 Linux host.
- **Session selection**: Runtime switch via `WAYLAND_DISPLAY` / `XDG_SESSION_TYPE`.
- **Manual verification checklist (on Linux)**:
  1. On Wayland: confirm Settings Diagnostics shows `accessibility_only` mode with no elevation prompt.
  2. Test GTK/Qt/Firefox/Chromium editable fields and password inputs (`ROLE_PASSWORD_TEXT` dropped).
  3. Verify GNOME Terminal / Konsole / Alacritty are excluded by default.
