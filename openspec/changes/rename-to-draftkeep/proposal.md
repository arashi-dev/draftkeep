# Proposal

## Why

The project was scaffolded under the working name **Typing Mirror**, which reads close to a typing-tutor tool and carries "mirror" surveillance connotations. Renaming the application and its internal identifiers to **Draftkeep** gives this local-only, encrypted text recovery utility a calm, trustworthy identity across packages, OS integration points, storage keys, UI copy, and documentation.

## What Changes

- **Product name & user-facing copy**: Replace `Typing Mirror` with `Draftkeep` in `src-tauri/tauri.conf.json` (`productName` and overlay `title`), `overlay.html`, `settings.html`, `src/settings/SettingsApp.tsx`, `src/settings/PrivacyTab.tsx`, `src/settings/DiagnosticsTab.tsx`, `src/settings/StorageTab.tsx`, tray menu/tooltips and Settings window title (`src-tauri/src/lib.rs`, `src-tauri/src/commands.rs`), macOS permission guidance (`src-tauri/src/capture/macos.rs`), `src-tauri/capabilities/default.json` description, and `README.md`.
- **Package & crate identifiers**: Rename npm metadata (`package.json`, `package-lock.json`) from `typing-mirror` to `draftkeep`, rename Cargo package and library (`src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/main.rs`) from `typing-mirror` / `typing_mirror_lib` to `draftkeep` / `draftkeep_lib`, update the panic string in `src-tauri/src/lib.rs`, and update the `description` wording in `package.json` and `src-tauri/Cargo.toml`.
- **BREAKING — Runtime identifiers & local storage paths (clean cutover, pre-release `v0.1.0`)**:
  - Tauri bundle `identifier`: `com.typingmirror.app` → `com.draftkeep.app` (`src-tauri/tauri.conf.json`), changing OS-resolved `app_config_dir()` and `app_data_dir()`.
  - OS credential store service name `KEYRING_SERVICE`: `com.typingmirror.app` → `com.draftkeep.app` (`src-tauri/src/keychain.rs`).
  - Encrypted SQLite database filename: `typing-mirror.db` → `draftkeep.db` (`src-tauri/src/lib.rs`).
  - Frontend theme `localStorage` key: `typing-mirror-theme` → `draftkeep-theme` (`src/lib/theme.ts`, `public/theme-init.js`).
  - Tray icon ID: `typing-mirror-tray` → `draftkeep-tray` (`src-tauri/src/commands.rs`).
- **Internal threads & test fixtures**: Rename OS worker thread names (`typing-mirror-*` → `draftkeep-*`) in `src-tauri/src/pipeline.rs` and `src-tauri/src/capture/{windows,macos,linux_x11,linux_wayland}.rs`, update the self-exclusion test fixture (`typing-mirror` / `typing-mirror.exe` → `draftkeep` / `draftkeep.exe`) in `src-tauri/src/privacy.rs`, and update temp-dir/DB fixtures (`typing-mirror-*` → `draftkeep-*`, `mirror.db` → `draftkeep.db`) in `src-tauri/src/{config,pipeline,retention,storage}.rs`.
- **Out of scope / unchanged**:
  - Default global summon hotkey remains `CmdOrCtrl+Shift+M` (keeping UX bindings stable during a rename).
  - No automatic runtime migration from old `com.typingmirror.app` / `typing-mirror.db` / `typing-mirror-theme` locations (pre-release `v0.1.0` clean cutover; see `design.md` for manual dev migration note).
  - Root workspace folder name (`typing-mirror`), Git history, and remote URLs are untouched.
  - Unarchived OpenSpec changes (`openspec/changes/build-typing-mirror/`, `openspec/changes/modernize-ui-shadcn/`) are left untouched; deletion of legacy `ui/` remains tracked by `modernize-ui-shadcn` task `5.2`.

## Capabilities

### New Capabilities

<!-- None: pure branding and internal-identifier rename. -->

### Modified Capabilities

<!-- None: no spec-level behavioral requirements change. `.openspec.yaml` sets `skip_specs: true`. -->

## Impact

- **Manifests & lockfiles**: `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`.
- **Config & ACLs**: `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json` (gitignored `src-tauri/gen/schemas/capabilities.json` regenerates on Tauri build).
- **Rust backend**: `src-tauri/src/{main,lib,commands,keychain,config,pipeline,privacy,retention,storage}.rs` and `src-tauri/src/capture/{windows,macos,linux_x11,linux_wayland}.rs`.
- **Frontend & docs**: `overlay.html`, `settings.html`, `public/theme-init.js`, `src/lib/theme.ts`, `src/settings/{SettingsApp,PrivacyTab,DiagnosticsTab,StorageTab}.tsx`, `README.md` (gitignored `dist/` regenerates on `npm run ui:build`).
- **Legacy `ui/`**: Still tracked on disk pending `modernize-ui-shadcn` task `5.2`; update `<title>` / brand text in `ui/overlay.html` and `ui/settings.html` only if those files still exist during apply.
- **Security & permissions**: Zero new dependencies, zero new Tauri permissions, CSP `connect-src 'none'` unchanged.
