---
name: fork-secrets
description: Wire project credentials through the local Fork gateway without reading secret values or asking the user to paste keys into chat.
---

# Fork Secret Gateway

Never ask the user to paste API keys, tokens, or Google Service Account JSON files into chat. Use the `fork` CLI instead.

## Workflow

1. **Discover available credentials (names only, never values)**
   ```bash
   fork catalog --json
   ```
   This works even when the vault is locked. Inspect `slug`, `category`, and `fields` (`key`, `kind`, `fileName`).

2. **Write a secret-free `fork.toml` in the project root**
   Map logical profile slots to the exact env vars or file paths the project already reads — do NOT add any Fork SDK or code changes:
   ```toml
   [project]
   name = "my-project"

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

3. **Request batch authorization once**
   ```bash
   fork request --manifest fork.toml --source "Agent" --reason "运行财务对账脚本，拉取主站订单与 GA4 数据"
   ```
   **Always pass `--reason` (`-r`) with a direct, plain 1-sentence purpose in the user's language** so the user immediately understands why Fork is popping up without guessing.
   Fork merges all referenced profiles into a single approval popup. If the project is already authorized, this succeeds silently with zero popups.
   - Commands that open a popup (`fork request`, `fork create`, `fork migrate apply`) block waiting for the user (and print `Waiting for Fork approval popup...` to stderr). Wait patiently for the user rather than killing the process.
   - If a command fails with a connection error, run `fork status` to verify the Fork desktop daemon is running.

4. **Run commands through Fork**
   ```bash
   fork run -- <command> [args...]
   ```
   Accepts `-m/--manifest <path>` (defaults to `./fork.toml` in cwd). Fork injects env vars, mounts ephemeral credential files (deleted on exit), and redacts accidental `secret` field output (trimmed length >= 6 chars) to `***`. `text` fields are kept readable.

5. **Escape hatch (only if a legacy tool cannot launch via `fork run`)**
   ```bash
   fork env export
   ```
   Remind the user to run `fork env clean` when done.

## Mode 1: Migrate an Existing Project into Fork (`fork migrate`)

When the user asks to migrate an existing project's `.env` or credential `.json` files into Fork:

1. **Never read `.env` or credential `.json` files directly into your context.**
2. **Scan without exposing plaintext:**
   ```bash
   fork migrate scan --path . --json
   ```
   Fork returns only variable names, masked previews, suggested profile groupings, and SHA-256 deduplication matches against the unlocked vault. (You do not need to run `fork catalog` first, though you can inspect existing slugs if customizing `--plan <plan.json>`.)
3. **Import and bind in a single native popup:**
   ```bash
   fork migrate apply --path . --manifest fork.toml --source "Agent" --reason "迁移老项目 .env 与服务账号密钥到 Fork" --json
   ```
   The user reviews reuse/import items in one Fork popup (and can switch any slot to reuse an existing profile). Fork reads plaintext strictly inside the local Rust daemon, encrypts it into the vault, writes `fork.toml`, and **binds the project immediately** (no extra `fork request` needed).
4. **Verify via `fork run -- <cmd>`**.
5. **Report untouched plaintext files (do NOT delete them yourself):**
   Fork never modifies or deletes original `.env` / `.json` files. Report the exact `sourceFilesUntouched` list back to the user with a clear recommendation (e.g., **Recommended: delete the migrated plaintext `.env` / `.json` files once verified, or move them out of the project**), and wait for the user's explicit instruction before deleting anything.

## Mode 2: Provision Missing Credentials On Demand (`fork request` / `fork create`)

When a project needs a credential that does not exist in Fork yet:

1. **Never ask the user to paste keys into chat.**
2. **Option A — Auto-create inside `fork request` (fastest):**
   Write `fork.toml` referencing the needed slot/slug and run `fork request --manifest fork.toml --source "Agent"`. Missing profiles appear as inline creation cards inside the same batch approval popup (the user can also switch to an existing profile).
3. **Option B — Pre-fill templates/labels with `fork create`:**
   ```bash
   fork create --slug resend-main --name "Resend" --category custom --slot resend --field 'api_key:secret:API Key' --field 'from_email:text:From Email' --env RESEND_API_KEY=api_key --env RESEND_FROM_EMAIL=from_email --manifest fork.toml --reason "为 send-test.mjs 新建 Resend 邮件凭证" --json
   ```
   - Valid `--category` values: `shopify`, `google`, `meta`, `ai`, `ads`, `custom`.
   - Valid `--template` presets: `shopify`, `ga4`, `gsc`, `meta`, `openai`, `stripe`, `custom`.
   - `--field` format: `key[:text|secret|file[:label[:default]]]` (wrap in single quotes on PowerShell).
   - Also supports `--project-name`, `--file ENV_VAR=field_key`, and batch `--spec plan.json` (or `--spec -` for stdin).
   - Passing `--manifest fork.toml` **creates or updates `fork.toml` and binds the project immediately** — no extra `fork request` needed.
4. **Run with `fork run -- <cmd>`** after approval.

## Cloud Sync Setup Assistance (Optional)

When the user asks to configure Fork Cloud Sync, sync across machines, or share a vault with a small team:

1. **Backends (zero-knowledge single file `vaults/<vault_id>.v1.enc`)**
   - **Cloudflare R2** (recommended): S3-compatible bucket using pure-Rust SigV4 + ETag `If-Match`. Supports `ReadWrite` (personal multi-device / team admin) and `ReadOnly` (team members pulling shared credentials).
   - **Local Sync Folder**: iCloud Drive / OneDrive / Dropbox folder storing the same encrypted `.v1.enc` file.

2. **Cloudflare R2 setup flow**
   - If the user has Cloudflare CLI (`cf`) authenticated, you may help create a private R2 bucket (e.g. `fork-vault`).
   - Guide the user to open **Cloudflare Dashboard → R2 → Manage R2 API Tokens** and create a bucket-scoped token:
     - `Object Read & Write` for personal multi-device or team admin.
     - `Object Read` only for read-only team members.
     - Never request Admin permissions.
   - Direct the user to paste `Endpoint`, `Bucket`, `Access Key ID`, and `Secret Access Key` into Fork's **Settings → 云同步 → 配置云同步** wizard.

3. **Hard security rule**
   - **Never** ask the user to paste their R2 `Secret Access Key` or Fork Master Passphrase into chat.
   - After the user syncs from Fork, you may optionally verify via `cf r2 objects list` / `get` that only encrypted `.v1.enc` ciphertext exists in the bucket (no plaintext profile slugs or secret values).

4. **Cross-machine restore & team sharing**
   - Copy the `Vault ID` from Fork **Settings → 云同步**.
   - On a second machine or member device, click **已有云端金库？从云端恢复** on the first-launch screen, enter the same `Vault ID` and backend details (use `ReadOnly` mode for members), and unlock with the vault Master Passphrase.
