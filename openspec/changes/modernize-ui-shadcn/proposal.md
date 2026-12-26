# Proposal

## Why

The starter UI in `ui/` consists of unstyled-feeling vanilla HTML, CSS, and JS files with a hardcoded dark palette, a fixed-size non-draggable Quick Overlay, raw `field:pattern` textareas for privacy rules, and native `window.confirm()` dialogs. Replacing it with a modern shadcn/ui (Zinc) + Tailwind CSS + Geist frontend with first-class system/light/dark theming and a repositionable, resizable split-pane overlay makes Typing Mirror feel crisp, accessible, and native while preserving its strict local-only privacy guarantees.

## What Changes

- Migrate the frontend from zero-build vanilla HTML/CSS/JS in `ui/` to a React + TypeScript + Vite multi-page build (`overlay.html` and `settings.html` outputting to `dist/`), styled with **Tailwind CSS v4**, **shadcn/ui (Zinc theme)**, **Lucide** icons, and locally bundled **Geist** / **Geist Mono** variable fonts.
- Keep `src-tauri/tauri.conf.json`'s strict local-only CSP (`default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'none'`) intact: no CDN fonts, no inline theme-bootstrap `<script>`, and no runtime `<style>` injection.
- Add backward-compatible `theme` persistence (`system` | `light` | `dark`, defaulting to `system`) in `src-tauri/src/config.rs` (`#[serde(default)]`, no config version bump), plus a dedicated `set_theme` IPC command in `src-tauri/src/commands.rs` that persists immediately, calls `win.set_theme(...)` on both windows for native titlebar/chrome sync, and broadcasts `theme-changed` so the hidden overlay and open Settings window stay synchronized.
- Preserve chosen theme safely across `update_config` calls so saving Privacy or Storage forms cannot revert an immediate theme switch.
- Upgrade the Quick Overlay (`overlay.html`) to a `720x460` command-palette split-pane (`minWidth: 560`, `minHeight: 380`, responsive stacked fallback when dragged narrow) with quick filter pills (`All`, `Pinned`, `Live`), full-height right preview with `Copy`/`Pin`/`Delete`, drag-to-reposition via `data-tauri-drag-region` (`core:window:allow-start-dragging` added to `src-tauri/capabilities/default.json`), and OS border resizing — **without persisting overlay position or size to disk** (in-session position/size survive hide/show by removing the per-show `win.center()` call, resetting to centered `720x460` on restart).
- Modernize the History & Settings window (`settings.html`) with icon navigation, immediate `System` / `Light` / `Dark` theme switcher in the sidebar footer, master-detail History with copy confirmation state and filter controls, a visual Privacy Gate rule builder (field `Select` + pattern `Input` + add/remove rows with an optional raw bulk-edit toggle), `PolicyMode` radio cards and `Switch` toggles, `AlertDialog` confirmations for destructive wipes (replacing `window.confirm()`), and KPI/permission `Card`s plus `Alert` banners in Diagnostics.
- Switch `src-tauri/tauri.conf.json` `build.frontendDist` to `../dist` with Vite `beforeDevCommand`/`beforeBuildCommand`, retiring the starter `ui/` files. **Note**: This supersedes open implementation tasks `6.2` and `6.3` in the unarchived `build-typing-mirror` change once applied.

### Out of Scope

- Changing capture, privacy-evaluation, sessionization, encryption, or retention semantics in Rust.
- Persisting Quick Overlay position or size across app restarts.
- Press-to-record hotkey capture UI (validated hotkey text inputs remain in v1).
- Transparent/glassmorphic frameless overlay window (`transparent: false` avoids WebView2/Linux quirks).
- Any outbound network call, CDN asset, or CSP relaxation.

## Capabilities

### New Capabilities

<!-- Note: openspec/specs/ currently has no archived specs; `build-typing-mirror` defines the initial `recovery-ui` delta in its unarchived change folder. This change extends the same `recovery-ui` capability path with distinct ADDED requirements so both changes remain clean to archive in sequence. -->

- `recovery-ui`: Adds adaptive light/dark/system theming with native window sync, locally bundled Geist typography and shadcn/ui Zinc design tokens under strict CSP, a repositionable/resizable non-persisted split-pane Quick Overlay, and modernized Settings/Privacy/Diagnostics UX workflows.

### Modified Capabilities

<!-- None archived in openspec/specs/ yet; see note above. -->

## Impact

- **Frontend (new)**: `vite.config.ts`, `tsconfig.json`, `components.json`, `overlay.html`, `settings.html`, `public/theme-init.js`, `src/index.css`, `src/components/ui/*`, `src/lib/*`, `src/overlay/*`, `src/settings/*`; removes starter `ui/*` files after parity is verified.
- **Tooling & Dependencies**: `package.json` adds React, React DOM, Vite, `@vitejs/plugin-react`, TypeScript, Tailwind CSS v4, `@tailwindcss/vite`, Radix UI primitives, `class-variance-authority`, `clsx`, `tailwind-merge`, `lucide-react`, `@fontsource-variable/geist`, `@fontsource-variable/geist-mono` (zero runtime network calls).
- **Tauri Config & ACL**: `src-tauri/tauri.conf.json` (`frontendDist: "../dist"`, `beforeDevCommand`/`beforeBuildCommand`, overlay `720x460`, `minWidth: 560`, `minHeight: 380`, `resizable: true`), `src-tauri/capabilities/default.json` (adds `core:window:allow-start-dragging` only; zero network/shell/fs permissions).
- **Minimal Rust Backend**: `src-tauri/src/config.rs` (`ThemeMode` enum + `#[serde(default)] theme` field), `src-tauri/src/commands.rs` (`set_theme` command, `win.set_theme(...)` sync, `theme-changed` emit, drop per-show `win.center()` in `toggle_overlay`), and `src-tauri/src/lib.rs` (apply initial native theme on startup and register `set_theme` in `invoke_handler`).
- **Coordination with `build-typing-mirror`**: Leaves `build-typing-mirror` artifacts untouched; tasks `6.2` and `6.3` in `build-typing-mirror` are superseded by this change.
