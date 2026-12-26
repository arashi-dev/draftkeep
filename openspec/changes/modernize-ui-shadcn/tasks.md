# Tasks

## 1. Minimal Rust Backend & Tauri Config Updates

- [x] 1.1 Add `ThemeMode` (`system` | `light` | `dark`, defaulting to `system`) with `#[serde(default)] pub theme: ThemeMode` to `AppConfig` in `src-tauri/src/config.rs` (no `CONFIG_VERSION` bump); add unit tests confirming missing `theme` in legacy JSON defaults to `system` and round-trips `light`/`dark`/`system`, and verify `cargo test --lib --manifest-path src-tauri/Cargo.toml` passes.
- [x] 1.2 Add `apply_native_theme`, the `set_theme` IPC command (atomic persist, `win.set_theme(...)` on open `overlay`/`settings` windows, emit `"theme-changed"`), and remove the per-show `win.center()` call in `toggle_overlay` inside `src-tauri/src/commands.rs`; apply the initial native theme during `setup()` and `open_settings_window()` and register `set_theme` in `src-tauri/src/lib.rs`, then verify `cargo check --manifest-path src-tauri/Cargo.toml` passes.
- [x] 1.3 Update `src-tauri/tauri.conf.json` (`beforeDevCommand`, `beforeBuildCommand`, `devUrl`, `frontendDist: "../dist"`, overlay `width: 720`, `height: 460`, `minWidth: 560`, `minHeight: 380`, `resizable: true`, `transparent: false`, `center: true`, CSP unchanged) and add `"core:window:allow-start-dragging"` to `src-tauri/capabilities/default.json` (confirming zero network/shell/arbitrary-fs permissions added).

## 2. Frontend Build Tooling, Tailwind v4, Geist & shadcn/ui Foundation

- [x] 2.1 Configure React, TypeScript, Vite multi-page build (`overlay.html`, `settings.html`, `build.assetsInlineLimit: 0`), Tailwind CSS v4 (`@tailwindcss/vite`), `tsconfig.json`, `components.json`, and install `@fontsource-variable/geist`, `@fontsource-variable/geist-mono`, `lucide-react`, Radix UI primitives, `class-variance-authority`, `clsx`, and `tailwind-merge` in `package.json`; verify `npx tsc --noEmit` and `npm run build` succeed once stub entrypoints exist.
- [x] 2.2 Create `src/index.css` with imported Geist / Geist Mono variable fonts, Tailwind v4 `@theme inline` mappings, and shadcn/ui Zinc OKLCH `:root` (light) and `.dark` tokens plus subtle semantic tokens (emerald/amber/rose); verify the built CSS emits local `.woff2` files in `dist/assets/` with no `data:` font URIs or external URLs.
- [x] 2.3 Create `public/theme-init.js` (external CSP-safe anti-FOUC bootstrap reading `localStorage["typing-mirror-theme"]` and OS `prefers-color-scheme`), `src/lib/utils.ts`, `src/lib/theme.ts` (apply/listen/sync with `set_theme`, `"theme-changed"`, and `matchMedia`), and `src/lib/tauri.ts` (typed IPC wrappers matching Rust commands/DTOs); verify TypeScript checks pass cleanly.
- [x] 2.4 Add reusable shadcn/ui Zinc primitives in `src/components/ui/` (`button`, `badge`, `card`, `input`, `textarea`, `label`, `select`, `switch`, `radio-group`, `alert`, `alert-dialog`, `scroll-area`, `separator`, `tooltip`, `toast` using pure CSS/Tailwind with zero runtime `<style>` tag injection); verify `npx tsc --noEmit` passes.

## 3. Repositionable, Resizable Split-Pane Quick Overlay

