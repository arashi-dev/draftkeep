# Design

## Context

See `proposal.md` for motivation and scope boundaries. Currently:
- `package.json` has zero frontend dependencies and no build script; `src-tauri/tauri.conf.json` sets `build.frontendDist` to `../ui` (vanilla HTML/CSS/ES modules).
- `src-tauri/tauri.conf.json` enforces `"csp": "default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'none'"`.
- `src-tauri/capabilities/default.json` grants minimal local permissions (`core:default`, window hide/show/set-focus/close/destroy, `core:event:default`) with zero network, shell, or arbitrary filesystem permissions.
- `overlay` (`560x420`, `decorations: false`, `resizable: false`, pre-created hidden) stays alive across hide/show; `toggle_overlay` in `src-tauri/src/commands.rs` currently calls `win.center()` on every show. `settings` (`960x660`, min `760x520`) is created lazily and destroyed on close.
- `AppConfig` in `src-tauri/src/config.rs` already applies `#[serde(default)]` to every field, and `tauri 2.13.1` exposes `WebviewWindow::set_theme(Option<tauri::Theme>)`.
- Unarchived change `build-typing-mirror` owns the Rust core and initial `recovery-ui` spec; its tasks `6.2` and `6.3` are still open and will be superseded by this change.

## Goals / Non-Goals

**Goals:**
- Deliver a crisp, modern shadcn/ui (**Zinc**) interface using **Tailwind CSS v4**, **Lucide** icons, and locally bundled **Geist** / **Geist Mono** variable fonts.
- Keep the two-window memory model intact: tiny pre-warmed `overlay` and lazily mounted/destroyed `settings`.
- Maintain strict local-only privacy (`connect-src 'none'`, `script-src 'self'`, `style-src 'self'`, zero CDN assets, zero new network/shell/fs ACLs).
- Synchronize `system` | `light` | `dark` seamlessly across both WebViews and native window titlebars with zero flash of wrong theme on paint.
- Support smooth, non-persisted drag-to-reposition and border resize for the frameless Quick Overlay.

**Non-Goals:**
- Modifying capture, privacy gating, sessionization, encryption, or retention internals.
- Persisting Quick Overlay position or size across app restarts.
- Adding a press-to-record hotkey capture widget or window transparency/glassmorphism in this change.

## Decisions

### 1. Multi-page Vite + React + TypeScript build outputting to `dist/`
- **Decision**: Use Vite with two HTML entrypoints (`overlay.html` -> `src/overlay/main.tsx` and `settings.html` -> `src/settings/main.tsx`) sharing `src/index.css`, `src/components/ui/*`, `src/lib/theme.ts`, and `src/lib/tauri.ts`. Update `src-tauri/tauri.conf.json` to `beforeDevCommand: "npm run dev"`, `beforeBuildCommand: "npm run build"`, `devUrl: "http://localhost:5173"`, and `frontendDist: "../dist"`. (Tauri dev serves from Vite HMR; production builds bundle static assets in `dist/`.)
- **Alternative considered**: Single-page app switching views by query string (`?window=overlay`). Multi-page entrypoints keep the always-resident hidden overlay bundle leaner and avoid shipping Privacy/Settings code into the overlay WebView.

### 2. Tailwind CSS v4 + shadcn/ui (Zinc OKLCH tokens) + Lucide
- **Decision**: Configure `@tailwindcss/vite` with CSS-first `@theme inline` tokens in `src/index.css` using shadcn/ui's official Zinc light (`:root`) and dark (`.dark`) OKLCH palette plus subtle semantic accents (emerald active, amber paused/degraded, rose destructive). Use standard shadcn/ui source-copied primitives in `src/components/ui/` built on Radix UI (`@radix-ui/react-dialog` / `alert-dialog`, `select`, `switch`, `scroll-area`, `radio-group`, `separator`, `tooltip`, `label`, `slot`).
- **Alternative considered**: Tailwind v3 (`tailwind.config.js`). Tailwind v4 removes config boilerplate and matches current shadcn/ui Zinc presets.

### 3. Locally bundled Geist typography & strict CSP compliance
- **Decision**: Install `@fontsource-variable/geist` and `@fontsource-variable/geist-mono` as local npm dependencies imported from `src/index.css`. Keep `src-tauri/tauri.conf.json` CSP strict:
  - Set `build.assetsInlineLimit: 0` in `vite.config.ts` so Vite never emits `data:` URI font assets that could violate `default-src 'self'`.
  - Add an external script `public/theme-init.js` loaded in `<head>` of both HTML entrypoints before React mounts to read `localStorage["typing-mirror-theme"]` and apply/remove `.dark` before first paint (avoiding any inline `<script>` under `script-src 'self'`).
  - Use a lightweight CSS-only shadcn-styled toast provider (`src/components/ui/toast.tsx` backed by React context + Tailwind classes in `src/index.css`) instead of `sonner`, because `sonner` injects a `<style>` tag at runtime that strict `style-src 'self'` blocks.
