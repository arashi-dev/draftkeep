# Tasks

## 1. Manifests, Tauri Config & Capability ACL

- [x] 1.1 Update `package.json` (`"name": "draftkeep"`, `"description": "Local-only, encrypted cross-platform safekeeping for everything you type, built with Tauri v2 and Rust."`) and refresh `package-lock.json` via `npm install --package-lock-only` (falling back to updating both `"name"` fields if offline); verify `package.json` and `package-lock.json` report `draftkeep` with zero dependency version changes.
- [x] 1.2 Update `src-tauri/Cargo.toml` (`name = "draftkeep"`, `[lib] name = "draftkeep_lib"`, `description = "Local-only, encrypted cross-platform safekeeping for everything you type."`), `src-tauri/tauri.conf.json` (`productName: "Draftkeep"`, `identifier: "com.draftkeep.app"`, overlay window `title: "Draftkeep"`), and `src-tauri/capabilities/default.json` description (`Typing Mirror` → `Draftkeep`); verify `src-tauri/tauri.conf.json` retains `connect-src 'none'` and `default.json` adds zero network, shell, or arbitrary filesystem permissions.

## 2. Rust Core & Test Fixtures

- [x] 2.1 Update Rust runtime identifiers and user-facing strings:
  - `src-tauri/src/main.rs`: `typing_mirror_lib::run()` → `draftkeep_lib::run()`.
  - `src-tauri/src/keychain.rs`: `KEYRING_SERVICE` `com.typingmirror.app` → `com.draftkeep.app`.
  - `src-tauri/src/commands.rs`: `TRAY_ID` `typing-mirror-tray` → `draftkeep-tray`, tooltips `Draftkeep (Paused)` / `Draftkeep (Active)`, Settings title `Draftkeep — History & Settings`.
  - `src-tauri/src/lib.rs`: DB filename `typing-mirror.db` → `draftkeep.db`, menu item `Quit Draftkeep`, tooltips `Draftkeep (Paused)` / `Draftkeep (Active)`, panic message `error while running draftkeep application`.
  - `src-tauri/src/capture/macos.rs`: accessibility and input-monitoring guidance strings (`Typing Mirror` → `Draftkeep`).
  Verify with `cargo check --offline --manifest-path src-tauri/Cargo.toml` (or without `--offline` if needed) that compilation succeeds and `src-tauri/Cargo.lock` updates `typing-mirror` → `draftkeep` (and gitignored `src-tauri/gen/schemas/capabilities.json` regenerates).
- [x] 2.2 Rename worker thread names (`typing-mirror-*` → `draftkeep-*`) across `src-tauri/src/pipeline.rs` and `src-tauri/src/capture/{windows,macos,linux_x11,linux_wayland}.rs`, update the self-exclusion fixture (`typing-mirror` / `typing-mirror.exe` → `draftkeep` / `draftkeep.exe`) in `src-tauri/src/privacy.rs`, and update temp-dir/DB fixtures (`typing-mirror-{cfg,pipe,ret,db}-` → `draftkeep-{cfg,pipe,ret,db}-`, `mirror.db` → `draftkeep.db`) in `src-tauri/src/{config,pipeline,retention,storage}.rs`; verify `cargo test --lib --manifest-path src-tauri/Cargo.toml` passes all unit tests.

## 3. Frontend, Docs & Legacy UI Coordination

- [x] 3.1 Update HTML entrypoints and theme storage key: `overlay.html` (`<title>Draftkeep</title>`), `settings.html` (`<title>Draftkeep — History &amp; Settings</title>`), `public/theme-init.js` (`"typing-mirror-theme"` → `"draftkeep-theme"`), and `src/lib/theme.ts` (`THEME_STORAGE_KEY = "draftkeep-theme"`); verify both scripts reference the exact same key `"draftkeep-theme"`.
- [x] 3.2 Update visible brand strings (`Typing Mirror` → `Draftkeep`) in `src/settings/SettingsApp.tsx`, `src/settings/PrivacyTab.tsx`, `src/settings/DiagnosticsTab.tsx`, and `src/settings/StorageTab.tsx` (leaving `CmdOrCtrl+Shift+M` and generic `"typing"` wording untouched); verify `npx tsc --noEmit` and `npm run ui:build` succeed cleanly.
- [x] 3.3 Update `README.md` branding (`# Draftkeep`, intro copy, self-exclusion bullet; leaving `CmdOrCtrl+Shift+M` intact) and, if `ui/overlay.html` / `ui/settings.html` still exist on disk, update their `<title>` and `.brand-name` text to `Draftkeep` (without deleting `ui/`); verify `README.md` contains no `Typing Mirror` / `typing-mirror` references.

## 4. Integration Verification & Residual Audit

- [x] 4.1 Run a case-insensitive repo scan for `typing[-_ ]?mirror|TypingMirror|typing\.mirror|mirror\.db` (excluding `.git/`, `src-tauri/target/`, `node_modules/`, `dist/`, `src-tauri/gen/`, and historical `openspec/changes/{build-typing-mirror,modernize-ui-shadcn}/`) and confirm zero active-code hits remain.
- [x] 4.2 Run full build verification (`npx tsc --noEmit`, `npm run ui:build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --lib --manifest-path src-tauri/Cargo.toml`) and verify `dist/overlay.html`, `dist/settings.html`, and `dist/theme-init.js` reflect `Draftkeep` / `draftkeep-theme` with zero external URLs or `data:` font URIs.
- [ ] 4.3 Launch the renamed app (`npm run dev` or built binary) to manually confirm tray tooltip (`Draftkeep (Active)` / `Draftkeep (Paused)`), tray menu (`Quit Draftkeep`), Quick Overlay & Settings window titles, `draftkeep.db` creation under the `com.draftkeep.app` data dir, and self-exclusion inside Overlay/Settings.

## Workflow follow-up

- Optionally migrate any existing local dev data (`config.json`, `typing-mirror.db`, and keyring secret `com.typingmirror.app`) using the manual steps in `design.md`.
- Note separately if the root workspace folder name (`typing-mirror`), Git remote, or default summon hotkey (`CmdOrCtrl+Shift+M`) should ever be renamed later.
- Archive `rename-to-draftkeep` with `/openspec-archive-change` once applied and verified.
