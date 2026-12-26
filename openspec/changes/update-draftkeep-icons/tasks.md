# Tasks

## 1. Master Vector Source

- [x] 1.1 Create `src-tauri/icons/icon.svg` from the canonical **Keeper Tray** SVG specification in `design.md` (512×512 viewBox, warm ceramic squircle, stacked draft bars, ink-black U-tray, emerald active caret `#10B981`); verify the XML parses cleanly and matches `design.md`.

## 2. Raster Export & Multi-Size ICO Packing

- [x] 2.1 Render `src-tauri/icons/icon.svg` via headless Chrome with transparent background (`--default-background-color=00000000`) at `1024×1024` (and a paused variant with caret fill `#D97706`) into a temporary folder outside the repo, then downsample via Pillow (`LANCZOS`) to write:
  - `src-tauri/icons/icon.png` (`512×512` RGBA)
  - `src-tauri/icons/tray-active.png` (`32×32` RGBA)
  - `src-tauri/icons/tray-paused.png` (`32×32` RGBA)
  - `src-tauri/icons/icon.ico` (multi-size RGBA ICO with `16`, `32`, `48`, `64`, `128`, and `256` frames)
  Verify via Python Pillow that every PNG/ICO matches the exact target dimensions, uses `RGBA`, has transparent outer corners (`alpha == 0` at `(0, 0)`), and that `icon.ico` contains all 6 embedded frame sizes.
- [x] 2.2 Visually inspect the generated `icon.png`, `tray-active.png`, and `tray-paused.png` (including `16×16` / `32×32` previews on both dark and light backdrops) to confirm crisp anti-aliasing, transparent corners, and clear emerald-vs-amber caret distinction; clean up any temporary render files outside `src-tauri/icons/`.

## 3. Build Integration & Verification

- [x] 3.1 Confirm `src-tauri/tauri.conf.json` (`bundle.icon`) and `src-tauri/src/lib.rs` (`include_bytes!` for tray PNGs) require zero code edits, and verify `cargo check --manifest-path src-tauri/Cargo.toml` succeeds cleanly with the replaced icons embedded.
- [ ] 3.2 Launch the app (`npm run dev` or debug binary) and manually verify the taskbar/window icon and the system tray icon switching cleanly between active (emerald caret) and paused (amber caret) via `Pause / Resume` or hotkey.

## Workflow follow-up

- Archive `update-draftkeep-icons` with `/openspec-archive-change` once applied and verified.
- Consider a future change if you want a matching sidebar logo mark, HTML `<link rel="icon">` favicons, or macOS `.icns` / monochrome menu-bar template tray icons.
