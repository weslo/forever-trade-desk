# Implementation matrix

- **Requirements:** [REQUIREMENTS.md](REQUIREMENTS.md)
- **Updated:** 2026-12-29
- **Now:** Phase 0 is done. Phase 1 is next

Work stops at the end of every phase until the owner approves its gate, and at every pull request until they've
reviewed it. Each slice gets its own Issue and pull request.

**Status:** planned, in progress, done (merged), verified (done, with evidence below), blocked, dropped.

## Build order

### Phase 0: Set up and understand

Gate: the owner approves the requirements and the guidance files.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-001 | Guidance files, and checks for secrets and private files | REQ-012 | Verified: V-008, V-009 |
| IMP-002 | Requirements, this matrix and the notes on data sources | All | Done |
| IMP-003 | The public GitHub repo. `main` is protected, only merge commits are allowed, actions must be pinned, and secret scanning and push protection are on | REQ-012, REQ-053 | Verified: V-011 |

### Phase 1: Design

Gate: the owner approves the design. No interface code before this.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-004 | Design System artifact, with only what egui can draw | REQ-042 to REQ-045 | Planned |
| IMP-005 | Design canvas: dashboard, item view, first run, settings and privacy, and the main empty and error states | REQ-005, REQ-008, REQ-029 to REQ-038, REQ-042 to REQ-045 | Planned |
| IMP-006 | The approved design, saved in `docs/plans/forever-trade-desk/mockup/` | REQ-046 | Planned |

### Phase 2: First useful version

Gate: the owner scans, types `/reload`, and sees new prices with no clicks. They've seen the speed numbers and a
comparison with the design.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-007 | Rust project. CI builds, tests and lints it on Windows and macOS, and checks its dependencies. Pick the renderer | REQ-001, REQ-013 | Planned |
| IMP-008 | Reader for saved addon files, with limits, fuzzing and a benchmark | REQ-009, REQ-011, REQ-050 | Planned |
| IMP-009 | Storage, with export and delete | REQ-003, REQ-008, REQ-020 | Planned |
| IMP-010 | ForeverTrading import: markets, days, names, and what's for sale now | REQ-010, REQ-021 to REQ-024, REQ-028 | Planned |
| IMP-011 | Fair price, checked against the addon's own Lua | REQ-027 | Planned |
| IMP-012 | Find the game, import on start, and watch the files | REQ-014 to REQ-017 | Planned |
| IMP-013 | Dashboard and item view | REQ-002, REQ-004, REQ-029 to REQ-037, REQ-042 to REQ-045 | Planned |
| IMP-014 | Settings and the Privacy page | REQ-008, REQ-036, REQ-038 | Planned |
| IMP-015 | Speed numbers and a comparison with the design | REQ-047 to REQ-052 | Planned |

### Phase 3: Undermine

Gate: the owner pastes a key once and the history fills in. Searching the database, settings and logs for the key
finds nothing.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-016 | The key: getting and pasting it, its type, the credential store, remember and forget | REQ-005, REQ-006, REQ-008, REQ-038 | Planned |
| IMP-017 | The one module that talks to Undermine | REQ-007, REQ-019 | Planned |
| IMP-018 | Current prices, missing days, the point budget and working offline | REQ-002, REQ-017 to REQ-019, REQ-021, REQ-026, REQ-036 | Planned |
| IMP-019 | Sources labelled and compared | REQ-022, REQ-023, REQ-025 | Planned |

### Phase 4: More addons

Gate: each one imports from a real file and agrees with the other sources.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-020 | Auctionator | REQ-009, REQ-010, REQ-015, REQ-023, REQ-024 | Planned: needs a real file |
| IMP-021 | Goonberg Terminal | REQ-009, REQ-010, REQ-015, REQ-023, REQ-024 | Planned: needs a real file |

### Phase 5: Watchlist and trades

Gate: the owner agrees the ideas are worth showing.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-022 | Watchlist and limits | REQ-029, REQ-031, REQ-038, REQ-039 | Planned |
| IMP-023 | A test that runs the formula over past prices and counts how often each rating would have made money | REQ-041 | Planned |
| IMP-024 | Trade ideas and the trade log | REQ-003, REQ-037, REQ-040 | Planned |

### Phase 6: First release

Gate: the owner approves the release.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-025 | Check for a new version | REQ-055 | Planned |
| IMP-026 | Review against every security and privacy rule | REQ-005 to REQ-013 | Planned |
| IMP-027 | Changelog, version tag, and a build from a fresh clone. Ask about a ready-made download, with checksums and what code signing costs | REQ-054 | Planned |

## Evidence

Phase 0 checks, all on 2026-12-29. Facts and format details are in [data sources](../../data-sources.md).

| ID | Checked | How | Result |
|---|---|---|---|
| V-001 | ForeverTrading's saved format | Its source at `4f85309`, and a script that read a real 1.4 MB file and printed only counts | Pass. Every record had the expected fields |
| V-002 | Undermine's endpoints, costs, regions and terms | Its docs and terms pages | Pass. The list of markets and the start of history weren't checked, because that needs a key |
| V-003 | Undermine's answers to a missing key and a malformed key | One request each | Pass: 401 and 403. Going over the limit wasn't tried |
| V-004 | Built-in item names | Compared with the names ForeverTrading saved | Pass: 30 of 30 |
| V-005 | Which day a price belongs to | 90 daily closes compared with Undermine's, by date and by UTC day | Pass: a median gap of 7.7% by date and 3.9% by UTC day. One market and three evenings, so check again in Phase 3 |
| V-006 | Auctionator's saved format | The source of version 346 | Partly. No real file, and version 361 is out |
| V-007 | Goonberg Terminal's saved format | Its source at `28dd45a` | Partly. No real file |
| V-008 | The check for private files and paths | 34 cases in throwaway repos, with planted files, paths and history | Pass, after fixing five cases the first version missed |
| V-009 | The secret scan, the commit hook and the CI workflow | gitleaks 8.30.1 over every commit, the hook in a throwaway clone with fake keys planted, and the workflow's first run on `main` | Pass. No secrets found. The hook stopped all five planted cases and let two ordinary files through |
| V-010 | What `egui_mcp` can do | Its docs: it reads the widgets, clicks, types, resizes and takes screenshots | Not tried yet. Phase 2 will |
| V-011 | GitHub's settings for the repo and for `main` | Read back from GitHub after setting them | Pass. Nobody can bypass the rules for `main`, the owner included. A direct push wasn't tried |

## Next

Phase 1 starts with IMP-004, the Design System artifact.
