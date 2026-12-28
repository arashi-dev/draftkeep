#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, "..");

const SEMVER_RE =
  /^\d+\.\d+\.\d+(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

const files = {
  packageJson: path.join(rootDir, "package.json"),
  packageLock: path.join(rootDir, "package-lock.json"),
  tauriConf: path.join(rootDir, "src-tauri", "tauri.conf.json"),
  tauriAndroidConf: path.join(rootDir, "src-tauri", "tauri.android.conf.json"),
  cargoToml: path.join(rootDir, "src-tauri", "Cargo.toml"),
  cargoLock: path.join(rootDir, "src-tauri", "Cargo.lock"),
};

function computeAndroidVersionCode(version) {
  const core = version.split(/[-+]/)[0];
  const parts = core.split(".").map((part) => Number.parseInt(part, 10));
  if (parts.length !== 3 || parts.some((n) => !Number.isInteger(n) || n < 0)) {
    throw new Error(`Cannot derive Android versionCode from version "${version}".`);
  }
  const [major, minor, patch] = parts;
  if (minor >= 1000 || patch >= 1000) {
    throw new Error(
      `Version "${version}" exceeds Android versionCode component bounds (minor and patch must be < 1000).`
    );
  }
  return major * 1_000_000 + minor * 1_000 + patch;
}

function normalizeVersion(raw) {
  const trimmed = String(raw || "").trim();
  const stripped = trimmed.startsWith("v") ? trimmed.slice(1) : trimmed;
  if (!SEMVER_RE.test(stripped)) {
    throw new Error(
      `Invalid semver version "${raw}". Expected e.g. 0.1.0 or v0.1.0.`
    );
  }
  return stripped;
}

function readJson(filePath) {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function writeJsonPreservingEol(filePath, data) {
  const existing = fs.readFileSync(filePath, "utf8");
  const eol = existing.includes("\r\n") ? "\r\n" : "\n";
  const trailingNewline = existing.endsWith("\n") ? eol : "";
  const formatted = JSON.stringify(data, null, 2).replace(/\n/g, eol) + trailingNewline;
  fs.writeFileSync(filePath, formatted, "utf8");
}

function readCargoPackageVersion(tomlText) {
  const pkgMatch = tomlText.match(/^\[package\]\s*\r?\n([\s\S]*?)(?=^\[|(?![\s\S]))/m);
  if (!pkgMatch) {
    throw new Error("Could not find [package] section in src-tauri/Cargo.toml");
  }
  const verMatch = pkgMatch[1].match(/^version\s*=\s*"([^"]+)"/m);
  if (!verMatch) {
    throw new Error("Could not find version field in [package] of src-tauri/Cargo.toml");
  }
  return verMatch[1];
}

function replaceCargoPackageVersion(tomlText, nextVersion) {
  const lines = tomlText.split(/(\r?\n)/);
  let inPackage = false;
  let replaced = false;
  for (let i = 0; i < lines.length; i += 2) {
    const line = lines[i];
    const sectionMatch = line.match(/^\s*\[([^\]]+)\]\s*$/);
    if (sectionMatch) {
      inPackage = sectionMatch[1].trim() === "package";
      continue;
    }
    if (inPackage && /^version\s*=\s*"[^"]+"/.test(line)) {
      lines[i] = line.replace(/^version\s*=\s*"[^"]+"/, `version = "${nextVersion}"`);
      replaced = true;
      break;
    }
  }
  if (!replaced) {
    throw new Error("Failed to update [package] version in src-tauri/Cargo.toml");
  }
  return lines.join("");
}

function readVersions() {
  const pkg = readJson(files.packageJson);
  const tauri = readJson(files.tauriConf);
  const cargoToml = fs.readFileSync(files.cargoToml, "utf8");
  const versions = {
    "package.json": pkg.version,
    "src-tauri/tauri.conf.json": tauri.version,
    "src-tauri/Cargo.toml": readCargoPackageVersion(cargoToml),
  };
  if (fs.existsSync(files.packageLock)) {
    const lock = readJson(files.packageLock);
    versions["package-lock.json"] = lock.version;
    if (lock.packages && lock.packages[""]) {
      versions['package-lock.json (packages[""])'] = lock.packages[""].version;
    }
  }
  return versions;
}

