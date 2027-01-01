<div align="center">

<img src="src-tauri/icons/128x128.png" width="84" height="84" alt="Fork icon" />

# Fork

**A 24/7 local secret gateway for you and your AI agents.**

[![release](https://img.shields.io/github/v/release/neational/fork?color=18181b&label=release)](https://github.com/neational/fork/releases/latest)
[![status](https://img.shields.io/badge/status-Stage%203%20migration%20%26%20sync-brightgreen)](#status)
[![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)](#download)
[![local](https://img.shields.io/badge/data-local--first-brightgreen)](#)
[![ui](https://img.shields.io/badge/UI-light%20minimal-fafafa?labelColor=18181b)](#)

</div>


Fork sits quietly in your system and keeps all secrets in a vault for distribution. You store each credential once — Admin tokens, Google service account JSON files, Meta Ads tokens, AI keys — and reuse them across every project with **one batch approval popup** and **zero source code changes**.

## Download

Get the latest desktop app or standalone `fork` CLI from [GitHub Releases](https://github.com/neational/fork/releases/latest):

| Platform | Desktop App | Standalone CLI (+ `SKILL.md`) |
| --- | --- | --- |
| **macOS (Apple Silicon)** | `Fork_*_aarch64.dmg` | `fork-cli-*-macos-arm64.tar.gz` |
| **macOS (Intel)** | `Fork_*_x64.dmg` | `fork-cli-*-macos-x64.tar.gz` |
| **Windows (x64)** | `Fork_*_x64-setup.exe` / `Fork_*_x64_en-US.msi` | `fork-cli-*-windows-x64.zip` |
| **Linux (x64)** | `Fork_*_amd64.deb` | `fork-cli-*-linux-x64.tar.gz` |

> **macOS first launch:** Unsigned builds may trigger Gatekeeper. If macOS reports the app is damaged, run `xattr -cr /Applications/Fork.app` once.

## Quick Start

1. **Create or restore your vault** — Set a master recovery passphrase (8+ characters) and optionally enable **Windows Hello** or **Touch ID**, or restore an existing vault from **Cloudflare R2** / a local sync folder (iCloud Drive / OneDrive / Dropbox).
2. **Optional E2EE cloud sync** — Keep profiles synced across your machines (or share a **read-only** team vault via Cloudflare R2 Read-Only tokens). Cloud providers never see plaintext keys.
3. **Add your first credential & connect agents** — Pick a template (**Shopify Admin**, **Google Service Account** with `.json` drag-and-drop, **Meta Ads**, **API Key**, or **Custom**), then open **Settings → Agent Skill** to install `SKILL.md` in one click.

## How It Works

1. **Store each credential once** as a Service Profile in Fork.
2. **Ask your agent to build or run a project** — via `SKILL.md`, the agent inspects available profile *names and fields* (never values) and writes a secret-free `fork.toml`.
3. **Approve once in a batch popup** — Fork opens a single compact window listing all requested profiles. Swap stores inline if needed (e.g., `shopify-main` ↔ `shopify-test`) and click **Approve & Bind**.
4. **Run with zero code changes** — your code reads normal environment variables and file paths. Bound projects run silently, and accidental secret prints in terminal output are automatically redacted (`***`).

```toml
# fork.toml — zero secrets, safe to commit to Git
[project]
name = "finance-report"

[profiles]
shopify = "shopify-main"
ga4 = "ga4-main"

[env]
SHOPIFY_DOMAIN = "shopify.domain"
SHOPIFY_ADMIN_TOKEN = "shopify.admin_token"
GA4_PROPERTY_ID = "ga4.property_id"

[files]
GOOGLE_APPLICATION_CREDENTIALS = "ga4.service_account_json"
```

## Key Highlights

- **Ultra-light 24/7 residency** — closing the main window destroys the UI WebView so only the tiny background tray daemon stays running.
- **Single source of truth** — update a rotated token in one place; every bound project picks it up on the next run.
- **Zero popup fatigue** — vault unlock and project binding are decoupled; multi-profile requests merge into one popup, and bound projects run silently.
- **Pure light, native feel** — bright, minimalist UI tailored to both Windows and macOS, with switchable tray / menu bar icon styles.
- **Zero-knowledge E2EE sync** — sync encrypted single-file vaults (`vaults/<vault_id>.v1.enc`) via **Cloudflare R2** or a local sync folder, with **read-only** mode for small teams and conflict-safe copies.
- **Zero-exposure migration** — run `fork migrate scan` / `apply` to import legacy `.env` and Service Account `.json` files into Fork without ever exposing plaintext values to AI agents (auto-deduplicates against your vault and leaves original files untouched for your review).
- **On-demand provisioning** — when a project references a missing credential, `fork request` or `fork create` opens an inline creation card right inside the same approval popup.
- **Lightweight update checks** — zero-polling check against GitHub Releases (once per 24h on open or manually in Settings) with one-click platform installer download.

## Status

Currently at **Stage 3 (Modes 1 & 2)** — local vault, standalone CLI, lightweight update checker, E2EE cloud sync (**Cloudflare R2** & **local sync folders**), zero-exposure project migration (`fork migrate`), and on-demand credential creation (`fork request` / `fork create`) are ready.

See full product and technical details in [docs/spec.md](docs/spec.md).

## Roadmap

- [x] Product & technical specification (`docs/spec.md`)
- [x] **Stage 0** — Pure-light desktop UX MVP (Windows & macOS native chrome, tray icon switcher, batch approval popup)
- [x] **Stage 1** — Encrypted local vault, zero-WebView tray daemon, multi-step onboarding, local IPC, `fork` CLI, streaming output redaction, `SKILL.md`
- [x] **Stage 1.5** — Native Windows Hello / DPAPI, macOS Touch ID / Keychain, screen-lock auto-lock, login item, passphrase rotation, developer mode, and automated cross-platform releases
- [x] **Stage 2** — Lightweight update checker & end-to-end encrypted cloud sync (Cloudflare R2 + local sync folders + read-only team mode)
- [x] **Stage 3 (Modes 1 & 2)** — Zero-exposure legacy project migration (`fork migrate scan/apply`) & on-demand credential provisioning (`fork request` auto-create / `fork create`)
- [ ] **Stage 3 (Next)** — Optional local HTTP proxy/tunnel mode & enterprise Workers auth gateway
