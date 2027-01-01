# Implementation matrix

- **Requirements:** [REQUIREMENTS.md](REQUIREMENTS.md)
- **Updated:** 2026-12-31
- **Now:** Phase 2. IMP-010 to IMP-013 and IMP-029 to IMP-031 are done. Next is IMP-032, an item's page and the search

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
| IMP-004 | Design System artifact, with only what egui can draw | REQ-042 to REQ-045 | Verified: V-012 to V-015 |
| IMP-005 | Design canvas: dashboard, item view, first run, settings and privacy, and the main empty and error states | REQ-005, REQ-008, REQ-029 to REQ-038, REQ-042 to REQ-045 | Verified: V-012, V-013 |
| IMP-006 | The approved design, [saved in the repo](mockup/README.md), and the rule that keeps it true | REQ-046, REQ-056 | Verified: V-016 |

### Phase 2: First useful version

Gate: the owner scans, types `/reload`, and sees new prices with no clicks. They've seen the speed numbers and a
comparison with the design.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-007 | Rust project. CI builds, tests and lints it on Windows and macOS, and checks its dependencies. Pick the renderer | REQ-001, REQ-013 | Verified: V-017 to V-021 |
| IMP-008 | Reader for saved addon files, with limits, fuzzing and a benchmark | REQ-009, REQ-011, REQ-050 | Verified: V-022 to V-025 |
| IMP-009 | Storage, with export and delete | REQ-003, REQ-008, REQ-020 | Verified: V-026 to V-030 |
| IMP-010 | ForeverTrading import: markets, days, names, and what's for sale now | REQ-010, REQ-021 to REQ-024, REQ-028 | Verified: V-034 to V-039 |
| IMP-011 | Our own [fair price](REQUIREMENTS.md#the-fair-price) | REQ-027 | Verified: V-046 |
| IMP-029 | An item's newest price of the day from each source, and one price once the day is over | REQ-020 to REQ-022 | Verified: V-042 to V-045 |
| IMP-012 | Find the game, import on start, and watch the files | REQ-014 to REQ-017 | Verified: V-047 to V-052 |
| IMP-013 | Dashboard, watchlist, and every signal but Buy and Sell | REQ-002 to REQ-004, REQ-014, REQ-016, REQ-017, REQ-022, REQ-029 to REQ-033, REQ-035 to REQ-037, REQ-039, REQ-042 to REQ-045, REQ-057, REQ-058 | Verified: V-055 to V-069 |
| IMP-032 | An item's page, and finding an item by name or ID. It was a part of IMP-013, which got too big for one review | REQ-033 to REQ-036, REQ-042 to REQ-044, REQ-057, REQ-058 | Planned |
| IMP-014 | Settings, with the thresholds, and the Privacy page | REQ-008, REQ-033, REQ-036, REQ-038, REQ-057, REQ-058 | Planned |
| IMP-015 | Speed numbers and a comparison with the design | REQ-047 to REQ-052 | Planned |
| IMP-030 | Undermine for history, and our own fair price: the changed rules and design | REQ-018, REQ-020 to REQ-022, REQ-025, REQ-027, REQ-056, REQ-059 | Verified: V-040, V-041 |
| IMP-031 | Going ahead without Undermine's OK: the changed rules and design | REQ-019, REQ-059, REQ-060 | Verified: V-053, V-054 |
| IMP-028 | Signals instead of sentences: the changed design, [saved in the repo](mockup/README.md), and the rules behind each flag | REQ-029, REQ-030, REQ-035, REQ-037, REQ-044, REQ-056, REQ-058 | Verified: V-031 to V-033 |

### Phase 3: Undermine

Gate: the owner pastes a key once and the history fills in. Searching the database, settings and logs for the key
finds nothing.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-016 | The key: getting and pasting it, its type, the credential store, remember and forget | REQ-005, REQ-006, REQ-008, REQ-038 | Planned |
| IMP-017 | The one module that talks to Undermine | REQ-007, REQ-019, REQ-060 | Planned |
| IMP-018 | Newest prices every hour, history every day, the point budget and working offline | REQ-002, REQ-017 to REQ-022, REQ-026, REQ-036, REQ-059 | Planned |
| IMP-019 | Sources labelled and compared | REQ-023, REQ-025 | Planned |

### Phase 4: More addons

Gate: each one imports from a real file and agrees with the other sources.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-020 | Auctionator | REQ-009, REQ-010, REQ-015, REQ-023, REQ-024 | Planned: needs a real file |
| IMP-021 | Goonberg Terminal | REQ-009, REQ-010, REQ-015, REQ-023, REQ-024 | Planned: needs a real file |

### Phase 5: Trades

Gate: the owner agrees that Buy and Sell are worth showing.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-022 | Limits for trades | REQ-038, REQ-039 | Planned |
| IMP-023 | A test that runs Buy and Sell over past prices, and counts how often each would have made money, compared with picking any item | REQ-041 | Planned |
| IMP-024 | Buy and Sell, the Trades page and its log | REQ-003, REQ-029, REQ-037, REQ-040, REQ-057, REQ-058 | Planned |

### Phase 6: First release

Gate: the owner approves the release.

| ID | Slice | Requirements | Status |
|---|---|---|---|
| IMP-025 | Check for a new version | REQ-055, REQ-060 | Planned |
| IMP-026 | Review against every security and privacy rule | REQ-005 to REQ-013, REQ-060 | Planned |
| IMP-027 | Changelog, version tag, and a build from a fresh clone. Ask about a ready-made download, with checksums and what code signing costs | REQ-054 | Planned |

## Evidence

V-001 to V-011 are from Phase 0, V-012 to V-016 from Phase 1, and the ones from V-017 on from Phase 2. V-001 to V-025
were on 2026-12-29, V-026 to V-054 on 2026-12-30, and the rest on 2026-12-31. Facts and format details are in
[data sources](../../data-sources.md).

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
| V-010 | What `egui_mcp` can do | Its docs: it reads the widgets, clicks, types, resizes and takes screenshots. In Phase 2, version 0.4.0 with the app | Pass. It read the window, resized it and took a picture. There's nothing to click or type into yet |
| V-011 | GitHub's settings for the repo and for `main` | Read back from GitHub after setting them | Pass. Nobody can bypass the rules for `main`, the owner included. A direct push wasn't tried |
| V-012 | The design works, and the canvas and the system agree | 31 checks on the live canvas. Then a script that pressed, hovered, typed into and tabbed through everything on all 16 boards | Pass, with no errors. Nothing has been drawn in egui yet, and no screen reader was used |
| V-013 | The whole design, by two separate reviewers | Impeccable 4.13.22. One judged the design and the words, and one scanned and measured | 131 findings: 127 changed, 3 kept on purpose, and 1 left for later (DEC-026). The new version wasn't reviewed again |
| V-014 | Blue and coral for colour-blind readers | A script that simulates red-, green- and blue-blindness, on the panel colour | Pass. The smallest gap is 19.9, and 8 is enough. The script would also like darker colours for charts, but these two are the plan's |
| V-015 | Contrast | Worked out for every text colour on every background | Pass: 5.9 to 1 or better. Chart lines are 3.5 to 1. The faint edge of a button is 2.4 to 1, as in the plan |
| V-016 | The saved design | Checksums of all 59 files against the live versions, and a look at every picture | Pass. The files are the same, and nothing private is in them |
| V-017 | The window | Opened on Windows 11 and pictured. A test that it stays still, which fails when the window is made to redraw | Pass: the app's name, 1280 × 900 and the design's background. It has no text, fonts or icon yet. Nobody has opened it on a Mac |
| V-018 | `glow` against `wgpu` | Release builds of the same window on one fast Windows 11 computer with an NVIDIA card, while the game ran. Ten starts of each, in turn, on a desktop that isn't shown, then 15 seconds idle. Copies of the app logged every frame | `glow`: opens in 248 ms, uses 34 MB, and is 4.9 MB. `wgpu` with only DirectX 12: 395 ms, 56 MB, 8.7 MB. `wgpu` as it comes: 553 ms, 101 MB, 10.4 MB. All were at about 0% while idle, and neither renderer drew a frame. Not measured on a Mac or a slower computer |
| V-019 | The test port, and release builds | Port 5719 with each build running. `tools/checks/check-release.sh` on the real builds, on a release with the port made in a throwaway copy, and on eight made-up builds | Pass. Only a development build with the port answers, and only when it's asked to. The check refused the release with the port. The first release build named its builder's user folder 230 times. That's cut out now, and CI checks it |
| V-020 | What the app depends on | `cargo audit` 0.23.0 and `cargo deny` 0.22.3 | Pass. No known security problems, and only licenses we allow. Three packages are marked as unmaintained, but only Linux builds use them |
| V-021 | CI on Windows and macOS | The first run on IMP-007's pull request, and its logs | Pass, in 5½ minutes on Windows and 3½ on macOS. The release check ran on both |
| V-022 | The reader, against Lua | 72 real files, 30 MB in all, read by the reader and by Lua 5.1 in a throwaway program that printed only counts. Then 1.5 million damaged made-up files | Pass. All 173,565 values in the real files are the same. The reader refused most of the damaged files. It read the other 108,471 as Lua does, except where they had something the game never writes, such as a name saved twice |
| V-023 | The fuzzer | A trial version for Windows, four copies for eight minutes, and six planted bugs, three times each. Then the first run of the real one on GitHub, for a minute | Pass. No crash in 739 million tries here, with 32 MB of memory at most, or in 16 million on GitHub. The trial version found every planted bug within 5 seconds. Nobody has seen the one on GitHub find something |
| V-024 | Speed of the reader | `cargo bench`, and a copy of it with bigger files, on the computer from V-018 | Pass. 20 MB like ForeverTrading's takes 26 ms, and 20 MB of tiny values, the most work a file can be, 74 ms. At the 200 MB limit it's 279 ms and 891 ms. Not measured on a Mac or a slower computer |
| V-025 | The game's folder | Tests on a made-up one | Pass. Reading changes nothing in it. The game can move a file aside and save a new one while the app has it open |
| V-026 | The storage, against a plain calculation | A throwaway program added 94,315 made-up prices in 150 runs, and worked out each day's last price with simple loops too. Then 37 planted bugs, one at a time | Pass. All 2,675 daily prices are the same. The tests find every planted bug, after eight gaps in them were closed |
| V-027 | Saved data that's damaged, cut short, out of space or in use | Tests that overwrite each page of a made-up file in turn, copy one in the middle of a change, and open one twice. Throwaway programs, killed 100 times while saving scans and 60 times while exporting. A file that may not grow, which SQLite treats like a full disk. A look at the computer's temp folder while SQLite sorted 462,000 prices | Pass. A damaged page is refused, or makes no difference to what's read. A change that was cut short is undone, and all 533 scans saved before a kill were whole. Half an export never got a real name. Without enough room, a scan is refused and nothing changes. Two copies of the app can use one file, and an export made while the other one saves is from one moment. SQLite would have put prices in the temp folder, and the app's setting stops that. No power cut was tried |
| V-028 | Speed and size of the storage | `cargo bench --bench storage`, with 7,700 made-up items, on the computer from V-018. A real ForeverTrading file, by a throwaway program that printed only counts | 90 days of prices take 504 ms to add, 122 ms when nothing is new, and 12.3 MB. A scan takes 10 ms and 146 KB. The real file's 38,316 prices took 46 ms and 0.6 MB. A copy of 1.8 million prices takes 0.7 seconds and is 33.5 MB. Not measured on a Mac or a slower computer |
| V-029 | The app with saved data | A throwaway version that reads 90 days of prices for 50 items, from a 34 MB file, while its window opens. `measure.ps1` and `check-release.sh` on it, `cargo audit` and `cargo deny` | Pass. The prices are ready 40 ms after the program starts, and the window opens in 259 ms, against 258 without them. It uses 36.9 MB of memory instead of 34.2, and is 6.6 MB instead of 4.9. It holds no user folder. The new dependencies have no known security problems. Not tried on a Mac |
| V-030 | The storage, by a separate reviewer | An agent that hadn't seen how it was made read the code and tried to break it, on Windows | It found nothing wrong with how prices are saved or read. Its 8 other findings are fixed. The worst two: a price with an impossible time made every later export fail, and a power cut on a Mac could have damaged the file. Two of the fixes only matter on a Mac, and nobody has tried them there. The new version wasn't reviewed again |
| V-031 | The changed design works | 43 checks on the live canvas. Then a script that pressed, hovered, typed into and tabbed through everything on all 17 boards, and one that looked for text that's cut off. All three again on a copy, after a last change to two boards | Pass, with no errors. Nobody else has reviewed this version, nothing has been drawn in egui yet, and no screen reader was used |
| V-032 | Contrast of the flags and the gauges | Worked out for each one | Pass: the words on a flag are 8.2 to 1 or better. A part of a gauge that hasn't been reached is only about 1.6 to 1 against the rest, so there's always a label under it |
| V-033 | The saved design | Checksums of all 68 files against the live versions, and a look at every new picture | Pass. The files are the same, and nothing private is in them |
| V-034 | The import, against the addon itself | A throwaway program that ran the addon's own Lua on a real file, outside of the game, and printed only counts. Then that code played on from there, with five made-up scans over 2½ days, and the app read each new file, in four different orders. Then it played 14 days on two made-up accounts with the same market, 24 times | Pass. All 7,729 items in the real file have the same price, time and days, and the same ones are for sale. The 215 lists of price levels and 7,813 names are the same too. After the made-up scans, 277,085 more answers are the same. With days from another player in the file, 14 of 276,987 aren't: the last price of an item with a doubted price is that player's newer one. With two accounts, all 18,586 daily prices are the last ones that the files know, in any order. For 7 of 218 followed items, the addon says that more are listed, because it gives the day's most |
| V-035 | Speed and size of the import | `cargo bench` for the import and the storage, on the computer from V-018. A real file, by a throwaway program | A made-up 19.3 MB file with 90 days of prices takes 648 ms the first time, 228 ms with nothing new, and 255 ms with a new scan. Its days take 16.0 MB, and each scan 154 KB. What the dashboard needs for 50 items takes 17 ms. The real 1.5 MB file takes 62 ms and 1.1 MB. Not measured on a Mac or a slower computer |
| V-036 | The import's tests | 101 planted bugs, one at a time | Pass. The tests notice every one, after the gaps this showed were closed |
| V-037 | The fuzzer, with the new reader | The trial version from V-023, four copies for 75 seconds, and six planted bugs. Then the first run of the real one on GitHub, for a minute | Pass. No crash in 35.6 million tries here, with 34 MB of memory at most, or in 11.2 million on GitHub. The trial version found every planted bug within 7 seconds |
| V-038 | Nothing private is saved | A test with marked names in every table that the app must not read. Then a throwaway program that took every text in those tables of a real file, looked for it in the saved data and its copy, and printed only counts | Pass. Of 209 texts with four letters or more, the only ones that turned up are also in an item's name, the server's name or a time |
| V-039 | The import, by a separate reviewer | An agent that hadn't seen how it was made read the code and tried to break it, on Windows | It found no crash and nothing private. Of its nine findings, five are fixed. The worst two: with two accounts on one market, a day could close with the wrong one's price, and the app guessed which server a `?` market is on. Two are how the addon saves things, and the [data sources](../../data-sources.md) say so now. Two are left: looking for an item that was never seen gets slower with each scan, to 6 ms after 22,000 of them, and if two files have names in different languages, the last one read counts. The new version wasn't reviewed again |
| V-040 | The design with Undermine as the history, and our own fair price | 43 checks on the live canvas. Then a script that pressed, hovered, typed into and tabbed through everything on all 17 boards, one that looked for text that's cut off, and a look at every board that changed. After the last change to one board, all of it ran again on a copy | Pass, with no errors. Nobody else has reviewed this version, nothing has been drawn in egui yet, and no screen reader was used |
| V-041 | The saved design, with IMP-030's changes | Checksums of all 68 files against the live versions, a look at every picture that changed, and a search for private words and names | Pass. The files are the same, and nothing private is in them |
| V-042 | One price a day, against the addon itself | The programs from V-034, on a real file and with made-up scans after it. Then 14 days on one or two made-up accounts, 180 times in 10 time zones, with a simple model of the rules to compare every daily price with | Pass. All 7,741 items in the real file have the same price, time and days, and the same ones are for sale. After the made-up scans, 554,875 answers are the same, and 10 aren't: the last price of an item with a doubted price is another player's newer one. All 119,484 daily prices are what the model says, in any order |
| V-043 | Speed and size with one price a day | `cargo bench` for the storage and the import, on the computer from V-018 | A year of prices for 7,700 items is 73.0 MB and takes 2.5 seconds to add. After that, a scan takes 17 ms, a year of Undermine's prices for one item 29 ms, and opening the file to read 50 items 13 ms. The made-up file from V-035 takes 0.68 seconds the first time, 0.33 with nothing new, and 0.35 with a new scan. What the dashboard needs for 50 items takes 11 ms, and looking for an item that was never seen 2.3 ms. Not measured on a Mac or a slower computer |
| V-044 | The storage's tests | 111 planted bugs, one at a time | Pass. The tests notice 110 of them, after the gaps this showed were closed. The other one only makes it slower |
| V-045 | One price a day, by a separate reviewer | An agent that hadn't seen how it was made read the code, wrote its own version of the rules, and compared the two over made-up files from all four sources, on Windows | Pass, after fixes. It found two slow spots and four rare cases with a wrong answer, and its version then showed one more. One thing stays: once Undermine's price for a finished day is in, nothing says any more whether the item was gone that evening. With that and DEC-042's drawbacks in its version too, both give the same 1,296,128 answers about 10,600 sets of files, each in two orders. Not looked at: a Mac, memory, real files, and a computer that changes its time zone between imports |
| V-046 | Our own fair price | Examples worked out by hand, and 27 planted bugs. A second version of the rule, written in Python from the words in the requirements. The 53 made-up days on the design's item page. A throwaway program for the speed, on the computer from V-018 | Pass. The tests notice every planted bug. All 687,207 fair prices from 18,724 made-up items are the same in both versions, with the days behind them and the week before. 51 of the design's 53 days are too: one is rounded to whole silver there, and one is the item's first day, which has no fair price by the rule. Every day of a 90-day chart for 50 items takes 0.26 ms |
| V-047 | Finding the game | Tests with made-up lists, folders and drives. Then each way alone on a Windows 11 computer with the game, in a throwaway copy that printed only yes or no | Pass. Battle.net's list, the registry and the usual folders each find it alone, in 0.1 ms. A card reader isn't searched. Not tried on a Mac |
| V-048 | New prices, read by themselves | Tests that go through a save step by step. A throwaway program that saved the files of three made-up accounts 146 times in a minute, the way the game does, in pieces and with pauses. Then the app itself with a real game's files, which printed only counts: started twice, and left open until the game saved | Pass. In the end, the last price of all three accounts was saved. The app showed no problem, and was never in the way of a save. With the real files, the first start read 30,411 prices, and the second read nothing again. Nothing in the game's folder changed. When the real game saved its file, the app noticed after 0.2 seconds, and after 0.4 it had saved the 55 new prices. What it knew then was the same as after a fresh import. That was one save, from closing the game. **Not tried yet:** `/reload` in the real game, which saves the file the same way |
| V-049 | The tests for both | 126 planted bugs, one at a time | Pass. The tests notice 124 of them, after the gaps this showed were closed. One of the others makes no difference as long as there's only one addon. The other one can only be seen on a computer with a card reader, and it was tried on one |
| V-050 | The fuzzer, with the reader of Battle.net's list | The trial version from V-023 for a minute, and three planted bugs | Pass. No crash in 16.2 million tries, and it found every planted bug within a second |
| V-051 | Speed | `measure.ps1` on release builds with and without this slice, in turn, with a made-up game to watch. A copy of it with a 19.3 MB file and no saved data at each start. `cargo bench` for the import. All on the computer from V-018 | Pass. Both builds open in 250 to 260 ms, and use 34 MB of memory. While idle, the app now uses 0.13% of one core instead of 0.04%. The script counts that by cycles now, because Windows counts time in steps of 16 ms. The window opens just as fast while the big file is read behind it. The program is 6.8 MB instead of 4.9, because the app now uses its storage. From a 19.3 MB file with 90 days of prices, a new scan is saved 625 ms after the game wrote it, and 863 ms at most. Not measured on a Mac or a slower computer |
| V-052 | Both, by a separate reviewer | An agent that hadn't seen how it was made read the code and tried to break it, on Windows | Pass, after fixes. It found no wrong price, and no name that leaked. It found ten smaller things. The two that kept new prices out: once the app had fallen back to another copy of the game, it stayed there, and a file that was read while the computer's clock was over a day behind counted as read. The others were about what the window hears, stopping, a full drive, Macs and the tests. All ten are fixed, and tested. Then the reviewer's own random model, with all the rules in it, agreed with the app on 36,000 looks. The fixes themselves weren't reviewed again |
| V-053 | The design with IMP-031's changes: what the Privacy page says is sent, no more requests after a refused key, and no fair price on an item's first day | 43 checks on the live canvas. A script that pressed, hovered, typed into and tabbed through everything on all 17 boards, one that looked for text that's cut off, and a look at the four boards that changed | Pass, with no errors. Nobody else has reviewed this version, and nothing has been drawn in egui yet |
| V-054 | The saved design, with IMP-031's changes | Checksums of all 68 files against the live versions, a look at every picture that changed, and a search for private words and names | Pass. The files are the same, and nothing private is in them |
| V-055 | The design's two fonts, with digits that line up | A script that compared each copy with its original from Google's collection, table by table, and made the copies again | Pass. Each font's digits have one width now, and nothing else about its letters changed. Alegreya lost its signature, which no longer fits. The script made the same files again, byte for byte |
| V-056 | The tests of the dashboard | 481 planted bugs, one at a time: in the numbers, the flags, the dates, the words, the thread behind the window, and everything the window draws | Pass. The tests notice every one, after the gaps this showed were closed |
| V-057 | The window, next to the design | A throwaway program that drew the app's own window with the design's made-up prices, on a desktop that isn't shown. A script that compared where 159 texts are on five boards | Pass. 116 are in the same place, 42 are 1 pixel off, and one is 2. The buttons for the days are 1 to 2 pixels wider, so that their words fit. "7 days ago" says −1% and not −2%, because the design rounds its normal prices. What belongs to later slices isn't there yet |
| V-058 | Every state of the window | Tests that use the window without a screen, like people and screen readers do: its 33 states in both of the design's sizes, and larger, smaller and zoomed in. A script that read the running app through UI Automation, as Windows' screen readers do | Pass. No text covers another one or leaves the window. The keyboard gets to everything that can be used, and all of it has a name. The window stays still while nothing happens. Ctrl and + makes everything larger, up to where there's no more room. The script got the names and the numbers, and could press a star. Narrator itself wasn't used, and nobody has seen the app on a Mac |
| V-059 | Dates in other time zones | The tests of the window and its words, in seven time zones from UTC−12 to UTC+14 | Pass, after a fix. In America, two days in a row can be from the same date, and the app called both of them "Today" (DEC-061) |
| V-060 | The app with a real game | A throwaway program that ran the app's own code with a real game's files, drew the window in memory, and printed only counts. The window for picking a folder, in a throwaway copy that finds no game, on a desktop that isn't shown. The commands that open a page and show a file, with a stand-in for Explorer | Pass. It found the game, and read its file without a problem. No text left the window, everything had a name, and nothing in the game's folder changed. After a made-up game's folder was picked, the app read its prices. After the picker was closed without one, the app went on. Explorer gets the right page and the right file |
| V-061 | Speed | `measure.ps1` on a release build, twice, with a made-up game and 90 days of prices. `cargo bench` for the import, the storage and the reader. All on the computer from V-018 | Pass. The whole dashboard opens in 259 ms, and in 269 at most. An empty window took as long (V-051). While idle, the app uses 0.12% of one core. It uses 42 MB of memory, and the program is 9.4 MB. From a 19.3 MB file with 90 days of prices, a new scan is on screen 675 ms after the game wrote it, and 894 ms at most. Drawing the window again takes 0.6 ms. The first start of a new build took 426 ms, probably because Windows checks a program that it doesn't know. The next first start, without saved data either, took 262. Not measured on a Mac or a slower computer |
| V-062 | What the app depends on | `cargo audit` and `cargo deny` | Pass. No known security problems. Two new packages have the Boost license (DEC-063). The three unmaintained ones from V-020 are the same |
| V-063 | The numbers, and the thread behind the window, by a separate reviewer | An agent that hadn't seen how it was made read the code and tried to break it, on Windows | Pass, after fixes. Its own model of the rules agreed with the app over 7,000 made-up markets in seven time zones, but for two ways of rounding. Names it had marked, of characters, sellers, guilds and accounts, turned up nowhere. It found 11 things to fix, in rare cases. For example, a watched item that nobody had ever sold was missing, and a star was lost if another program was using the saved data. All are fixed, with tests |
| V-064 | The window against the design, by a separate reviewer | Another one that compared every screen and every word with the design, and used the window without a screen | Pass, after fixes. In 14 sizes and scales, nothing was covered or cut off, and 105,000 random steps never stopped it. It found 25 things to fix, most of them small. For example, item names in Korean and Chinese were empty boxes (DEC-064), the keyboard lost its place when an item left the table, and nothing on the first six days said that a price was doubted. All are fixed, with tests |
| V-065 | The design with IMP-013's changes | 43 checks on a copy of the canvas, a script that pressed, hovered, typed into and tabbed through everything on all 17 boards, one that looked for text that's cut off, and a look at everything that changed | Pass, with no errors. Checksums show that the live files are the ones that were checked |
| V-066 | Asking for the game's folder, on screen (REQ-014) | A release build in a copy that finds no game by itself, on a desktop that isn't shown. A script read the window through UI Automation, pressed **Choose the folder**, and answered the system's own window: first with a wrong folder, then with a made-up game's. Then it started the app again | Pass. The app asked for the folder, said that the first one was wrong, asked again, and showed the prices from the second. After a restart, it showed them right away and didn't ask. Nothing in the made-up game's folder had changed. The app itself, which finds the game, never asked (V-067, V-068) |
| V-067 | New prices on screen, by themselves (REQ-016) | The release build with a made-up game, on a desktop that isn't shown. A script saved a 21 MB file 40 times the way the game does: the old one is moved aside, and the new one is written in pieces, half of the times with pauses, over up to 2.8 seconds. It read the window through UI Automation, and never touched it | Pass. Every time, the new prices were on screen 187 to 863 ms after the last piece. Until then, the old ones stayed, and no notice showed up. In the end, the window had the same 86 things in the same places as one that was opened afterwards. A copy of the app that doesn't wake its window failed, so the script can tell. **Not tried yet:** `/reload` in the real game with this window open. It's in the steps of pull request 27 for the owner |
| V-068 | The last saved prices first, then the new ones, and what was updated (REQ-017) | The same, with a new file that was saved before the app started, four times. Then the script asked the window's thread for an answer about 60 times a second, during six imports: three while the app was open, and three at its start | Pass. After 0.3 seconds, the window showed the saved prices, and the line at the bottom said "Reading new prices from ForeverTrading". After 0.4 to 0.5, it showed the new ones, and the line said "Read 7,700 prices from ForeverTrading at 14:15", which was the time. The window's thread always answered within 1 ms, as it does while nothing happens. Requests to Undermine come in Phase 3 |
| V-069 | The saved design, with IMP-013's changes | Checksums of all 68 files against the live versions, a look at every picture that changed, and a search for private words and names | Pass. The files are the same, and nothing private is in them |

## Next

IMP-032, an item's page and the search.

Still to design: how the app asks which market a file means, when the name in it doesn't say (REQ-024). ForeverTrading
sorts out its `?` markets by itself (DEC-043), so Auctionator in Phase 4 is the first that needs it.