- **Alternative considered**: Google Fonts CDN (rejected — violates local-only `connect-src 'none'` guarantee); relaxing CSP with `'unsafe-inline'` (rejected — unnecessary weakening of WebView hardening).

### 4. Theme persistence, native chrome sync, and `update_config` safety
- **Decision**:
  - Add `ThemeMode` (`System`, `Light`, `Dark`, `#[serde(rename_all = "snake_case")]`, default `System`) to `src-tauri/src/config.rs` as `#[serde(default)] pub theme: ThemeMode` inside `AppConfig` (no `CONFIG_VERSION` bump).
  - Add helper `apply_native_theme(app, mode)` in `src-tauri/src/commands.rs` calling `win.set_theme(match mode { System => None, Light => Some(Theme::Light), Dark => Some(Theme::Dark) })` on existing `overlay` and `settings` windows, called during `setup()` and `open_settings_window()`.
  - Add `#[tauri::command] set_theme(app, state, theme: ThemeMode) -> Result<ThemeMode, String>` that updates `state.config`, saves atomically via `save_atomic`, applies native window theme to all open windows, and emits `"theme-changed"` to sync both WebViews immediately (and update `localStorage` for next anti-FOUC boot).
  - In `src-tauri/src/lib.rs`, apply the loaded config's `theme` to the initial `overlay` window and register `set_theme` in `invoke_handler`.
  - On the frontend (`src/settings/`), listen for `"theme-changed"` to keep local `currentConfig.theme` synced immediately, and always pass that synced `currentConfig.theme` in `update_config` payloads so Privacy/Storage saves never revert a live theme toggle.
- **Alternative considered**: `localStorage`-only theme (no Rust edit). Rejected because native Windows/macOS titlebars would not sync cleanly on startup and theme would not follow `config.json`'s single source of truth.

### 5. Repositionable, resizable, non-persisted Quick Overlay
- **Decision**:
  - Update `overlay` in `src-tauri/tauri.conf.json`: `width: 720`, `height: 460`, `minWidth: 560`, `minHeight: 380`, `resizable: true`, `decorations: false`, `transparent: false`, `center: true`, `alwaysOnTop: true`, `skipTaskbar: true`.
  - Add `"core:window:allow-start-dragging"` to `src-tauri/capabilities/default.json` (only new ACL permission; still zero network/shell/fs access).
  - Place `data-tauri-drag-region` on non-interactive parts of the overlay top bar (and a subtle grip handle icon), keeping inputs and buttons explicitly outside/clickable.
  - Remove the per-show `let _ = win.center();` line in `toggle_overlay` (`src-tauri/src/commands.rs`) so initial creation centers at `720x460`, in-session moves/resizes stay put across hide/show, and nothing is written to disk so app restart resets cleanly to centered `720x460`.
  - Use CSS container/media breakpoint (`@media (max-width: 619px)` or `@container`) to switch from side-by-side split-pane (list ~44% / preview ~56%) to a stacked layout when dragged narrow.
- **Alternative considered**: Calling `win.center()` on every open. Rejected because moving the overlay becomes pointless during the same session.

### 6. Modern UI & UX layout
- **Quick Overlay (`src/overlay/`)**:
  ```text
  +----------------------------------------------------------------------+
  | [Grip] [Search] Search drafts, apps, titles...     [Active]  [v]     |
  |        [All]  [Pinned]  [Live]                                       |
  +------------------------------+---------------------------------------+
  | > slack.exe          2m ago  |  slack.exe  |  #eng-team              |
  |   "Before we merge..."       |  Verified   |  Submit  |  142 chars   |
  |   [Pin] [Live]               |---------------------------------------|
  |                              |  Full entry text preview              |
  |   chrome.exe        11m ago  |  (ScrollArea, wrap, crisp line-ht)    |
  |   "Release checklist..."     |                                       |
  |                              |  [Copy]  [Pin]  [Delete]              |
  +------------------------------+---------------------------------------+
  | [Up/Down] Select  [Enter] Copy & Hide  [Ctrl+P] Pin  [Esc] Close     |
  +----------------------------------------------------------------------+
  ```
  Retains exact keyboard workflows (`Up`/`Down` navigate, `Enter` copy & hide, `Ctrl+P`/`Cmd+P` pin, `Delete` when search input unfocused, `Escape`/blur hide without modifying clipboard), plus quick filter pills (`All`, `Pinned`, `Live` — client-side `Live` filter over loaded rows or `pinned_only: true` passed to `search_entries`).
