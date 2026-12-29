<div align="center">

# Fork

**A 24/7 local secret manager for every platform.**

[![status](https://img.shields.io/badge/status-idea%20%2F%20early%20draft-lightgrey)](#)
[![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue)](#)
[![local](https://img.shields.io/badge/data-stays%20on%20your%20machine-brightgreen)](#)

</div>

---

> **This is a raw idea.** Nothing here is final — scope, interface, and design are all up for discussion.

## The Idea

Fork is a desktop app that lives quietly in your system tray / menu bar / dock — a bit like Clash Verge — and stays running on your machine all day, every day. It holds your API keys, tokens, passwords, and other secrets so that you don't have to scatter them across `.env` files, shell profiles, and half-forgotten config folders.

It's meant to sit there in the background, always ready when something needs a credential, and never in the way when nothing does.

The point is simple: **apps get the secrets they need, without the secrets ever being exposed to the tools, agents, or scripts that touch them.**

## Why

- Secrets end up in plaintext files everywhere.
- Agents and automation tools read your environment and can leak what they find.
- Copy-pasting keys between projects is error-prone and hard to revoke.
- Cloud secret managers require an account, a network, and trust in someone else's servers.

## What It Should Do (Roughly)

- **Hold secrets securely** — encrypted at rest, on your device, nowhere else.
- **Unlock with what you already have** — passkeys, Windows Hello, macOS Touch ID / device password, or whatever native authentication the platform offers, for identifying you and unlocking the vault.
- **Stay available 24/7** — lives in the tray / dock, always running, always ready to hand credentials to apps that ask.
- **Grant without revealing** — apps can *use* a secret without ever seeing its value, or at least without the surrounding tooling seeing it.
- **Work everywhere** — the same experience on Windows, macOS, and Linux.
- **Plug into your projects easily** — a small, friendly way for other apps to request what they need.
- **Speak agent** — ships with skills that teach agents how to set up tunnels/links to a key, so they can wire an app to a secret without ever reading its value.
- **Be auditable** — know which app asked for what, and when.
- **Back up somewhere** — keeping everything on one local machine is risky. Eventually Fork needs some form of encrypted backup or cloud sync — end-to-end, so the storage provider never sees a plaintext key. Details TBD.

## Modes (Rough)

1. **Vault only** — there's just one copy of each key, and it lives in Fork. Projects reach it through links.
2. **Vault + duplicates** — Fork holds the source of truth, and keys are also copied into other projects where needed.

Whether these modes coexist, or whether you pick one, is still TBD.

## Non-Goals (For Now)

- Not a cloud product by default — local-first, with optional encrypted backup/sync eventually.
- Not a team/enterprise system.
- Not a browser password manager.

## Status

Just an idea. The shape of it is intentionally vague so it can be sharpened.

## Contributing

Nothing to build yet. Ideas and feedback are welcome.
