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
   fork request --manifest fork.toml --source "Agent"
   ```
   Fork merges all referenced profiles into a single approval popup. If the project is already authorized, this succeeds silently with zero popups.

4. **Run commands through Fork**
   ```bash
   fork run -- <command> [args...]
   ```
   Fork injects env vars, mounts ephemeral credential files (deleted on exit), and redacts accidental secret output to `***`.

5. **Escape hatch (only if a legacy tool cannot launch via `fork run`)**
   ```bash
   fork env export
   ```
   Remind the user to run `fork env clean` when done.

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