- **History & Settings (`src/settings/`)**:
  - Fixed Zinc sidebar (`228px`) with app mark + live status badge (`Active` / `Paused`), Lucide-icon navigation (`History`, `Privacy Gate`, `Storage & Hotkeys`, `Diagnostics`), and footer containing a 3-way `Theme` segmented toggle (`System` / `Light` / `Dark`), `Pause/Resume`, `Wipe Last 5 Min`, and `Wipe All History` (opens shadcn `AlertDialog`).
  - **History**: Filter toolbar (`Search`, `App ID`, `Pinned only` `Switch`, `Refresh`), scrollable list + detail `Card` with metadata `Badge`s (`Verified`/`Unverified`, `Live`, boundary reason, exact timestamp), `Copy` with brief check-icon feedback, `Pin`/`Unpin`, and `Delete`.
  - **Privacy Gate**: `PolicyMode` selectable radio cards (`Tiered`, `Blocklist Only`, `Allowlist Only`), `Switch` rows for default exclusions and unverified fallback toggle, and a reusable `RuleListEditor` component for all 6 rule lists (field `Select` + pattern `Input` + Add button + removable row chips, plus an optional `Raw` textarea toggle for fast bulk editing). Surfaces Rust `ValidationError` inline without clearing form state.
  - **Storage & Hotkeys**: Grouped `Card`s for Session & Shrink Thresholds, Retention & Cap, and Startup & Global Hotkeys with numeric units, inline validation, and `Switch` for autostart.
  - **Diagnostics**: `Alert` banners (storage/keychain errors, Wayland A11y-only guidance, config recovery notices), responsive KPI `Card` grid (`Platform`, `Capture Mode`, `Total Entries`, `Live Drafts`, `Pinned`, `Encrypted DB Size`, `Cipher Engine`, `Recovered on Startup`), permission status cards with color-coded `Badge`s, and notices list.

## Risks / Trade-offs

- **[CSP blocking runtime style/script injection from UI libraries]** -> Verified via custom CSS-only toast provider, external `public/theme-init.js`, and `build.assetsInlineLimit: 0`; manually inspect WebView DevTools console for zero CSP violations during verification.
- **[Dragging/resizing frameless overlay triggering `blur` hide]** -> Test dragging the `data-tauri-drag-region` grip and resizing all window edges on Windows (and document macOS/Linux check); if a platform fires transient `blur` during border drag, guard hide behind a short `requestAnimationFrame` / focus-check or drag flag.
- **[`Live` filter pill vs backend `SearchFilters`]** -> `SearchFilters` currently has `app_id`, `pinned_only`, `since_ms`, `until_ms` (no `live_only` field). Filtering `is_live` client-side on the fetched overlay window (`limit: 100` or `50`) avoids altering `storage.rs`; document this tradeoff clearly (sufficient for active drafts, which are few and recent).
- **[Initial `overlay` `beforeDevCommand` / `tauri build` packaging]** -> Keep `src-tauri/build.rs` untouched and verify both `npm run build` and `cargo check` / `cargo tauri build` resolve `../dist` cleanly.
- **[Bundled Geist font size]** -> `@fontsource-variable/geist` and `geist-mono` add modest static asset size to the local installer, acceptable for a desktop app prioritizing crisp offline typography.
- **[Superseded tasks in `build-typing-mirror`]** -> Leave `build-typing-mirror` untouched per user choice; record clearly in the final summary that `build-typing-mirror` tasks `6.2` and `6.3` are superseded once `modernize-ui-shadcn` lands.

## Migration Plan

1. Add minimal Rust `ThemeMode`, `set_theme`, `apply_native_theme`, and `toggle_overlay` update (unit-tested with `cargo test --lib`).
2. Add frontend tooling (`vite.config.ts`, `tsconfig.json`, `components.json`, Tailwind v4, shadcn/ui Zinc primitives, Geist fonts, `public/theme-init.js`) and update `src-tauri/tauri.conf.json` + `src-tauri/capabilities/default.json`.
3. Build `overlay.html` + `src/overlay/*` and `settings.html` + `src/settings/*` with full feature parity against existing `ui/` files.
4. Verify builds (`npm run build`, `npx tsc --noEmit`, `cargo check`, `cargo test --lib`) and manual UI/CSP/theme/drag/resize/self-exclusion checks.
5. Remove legacy `ui/` directory once parity is verified.

- **Rollback**: Revert the single commit/branch restoring `frontendDist: "../ui"` and removing `dist/` tooling; `config.json` remains backward-compatible because unknown/extra JSON fields are ignored by default or default cleanly.
