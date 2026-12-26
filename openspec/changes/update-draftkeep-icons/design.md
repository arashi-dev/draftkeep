# Design

## Context

See `proposal.md` for motivation and scope. Current assets in `src-tauri/icons/` are:
- `icon.png`: `128×128` RGBA (referenced by `src-tauri/tauri.conf.json` -> `bundle.icon`).
- `icon.ico`: single-frame `32×32` RGBA (referenced by `src-tauri/tauri.conf.json` -> `bundle.icon`).
- `tray-active.png` and `tray-paused.png`: `32×32` RGBA (embedded via `include_bytes!` in `src-tauri/src/lib.rs`).

`src-tauri/src/commands.rs` switches between the preloaded `active_icon` and `paused_icon` handles without touching disk at runtime.

Available host rasterization tooling verified on Windows:
- Google Chrome headless (`C:\Program Files\Google\Chrome\Application\chrome.exe`) for crisp vector SVG rendering with anti-aliased gradients, strokes, and transparent outer corners.
- Python 3.11 with Pillow (`PIL`) for inspecting dimensions/alpha channels, Lanczos downsampling, and packing multi-size `.ico` files.

## Goals / Non-Goals

**Goals:**
- Commit the canonical **Keeper Tray** SVG source (`src-tauri/icons/icon.svg`) directly in the repo so future re-exports do not depend on temporary chat artifacts.
- Produce sharp, transparent-corner RGBA rasters across desktop bundle and tray resolutions without adding runtime or npm dependencies.
- Keep **active** (`#10B981` emerald caret) and **paused** (`#D97706` amber caret) tray icons immediately distinguishable inside a consistent ceramic squircle tile on both dark and light taskbars.

**Non-Goals:**
- Changing Rust, TypeScript, CSS, HTML titles/favicons, or `tauri.conf.json`.
- Generating macOS `.icns` or monochrome menu-bar template glyphs in this change.
- Adding a checked-in build script dependency to `package.json` or `Cargo.toml`.

## Decisions

1. **Commit `src-tauri/icons/icon.svg` as the single source of truth**
   - Rationale: Keeping the vector master alongside the generated PNG/ICO files makes future tweaks (macOS `.icns`, in-app sidebar mark, dark variant, or favicon) trivial and self-contained.
   - Alternative considered: Storing only rasters and leaving the SVG in scratch/external files — rejected because future resolution updates would become lossy.

2. **Full ceramic squircle for system tray icons (user choice)**
   - Rationale: Matches the main app icon identically and preserves strong figure-ground contrast on both dark and light taskbars (Windows/Linux) without maintaining separate light/dark tray variants.
   - Alternative considered: Transparent glyph only — deferred for a future macOS menu-bar template asset.

3. **Paused tray variant swaps only the caret color (`#10B981` -> `#D97706`)**
   - Rationale: Keeps silhouette identity 100% consistent while matching the app's semantic `--warning` hue for paused capture and `--success` hue for active capture.
   - Alternative considered: Recoloring the entire U-tray or bars — rejected because excessive color shift hurts brand recognition at 16–32px.

4. **Render via headless Chrome (`--default-background-color=00000000`) + pack `.ico` with Pillow**
   - Rationale: Produces crisp browser-grade anti-aliasing for rounded-rect gradients and stroke caps, preserves true alpha transparency outside the squircle, and requires zero new packages (`cairosvg`/`sharp`/ImageMagick are not installed on the host).
   - Multi-size ICO frames: `16×16`, `32×32`, `48×48`, `64×64`, `128×128`, `256×256` RGBA, all downsampled with `PIL.Image.Resampling.LANCZOS` from a high-res transparent `1024×1024` (or `512×512`) master render — rendering at `1024×1024` and downsampling gives ultra-smooth anti-aliased edges on `512`, `256`, `128`, `64`, `48`, `32`, and `16`.
   - Note on Chrome headless screenshot transparency: Verify corner pixel alpha equals `0` (`rgba(*, *, *, 0)`) after rendering! If headless Chrome ignores `--default-background-color=00000000` on a file URL or wraps margins, render inside a zero-margin transparent HTML wrapper using exact viewport size matching the SVG dimensions (`width`/`height` = `512` or `1024`), and assert `img.getpixel((0, 0))[3] == 0` in Python.

5. **Canonical Master SVG Specification (`src-tauri/icons/icon.svg`)**
   ```xml
   <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
     <defs>
       <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
         <stop offset="0%" stop-color="#FAFAF8"/>
         <stop offset="100%" stop-color="#EAEAE5"/>
       </linearGradient>
       <linearGradient id="rim" x1="0" y1="0" x2="0" y2="1">
         <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.95"/>
         <stop offset="100%" stop-color="#C8C8CE" stop-opacity="0.88"/>
       </linearGradient>
     </defs>

     <rect x="16" y="16" width="480" height="480" rx="112" fill="url(#bg)" stroke="#D4D4D8" stroke-width="2"/>
     <rect x="19" y="19" width="474" height="474" rx="109" fill="none" stroke="url(#rim)" stroke-width="2"/>

     <!-- Stacked kept draft bars sitting safely inside the tray -->
     <rect x="172" y="132" width="168" height="36" rx="18" fill="#A1A1AA" opacity="0.45"/>
     <rect x="172" y="190" width="168" height="36" rx="18" fill="#52525B" opacity="0.72"/>
     <!-- Active newest draft line + vertical emerald typing caret -->
     <rect x="172" y="248" width="132" height="38" rx="19" fill="#18181B"/>
     <rect x="318" y="242" width="22" height="50" rx="11" fill="#10B981"/>

     <!-- Bold ink-black U-shaped Keep cradle / tray -->
     <path d="M 106 226 L 106 316 C 106 352 134 380 170 380 L 342 380 C 378 380 406 352 406 316 L 406 226"
           fill="none" stroke="#18181B" stroke-width="40" stroke-linecap="round" stroke-linejoin="round"/>
   </svg>
   ```
   For `tray-paused.png`, render the exact same SVG with the caret fill changed from `#10B981` to `#D97706`.

## Risks / Trade-offs

- **Headless Chrome corner background opacity** → Assert corner alpha `(0, 0)[3] == 0` in Python after export; if non-zero, use `--default-background-color=00000000` with explicit `background: transparent` on `html, body` (or apply a clean anti-aliased alpha mask matching `rx=112` on `512×512`).
- **Small-size clarity (`16×16` / `32×32`) of the `#10B981` vs `#D97706` caret** → Visually inspect rendered `tray-active.png` and `tray-paused.png` on both dark and light backgrounds before finishing apply.
- **Tauri `icon.ico` frame compatibility** → Verify Pillow writes valid multi-entry `ICO` frames (`16, 32, 48, 64, 128, 256`) and confirm `cargo check --manifest-path src-tauri/Cargo.toml` succeeds (which embeds `tray-*.png` and parses `tauri.conf.json`).
