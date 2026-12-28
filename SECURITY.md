# Security Policy

DraftKeep handles sensitive user input locally. Security and privacy regressions are treated as high priority.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` (latest release) | Yes |
| Older tags | No |

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through [GitHub Private Vulnerability Reporting](https://github.com/arashi-dev/draftkeep/security/advisories/new). Include:

- Affected version and platform (Windows, macOS, Linux Wayland/X11, or Android)
- Clear reproduction steps or a minimal proof of concept
- Expected vs. actual behavior (especially for privacy-gate bypasses, encryption, or key storage issues)

You can expect an initial response within **7 days**, followed by a coordinated fix and disclosure plan once confirmed.

## Core Security Guarantees & Threat Model

- **Local-only storage**: Drafts, history, and configuration never leave your device. The WebView runs with `connect-src 'none'` and minimal Tauri capabilities (no HTTP, shell, or arbitrary filesystem access). Android release APKs additionally omit `android.permission.INTERNET`, `ACCESS_LOCAL_NETWORK`, `WAKE_LOCK`, and `POST_NOTIFICATIONS` (CI-enforced via `aapt2 dump permissions`), keeping only `RECEIVE_BOOT_COMPLETED` for optional launch-on-boot; opening GitHub Releases on Android hands the URL off to the system browser via OS `ACTION_VIEW` intent rather than making in-app network requests.
- **Encryption at rest**: Statically linked SQLite3 Multiple Ciphers (`ChaCha20-Poly1305`) with `WAL` (`synchronous = FULL`), `secure_delete = ON`, and `temp_store = MEMORY`.
- **Fail-closed key management**:
  - **Desktop**: 256-bit random master key stored in the native OS credential store (Windows Credential Manager, macOS Keychain, Linux Secret Service). No plaintext fallback if unavailable.
  - **Android**: 256-bit random key wrapped with a non-exportable AES-256-GCM key in `AndroidKeyStore` (StrongBox with TEE fallback), stored in `noBackupFilesDir`, with cloud backups and device transfers disabled (`android:allowBackup="false"`).
- **Mandatory exclusions**: Self-PID / `com.draftkeep.app` exclusion, global pause, OS password / Secure Input drops, default exclusions for password managers, terminals, and incognito titles, and Android 14+ `accessibilityDataSensitive` compliance.
- **Signed updates**: Desktop auto-updates verify Ed25519 signatures before installing. Update checks are optional and only query GitHub Releases metadata — never typing data or settings.
- **Known out-of-scope / platform notes**:
  - Local malware or privileged processes running under your own OS user account or with root/administrator access.
  - Physical-device debug builds include `tauri-plugin-mcp-bridge` behind `#[cfg(debug_assertions)]` on `127.0.0.1:9223`. Scoping `"mcp-bridge:default"` out of release capability ACLs is tracked as a pre-release hardening item.
  - OS code signing (Windows Authenticode / macOS notarization) is not yet enabled on `v0.1.0`.
