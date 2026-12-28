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
- **Launch on startup**:
  - Enabled by default (`AppConfig::autostart = true`). On first **release** launch (`!config.json` and `#[cfg(not(debug_assertions))]`), DraftKeep registers once via `tauri-plugin-autostart` under the display name `DraftKeep` and persists `config.json` (saving `autostart: false` if OS registration fails). Debug builds (`tauri dev`) never auto-register.
  - Subsequent launches never call `enable()` automatically, so disabling `DraftKeep` in Windows Task Manager (`Explorer\StartupApproved\Run`) or macOS Login Items is preserved.
  - `get_config()` reconciles `autostart` with live `app.autolaunch().is_enabled()`, `SettingsApp.tsx` refreshes config on entering the Storage tab, and `update_config()` diffs against the live OS state so saving unrelated settings never re-enables a Task Manager override (flipping the switch back ON in Settings does clear the override).
  - *Elevated launch note*: `tauri-plugin-autostart` uses `WindowsEnableMode::Dynamic` (writes `HKCU\...\Run` normally, `HKLM\...\Run` only if first launch runs elevated).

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
- **Launch on startup limitation**: `auto-launch 0.6.1`'s `is_enabled()` only checks whether `~/.config/autostart/DraftKeep.desktop` exists and does not inspect `Hidden=true` or `X-GNOME-Autostart-enabled=false` written by some desktop startup managers.
- **Manual verification checklist (on Linux)**:
  1. On Wayland: confirm Settings Diagnostics shows `accessibility_only` mode with no elevation prompt.
  2. Test GTK/Qt/Firefox/Chromium editable fields and password inputs (`ROLE_PASSWORD_TEXT` dropped).
  3. Verify GNOME Terminal / Konsole / Alacritty are excluded by default.

## Android (Sideloaded APK via GitHub Releases)
- **Architecture**: Single APK combining the on-demand Tauri v2 React WebView (`MainActivity` loading `mobile.html` via `src-tauri/tauri.android.conf.json`) with the OS-managed `DraftkeepAccessibilityService` (Kotlin). Both share one lazy process-singleton Rust `CoreRuntime` (`src-tauri/src/runtime.rs`) over JNI (`src-tauri/src/android_jni.rs`).
- **Capture & privacy**:
  - `DraftkeepAccessibilityService` captures editable non-password text (`TYPE_VIEW_TEXT_CHANGED`, `TYPE_VIEW_FOCUSED`, `TYPE_VIEW_CLICKED`, `TYPE_WINDOW_STATE_CHANGED`, throttled content updates) using `CaptureMode::AccessibilityOnly` — no custom keyboard required.
  - Password fields (`isPassword` + `inputType` password variations) are dropped immediately without debounce.
  - Placeholder/hint text (`isShowingHintText()` and `hintText` equality check) is treated as empty.
  - Non-empty → empty transitions wait 300 ms before emitting empty state to prevent transient layout/IME churn from prematurely freezing active drafts.
  - Android 14+ views marked `accessibilityDataSensitive` are hidden by the OS and respected automatically (`android:isAccessibilityTool="false"`).
  - Mobile browsers rarely expose "Incognito" in accessibility window titles; rely on explicit blocklist rules or OS privacy boundaries when needed.
  - Self-exclusion matches `app_id == "com.draftkeep.app"` alongside `self_pid`.
- **Key storage & backup exclusion**:
  - 256-bit DB master key generated in Rust (`getrandom`), wrapped with a non-exportable AES-256-GCM key in `AndroidKeyStore` (StrongBox with TEE fallback), and stored under `context.noBackupFilesDir`.
  - Fails closed (starts paused, refuses plaintext fallback) if Keystore is unavailable or locked before first unlock.
  - `android:allowBackup="false"`, `res/xml/data_extraction_rules.xml`, and `res/xml/backup_rules.xml` exclude app data, DB, WAL, config, and wrapped key material from cloud backup and device transfer.
- **Contextual floating pill, Quick Settings tiles & selection bar**:
  - Draggable `TYPE_ACCESSIBILITY_OVERLAY` floating pill (no `SYSTEM_ALERT_WINDOW` permission) shown only on allowed, non-password editable focus; hidden immediately when paused, in `com.draftkeep.app`, on excluded apps, or on sensitive fields.
  - Expanded native Kotlin quick-history sheet sets `FLAG_SECURE` (blocked from screenshots/recordings), defaults to active `packageName` filter with an `All apps` toggle, and inserts via `ACTION_SET_TEXT` when empty (clipboard fallback) or copies with explicit `Replace` when non-empty.
  - Includes **Open DraftKeep** and **Pause / Resume** Quick Settings tiles plus `ACTION_PROCESS_TEXT` text-selection integration.
- **Cross-compilation notes**:
  - `src-tauri/build.rs` checks `CARGO_CFG_TARGET_FAMILY == "unix"` for `HAVE_USLEEP=1` and sets `SQLITE3MC_OMIT_AES_HARDWARE_SUPPORT=1` + `HAVE_CIPHER_AEGIS=0` on Android (DraftKeep uses ChaCha20-Poly1305) so `sqlite3mc` compiles cleanly with NDK 23.1 (`aarch64-linux-android` API 24).
