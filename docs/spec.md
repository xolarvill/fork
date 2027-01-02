# Fork Product & Technical Specification

> **Status**: Draft v0.1 (UX-First MVP phase)
> **Platforms**: Windows (primary MVP), macOS, Linux
> **Design Language**: Pure Light Mode, minimalist native desktop (shadcn/ui Zinc-Light)

---

## 1. Product Vision & Priorities

Fork is a **24/7 local-first secret gateway** that lives quietly in your system tray (similar in form factor to Clash Verge or Magpie). It exists so you and your AI coding agents can wire up API keys, service credentials, and key files across multiple projects **without pasting secrets into chat, duplicating `.env` files everywhere, or modifying project source code**.

### Priority Order

1. **Convenience (P0)** — Store each credential once. Reuse it across SEO, creative, finance, ads, and automation projects with a single batch approval popup. No copy-paste, no per-project config churn, no biometric spam.
2. **Security (P1)** — Secrets never enter AI chat history or project Git repositories by default. Child process stdout/stderr is redacted (`***`) if a secret accidentally leaks at runtime.
3. **Manageability (P2)** — Reverse lookup (which projects use this credential), one-place rotation, instant pause/revoke, and clean activity history.

### Non-Goals (For Now)

- Not a cloud-first SaaS (optional end-to-end encrypted backup/sync uses your own R2 bucket or local sync folder).
- Not a team/enterprise IAM platform.
- Not a browser password manager.
- Not defending against local malware or compromised administrator accounts on the same OS user session (honest threat model: defend against accidental chat pastes, AI file reads, Git leaks, and log leaks).

---

## 2. Core User Workflow (The 30-Second Loop)

1. **One-time entry** — Add a credential *profile* once inside Fork (e.g., `shopify-main`, `ga4-main`, `gsc-main`). Fork stays idle in the system tray.
2. **New project request** — Tell your AI agent to build or run a project (e.g., `finance-report`) that needs Shopify orders and GA4 data.
3. **Catalog discovery (no values)** — Using Fork's `SKILL.md`, the agent queries the local catalog. It sees only profile names, slugs, categories, and field names (`domain`, `admin_token`, `service_account_json`) — **never plaintext values**.
4. **Manifest generation** — The agent writes a secret-free `fork.toml` into the project root describing which profiles map to which env vars or temp files, then invokes `fork request`.
5. **Single batch approval** — Fork raises **one** compact floating popup listing all requested profiles. You can uncheck items, expand exact env/file mappings, or swap a store/environment inline (e.g., `shopify-main` ↔ `shopify-test`), then click **Approve & Bind** once.
6. **Zero-adaptation execution** — The agent runs the project via `fork run -- <cmd>`. Project code uses standard env vars and file paths with zero Fork SDK imports. Subsequent runs are completely silent.

---

## 3. System Architecture

Fork is composed of four cleanly separated layers:

| Component | Responsibility | Stack |
| --- | --- | --- |
| **`fork-core`** | Vault crypto, profile storage, `fork.toml` parser, mapping engine, policy rules, sync envelope format. Reused by desktop and future headless Linux servers. | Rust library crate |
| **`fork-cli`** | Fast single-binary CLI (`fork catalog`, `fork request`, `fork run -- <cmd>`) for developers and AI agents. Starts in milliseconds, mounts ephemeral credential files, and redacts stdout/stderr. | Rust binary crate |
| **`fork-app`** | 24/7 "tray-as-daemon" desktop app: system tray residency, main management UI, and frameless floating batch-approval popup. | Tauri v2 + React + TypeScript + Tailwind v4 |
| **OS Unlock Layer** | Platform-native authentication and key wrapping: Windows Hello + DPAPI, macOS Touch ID + Keychain, Linux Secret Service / master password fallback. | Rust OS bindings |

### Local IPC

- **Windows**: Named Pipe (scoped to current user).
- **macOS / Linux**: Unix Domain Socket (mode `0600`).
- **No exposed HTTP port** by default, avoiding cross-site browser probing and enabling caller process inspection (PID / path) for approval prompts and audit logs.

### Daemon Model

On desktop, Fork uses a **tray-as-daemon** architecture: closing the main window hides it while keeping the Rust backend resident in the tray (~15–30 MB idle). No privileged background service installer is required.

