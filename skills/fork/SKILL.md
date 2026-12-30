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
