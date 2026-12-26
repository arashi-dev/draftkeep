# Proposal

## Why

The repository has been renamed from **Typing Mirror** to **Draftkeep** (see `rename-to-draftkeep`), but `src-tauri/icons/` still ships placeholder dark-navy `|·|` raster assets (a single-size `32×32` `icon.ico`, a `128×128` `icon.png`, and pixelated `32×32` tray PNGs). Replacing them with the approved **Keeper Tray** vector identity gives Draftkeep a crisp, calm, high-DPI icon set aligned with its Geist monochrome UI and makes active versus paused capture unmistakable at tray sizes.

## What Changes

- **Add master vector source**: Commit `src-tauri/icons/icon.svg` containing the approved **Keeper Tray** design (warm ceramic off-white squircle, stacked kept draft bars, bold ink-black U-cradle, and vertical emerald active caret `#10B981`).
- **Upgrade app bundle icons**:
  - Replace `src-tauri/icons/icon.png` with a crisp `512×512` RGBA PNG rendered with transparent outer corners from `icon.svg` (upgraded from `128×128`).
  - Replace `src-tauri/icons/icon.ico` with a multi-resolution RGBA ICO containing `16×16`, `32×32`, `48×48`, `64×64`, `128×128`, and `256×256` frames (upgraded from single `32×32`).
- **Replace system tray status icons (full ceramic squircle variant)**:
  - Replace `src-tauri/icons/tray-active.png` with a crisp `32×32` RGBA PNG rendered from the Keeper Tray design with emerald active caret (`#10B981`).
  - Replace `src-tauri/icons/tray-paused.png` with a crisp `32×32` RGBA PNG rendered from the Keeper Tray design with amber paused caret (`#D97706`).
- **No behavioral or code changes**: `src-tauri/tauri.conf.json` already bundles `icons/icon.png` and `icons/icon.ico`, and `src-tauri/src/lib.rs` already embeds `tray-active.png` and `tray-paused.png` via `include_bytes!`. No Rust, TypeScript, CSS, or permission changes are required.
- **Out of scope / unchanged**:
  - Adding an inline logo mark inside `SettingsApp.tsx` or `OverlayApp.tsx`, or adding `<link rel="icon">` favicons to `overlay.html` / `settings.html`.
  - macOS `.icns` / template monochrome tray icon generation (can be added later when macOS distribution packaging is finalized).
  - Re-adding a permanent Node/Python build-time icon generator dependency to `package.json`.

## Capabilities

### New Capabilities

<!-- None: visual asset replacement with no new system behavior. -->

### Modified Capabilities

<!-- None: existing tray presence and active/paused visual distinction requirements are unchanged. `.openspec.yaml` sets `skip_specs: true`. -->

## Impact

- **Added asset**: `src-tauri/icons/icon.svg`.
- **Replaced assets**: `src-tauri/icons/icon.png`, `src-tauri/icons/icon.ico`, `src-tauri/icons/tray-active.png`, `src-tauri/icons/tray-paused.png`.
- **Unchanged consumers**: `src-tauri/tauri.conf.json` (`bundle.icon`), `src-tauri/src/lib.rs` (`include_bytes!` for tray icons), `src-tauri/src/commands.rs` (`update_tray_visuals`).
- **Security & dependencies**: Zero new runtime or build dependencies, zero permission/CSP changes.
