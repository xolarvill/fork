#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);

if (args.length === 0 || args.includes("--help") || args.includes("-h")) {
  console.log("Usage: node scripts/bump-version.mjs <major|minor|patch|X.Y.Z> [--tag]");
  process.exit(0);
}

const targetArg = args.find((a) => !a.startsWith("-"));
const shouldTag = args.includes("--tag");

const pkgPath = path.join(root, "package.json");
const tauriPath = path.join(root, "src-tauri", "tauri.conf.json");
const cargoPath = path.join(root, "Cargo.toml");
const readmePath = path.join(root, "README.md");

const pkg = JSON.parse(fs.readFileSync(pkgPath, "utf8"));
const current = pkg.version;

const SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?$/;
const curMatch = current.match(SEMVER_RE);
if (!curMatch) {
  console.error(`Current package.json version is not valid semver: ${current}`);
  process.exit(1);
}

let next = targetArg;
if (targetArg === "major" || targetArg === "minor" || targetArg === "patch") {
  let major = Number(curMatch[1]);
  let minor = Number(curMatch[2]);
  let patch = Number(curMatch[3]);
  if (targetArg === "major") {
    major += 1;
    minor = 0;
    patch = 0;
  } else if (targetArg === "minor") {
    minor += 1;
    patch = 0;
  } else {
    patch += 1;
  }
  next = `${major}.${minor}.${patch}`;
}

if (!next || !SEMVER_RE.test(next)) {
  console.error(`Invalid target version: ${targetArg}`);
  process.exit(1);
}

// 1. package.json
pkg.version = next;
fs.writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + "\n", "utf8");

// 2. src-tauri/tauri.conf.json
const tauriConf = JSON.parse(fs.readFileSync(tauriPath, "utf8"));
tauriConf.version = next;
fs.writeFileSync(tauriPath, JSON.stringify(tauriConf, null, 2) + "\n", "utf8");

// 3. Cargo.toml ([workspace.package] version)
const cargoRaw = fs.readFileSync(cargoPath, "utf8");
const updatedCargo = cargoRaw.replace(
  /(\[workspace\.package\][\s\S]*?^version\s*=\s*")[^"]+(")/m,
  `$1${next}$2`,
);
if (updatedCargo === cargoRaw && current !== next) {
  console.error("Failed to update [workspace.package] version in Cargo.toml");
  process.exit(1);
}
fs.writeFileSync(cargoPath, updatedCargo, "utf8");

// 4. README.md (static release badge)
const readmeRaw = fs.readFileSync(readmePath, "utf8");
const updatedReadme = readmeRaw.replace(
  /(https:\/\/img\.shields\.io\/static\/v1\?label=release&message=v)[^&")]+(&color=)/,
  `$1${next}$2`,
);
if (updatedReadme === readmeRaw && current !== next) {
  console.error("Failed to update release badge version in README.md");
  process.exit(1);
}
fs.writeFileSync(readmePath, updatedReadme, "utf8");

console.log(`Updated version: ${current} -> ${next}`);
console.log("  - package.json");
console.log("  - src-tauri/tauri.conf.json");
console.log("  - Cargo.toml ([workspace.package])");
console.log("  - README.md (release badge)");

if (shouldTag) {
  execFileSync("git", ["add", "package.json", "src-tauri/tauri.conf.json", "Cargo.toml", "README.md"], {
    cwd: root,
    stdio: "inherit",
  });
  execFileSync("git", ["commit", "-m", `chore(release): v${next}`], {
    cwd: root,
    stdio: "inherit",
  });
  execFileSync("git", ["tag", "-a", `v${next}`, "-m", `Release v${next}`], {
    cwd: root,
    stdio: "inherit",
  });
  console.log(`\nCreated commit and tag v${next}. Push with:`);
  console.log("  git push --follow-tags");
} else {
  console.log("\nTo commit & tag:");
  console.log(`  node scripts/bump-version.mjs ${next} --tag`);
}
