# Design

## Context

See `proposal.md` for motivation and scope boundaries. Currently the repository is at pre-release `v0.1.0` with two commits and zero archived specs in `openspec/specs/`. Active code uses `typing-mirror` / `Typing Mirror` / `typing_mirror_lib` / `com.typingmirror.app` across:

- Node/Vite manifests and lockfile (`package.json`, `package-lock.json`)
- Rust/Tauri manifests, lockfile, config, and ACLs (`src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`)
- Rust runtime constants, tray metadata, window titles, thread names, and unit-test fixtures
- React/HTML/JS UI entrypoints and theme storage (`overlay.html`, `settings.html`, `public/theme-init.js`, `src/lib/theme.ts`, `src/settings/*.tsx`)
- Docs (`README.md`) and legacy unremoved starter files (`ui/overlay.html`, `ui/settings.html`)

Build outputs `dist/` and `src-tauri/gen/` are both gitignored and regenerate during build checks.

## Goals / Non-Goals

**Goals:**
- Consistently rename every active package, crate, bundle, keychain, DB, theme-key, tray, thread, fixture, UI, and README identifier from **Typing Mirror** to **Draftkeep** with zero leftover active references.
- Preserve all security invariants (zero new dependencies, zero new Tauri capabilities, CSP `connect-src 'none'`, self-PID exclusion, OS keychain refusal of plaintext fallback).
- Keep the rename cleanly verified with TypeScript, Vite, Cargo, and a repo-wide residual-reference audit.

**Non-Goals:**
- Changing runtime UX behavior (default hotkey stays `CmdOrCtrl+Shift+M`, tray menu labels stay unchanged except `Quit Draftkeep`).
- Building a legacy migration path from `com.typingmirror.app` / `typing-mirror.db` / `typing-mirror-theme` to the new names.
- Modifying Git history, renaming the active workspace directory (`e:\arash\dev\projects\typing-mirror`), or editing unarchived OpenSpec change histories (`build-typing-mirror`, `modernize-ui-shadcn`).
- Deleting legacy `ui/` (still owned by `modernize-ui-shadcn` task `5.2`) or refactoring `README.md` architecture notes for the React/shadcn migration.

## Decisions

### 1. Canonical Identifier Map
Use a single consistent mapping across every layer:

| Kind | Old Value | New Value |
| :--- | :--- | :--- |
| Display / product name | `Typing Mirror` | `Draftkeep` |
| npm & Cargo package / binary | `typing-mirror` | `draftkeep` |
| Rust library crate (`[lib].name`) | `typing_mirror_lib` | `draftkeep_lib` |
| Bundle ID & OS keyring service | `com.typingmirror.app` | `com.draftkeep.app` |
| Database filename | `typing-mirror.db` | `draftkeep.db` |
| Test temp DB filename | `mirror.db` | `draftkeep.db` |
| Test temp dir prefix | `typing-mirror-{cfg,pipe,ret,db}-` | `draftkeep-{cfg,pipe,ret,db}-` |
| Theme `localStorage` key | `typing-mirror-theme` | `draftkeep-theme` |
| Tray icon ID | `typing-mirror-tray` | `draftkeep-tray` |
| Worker thread names | `typing-mirror-*` | `draftkeep-*` |
| Self-exclusion test fixture | `typing-mirror` / `typing-mirror.exe` | `draftkeep` / `draftkeep.exe` |

- **Rationale**: Mirrors Tauri/Rust/npm naming conventions (`kebab-case` for binaries/IDs/dirs, `snake_case` for Rust crate lib, reverse-DNS for bundle and keyring service, Title Case for UI).
- **Alternative considered**: Keeping `com.typingmirror.app` or `typing-mirror.db` to avoid breaking dev data. Rejected because this is an unreleased `v0.1.0` repo and leaving old internal identifiers defeats the full rename.

### 2. Clean Cutover Instead of Runtime Migration Shim
Switch `identifier`, `KEYRING_SERVICE`, `db_path`, and `THEME_STORAGE_KEY` directly without dual-read fallback code.
- **Rationale**: There are no released end users yet, and adding fallback reads across OS credential stores and app-data directories complicates security-sensitive startup logic (`keychain.rs` / `lib.rs`).
- **Alternative considered**: Auto-migrating the old DB file and keyring secret on startup. Rejected as premature complexity for pre-release `v0.1.0`.