- [x] 3.1 Build `overlay.html` and `src/overlay/` with the command-palette header (subtle grip + `data-tauri-drag-region` on non-interactive space, search `Input`, live/paused status `Badge`), quick filter pills (`All`, `Pinned`, `Live`), scrollable results list on the left, full-height preview pane on the right (`Copy`, `Pin`/`Unpin`, `Delete`, metadata badges, char count), responsive stacked layout below `620px`, and `<kbd>` footer hints using Geist Mono; verify `npm run build` emits `dist/overlay.html`.
- [x] 3.2 Wire full keyboard and lifecycle parity in `src/overlay/`: `Up`/`Down` navigation, `Enter` copy-and-hide, `Ctrl+P`/`Cmd+P` pin toggle, `Delete` when search input unfocused, `Escape`/blur hide without modifying clipboard, `overlay-opened` reset/focus, `status-changed` updates, storage-error `Alert` banner, and theme sync; verify TypeScript compilation and bundle build succeed.

## 4. Modernized History & Settings Window

- [x] 4.1 Build `settings.html` and `src/settings/` shell with fixed Zinc sidebar (`228px`), app brand + live status `Badge`, Lucide-icon navigation (`History`, `Privacy Gate`, `Storage & Hotkeys`, `Diagnostics`), 3-way immediate `Theme` switcher (`System` / `Light` / `Dark`) calling `set_theme`, `Pause/Resume` button, `Wipe Last 5 Min`, `Wipe All History` wired to shadcn `AlertDialog` (explicit pinned-entry warning, Cancel/Escape safe, never `window.confirm()`), and CSS-only toast notifications; verify `npm run build` emits `dist/settings.html`.
- [x] 4.2 Implement the **History** tab with search input, app ID filter, `Pinned only` `Switch`, refresh button, master-detail split view, metadata `Badge`s (`Verified`/`Unverified`, `Live`, boundary reason, timestamp), `Copy` with check-icon confirmation feedback, `Pin`/`Unpin`, `Delete`, and empty states.
- [x] 4.3 Implement the **Privacy Gate** tab with `PolicyMode` selectable radio cards (`Tiered`, `Blocklist Only`, `Allowlist Only`), `Switch` toggles for default exclusions and unverified fallback, and a reusable `RuleListEditor` (field `Select`, pattern `Input`, Add/Remove rows + optional `Raw` bulk-edit toggle) for all 6 rule lists with inline Rust `ValidationError` reporting that preserves unsaved edits and synced `currentConfig.theme`.
- [x] 4.4 Implement the **Storage & Hotkeys** tab (grouped `Card`s for session/shrink thresholds, retention/cap with unit labels, autostart `Switch`, validated summon/pause hotkey inputs, inline error display) and the **Diagnostics** tab (`Alert` banners for storage errors, Wayland A11y-only guidance, and config notices; KPI `Card` grid; permission status cards with semantic `Badge`s; notices list), ensuring `update_config` always preserves synced `currentConfig.theme`.

## 5. Legacy Cleanup & Integration Verification

- [x] 5.1 Run full build and static verification (`npx tsc --noEmit`, `npm run build`, `cargo check --manifest-path src-tauri/Cargo.toml`, `cargo test --lib --manifest-path src-tauri/Cargo.toml`), inspect `dist/` and `src-tauri/tauri.conf.json` to confirm zero external URLs, zero inline scripts, zero `data:` font URIs, and `connect-src 'none'` preserved.
- [ ] 5.2 Remove legacy vanilla files in `ui/` once `dist/` parity is confirmed, and run manual verification on the running app covering: first-launch `system` theme without flash, live `Light`/`Dark`/`System` switching (Settings + native titlebar + hidden Overlay), theme-change then Privacy-save preservation, zero DevTools CSP errors, overlay drag-to-reposition and border resize (no unexpected `blur` hide, responsive collapse at `560x380`, in-session preservation across hide/show, reset to centered `720x460` after restart), keyboard navigation/copy/pin/delete, `RuleListEditor` add/remove/raw/invalid-glob inline error, `AlertDialog` cancel & confirm on `Wipe All History`, and self-exclusion when typing inside Overlay/Settings.

## Workflow follow-up

- Note that `build-typing-mirror` tasks `6.2` and `6.3` are superseded by this change once applied.
- Archive `build-typing-mirror` and `modernize-ui-shadcn` in sequence with `/openspec-archive-change` (or check spec merging order so `recovery-ui` combines cleanly).
