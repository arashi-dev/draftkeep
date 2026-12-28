<!-- OpenGraph / Telegram / Discord / X Social Preview: upload docs/assets/social-preview.png (1280x640) in GitHub Settings -> Social preview -->

<div align="center">

<img src="docs/assets/social-preview.png" alt="DraftKeep — Local-only, encrypted safekeeping for everything you type" width="100%" />

<br />

**Stop losing what you type.** Drafts, messages, and snippets stay saved and encrypted on your device — no `Ctrl+C`, no cloud, no accounts.

<br />

[![Release](https://img.shields.io/github/v/release/arashi-dev/draftkeep?include_prereleases&style=flat-square&color=10b981&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/arashi-dev/draftkeep/ci.yml?branch=main&style=flat-square&label=ci&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-27272a?style=flat-square&labelColor=18181b)](#platform-support)
[![Encryption](https://img.shields.io/badge/encryption-ChaCha20--Poly1305-10b981?style=flat-square&labelColor=18181b)](#privacy--security)
[![License](https://img.shields.io/badge/license-MIT-3f3f46?style=flat-square&labelColor=18181b)](LICENSE)

<sub>
  <a href="https://github.com/arashi-dev/draftkeep/releases/latest"><strong>Download</strong></a> ·
  <a href="#quick-overlay">Quick Overlay</a> ·
  <a href="#android">Android</a> ·
  <a href="#privacy--security">Security</a> ·
  <a href="#build--release">Build</a>
</sub>

</div>

<br />

## Contents

- [Why DraftKeep](#why-draftkeep)
- [Quick Overlay](#quick-overlay)
- [Android](#android)
- [Privacy & Security](#privacy--security)
- [Platform Support](#platform-support)
- [Build & Release](#build--release)
- [License](#license)

---

## Why DraftKeep

Crashed tabs, accidental clears, and messages deleted right after sending shouldn't erase your work. DraftKeep captures text continuously into a local encrypted database built with **Tauri v2**, **Rust**, and **React**.

<p align="center">
  <img src="docs/assets/hero-showcase.jpg" alt="DraftKeep desktop Quick Overlay and Android companion app" width="100%" />
</p>

- **Zero-effort snapshots** — freezes immutable drafts on `Enter`/`Ctrl+Enter`, clears, shrinks, focus switches, and idle timeouts.
- **Instant search** — full-text FTS5 lookup across recovered drafts, apps, and window titles.
- **Smart retention** — 7-day expiry, 500 entries/app (`0` = unlimited), and 250 MB cap; pinned items and live drafts are always spared.
- **Low idle footprint** — Settings window is destroyed on close; Quick Overlay stays hidden until summoned.

---

## Quick Overlay

Hit `CmdOrCtrl+Shift+M` anywhere to search, filter (`All`, `Pinned`, `Live`), preview, and copy recovered text without breaking flow.

<p align="center">
  <img src="docs/assets/mockup-overlay.jpg" alt="DraftKeep Quick Overlay split-pane mockup" width="100%" />
</p>

| Shortcut | Action |
| :--- | :--- |
| `CmdOrCtrl+Shift+M` | Toggle Quick Overlay *(configurable)* |
| `CmdOrCtrl+Shift+P` | Pause / resume capture *(configurable)* |
| `↑` / `↓` · `Enter` | Navigate results · copy & hide |
| `Ctrl+P` · `Del` · `Esc` | Pin entry · delete · dismiss |

---

## Android

No custom keyboard required. DraftKeep runs as an OS-managed `AccessibilityService` backed by the same Rust core, with a contextual floating pill that appears only on allowed, non-password text fields.

<p align="center">
  <img src="docs/assets/mockup-android.jpg" alt="DraftKeep Android history app and contextual floating pill with FLAG_SECURE quick sheet" width="100%" />
</p>

- **Contextual floating pill** — draggable `TYPE_ACCESSIBILITY_OVERLAY` (no draw-over-apps permission needed).
- **Screenshot-protected quick sheet** — sets `FLAG_SECURE` and filters drafts to the active app by default.
- **Quick Settings tiles & selection menu** — one-tap **Pause / Resume**, **Open DraftKeep**, and `ACTION_PROCESS_TEXT` lookup.
- **Strictly offline release APK** — omits `INTERNET`, `ACCESS_LOCAL_NETWORK`, `WAKE_LOCK`, and `POST_NOTIFICATIONS` (enforced in release CI via `aapt2 dump permissions`). Opening the Releases link hands off to your system browser instead of making in-app network requests.
- **Sideloaded APK** — distributed via GitHub Releases. Installing an APK that declares `BIND_ACCESSIBILITY_SERVICE` from a browser or file manager can trigger Google Play Protect's **Enhanced Fraud Protection** block ("Got it" only): install via `adb install -r <apk>`, temporarily pause **Play Store → Play Protect → Scan apps with Play Protect**, or use a Shizuku-backed installer (see [Android notes](docs/platform-notes.md#android-sideloaded-apk-via-github-releases)). On Android 13+, also enable **App Info → ⋮ → Allow restricted settings** before turning on Accessibility.

---

## Privacy & Security

Drafts, history, and settings never leave your device. The WebView runs under `connect-src 'none'` with zero HTTP, shell, or arbitrary filesystem permissions.

<p align="center">
  <img src="docs/assets/architecture-privacy.jpg" alt="DraftKeep local-only privacy gate and ChaCha20-Poly1305 encryption pipeline" width="100%" />
</p>

| Layer | Guarantee |
| :--- | :--- |
| **Encryption** | Statically linked SQLite3 Multiple Ciphers (`ChaCha20-Poly1305`), WAL (`synchronous = FULL`), `secure_delete = ON`, `temp_store = MEMORY`. |
| **Key Storage** | 256-bit random key in OS credential store (Windows Credential Manager, macOS Keychain, Linux Secret Service) or `AndroidKeyStore` (StrongBox/TEE, `allowBackup="false"`). Refuses plaintext fallback. |
| **Privacy Gate** | Hard drops for password fields, macOS Secure Input, self-PID / `com.draftkeep.app`, and Android 14+ `accessibilityDataSensitive`. Default exclusions for password managers, terminals, and incognito titles. |
| **Panic Wipes** | **Wipe Last 5 Minutes** and **Wipe All History** clear entries, purge memory buffers, rebuild FTS5, and truncate the WAL. |
| **Updates** | Desktop checks are optional (toggle in **Settings → Updates**), verify Ed25519 signatures, and fetch only GitHub Releases metadata. |

See [SECURITY.md](SECURITY.md) for the vulnerability disclosure policy and full threat model.

---

## Platform Support

[![Latest release](https://img.shields.io/github/v/release/arashi-dev/draftkeep?include_prereleases&style=flat-square&label=latest&color=10b981&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/arashi-dev/draftkeep/total?style=flat-square&color=27272a&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases)

Latest version: **[v0.1.0](https://github.com/arashi-dev/draftkeep/releases/tag/v0.1.0)** — grab the installer for your platform below, or browse [all releases](https://github.com/arashi-dev/draftkeep/releases).

| Platform | Download (`v0.1.0`) | Capture Backend | Status |
| :--- | :--- | :--- | :--- |
| **Windows** (`x64`) | [![Download NSIS .exe](https://img.shields.io/badge/download-NSIS%20.exe-10b981?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_x64-setup.exe) [![Download .msi](https://img.shields.io/badge/download-.msi-27272a?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_x64_en-US.msi) | UI Automation + `WH_KEYBOARD_LL` fallback | Verified host build |
| **macOS** (`ARM64` & `x64`) | [![Download ARM64 .dmg](https://img.shields.io/badge/download-ARM64%20.dmg-10b981?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_aarch64.dmg) [![Download x64 .dmg](https://img.shields.io/badge/download-x64%20.dmg-27272a?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_x64.dmg) | TCC checks + Secure Input monitoring | `AXUIElement` / `CGEventTap` loop pending host verification |
| **Linux (Wayland)** (`x64`) | [![Download AppImage](https://img.shields.io/badge/download-AppImage-10b981?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_amd64.AppImage) [![Download .deb](https://img.shields.io/badge/download-.deb-27272a?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep_0.1.0_amd64.deb) [![Download .rpm](https://img.shields.io/badge/download-.rpm-27272a?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/download/v0.1.0/Draftkeep-0.1.0-1.x86_64.rpm) | AT-SPI2-only (no elevated permissions) | AppImage supports in-app self-update |
| **Linux (X11)** (`x64`) | Same Linux packages above | AT-SPI2 + X11 session detection | XInput2/XRecord fallback loop pending host verification |
| **Android** (`universal`, `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64`) | [![Download APK](https://img.shields.io/badge/download-APK%20(latest)-27272a?style=flat-square&labelColor=18181b)](https://github.com/arashi-dev/draftkeep/releases/latest) | `AccessibilityService` + floating pill | Sideloaded signed APKs via GitHub Releases *(publishing starts next release build)* |

> OS code signing (Windows Authenticode / macOS notarization) is not yet enabled on `v0.1.0`. Android releases publish signed APKs for all four ABIs plus `universal` alongside `SHA256SUMS-android.txt`. See [docs/platform-notes.md](docs/platform-notes.md) for setup checklists and measured WAL benchmarks (`0.61 ms/char` with `synchronous = FULL`).

---

## Build & Release

```sh
# Develop (desktop Tauri app + Vite dev server)
npm run dev

# Verify frontend & Rust core
npm run typecheck
cargo test --lib --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml

# Bump all 5 version manifests together & trigger release CI
npm run release:bump -- 0.2.0
git commit -am "chore(release): bump version to 0.2.0"
git tag v0.2.0 && git push origin main --tags
```

---

## License

Released under the [MIT License](LICENSE). © 2026 Arash.