- **Zero-network release manifest**:
  - Release APKs omit `android.permission.INTERNET`, `android.permission.ACCESS_LOCAL_NETWORK`, `android.permission.WAKE_LOCK`, and `android.permission.POST_NOTIFICATIONS`, and exclude `tauri-plugin-notification` broadcast receivers (including `directBootAware="true"` `LocalNotificationRestoreReceiver` / `LOCKED_BOOT_COMPLETED`). Only `RECEIVE_BOOT_COMPLETED` (for `BootReceiver` launch-on-boot) and AndroidX's signature-level `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` remain.
  - `src-tauri/gen/android/app/src/main/AndroidManifest.xml` omits `INTERNET`; `src/debug/AndroidManifest.xml` re-adds `INTERNET` strictly for `tauri android dev` live-reload against Vite; and `src/release/AndroidManifest.xml` declares `INTERNET` with `tools:node="remove"` so future transitive dependencies cannot re-introduce it silently. Do not re-add `INTERNET` to `src/main/AndroidManifest.xml`.
  - Release CI (`.github/workflows/release.yml`, `build-android`) runs `aapt2 dump permissions` on all five APKs and fails if any forbidden permission appears. Users can verify any downloaded APK locally with `aapt2 dump permissions DraftKeep_<version>_<abi>.apk` or Android **App Info**.
  - **Updates -> Open Releases** hands the GitHub Releases URL off to the system browser via OS `ACTION_VIEW` intent (`tauri-plugin-opener`) rather than performing in-app network requests.
- **Onboarding & OEM notes (sideloaded APKs)**:
  - **Google Play Protect Enhanced Fraud Protection (install-time block)**: Because DraftKeep declares `BIND_ACCESSIBILITY_SERVICE`, installing a signed release APK directly from a browser, messaging app, or **Downloads** can trigger a hard Play Protect block (*"App blocked to protect your device — This app can request access to sensitive data"*, with only a **Got it** button). Removing `INTERNET` proves DraftKeep is offline but does not remove this Play Protect check. Use one of:
    1. **ADB (recommended for testing/power users):** `adb install -r DraftKeep_<version>_arm64-v8a.apk` (shell installs bypass Play Protect's internet-sideloading block).
    2. **Temporary Play Protect toggle:** **Play Store → profile icon → Play Protect → Settings (gear) →** turn off **Scan apps with Play Protect**, install the APK, then re-enable Play Protect immediately. *(If the toggle is unavailable/locked, check whether Google's Advanced Protection Program is enabled on the account.)*
    3. **On-device without a PC:** **Shizuku** paired with a Shizuku-backed installer (such as *Install with Options* or *InstallerX*), which installs via local ADB.
  - **Android 13+ Restricted Settings**: After installing an APK from GitHub Releases, open **App Info -> menu (⋮) -> Allow restricted settings** before enabling DraftKeep under **Settings -> Accessibility**.
  - **Samsung One UI / OEM battery killers**: Set DraftKeep battery usage to **Unrestricted** so the OS does not stop `DraftkeepAccessibilityService` in the background.
- **Launch on boot / package update**:
  - Supersedes the earlier autostart-hiding note in `add-android-mobile-support`: `Storage` exposes **Start automatically after reboot** (`supports_autostart = true` on desktop and Android; `false` only on iOS).
  - `BootReceiver` (`RECEIVE_BOOT_COMPLETED`, `android:directBootAware="false"`, `android:exported="true"`) handles post-unlock `ACTION_BOOT_COMPLETED` and `ACTION_MY_PACKAGE_REPLACED` using `goAsync()` on a daemon thread, never launching an Activity.
  - Because `AndroidKeystoreHelper` stores the wrapped DB key in Credential-Encrypted `noBackupFilesDir`, Direct Boot (`LOCKED_BOOT_COMPLETED`) before first unlock is intentionally excluded.
  - `BootStartupPrefs` reads `"autostart"` directly from `noBackupFilesDir/config/config.json` (defaulting to `true` when absent/unparseable) before loading `libdraftkeep_lib.so`. When `false`, `BootReceiver` exits without initializing Rust, and `DraftkeepAccessibilityService` enforces a once-per-boot paused capture gate (keyed on `Settings.Global.BOOT_COUNT` in `draftkeep_boot_prefs`) before reporting connected so capture and the floating pill stay paused until the user opens `MainActivity` or resumes via the Quick Settings tile or UI (without overriding later manual pauses, and without false boot-pauses during the current boot).
  - Android never delivers `BOOT_COMPLETED` to force-stopped apps or apps never opened once.
- **Physical-device debug workflow (`tauri` MCP bridge)**:
  - `tauri-plugin-mcp-bridge` is registered behind `#[cfg(debug_assertions)]` bound to `127.0.0.1:9223`. Forward USB traffic via `adb forward tcp:9223 tcp:9223` before starting `driver_session`.
  - Follow-up before public release signing: move `"mcp-bridge:default"` out of release capability ACLs in `src-tauri/capabilities/default.json` and finalize deterministic Android `versionCode` derivation in `scripts/bump-version.mjs`.
- **Distribution & updates**: Signed APKs distributed via GitHub Releases (Play Store restricts non-disability `AccessibilityService`); in-app Updates tab on Android is link-only and opens official DraftKeep GitHub Releases.