### 3. Lockfile Regeneration via Tooling (Not Hand-Editing)
Update `package-lock.json` via `npm install --package-lock-only` (or matching minimal name update if offline) and update `src-tauri/Cargo.lock` via `cargo check --manifest-path src-tauri/Cargo.toml` so lockfiles stay tool-consistent and zero dependency versions drift.
- **Rationale**: Avoids accidental lockfile schema or checksum corruption and confirms Cargo resolves the renamed `draftkeep` / `draftkeep_lib` package cleanly.

### 4. Keep `CmdOrCtrl+Shift+M` Unchanged
Leave `DEFAULT_SUMMON_HOTKEY` (`src-tauri/src/config.rs`) and its placeholder/hint text (`src/settings/StorageTab.tsx`, `README.md`) as `CmdOrCtrl+Shift+M`.
- **Rationale**: Changing a global shortcut alters externally observable UX beyond a rename. If a mnemonic change (e.g., `CmdOrCtrl+Shift+D`) is desired later, it can be done as a tiny follow-up.

### 5. Coordinate with Legacy `ui/` Cleanly
`modernize-ui-shadcn` task `5.2` already tracks removing `ui/`. If `ui/overlay.html` and `ui/settings.html` still exist when this change is applied, update only their visible `<title>` and `.brand-name` text so no active-tree grep hit remains; do not delete `ui/` in this change.

### 6. Copy & Description Polish
Update `package.json` and `src-tauri/Cargo.toml` `description` strings from `"typing backup mirror"` phrasing to `"Local-only, encrypted cross-platform safekeeping for everything you type..."` (plus `"built with Tauri v2 and Rust."` in `package.json`) and align `README.md` prose (`# Draftkeep`, intro line, self-exclusion line). Keep technical/generic uses of the word "typing" in UI copy (`"No recovered typing yet."`, `"Wipe all typing history?"`) unchanged because they describe the user action, not the old brand.

## Risks / Trade-offs

- **[Risk] Existing local dev database, config, keyring entry, and theme reset to defaults on first run after rename** → Expected for a clean `v0.1.0` cutover. Document manual migration steps in the Migration Plan below so local dev state can be preserved if desired.
- **[Risk] Binary rename changes OS Accessibility / Input Monitoring grants on macOS and autostart entry paths** → Re-grant permissions and re-toggle autostart on dev machines after rebuilding `draftkeep`.
- **[Risk] Residual `typing_mirror` / `typingmirror` / `typing-mirror` string left behind** → Run a final repo-wide case-insensitive scan excluding `.git/`, `target/`, `node_modules/`, `dist/`, `src-tauri/gen/`, and historical `openspec/changes/{build-typing-mirror,modernize-ui-shadcn}/`.
- **[Risk] Lockfile offline constraints during apply** → Both `npm install --package-lock-only` and `cargo check --offline` can be attempted first without hitting the network for new packages (zero dependencies change).

## Migration Plan

1. Apply edits per `tasks.md` in dependency order (manifests/configs → Rust sources → frontend/docs → lockfile & generated output refresh).
2. *(Optional, for local dev machines holding prior `Typing Mirror` data)*:
   - Before launching the renamed binary, copy `config.json` from the old `com.typingmirror.app` config directory to the new `com.draftkeep.app` config directory.
   - Copy `typing-mirror.db` (plus any `-wal`/`-shm` files) from the old `com.typingmirror.app` data directory to the new `com.draftkeep.app` data directory and rename to `draftkeep.db`.
   - Copy the hex key from OS credential store service `com.typingmirror.app` (account `database-master-key-v1`) into service `com.draftkeep.app` (same account) before opening `draftkeep.db`.
   - Remove the old `com.typingmirror.app` keyring entry and directories once verified.
3. **Rollback**: Revert the Git commit (or branch) and rebuild; old `com.typingmirror.app` data/keychain entries remain untouched by the clean cutover.