---

## 4. Zero-Adaptation Project Integration

Fork keeps **project source code 100% unaware of Fork**:

- **Standard env vars**: Source code simply reads `os.getenv("SHOPIFY_ADMIN_TOKEN")` or `process.env.OPENAI_API_KEY`.
- **Field mapping**: Different projects can bind the same profile field to different variable names (e.g., `SHOPIFY_TOKEN` in SEO vs. `SHOPIFY_ADMIN_KEY` in Finance).
- **Ephemeral file mounting**: File-based credentials (such as Google Service Account JSON for GA4/GSC) are materialized to a short-lived, user-restricted temporary file before starting the child process, its path is injected via the configured env var (e.g., `GOOGLE_APPLICATION_CREDENTIALS`), and the file is deleted when the process exits.
- **Output redaction**: `fork run` streams child stdout/stderr through an in-memory matcher that replaces any exact plaintext secret value with `***` before returning output to the terminal or AI agent.
- **Escape hatch (managed `.env` copy)**: For legacy tools or IDE buttons that cannot launch through `fork run`, users may manually trigger **Export temporary `.env`**. Fork tracks the copy, surfaces an amber warning badge on the project card, and provides one-click revocation/cleanup.

---

## 5. `fork.toml` Manifest Specification

Inspired by `uv` / `pyproject.toml` and `.env`, `fork.toml` contains **zero secrets** and is safe to commit to Git. When switching machines or pairing with future cloud sync, cloning the repo plus unlocking Fork reconnects the project automatically.

### Full Form (Recommended for Multi-Store / Multi-Environment)

```toml
[project]
name = "finance-report"

# Logical slots bound to specific Fork profiles (swappable per machine or in the approval popup)
[profiles]
shopify = "shopify-main"
ga4 = "ga4-main"
gsc = "gsc-main"

# Environment variable mappings (alias.field)
[env]
SHOPIFY_DOMAIN = "shopify.domain"
SHOPIFY_ADMIN_TOKEN = "shopify.admin_token"
GA4_PROPERTY_ID = "ga4.property_id"
GSC_SITE_URL = "gsc.site_url"

# Ephemeral file injections (materialized for process lifetime, deleted on exit)
[files]
GOOGLE_APPLICATION_CREDENTIALS = "ga4.service_account_json"
```

### Shorthand Form (Minimal Projects)

For simple single-key projects, `[profiles]` may be omitted by referencing `profile_slug.field_name` directly:

```toml
[project]
name = "quick-script"

[env]
OPENAI_API_KEY = "openai-main.api_key"
```

### Parsing Rules

- Unknown future keys should be ignored with a warning so manifests stay forward-compatible.
- A project's `fork.toml` drives **batch approval**: `fork request` collects all referenced profiles and presents them together in a single popup.
- Adding a new profile later triggers an **incremental** popup for the newly added profile(s) only.

---

## 6. Data Model & Future E2EE Sync Boundary

### Core Entities

1. **Secret Profile (`SecretProfile`)**
   - `id`, `slug` (stable key used in `fork.toml`), `name`, `category` (`shopify` | `google` | `ai` | `ads` | `custom`).
   - `fields`: array of `{ key, label, kind: "text" | "secret" | "file", value, fileName? }`.
   - `highSensitivity`: boolean (default `false`; if `true`, requires biometric confirmation on new binding).
   - `updatedAt`, `version`.
2. **Project Binding (`ProjectBinding`)** — machine-local
   - `id`, `name`, `path`, `status` (`active` | `paused`).
   - `mappings`: profile slot → bound `profileId`, env mappings, file mappings.
   - `hasLocalEnvCopy`: boolean + optional `localEnvPath` (for the `.env` escape hatch).
   - `lastUsedAt`, `approvedAt`.
3. **Activity Entry (`ActivityEntry`)** — machine-local
   - `id`, `timestamp`, `type` (`approval` | `once` | `rejected` | `silent_run` | `redaction` | `env_export` | `env_cleanup` | `vault`).
   - `projectName`, `profileSlugs`, `summary`, `redactionCount?`.

### Encryption & Sync Separation

