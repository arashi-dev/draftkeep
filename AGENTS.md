# Draftkeep — Agent Instructions

## Versioning & Release Procedure

Draftkeep keeps its app version synchronized across five places:
- `package.json` (`version`)
- `package-lock.json` (`version` and `packages[""].version`)
- `src-tauri/tauri.conf.json` (`version`)
- `src-tauri/Cargo.toml` (`[package] version`)
- `src-tauri/Cargo.lock` (`draftkeep` package version)

When asked to bump the version or cut a release (e.g., to `X.Y.Z`):

1. **Bump all manifests with the single helper script** (never edit only one file):
   ```sh
   npm run release:bump -- X.Y.Z
   ```
   This validates semver, updates all five locations above (preserving line endings), refreshes `Cargo.lock` for `draftkeep`, and runs a consistency check.

2. **Verify alignment and build checks**:
   ```sh
   npm run release:check -- vX.Y.Z
   npm run typecheck
   npm run ui:build
   cargo test --lib --manifest-path src-tauri/Cargo.toml
   ```

3. **Commit the bump on `main`**:
   ```sh
   git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
   git commit -m "chore(release): bump version to X.Y.Z"
   ```

4. **Tag and push to trigger `.github/workflows/release.yml`**:
   ```sh
   git tag vX.Y.Z
   git push origin main --tags
   ```

### Release Rules & Gotchas

- Always push the bumped commit **before or together with** the `vX.Y.Z` tag. `.github/workflows/release.yml` runs `node scripts/bump-version.mjs --check "$TAG"` and fails if the tag drifts from any manifest.
- `TAURI_SIGNING_PRIVATE_KEY` (and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) must be set in GitHub repository secrets (**Settings -> Secrets and variables -> Actions**). Without it, `release.yml` fails fast instead of silently skipping `.sig` files and `latest.json`.
- Keep `releaseDraft: false` and `prerelease: false` in `release.yml`: the updater endpoint (`https://github.com/arashi-dev/draftkeep/releases/latest/download/latest.json`) only serves published, non-prerelease releases.
- Keep `updaterJsonPreferNsis: true` in `release.yml` and `plugins.updater.windows.installMode: "passive"` in `src-tauri/tauri.conf.json` so Windows updates use NSIS with automatic relaunch (`/P /UPDATE /R`).
- Keep WebView CSP `connect-src 'none'` and minimal ACLs in `src-tauri/capabilities/default.json`; update checks, notifications, and URL opening are wrapped in Rust (`src-tauri/src/updater.rs`).
- On Linux, in-app self-update applies to **AppImage** builds; `.deb`/`.rpm` installs open the GitHub Release page instead.
- OS code signing (Windows Authenticode / macOS notarization) is currently deferred.
- Never commit `openspec/` (it is local-only and ignored in `.gitignore`).
