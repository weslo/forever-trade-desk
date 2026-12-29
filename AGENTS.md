# Guide for coding agents

Forever Trade Desk is a small, fast, private desktop app for World of Warcraft: Forever. It shows auction
house prices from addon files and the Undermine Exchange API. It's built with Rust, egui and one local
SQLite file, for Windows first and macOS second.

**Where it stands:** planning. There's no app code yet. The
[implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md) says what's next.

## What matters, in order

When two of these conflict, the higher one wins.

1. **Security and privacy.** Data and secrets stay on the user's computer.
2. **Speed and automation.** It opens at once, does nothing while idle, and never asks for a click it
   could save.
3. **Data that fills itself in.** Addons for prices now, Undermine for history and gaps.
4. **Simple, clear, in the user's control.**

## Never break these

- No secret in the repo, a log, an error or the database. The Undermine key goes to Undermine and nowhere
  else.
- No real data in the repo: no saved addon files, no prices from Undermine, no account or character names,
  no local paths. Generate test data.
- Read game files, never write in the game's folder, and never touch the running game.
- No AI in the app.
- Never push to `main`, and never merge a pull request without the owner's OK. Merge without squashing.

The full rules are in [CONTRIBUTING.md](CONTRIBUTING.md#security-and-privacy-rules).

## What to read for what

| For | Read |
|---|---|
| What to build, what's decided and what's still open | [Requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md) |
| Build order, status and evidence | [Implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md) |
| Reading an addon's file, calling Undermine, or matching markets and days | [Data sources](docs/data-sources.md) |
| Branches, commits, pull requests, code style, tests, speed, security | [CONTRIBUTING.md](CONTRIBUTING.md) |
| What the app is, in the user's words | [README.md](README.md) |
| This computer's paths, tools and preferences | `AGENTS.local.md`, if there is one. Git ignores it |

## Map

| Path | What it is |
|---|---|
| `tools/check-private.sh` | Fails if git holds a private file, a saved addon file or a path that names a person |
| `.githooks/pre-commit` | Runs that check and a secret scan before each commit |
| `.github/workflows/checks.yml` | Runs both on every pull request, over every commit |

## Commands

| To | Run |
|---|---|
| Check for private files and paths | `bash tools/check-private.sh` |
| Check for secrets | `gitleaks git --redact` |

Keep this file true. When a change makes a line here wrong, fix it in the same pull request.