- **Cryptographic primitives (Stage 1)**: `Argon2id` key derivation + `XChaCha20-Poly1305` authenticated encryption + `zeroize` on sensitive in-memory buffers.
- **Storage split**:
  - *Syncable encrypted envelopes*: `SecretProfile` records with version metadata / timestamps.
  - *Local-only SQLite tables*: local project paths, active session tokens, audit/activity logs, `.env` export tracking.
- Because the split exists from day one, Stage 2 E2EE cloud sync (WebDAV, Cloudflare R2, S3, or private Git) syncs only opaque encrypted envelopes without rewriting the schema.

---

## 7. Unlock & Batch Approval Cadence

Decoupling **Vault Unlock** from **Project Authorization** prevents popup fatigue:

| Scenario | Popup Shown | Biometric Prompt (Windows Hello / Touch ID) |
| --- | --- | --- |
| Idle / post-boot before first request | None | None (lazy unlock on first real need) |
| New project requests 1 or 5+ profiles | **1 batch popup** containing all profiles | **0** if vault already unlocked (1-click Approve); **1** if locked ("Unlock & Approve" merges both) |
| Existing project adds new profile(s) | **1 incremental popup** (new items only) | Same as above |
| Bound project runs repeatedly (`fork run`) | **0 popups** (completely silent) | **0** (logged silently in Activity) |
| Profile manually marked High-Sensitivity | 1 batch popup (marked amber) | Optional per-binding biometric confirmation (off by default) |

Configurable auto-lock TTL options: **Lock on screen lock**, **4 hours**, **8 hours** (default), **24 hours**, **Manual only**.

---

## 8. UI/UX Specification

### Visual Direction

- **Pure Light Mode only** — clean, bright, minimalist native desktop feel.
- **Palette (shadcn/ui Zinc-Light)**:
  - Canvas background: `#FAFAFA`
  - Sidebar surface: `#F5F5F7`
  - Cards / popup surface: `#FFFFFF`
  - Hairline borders: `#E4E4E7`
  - Primary ink: `#18181B`
  - Muted ink: `#71717A`
  - Accents (restrained): Emerald (active / unlocked / approved), Amber (locked / high-sensitivity / `.env` copy warning), Rose (rejected / revoked).
- **Typography**: System native sans (`Segoe UI Variable` / `SF Pro`) with monospace for slugs, paths, env var names, and `fork.toml`.

### Surface Map (1 Popup + 4 Main Views)

1. **Floating Batch Approval Popup** (`440 × 540`, frameless, always-on-top, bottom-right anchor)
   - Draggable header with lock status pill & reject close button.
   - Project name, monospace path, source badge (`Agent batch request`).
   - Checkbox list of requested profiles (all checked by default) with inline **profile/store switcher** (e.g., `shopify-main` ↔ `shopify-test`), high-sensitivity amber indicator, and expandable env/file mapping rows.
   - Collapsible `fork.toml` preview.
   - Footer actions: `Reject` (`Esc`), `Allow Once`, primary **`Approve & Bind (N)`** or **`Unlock & Approve (N)`** (`Enter`, triggers simulated/native biometric verification).
2. **Main View · Vault**
   - Category pills (`All`, `Shopify`, `Google`, `AI`, `Ads`, `Custom`), search bar, `+ New Profile`.
   - Profile cards showing bound project count, masked fields with per-field reveal toggle, high-sensitivity toggle, edit/delete.
   - Create/Edit modal with templates (`Shopify Admin`, `Google Service Account`, `API Key`, `Custom`) and real **`.json` drag-and-drop** parser for Google Service Account credentials.
3. **Main View · Projects**
   - Bound project cards with path, profile pills, env/file count, last used timestamp, active/paused toggle, revoke button.
   - Per-project actions: `View fork.toml` (with copy), `Simulate Silent Run` (MVP demo), `Export .env` escape hatch (triggers amber local-copy banner + `Clean Up` button).
4. **Main View · Activity**
   - Filterable chronological timeline (`All`, `Approvals`, `Silent Runs`, `Redactions`, `Env Copies`) highlighting redacted stdout occurrences (`***`).
5. **Main View · Settings**
   - Auto-lock policy selector, Windows Hello toggle, launch at login / close-to-tray behavior.
   - **One-Click Agent Skill Installer** cards (`Claude Code`, `Codex`, `Cursor`, `Antigravity`) with install/sync toggles and collapsible `SKILL.md` preview.
   - Demo reset utility (Stage 0 MVP).