function checkVersions(expectedArg) {
  const versions = readVersions();
  const entries = Object.entries(versions);
  const expected = expectedArg ? normalizeVersion(expectedArg) : entries[0][1];
  const expectedVersionCode = computeAndroidVersionCode(expected);

  let ok = true;
  for (const [label, version] of entries) {
    const matches = version === expected;
    if (!matches) ok = false;
    console.log(`${matches ? "OK" : "MISMATCH"}  ${label}: ${version} (expected ${expected})`);
  }

  const tauriAndroid = readJson(files.tauriAndroidConf);
  const actualVersionCode = tauriAndroid?.bundle?.android?.versionCode;
  const versionCodeMatches = actualVersionCode === expectedVersionCode;
  if (!versionCodeMatches) ok = false;
  console.log(
    `${versionCodeMatches ? "OK" : "MISMATCH"}  src-tauri/tauri.android.conf.json (bundle.android.versionCode): ${actualVersionCode} (expected ${expectedVersionCode})`
  );

  if (!ok) {
    console.error(
      `\nVersion mismatch detected. Run "npm run release:bump -- ${expected}" to synchronize manifests.`
    );
    process.exit(1);
  }
  console.log(`\nAll version manifests match ${expected} (Android versionCode ${expectedVersionCode}).`);
}

function bumpVersions(nextArg) {
  const nextVersion = normalizeVersion(nextArg);
  const nextVersionCode = computeAndroidVersionCode(nextVersion);

  const pkg = readJson(files.packageJson);
  pkg.version = nextVersion;
  writeJsonPreservingEol(files.packageJson, pkg);

  if (fs.existsSync(files.packageLock)) {
    const lock = readJson(files.packageLock);
    lock.version = nextVersion;
    if (lock.packages && lock.packages[""]) {
      lock.packages[""].version = nextVersion;
    }
    writeJsonPreservingEol(files.packageLock, lock);
  }

  const tauri = readJson(files.tauriConf);
  tauri.version = nextVersion;
  writeJsonPreservingEol(files.tauriConf, tauri);

  const tauriAndroid = readJson(files.tauriAndroidConf);
  tauriAndroid.bundle = tauriAndroid.bundle || {};
  tauriAndroid.bundle.android = tauriAndroid.bundle.android || {};
  tauriAndroid.bundle.android.versionCode = nextVersionCode;
  writeJsonPreservingEol(files.tauriAndroidConf, tauriAndroid);

  const cargoToml = fs.readFileSync(files.cargoToml, "utf8");
  fs.writeFileSync(
    files.cargoToml,
    replaceCargoPackageVersion(cargoToml, nextVersion),
    "utf8"
  );

  // Keep Cargo.lock in sync for the draftkeep package.
  if (fs.existsSync(files.cargoLock)) {
    try {
      execFileSync(
        "cargo",
        ["update", "--manifest-path", files.cargoToml, "--package", "draftkeep", "--offline"],
        { cwd: rootDir, stdio: "inherit" }
      );
    } catch {
      execFileSync(
        "cargo",
        ["update", "--manifest-path", files.cargoToml, "--package", "draftkeep"],
        { cwd: rootDir, stdio: "inherit" }
      );
    }
  }

  console.log(`\nBumped DraftKeep to ${nextVersion}:`);
  checkVersions(nextVersion);
  console.log(`\nNext steps:`);
  console.log(`  git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/tauri.android.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock`);
  console.log(`  git commit -m "chore(release): bump version to ${nextVersion}"`);
  console.log(`  git tag v${nextVersion}`);
  console.log(`  git push origin main --tags`);
}

function main() {
  const args = process.argv.slice(2);
  if (args.length === 0) {
    console.error("Usage:");
    console.error("  node scripts/bump-version.mjs <x.y.z>");
    console.error("  node scripts/bump-version.mjs --check [x.y.z|vx.y.z]");
    process.exit(1);
  }
  if (args[0] === "--check") {
    checkVersions(args[1]);
    return;
  }
  bumpVersions(args[0]);
}

main();
