# AGENTS.md

Repository instructions for coding agents working in `d:\CODING\fork`.

## Source of Truth

- Read [docs/spec.md](docs/spec.md) before making architectural or UX changes.
- Keep `README.md` human-friendly and concise; put technical specs in `docs/`.

## Stack & Architecture

- **Cargo workspace (`Cargo.toml`)**:
  - `crates/fork-core`: Encrypted vault (`Argon2id` + `XChaCha20-Poly1305` + `zeroize`), split SQLite schema (`vault.db`), `fork.toml` parser, Aho-Corasick streaming redactor, OS auth (DPAPI + Windows Hello / macOS Touch ID + Keychain), `SKILL.md` installer, IPC protocol.
  - `crates/fork-cli`: Standalone fast `fork` binary (`status`, `catalog`, `request`, `run`, `lock`, `env export/clean`).
  - `src-tauri` (`fork-desktop`): Ultra-thin Tauri v2 shell using **Zero-WebView idle residency** (closing the main or approval window destroys the WebView while the pure-Rust tray + Named Pipe / Unix Socket IPC daemon stays running), plus macOS `LaunchAgent` login item and screen-lock auto-lock.
- **Frontend (`src/`)**: React + TypeScript + Vite + Tailwind v4 connected to real `fork-core` Tauri commands.
- **Canonical Agent Skill**: `skills/fork/SKILL.md`.

## Product & UI Rules

- **Pure Light Mode only**: never introduce dark mode themes or dark sidebars. Stick to the shadcn/ui Zinc-Light palette (`#FAFAFA` canvas, `#F5F5F7` sidebar, `#FFFFFF` cards, `#E4E4E7` borders, `#18181B` primary ink).
- **Batch approvals over popup spam**: always keep vault unlock decoupled from project authorization, and batch multi-profile requests into a single popup.
- **Zero-adaptation project model**: `fork.toml` contains zero plaintext secrets. Never make project code depend on a Fork SDK.
- **Developer Mode previews**: whenever adding a new modal, wizard, onboarding step, or popup mode, proactively add a non-destructive 1-click preview trigger under **Settings → 开发者工具** (using `DEMO` / preview mode so it never mutates the real vault).

## Environment & Disk Discipline (Windows)

- Keep caches, toolchains, and temp build artifacts on `D:` (not `C:`).
  - Set `$env:TEMP = "D:\Cache\temp"` and `$env:TMP = "D:\Cache\temp"` during Rust/Tauri builds.
  - `pnpm` store is `D:\Cache\pnpm-store`.
  - Rust (`rustup-msvc`) is managed by `scoop` on `D:\scoop\persist\rustup-msvc`.
- Write PowerShell scripts in pure ASCII (or UTF-8 with BOM) for PS 5.1 compatibility.

## Git & Verification

- Use **English Conventional Commits** (matching repository history).
- **Auto layered commits**: always commit coherent layers separately (docs, scaffold, feature, fix) without waiting for user reminders.
- **Auto version bumping**: after completing user-facing features, UI/UX updates, bug fixes, or dist rebuilds, automatically bump the unified workspace version (`Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`) via `pnpm version:bump <patch|minor>` without waiting to be asked:
  - `patch` (`0.1.x`): bug fixes, UI polish, platform fixes, minor refinements.
  - `minor` (`0.x.0`): new user-facing features or platform capabilities.
  - `major` (`x.0.0`): breaking schema/CLI/architecture changes (confirm with user first).
  Commit the version bump separately as `chore(release): vX.Y.Z`. Only pass `--tag` or run `git push --follow-tags` (which triggers `.github/workflows/release.yml`) when the user explicitly requests cutting/pushing a release.
- Verify changes with:
  - `pnpm build` (TypeScript + Vite)
  - `cargo build --workspace` (Rust: `fork-core`, `fork-cli`, `fork-desktop`)
  - `cargo test --workspace`
