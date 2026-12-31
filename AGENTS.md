# Guide for coding agents

Forever Trade Desk is a small, fast, private desktop app for World of Warcraft: Forever. It shows auction
house prices from addon files and the Undermine Exchange API. It's built with Rust, egui and one local
SQLite file, for Windows first and macOS second.

**Where it stands:** the design is approved. The app opens an empty window. Behind it, it finds the game and saves new
prices from ForeverTrading by itself. It can also work out fair prices, and keep lists and settings, but nothing uses
that yet. The [implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md) says what's next.

## What matters, in order

When two of these conflict, the higher one wins.

1. **Security and privacy.** Data and secrets stay on the user's computer.
2. **Speed and automation.** It opens at once, does nothing while idle, and never asks for a click it
   could save.
3. **Data that fills itself in.** Undermine for history, addons for the price right now.
4. **Simple, clear, in the user's control.**

## Never break these

- No secret in the repo, a log, an error or the database. The Undermine key goes to Undermine and nowhere
  else.
- No real data in the repo: no saved addon files, no prices from Undermine, no account or character names,
  no local paths. Generate test data.
- Read game files, never write in the game's folder, and never touch the running game.
- No AI in the app.
- An addon supplies data, never a formula or a rule. The flags and the
  [fair price](docs/plans/forever-trade-desk/REQUIREMENTS.md#the-fair-price) are our own, from first principles.
- No sentences on screen about the market. The app shows
  [numbers, thresholds and flags](docs/plans/forever-trade-desk/mockup/design-system/README.md#numbers-thresholds-and-flags).
- Never push to `main`, and never merge a pull request without the owner's OK. Merge without squashing.

The full rules are in [CONTRIBUTING.md](CONTRIBUTING.md#security-and-privacy-rules).

## Keep the design true

You're responsible for the [design canvas and the design system](CONTRIBUTING.md#design), and nobody has to ask.
When a change affects how the app looks, what it does on screen or what it says, update them in the same piece of
work, then the saved copy once the owner approves. The app and its design never disagree on `main`.

## What to read for what

| For | Read |
|---|---|
| What to build, what's decided and what's still open | [Requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md) |
| Build order, status and evidence | [Implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md) |
| What each screen looks like and says | [The approved design](docs/plans/forever-trade-desk/mockup/README.md), with pictures |
| How to change the design | [Design](CONTRIBUTING.md#design) |
| Reading an addon's file, calling Undermine, or matching markets and days | [Data sources](docs/data-sources.md) |
| Branches, commits, pull requests, code style, tests, speed, security | [CONTRIBUTING.md](CONTRIBUTING.md) |
| What the app is, in the user's words | [README.md](README.md) |
| This computer's paths, tools and preferences | `AGENTS.local.md`, if there is one. Git ignores it |

## Map

| Path | What it is |
|---|---|
| `src/main.rs` | The app's window |
| `src/lib.rs` | What the app does behind it |
| `src/watch.rs` | Reads new prices from the addons' files by itself, on a thread of its own, and says what it's doing |
| `src/game.rs` | Finds the game on this computer, and where its addons save |
| `src/saved_file.rs` | Reads the files addons save their data in |
| `src/forever_trading.rs` | Finds prices, price levels, scans and item names in ForeverTrading's file |
| `src/market.rs` | What a source can say about a market. Each reader makes this, and the storage keeps it |
| `src/storage.rs` | Keeps prices, lists and settings in one SQLite file, and which addon files were read. Says what an item costs now, and what it cost each day. Exports and deletes everything |
| `src/fair_price.rs` | Works out an item's fair price from its daily prices |
| `src/items.rs` | The names of the items the dashboard starts with |
| `src/test_folder.rs` | A folder for a test, which is gone when the test ends |
| `Cargo.toml`, `rust-toolchain.toml` | What it's built from, and the Rust version everyone uses |
| `deny.toml` | The licenses and sources a dependency may have |
| `docs/plans/forever-trade-desk/mockup/` | An exact copy of the approved design: every screen, its picture and the design system |
| `tools/checks/check-private.sh` | Fails if git holds a private file, a saved addon file or a path that names a person |
| `tools/checks/check-release.sh` | Fails if a release build holds the test port or a path that names a person |
| `tools/speed/measure.ps1` | Measures a release build's start, idle CPU, memory and size on Windows, with a made-up game and without showing a window |
| `tools/speed/saved_file.rs` | Times the reader of saved files |
| `tools/speed/storage.rs` | Times the storage, and measures how much it grows |
| `tools/speed/import.rs` | Times an import, from ForeverTrading's file to saved prices, and how soon the app does it by itself |
| `tools/fuzz/` | Tries to crash the readers, on Linux or macOS. It's a project of its own, so the app doesn't depend on it |
| `.githooks/pre-commit` | Runs that check and a secret scan before each commit |
| `.github/workflows/checks.yml` | Runs both over every commit of a pull request. Builds, tests and lints the app on Windows and macOS, tries to crash its readers, and checks its dependencies |

## Commands

| To | Run |
|---|---|
| Open the app | `cargo run` |
| Test it | `cargo test` |
| Format it | `cargo fmt` |
| Lint it | `cargo clippy --all-targets --all-features -- --deny warnings` |
| Build it for release | `cargo build --release` |
| Measure a release build, on Windows | `powershell -ExecutionPolicy Bypass -File tools/speed/measure.ps1` |
| Time the reader of saved files | `cargo bench --bench saved_file` |
| Time the storage | `cargo bench --bench storage` |
| Time an import | `cargo bench --bench import` |
| Try to crash the readers for a minute, on Linux or macOS | `cd tools/fuzz && cargo run --release -- -dict=words.dict -timeout=5 -max_total_time=60` |
| Let [egui_mcp](CONTRIBUTING.md#tests) drive it | `EGUI_INSPECTION=1 cargo run --features test-port` |
| Check its dependencies | `cargo audit`, then `cargo deny check` |
| Check for private files and paths | `bash tools/checks/check-private.sh` |
| Check for secrets | `gitleaks git --redact` |

Keep this file true. When a change makes a line here wrong, fix it in the same pull request.
