<div align="center">

# Fork

**A 24/7 local secret gateway for you and your AI agents.**

[![status](https://img.shields.io/badge/status-Stage%201%20working%20local%20vault-brightgreen)](#status)
[![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)](#)
[![local](https://img.shields.io/badge/data-local--first-brightgreen)](#)
[![ui](https://img.shields.io/badge/UI-light%20minimal-fafafa?labelColor=18181b)](#)

</div>

---

Fork sits quietly in your system tray like Clash Verge or Magpie. You store each credential once — Shopify Admin tokens, Google GA4 / GSC service account JSON files, AI keys, ad tokens — and reuse them across every project with **one batch approval popup** and **zero source code changes**.

## Why

- Copying the same Shopify, GA4, and GSC credentials across SEO, creative, finance, and ads projects is tedious.
- Pasting secrets into AI chat windows or scattering `.env` files across repositories leaks them into agent context and Git history.
- Cloud secret managers add accounts, network friction, and extra trust assumptions when you just want a fast local workflow.

## How It Works

1. **Add each credential once** as a Service Profile in Fork (supports multi-field credentials and dragging in Google `.json` key files).
2. **Ask your agent to build or run a project** — via Fork's `SKILL.md`, the agent inspects available profile *names and fields* (never values) and writes a secret-free `fork.toml`.
3. **Approve once in a batch popup** — Fork pops up a single compact window listing all requested profiles. Swap stores inline if needed (e.g. `shopify-main` ↔ `shopify-test`) and click **Approve & Bind**.
4. **Run with zero code changes** — your project reads normal environment variables and file paths. Subsequent runs are completely silent, and any secret that accidentally prints to terminal output is automatically redacted (`***`).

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

- **Single source of truth** — update a rotated token in one place; every bound project picks it up on the next run.
- **Zero popup fatigue** — vault unlock and project binding are decoupled; batch requests merge into a single popup, and bound projects run silently.
- **Pure light, native feel** — bright, minimalist desktop UI built for staying unobtrusive in your tray all day.
- **Escape hatch included** — need a plain `.env` for a legacy tool? Export it manually, track the warning badge, and clean it up in one click.
- **Built for future E2EE sync** — secret profiles are cleanly separated from machine-local state so encrypted cross-machine sync slots in later.

## Status

Currently in **Stage 1: Real Local Vault & Ultra-Thin Tray Daemon** (Cargo workspace: `fork-core` + `fork-cli` + Tauri v2 `fork-desktop`).

- Real encrypted SQLite vault (`Argon2id` + `XChaCha20-Poly1305` + `zeroize`) with Option A onboarding (master recovery passphrase + Windows Hello / Touch ID).
- **Zero-WebView idle residency** — closing the main window destroys the WebView so only the pure-Rust tray + IPC daemon stays resident.
- Standalone `fork` CLI (`status`, `catalog`, `request`, `run`, `lock`, `env export/clean`) with ephemeral temp file mounting and linear streaming `***` output redaction.

See the full product & technical specification in [docs/spec.md](docs/spec.md).

## Roadmap

- [x] Product & technical specification (`docs/spec.md`)
- [x] **Stage 0** — Pure-light desktop UX MVP (Windows & macOS native chrome, tray icon switcher, batch approval popup)
- [x] **Stage 1** — Real `fork-core` encryption, zero-WebView tray daemon, onboarding, Named Pipe / Unix Socket IPC, `fork` CLI, stdout redaction, `SKILL.md`
- [ ] **Stage 1.5** — Signed macOS Touch ID (`LAContext`) verification & installer packaging
- [ ] **Stage 2** — End-to-end encrypted cloud sync & optional HTTP proxy mode