---

## 9. Phased Roadmap

### Stage 0 — UX-First Interactive Desktop MVP (Completed)
- Real Tauri v2 Windows desktop app with system tray residency and real floating batch-approval window.
- Pure-light Zinc-Light interface covering Vault, Projects, Activity, Settings, and Approval Popup.
- Simulated unlock/biometric delay, mock Agent batch triggers (from both UI and tray menu), localStorage persistence, real JSON file dropzone, `fork.toml` generator, `.env` escape hatch state, and simulated stdout redaction log entries.
- Goal: validate ergonomics, density, approval cadence, and visual calm before writing crypto or IPC plumbing.

### Stage 1 — Local Core & Real CLI (Completed)
- Extract `fork-core` crate (`Argon2id` + `XChaCha20-Poly1305` + SQLite split schema + `zeroize`).
- Implement OS native unlock (Windows Hello + DPAPI first, then macOS Touch ID / Keychain, Linux Secret Service).
- Build `fork-cli` with Named Pipe / Unix Socket IPC, `fork catalog --json`, `fork request`, `fork run -- <cmd>` (env injection, ephemeral temp files, streaming stdout/stderr redaction).
- Ship production `SKILL.md` and real one-click installers for supported coding agents.
- Swap MVP mock store seamlessly behind the existing React UI.

### Stage 2 — Updater & E2EE Cloud Sync (Completed)
- **Lightweight Update Checker (Option B)**: zero-polling GitHub `releases/latest` check (on window open if > 24h since last check, or manually via **Settings → Version**), displaying release notes and downloading/opening the platform-matched installer (`.exe` / `.dmg` / `.deb`).
- **End-to-End Encrypted Sync (`fork-core::sync`)**:
  - Single-file zero-knowledge envelope (`vaults/<vault_id>.v1.enc`): outer header holds `schemaVersion`, `vaultId`, `revision`, and Argon2id-wrapped `wrappedVmk`; inner payload (profiles + delete tombstones) is encrypted with `XChaCha20-Poly1305` (AAD bound to `vault_id`).
  - Initial backends: **Cloudflare R2 / S3-compatible** (pure-Rust AWS SigV4 + `ETag` `If-Match`) and **Local Sync Folder** (iCloud Drive / OneDrive / Dropbox with atomic rename).
  - Supports **Read-Write** and **Read-Only** modes so small teams can share vaults via R2 Read-Only API tokens with zero backend servers.
  - Conflict-safe per-profile merge: tombstones prevent resurrection; concurrent divergent edits keep the newer version primary and preserve the older copy as `<slug>-conflict-YYYYMMDD`.
  - Event-driven auto-sync on unlock and profile writes (zero background polling). First-time Onboarding stays a focused 2-step local flow (`vault_setup` → `first_profile`) with an optional **Restore from Cloud** link; Cloud Sync setup lives in an on-demand 3-step wizard under **Settings → 云同步** with hover tooltips and matching `SKILL.md` guidance.

### Stage 3 — Project Migration & On-Demand Provisioning (Completed)
- **Mode 1 — Existing Project Migration (`fork migrate scan` / `apply`)**: zero-exposure local `.env` / Service Account `.json` scanner (path-confined inside the project root), SHA-256 fingerprint deduplication against unlocked vault profiles, single-popup import keeping plaintext strictly in Rust daemon memory (never crossing into WebView or Agent context), and automatic `fork.toml` generation. Original plaintext files are never modified or deleted; the CLI reports `sourceFilesUntouched` so the Agent recommends cleanup to the user.
- **Mode 2 — On-Demand Credential Provisioning (`fork request` auto-create & `fork create`)**: missing profile slugs in `fork.toml` open inline creation cards directly inside the single batch approval popup (with a switcher to reuse an existing profile). `fork create` adds template/label/batch JSON spec support and auto-updates `fork.toml`.

### Optional Future Extensions
- Optional local HTTP proxy/tunnel mode for pure-HTTP APIs (so secrets never enter child process memory) with live request inspection in the tray.
- Optional Cloudflare Workers + D1 zero-knowledge enterprise gateway in front of R2 (per-member key envelopes for instant offboarding revocation, role-based vault access, centralized redacted audit logs).
