# Draftkeep — Agent Instructions

## Versioning & Release Procedure

Draftkeep keeps its app version synchronized across six places:
- `package.json` (`version`)
- `package-lock.json` (`version` and `packages[""].version`)
- `src-tauri/tauri.conf.json` (`version`)
- `src-tauri/tauri.android.conf.json` (`bundle.android.versionCode`, derived as `major * 1_000_000 + minor * 1_000 + patch`)
- `src-tauri/Cargo.toml` (`[package] version`)
- `src-tauri/Cargo.lock` (`draftkeep` package version)

When asked to bump the version or cut a release (e.g., to `X.Y.Z`):

1. **Bump all manifests with the single helper script** (never edit only one file):
   ```sh
   npm run release:bump -- X.Y.Z
   ```
   This validates semver (and `minor`/`patch < 1000` for Android `versionCode`), updates all six locations above (preserving line endings), refreshes `Cargo.lock` for `draftkeep`, and runs a consistency check.

2. **Verify alignment and build checks**:
   ```sh
   npm run release:check -- vX.Y.Z
   npm run typecheck
   npm run ui:build
   cargo test --lib --manifest-path src-tauri/Cargo.toml
   ```

3. **Commit the bump on `main`**:
   ```sh
   git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/tauri.android.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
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
- `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, and `ANDROID_KEY_PASSWORD` must also be set in GitHub repository secrets. `release.yml`'s `verify-release` job decodes the keystore and validates store password, alias, and key password before any desktop or Android build runs. Back up the persistent keystore securely outside the repo: replacing it blocks in-place APK upgrades on user devices.
- Android `versionCode` in `src-tauri/tauri.android.conf.json` uses Tauri's `major * 1_000_000 + minor * 1_000 + patch` formula (`0.1.0` -> `1000`). Do not use a smaller multiplier or users on existing builds cannot upgrade cleanly.
- Signed Android release builds publish five APKs (`Draftkeep_<version>_universal.apk`, `Draftkeep_<version>_arm64-v8a.apk`, `Draftkeep_<version>_armeabi-v7a.apk`, `Draftkeep_<version>_x86.apk`, `Draftkeep_<version>_x86_64.apk`) plus `SHA256SUMS-android.txt` via `gh release upload --clobber` after `publish-tauri` finishes, leaving `latest.json` and desktop `.sig` assets untouched.
- Keep `src-tauri/gen/android/app/proguard-rules.pro` rules for `com.draftkeep.app.DraftkeepNative` intact because release builds enable R8 optimization (`optimization { enable = true }`).
- Keep `releaseDraft: false` and `prerelease: false` in `release.yml`: the updater endpoint (`https://github.com/arashi-dev/draftkeep/releases/latest/download/latest.json`) only serves published, non-prerelease releases.
- Keep `updaterJsonPreferNsis: true` in `release.yml` and `plugins.updater.windows.installMode: "passive"` in `src-tauri/tauri.conf.json` so Windows updates use NSIS with automatic relaunch (`/P /UPDATE /R`).
- Keep WebView CSP `connect-src 'none'` and minimal ACLs in `src-tauri/capabilities/default.json`; update checks, notifications, and URL opening are wrapped in Rust (`src-tauri/src/updater.rs`).
- On Linux, in-app self-update applies to **AppImage** builds; `.deb`/`.rpm` installs open the GitHub Release page instead.
- OS code signing (Windows Authenticode / macOS notarization) is currently deferred.
- Never commit `openspec/` (it is local-only and ignored in `.gitignore`).
