# Contributing

How changes get made here. If you want to change something, open an Issue first so we can agree on it.

- [Set up](#set-up)
- [Requirements](#requirements)
- [Issues and branches](#issues-and-branches)
- [Commits](#commits)
- [Pull requests](#pull-requests)
- [Design](#design)
- [Code](#code)
- [Tests](#tests)
- [Speed](#speed)
- [Security and privacy rules](#security-and-privacy-rules)
- [Other people's work](#other-peoples-work)
- [Guidance files](#guidance-files)
- [Releasing](#releasing)

## Set up

1. Install what the [README](README.md#build-it) lists for building the app.
2. Install [gitleaks](https://github.com/gitleaks/gitleaks/releases), which finds secrets before they're
   committed.
3. In your clone, turn on the check that runs before each commit:

   ```
   git config core.hooksPath .githooks
   ```

4. If you change what the app depends on, install the two checkers too:

   ```
   cargo install --locked cargo-audit cargo-deny
   ```

[AGENTS.md](AGENTS.md#commands) lists the commands for building, testing, linting and the rest. On every pull request,
GitHub builds, tests and lints the app on Windows and macOS.

## Requirements

- [Requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md) says what we're building, what's decided and
  what's still open. The [implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md) has
  the build order, the status and the evidence.
- Work goes phase by phase. It stops at each phase's gate until the owner approves.
- Each pull request names the requirements it covers, and updates both documents.
- Changing a requirement or a decision needs the owner's OK. Keep the ID, and never reuse one.

## Issues and branches

- One Issue per piece of work, on a branch named `feature/<issue>-<name>`.
- Nothing goes straight to `main`. It changes only through pull requests.

## Commits

- Commit as you go. Each commit is one complete change that builds and passes the tests.
- Write messages someone can follow a year from now. Start with a verb, keep the first line under about
  60 characters, and say what changed.
- Add a body only when the reason isn't obvious from the change.
- Good: `Read ForeverTrading daily prices`, `Show saved prices before refreshing`. Bad: `WIP`,
  `Fix stuff`, `Address feedback`.
- Tidy the branch before asking for review, so it has no broken or throwaway commits.

## Pull requests

- Keep each one small enough to review in one sitting, and have it close its Issue.
- Say what changed, why, and how you tested it. Say what you didn't test, too.
- Add a screenshot for anything visible, and speed numbers when the change could affect them.
- If it changes what's on screen, [update the design](#design) too, and say which version the app now matches.
- Update the [guidance files](#guidance-files) in the same pull request when they need it.
- Then stop and wait. The owner reviews every pull request, and nothing is merged without their OK.
- Merge with a merge commit. Don't squash or rebase, so the commit history survives.

## Design

The design says how the app looks, what it does on screen and what it says. It's in two private claude.ai artifacts,
which only the owner's account can open:

- The [design canvas](https://claude.ai/artifact/CYWGu1rkJ24XcyXciMduGt) has every screen and state.
- The [design system](https://claude.ai/artifact/WVbQiL6fFXuVNRit7EoPJB) has the colours, type, parts and words
  they share.

The repo has [an exact copy of the approved version](docs/plans/forever-trade-desk/mockup/README.md), with a picture of
each board.

Whoever changes the app keeps both true, as part of the same piece of work. That goes for a change that comes from a
review, from a requirement, or from something egui can't draw.

1. Read the live versions first. The owner can edit them, and their edits stay.
2. Draw a new screen or a different layout on the canvas, and get the owner's OK, before writing code for it.
   Smaller changes can go to review with the code.
3. Change a colour, a size, a shared part or a wording rule in the design system first, then on every board that
   uses it.
4. Look at every board you changed, and check that the canvas and the system still agree.
5. Once the owner approves, save both in the repo again. Take new pictures of the boards that changed, put both
   versions in the README there, and check that the files match the live ones. That copy is public, so every price,
   folder and market in it is made up.

If you can't open the artifacts, say in the pull request what has to change in them. Don't leave it out.

## Code

- Choose the simplest thing that meets the requirement.
- Ask before adding a dependency that isn't clearly needed. Say what it's for and what its license is.
- No `unsafe` in our own code. Every crate starts with `#![forbid(unsafe_code)]`.
- Do all file, network and database work off the interface thread, and repaint only when something
  changed.
- When a reader finds more in an addon's file than before, raise the version in `Cargo.toml`. Then the app reads every
  file again, also the ones it knows.
- No AI in the app. Numbers and flags come from fixed rules.
- Show the market in [numbers, thresholds and flags](docs/plans/forever-trade-desk/mockup/design-system/README.md#numbers-thresholds-and-flags).
  Never explain it in sentences, not even ones filled in from a template.
- Put each tool in the `tools/` subfolder for its purpose: `checks/` for what passes or fails, `speed/` for what
  measures, `fuzz/` for what tries to crash the app. Make a new subfolder for a new purpose.

## Tests

- Write tests with each piece. The file readers, the fair price and the key rules always need them.
- Generate all test data. Never use a real saved file, a real name or a price from Undermine.
- A test never depends on how fast the computer is, because GitHub's can be ten times slower. Count what happens
  instead of timing it, like `Storage::instead_of_waiting` does, or wait for it for up to a minute.
- Test the window without a screen. [Its tests](src/window/tests.rs) point, press keys and draw in memory. Then they
  read what it told a screen reader, and what it painted. Add each new state to `states()` there. The tests for names,
  the keyboard, and text that's cut off or covered go through all of them.
- Fuzz every reader of a file that something else wrote. [tools/fuzz](tools/fuzz/readers.rs) feeds them millions of
  damaged files, and GitHub runs that for a minute on every pull request. It needs Linux or macOS. If it finds a crash,
  make a test of the file that caused it.
- To let a tool read and drive the running app, use [egui_mcp](https://github.com/rerun-io/egui_crates). It needs a
  development build with `--features test-port`, started with `EGUI_INSPECTION=1`. Then anything on the computer
  can connect to the app through port 5719, with no password. So a release build with the port won't compile, and
  `tools/checks/check-release.sh` proves that ours doesn't have it.

## Speed

- The targets are in the [requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md#speed).
- Keep a benchmark for the saved-file reader, the import and the start of the app. `cargo bench` has the reader, the
  storage, and the import all the way to the screen. `tools/speed/measure.ps1` has the start, and also the idle CPU,
  memory and size.
- Measure on a release build, and put the numbers in every pull request that touches them.
- Load only the columns and days a view needs.

## Security and privacy rules

**Secrets are never uploaded anywhere. They stay on your computer.** There's one exception, and it can't
be avoided: the Undermine key goes to Undermine itself with each request, because Undermine issued it
and checks it.

Each rule gets a test or a CI check where that's possible. Today, the pre-commit hook and CI look for
secrets, private files, saved addon files and paths that name a person. CI also checks the dependencies, tries to
crash the file readers, and makes sure that a release build holds no test port and no user folder. The rest come with
the code they're about, as the
[requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md#security-and-privacy) list.

**The Undermine key**

- Save it in Windows Credential Manager or macOS Keychain, so it's pasted once. **Remember on this
  computer** is on by default. Turning it off keeps the key in memory only, until the app closes.
  **Forget key** removes it.
- It must never reach the database, a settings file, a log, an error message, a crash report, a command
  line, an environment variable or the clipboard.
- Wrap it in a type that can't be printed or serialized, and that clears its memory when dropped.
- Never ask anyone to paste a key, password or token into a chat, an Issue or a pull request.

**Network**

- One module makes every request to Undermine. It allows only `https://api.undermine.exchange`, refuses
  redirects, and always verifies TLS.
- Every request says what the app is, in its `User-Agent`: the app's name, its version and a link to this repo. Then
  whoever runs the server can see what's asking, and reach us. Nothing else goes in it.
- Checking for updates is a separate setting, off by default. It contacts GitHub only, and it never
  downloads or installs anything.
- The app's **Privacy** page lists every address it can contact, what it sends and where data is kept. It
  has **Export my data** and **Delete everything** buttons.

**Files the app reads**

- Treat saved addon files as untrusted. Parse them as data and never run them as Lua. Limit their size
  and nesting.
- Read them as bytes, not text. Some hold binary data.
- Import only markets, prices, quantities, times, item IDs and item names. Never import character, seller
  or guild names.
- Open game files read-only. Never write inside the World of Warcraft folder.
- Never read the game's memory, send it input or automate it.

**Undermine's data** ([terms](https://undermine.exchange/terms.html), [API terms](https://undermine.exchange/api.html))

- Only the API may be called automatically, never the website.
- Personal, non-commercial use only. No paid version, ads or donations tied to Undermine's data.
- One key per person. Never ship, share or pool a key.
- Never put Undermine's data in the repo, a release or test files.
- Sharing data between users or hosting anything needs the owner's decision and Undermine's permission.
- Nothing else waits for Undermine's OK, and we may never hear from them
  ([DEC-057](docs/plans/forever-trade-desk/REQUIREMENTS.md#undermine-for-history-and-our-own-fair-price)). If they
  object, stop working on that part and ask the owner.
- Read both pages again before Phase 3 and before every release. Undermine doesn't announce a change to its terms.
  Only the date on them shows it.

**The repo**

- It's public, so check every diff for secrets, real saved files, account and character names, and local
  paths before you push.
- Pin GitHub Actions to commit hashes, and give workflows the least access that works.
- Commit the lockfile, and run `cargo audit` and `cargo deny` in CI. `deny.toml` says which licenses and sources
  are allowed.

## Other people's work

- Addons supply data and nothing else. Learn their file formats, but don't copy or port their code. **ForeverTrading**
  is Apache-2.0, **Goonberg Terminal** is GPL-2.0, and current versions of **Auctionator** are all rights reserved.
  The [data sources](docs/data-sources.md) page has what we know.
- The fair price, the numbers and the flags are our own. Work each one out from what it's for, and write down why. That
  an addon does it some way isn't a reason.
- Bundle fonts with their licenses.

## Guidance files

Each file has one job, and each fact has one home. Link to it from elsewhere instead of copying it.

| File | In git? | For | Holds |
|---|---|---|---|
| `README.md` | Yes | People | What the app is, how to set it up and use it, and privacy in plain words |
| `CONTRIBUTING.md` | Yes | Anyone changing the code | Process and standards |
| `AGENTS.md` | Yes | Coding agents | What's true on any computer: a map of the code, commands, the few rules never to break, and what to read for what |
| `CLAUDE.md` | Yes | Claude Code | Imports `AGENTS.md`, plus anything only Claude Code needs |
| `AGENTS.local.md` | No | Agents on one computer | Folder paths, tools and personal preferences |
| `CLAUDE.local.md` | No | Claude Code on one computer | Imports `AGENTS.local.md`, plus anything only Claude Code needs |
| `scratch/` | No | Drafts and experiments | Anything disposable. Nothing in the repo may depend on it, and it never holds a key or password |

- When a change makes a line wrong, fix that line in the same pull request. Remove stale lines as readily
  as you add new ones.
- Keep `AGENTS.md` and `CLAUDE.md` well under 200 lines together.
- Nothing personal, or specific to one computer, goes in a file that's in git. If you're unsure, it goes in
  `AGENTS.local.md`.

## Releasing

Nothing has been released yet. The steps get written down with the first release.
