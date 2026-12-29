# AGENTS.md

Repository instructions for coding agents working in `d:\CODING\fork`.

## Source of Truth

- Read [docs/spec.md](docs/spec.md) before making architectural or UX changes.
- Keep `README.md` human-friendly and concise; put technical specs in `docs/`.

## Stack & Architecture

- **Desktop shell**: Tauri v2 (`src-tauri/`) with system tray residency and a secondary frameless floating `approval` window.
- **Frontend**: React + TypeScript + Vite + Tailwind v4 (`src/`).
- **Stage 0 (current)**: UX-first MVP using mock state persisted in `localStorage` and real Tauri multi-window / tray IPC.

## Product & UI Rules

- **Pure Light Mode only**: never introduce dark mode themes or dark sidebars. Stick to the shadcn/ui Zinc-Light palette (`#FAFAFA` canvas, `#F5F5F7` sidebar, `#FFFFFF` cards, `#E4E4E7` borders, `#18181B` primary ink).
- **Batch approvals over popup spam**: always keep vault unlock decoupled from project authorization, and batch multi-profile requests into a single popup.
- **Zero-adaptation project model**: `fork.toml` contains zero plaintext secrets. Never make project code depend on a Fork SDK.

## Environment & Disk Discipline (Windows)

- Keep caches, toolchains, and temp build artifacts on `D:` (not `C:`).
  - Set `$env:TEMP = "D:\Cache\temp"` and `$env:TMP = "D:\Cache\temp"` during Rust/Tauri builds.
  - `pnpm` store is `D:\Cache\pnpm-store`.
  - Rust (`rustup-msvc`) is managed by `scoop` on `D:\scoop\persist\rustup-msvc`.
- Write PowerShell scripts in pure ASCII (or UTF-8 with BOM) for PS 5.1 compatibility.

## Git & Verification

- Use **English Conventional Commits** (matching repository history).
- Commit coherent layers separately (docs, scaffold, feature, fix).
- Verify changes with:
  - `pnpm build` (TypeScript + Vite)
  - `cargo build --manifest-path src-tauri/Cargo.toml` (Rust / Tauri)
