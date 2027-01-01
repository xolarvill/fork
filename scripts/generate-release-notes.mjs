#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";

function parseArgs(argv) {
  const opts = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--version") opts.version = argv[++i];
    else if (a === "--tag") opts.tag = argv[++i];
    else if (a === "--prev-tag") opts.prevTag = argv[++i];
    else if (a === "--repo") opts.repo = argv[++i];
    else if (a === "--out") opts.out = argv[++i];
    else if (a === "--legacy-cli-names") opts.legacyCliNames = true;
    else if (a === "--help" || a === "-h") {
      console.log(
        "Usage: node scripts/generate-release-notes.mjs --version <X.Y.Z> [--tag vX.Y.Z] [--prev-tag vA.B.C] [--repo owner/name] [--out file.md] [--legacy-cli-names]",
      );
      process.exit(0);
    }
  }
  return opts;
}

function runGit(args) {
  try {
    return execFileSync("git", args, { encoding: "utf8" }).trim();
  } catch {
    return "";
  }
}

function detectRepo() {
  const url = runGit(["config", "--get", "remote.origin.url"]);
  const m = url.match(/github\.com[:/]([^/]+\/[^/.]+?)(?:\.git)?$/);
  return m ? m[1] : "xolarvill/fork";
}

function findPreviousTag(currentTag) {
  const raw = runGit(["tag", "--sort=-v:refname"]);
  if (!raw) return "";
  const tags = raw.split(/\r?\n/).filter(Boolean);
  const idx = currentTag ? tags.indexOf(currentTag) : -1;
  if (idx >= 0 && idx + 1 < tags.length) return tags[idx + 1];
  if (idx === -1 && tags.length > 0 && tags[0] !== currentTag) return tags[0];
  return "";
}

function collectCommits(prevTag, currentTag) {
  const range = prevTag ? `${prevTag}..${currentTag || "HEAD"}` : currentTag || "HEAD";
  const raw = runGit(["log", "--pretty=format:%h\t%s", range]);
  if (!raw) return [];

  const buckets = {
    features: [],
    ui: [],
    fixes: [],
    other: [],
  };

  for (const line of raw.split(/\r?\n/)) {
    if (!line) continue;
    const [hash, ...rest] = line.split("\t");
    const subject = rest.join("\t").trim();
    if (/^chore\(release\):/i.test(subject)) continue;

    const entry = `- ${subject} (${hash})`;
    if (/^feat(\([^)]+\))?:/i.test(subject)) buckets.features.push(entry);
    else if (/^ui(\([^)]+\))?:/i.test(subject)) buckets.ui.push(entry);
    else if (/^fix(\([^)]+\))?:/i.test(subject)) buckets.fixes.push(entry);
    else buckets.other.push(entry);
  }

  return buckets;
}

const opts = parseArgs(process.argv.slice(2));
const version =
  opts.version || JSON.parse(fs.readFileSync("package.json", "utf8")).version;
const tag = opts.tag || `v${version}`;
const repo = opts.repo || process.env.GITHUB_REPOSITORY || detectRepo();
const prevTag = opts.prevTag !== undefined ? opts.prevTag : findPreviousTag(tag);

const cliFiles = opts.legacyCliNames
  ? {
      macArm: `fork-cli-${version}-aarch64-apple-darwin.tar.gz`,
      macX64: `fork-cli-${version}-x86_64-apple-darwin.tar.gz`,
      winX64: `fork-cli-${version}-x86_64-pc-windows-msvc.zip`,
      linuxX64: `fork-cli-${version}-x86_64-unknown-linux-gnu.tar.gz`,
    }
  : {
      macArm: `fork-cli-${version}-macos-arm64.tar.gz`,
      macX64: `fork-cli-${version}-macos-x64.tar.gz`,
      winX64: `fork-cli-${version}-windows-x64.zip`,
      linuxX64: `fork-cli-${version}-linux-x64.tar.gz`,
    };

const lines = [
  "## Downloads",
  "",
  "| Platform | Desktop App | Standalone CLI (+ `SKILL.md`) |",
  "| --- | --- | --- |",
  `| macOS (Apple Silicon) | \`Fork_${version}_aarch64.dmg\` | \`${cliFiles.macArm}\` |`,
  `| macOS (Intel) | \`Fork_${version}_x64.dmg\` | \`${cliFiles.macX64}\` |`,
  `| Windows (x64) | \`Fork_${version}_x64-setup.exe\` / \`Fork_${version}_x64_en-US.msi\` | \`${cliFiles.winX64}\` |`,
  `| Linux (x64) | \`Fork_${version}_amd64.deb\` | \`${cliFiles.linuxX64}\` |`,
  "",
  "> **macOS first launch:** Unsigned builds may trigger Gatekeeper. If macOS reports the app is damaged, run `xattr -cr /Applications/Fork.app` once.",
  "",
];

const buckets = collectCommits(prevTag, tag);
const sections = [
  ["Features", buckets.features],
  ["UI & UX", buckets.ui],
  ["Fixes", buckets.fixes],
  ["Docs & Maintenance", buckets.other],
].filter(([, items]) => items && items.length > 0);

if (sections.length > 0) {
  lines.push("## What's Changed", "");
  for (const [title, items] of sections) {
    lines.push(`### ${title}`, "", ...items, "");
  }
}

if (prevTag) {
  lines.push(
    `**Full Changelog**: https://github.com/${repo}/compare/${prevTag}...${tag}`,
    "",
  );
} else {
  lines.push(
    `See [README.md](https://github.com/${repo}/blob/${tag}/README.md) and [docs/spec.md](https://github.com/${repo}/blob/${tag}/docs/spec.md) for documentation.`,
    "",
  );
}

const markdown = lines.join("\n").trimEnd() + "\n";

if (opts.out) {
  fs.writeFileSync(opts.out, markdown, "utf8");
  console.log(`Wrote release notes to ${opts.out}`);
} else {
  process.stdout.write(markdown);
}
