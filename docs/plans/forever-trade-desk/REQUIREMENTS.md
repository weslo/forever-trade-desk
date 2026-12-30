# Requirements

- **State:** what's on `main` is approved. The owner approves a change by approving its pull request.
- **Updated:** 2026-12-30
- **Source:** the owner's private build plan of 2026-12-29, with [these changes](#changes-to-the-plan),
  [what the design settled](#settled-by-the-design), [what building it settled](#settled-while-building), and the
  owner's later choice of [signals instead of sentences](#signals-instead-of-sentences).
- **Goal:** one fast, private window that shows what WoW: Forever's auction house is doing and, if wanted, what
  to buy and sell.
- **Not in scope:** accounts, servers, syncing, telemetry, ads, crafting profit, sniping, other versions of WoW,
  and anything that touches the running game.

Related: [build order and evidence](IMPLEMENTATION-MATRIX.md), [data sources](../../data-sources.md),
[rules and standards](../../../CONTRIBUTING.md), and
[what matters when two things conflict](../../../AGENTS.md#what-matters-in-order).

## The app

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-001 | A native desktop app for every US and EU market Undermine lists. Windows first, and macOS keeps building | CI builds both | 2 |
| REQ-002 | Fully useful with addon files and no key, and with a key and no addons | Each set-up fills the dashboard from generated data | 2, 3 |
| REQ-003 | No AI. The same data always gives the same numbers and flags | Two runs over one database match exactly | 2, 5 |
| REQ-004 | It works from the very first scan, and says when it's early | One generated scan fills the dashboard | 2 |

## Security and privacy

The rules themselves are in [CONTRIBUTING.md](../../../CONTRIBUTING.md#security-and-privacy-rules). This is how we'll
know they hold.

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-005 | The Undermine key is easy to add and easy to forget. A button opens Undermine's page in the browser, one box takes the key, and a 1-point request checks it. The system's credential store keeps it | It survives a restart. With **Remember on this computer** off, it's gone after closing | 3 |
| REQ-006 | The key never ends up anywhere else | A test runs every path with a marked key, errors included, then searches everything the app wrote and finds nothing | 3 |
| REQ-007 | Undermine requests go only to its API, refuse redirects and verify TLS | Another host, a redirect and a bad certificate are each refused in a test | 3 |
| REQ-008 | The Privacy page lists every address, what's sent and where data is kept, with **Export my data** and **Delete everything** | Delete everything leaves no file and no saved key | 2, 3 |
| REQ-009 | Saved addon files can't crash or stall the app | Fuzzing finds no crash. A file that's too big or too deep is refused with a plain message | 2, 4 |
| REQ-010 | No character, seller, guild or account name is stored or shown | Generated files with marked names leave none in the database, the export or the logs | 2, 4 |
| REQ-011 | Nothing in the game's folder changes | A test compares the folder before and after | 2 |
| REQ-012 | No secret, real saved file, name, local path or Undermine data in the repo or a release | The commit hook, CI and GitHub's push protection all pass | 0 |
| REQ-013 | The port that lets test tools drive the app exists only in development builds | CI checks the release build | 2 |

## Data without clicks

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-014 | It finds the game by itself, asks only if that fails, and remembers the answer | It works from Battle.net's records, the registry and the usual folders, each tested alone | 2 |
| REQ-015 | It imports every supported addon file, for every account, and skips files that haven't changed | A second start with the same files reads none of them again | 2, 4 |
| REQ-016 | After `/reload`, logout or exit, new prices appear with no clicks | It works while the file is missing or half written, and in the real game | 2 |
| REQ-017 | It opens with the last saved data, then refreshes, and says quietly what was updated and when | Nothing blocks the screen during an import or a request | 2, 3 |
| REQ-018 | With a key, it refreshes current prices at most once an hour, and fills in missing days for the items it follows or opens, at most once a day each. Opening an item also gets its price levels, if no addon has them, at most once an hour each | Shown by a test that counts requests | 3 |
| REQ-019 | It counts Undermine points and slows down before the limit. Offline or refused, it carries on with saved data. When it can't reach Undermine, it [tries again by itself](mockup/design-system/README.md#when-something-goes-wrong) | Tests cover a full budget, no network and a refusal | 3 |

## Prices from several sources

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-020 | Every observation is kept with its market, item, time, price, quantity and source. No source overwrites another. Daily values are worked out from them | Importing in any order gives the same result | 2 |
| REQ-021 | The current price is the newest observation. If nobody is selling the item now, or its addon doubts the price, it says so and shows the last price with its age | Tested for each source | 2, 3 |
| REQ-022 | For a past day, addon prices come before Undermine's. Sources are matched by UTC day, and the screen shows local dates and times | Tested on both sides of UTC, and across a clock change | 2, 3 |
| REQ-023 | Each price is labelled with its source and what that source means by a price | Hovering shows it. ForeverTrading's prices aren't called "your scans", because they can include other players' | 2–4 |
| REQ-024 | Each addon's market is matched to Undermine's. It asks once, and only when the file can't tell | A market saved as `?` and its real name count as one, with no day counted twice | 2, 4 |
| REQ-025 | It warns when two sources differ by a median of more than 25% over the same days, because the market or the units are probably wrong | Tested with prices in the wrong unit | 3 |
| REQ-026 | Undermine's data is fetched again or deleted within 30 days | Tested by moving the clock | 3 |
| REQ-027 | The fair price is ForeverTrading's formula | It matches the addon's own Lua on generated prices | 2 |
| REQ-028 | Items are matched by ID. Names come from the addons, then the built-in list. Until one is known, it says "Item 12345" | Two items with one name stay apart | 2 |

## Dashboard

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-029 | One window. The first screen shows, in order: what the market is doing, which items have a signal, and what I hold | It matches the approved design | 2, 5 |
| REQ-030 | **Market:** how far the middle of the key commodities is from normal, now and 7 days ago, and how many are below, near and above it. Under that, a chart of them against their 30-day normal, with 7, 30 and 90 day views | With less history than the view, it shows the days there are and says when they start | 2 |
| REQ-058 | **Signals:** a flag shows when one number passes its threshold. The dashboard lists every item that has a flag, with that number, and an item's page shows how close each number is. The user can change a threshold or turn its flag off | Each flag is tested just before, at and just past its threshold, and with too few days. Changed thresholds survive a restart | 2, 5 |
| REQ-031 | **Key commodities:** a compact, sortable table with a small chart, price, fair price, change and quantity listed. The watchlist comes first | It matches the approved design | 2 |
| REQ-032 | The default is the 24 busiest items: median price × median quantity, listed on most days we have, with at least 30 units listed. Until there are 7 days of prices, they come from the built-in list | Tested with 1, 7 and 30 days | 2 |
| REQ-033 | Any item can be added to the watchlist with its star, hidden, or found by name or ID | The choice survives a restart | 2 |
| REQ-034 | **Item view:** the full chart, sources, quantity, and price levels when there are any | It matches the approved design | 2 |
| REQ-035 | Every number and flag shows the facts behind it, its source and its age on hover | Checked across every screen | 2 |
| REQ-036 | Every empty, loading, offline, no-key and error state says in plain words what to do next | Each one can be opened in a test | 2, 3 |
| REQ-037 | It's honest about what it knows. With under 7 days of prices, or a price its addon doubts, an item gets neither Buy nor Sell. While it's Falling, it doesn't get Buy. When nothing has a flag, the list shows what it looks for | Tested with a falling, a spiking and a flat market | 2, 5 |
| REQ-038 | **Settings:** watchlist, hidden items, thresholds, data sources, key and limits. Privacy has its own page | It matches the approved design | 2, 3, 5 |

### The numbers behind the signals

The design system has
[the flags, their starting thresholds and their order](mockup/design-system/README.md#numbers-thresholds-and-flags).
They go by these numbers:

| Number | How it's worked out |
|---|---|
| Compared to fair | The current price (REQ-021) against the fair price (REQ-027) |
| Fair price, 7 days | The fair price now against the one 7 days ago |
| Listed, compared to usual | How many are listed now against the median of the daily quantities over the last 30 days |
| Days of prices | How many of the last 30 days have a price, from any source that's turned on |
| Middle of all 24 | The median of how far each of the 24 is from its normal price (DEC-024), now and 7 days ago. An item within 5% is near normal |

- An item's days are counted back from its own newest price, and the market's from the market's newest. The computer's
  clock isn't used, so the same data always gives the same flags.
- "7 days ago" is the end of that day. If it has no prices, it's the closest day that has, at most 3 days away.
- The fair price and the normal price start on an item's second day of prices. After about 4 days without a price, the
  fair price starts over (DEC-048).
- Percentages are rounded to whole numbers, and multiples to one decimal, before they're compared with a threshold.
- Buy, Sell, Falling, Rising and Many listed need 7 days of prices. If a number can't be worked out, its flags stay off.
- Buy also stays off when there's no telling whether the item is Falling. If the user turns Falling off, Buy doesn't go
  by it.
- The list of signals covers every item in the table, so also a watched one that isn't among the 24. Each counts once,
  under its first flag. "Doubted" and "1 of 7 days" aren't in the list, because they only say why there's no signal.
- The market's numbers and its chart are about the 24 alone. On a day without a price, an item counts with its last one.

## Watchlist and trades

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-039 | A watchlist, and limits the user sets for trades | Both survive a restart | 2, 5 |
| REQ-040 | **Trades** is off until it's turned on. For each item with a Buy or Sell flag, it says how many to buy or sell within the user's limits. It logs purchases and sales, with the real profit after the auction house's cut: 5%, or 15% at Blackwater | Profit is tested for both cuts | 5 |
| REQ-041 | Buy and Sell are tested over Undermine's past prices before the app shows them | The owner has seen how often each would have made money, compared with picking any item. What doesn't hold up is changed or dropped | 5 |

## Look and language

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-042 | It looks like [`revenge`](https://github.com/weslo/revenge/tree/main/docs/plans/revenge/mockup): quiet, dark and close to the game's own panels, with thin grey borders and small corners. Coral is the one loud colour. No gradients or glow | Compared side by side with the approved design | 1, 2 |
| REQ-043 | Below fair is blue `#8fb8ff` and above fair is coral `#ff8c6e`, always with a sign or a word. Never red and green for prices | Checked for colour-blind readers in Phase 1 | 1, 2 |
| REQ-044 | The market is shown in numbers and flags, never explained in sentences. The words that are left are short and plain, in sentence case. No hype, no exclamation marks, no scores for their own sake | The owner approves the words with the design | 1, 2 |
| REQ-045 | Inter for the frame, Alegreya Sans for panels and data, digits that line up in columns, and the app's own simple mark | Fonts ship with their licenses | 1, 2 |
| REQ-046 | The owner approves the design before any interface code is written | The approved version is in `mockup/` | 1 |
| REQ-056 | The design canvas and the design system [stay true](../../../CONTRIBUTING.md#design) as the app changes. Whoever makes the change updates them | Each pull request that changes the screen says which version of the design it matches | 1 to 6 |
| REQ-057 | Everything works without a mouse, with [the keys in the design](mockup/design-system/README.md#pointer-and-keyboard), and every control has a name for screen readers | A test reaches and uses every control from the keyboard, and finds none without a name | 2 to 5 |

## Speed

Starting targets. We'll measure them on a release build in Phase 2, and say so if one isn't realistic. No market
has 90 days of history before February 2027, so that test uses generated data.

An empty window already takes about 250 of REQ-047's 300 ms (V-018). Nearly all of it is Windows getting the window
and the graphics driver ready, so the saved data has to load at the same time. It can: 90 days of prices for 50 items
are ready 40 ms after the program starts, and the window opens as fast as before (V-029).

A new scan is read and saved in about a quarter of a second, from a file with 90 days of prices (V-035). That leaves
three quarters of REQ-051's second for noticing the file and drawing.

| ID | What | Target | Phase |
|---|---|---|---|
| REQ-047 | Open to a usable dashboard, from saved data | under 300 ms | 2 |
| REQ-048 | CPU while idle | about 0%, with no repaints | 2 |
| REQ-049 | Memory with 90 days of history loaded | under 100 MB | 2 |
| REQ-050 | Reading a 20 MB addon file | under 150 ms | 2 |
| REQ-051 | New scan saved to new prices on screen | under 1 second once the file is complete | 2 |
| REQ-052 | Program size | under 15 MB | 2 |

## Process and release

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-053 | After the first commit, every change lands through a pull request the owner has approved, merged without squashing | GitHub refuses a direct push to `main`, and offers only merge commits | 0 |
| REQ-054 | A first release that anyone can build from the README alone, with a changelog and a version tag | A fresh clone builds on a clean machine | 6 |
| REQ-055 | The user can turn on a check for new versions | It's off by default, asks only GitHub, once a day, and downloads nothing | 6 |

## Decisions

From the plan:

| ID | Decision |
|---|---|
| DEC-001 | The repo, package and program are `forever-trade-desk`. On screen it's "Forever Trade Desk" |
| DEC-002 | Rust on the stable toolchain, and egui with eframe. No web view |
| DEC-003 | One SQLite file in the user's app-data folder |
| DEC-004 | MIT license, public from the start, no hosted service of any kind |
| DEC-005 | Addon readers come in this order: ForeverTrading, Auctionator, Goonberg Terminal |
| DEC-006 | The key goes through `keyring-core` with the Windows and macOS stores. The `keyring` package now recommends itself to apps again, so Phase 3 compares the two |
| DEC-007 | Not in the first version: a tray icon, starting at login, a full item database |

### Changes to the plan

Found in Phase 0, and approved together with this document.

| ID | Decision | Why |
|---|---|---|
| DEC-008 | The auction house's cut depends on the market: 5%, or 15% at Blackwater | The plan said 5%. ForeverTrading and Goonberg Terminal both use 15% there |
| DEC-009 | Match sources by UTC day, and show local dates | Addons and Undermine start their days at different hours. Matching by UTC day halved the gap between them |
| DEC-010 | "Nobody is selling this now" is its own state | The newest price can be days old, and both kinds of source list items nobody is selling |
| DEC-011 | Keep Undermine's data for at most 30 days without fetching it again | Blizzard's API terms may cover it. Undermine returns the full daily history each time, so charts stay complete |
| DEC-012 | For Auctionator, ask once which faction the prices are for | Its file doesn't say |
| DEC-013 | Import the market with each price, and never store account folder names | The plan's list of what may be imported left out the market. Folder names can identify an account |
| DEC-014 | Until Trades is on, "what do I hold" shows the watchlist | Nothing else knows. ForeverTrading saves belongings by character, which the app never reads |
| DEC-015 | Show 24 key commodities, picked from the 30 built-in items at first | The plan gave both numbers |
| DEC-016 | GitHub requires a pull request and passing checks, but not an approving review | The pull requests come from the owner's own account, and GitHub lets nobody approve their own. The owner's OK still comes first |
| DEC-017 | Code ported from ForeverTrading keeps its Apache-2.0 license text as well as a `NOTICE` | The license asks for its own text and a note that the code was changed. A `NOTICE` alone isn't enough |
| DEC-018 | The update check is a separate module, built in Phase 6 | Undermine's module allows one address only, and no phase included the check |
| DEC-019 | Use `egui_mcp` to test the app, in development builds only | It can read and drive the running app, but it opens a port with no password |

### Settled by the design

From Phase 1. The [design](mockup/README.md) shows most of these on screen.

| ID | Decision | Why |
|---|---|---|
| DEC-020 | Ship both fonts as copies with lined-up digits already switched on, each with its license. Phase 2 makes them | Answers Q-005. Both fonts have those digits, but they're switched off at first, and egui can't switch them on |
| DEC-021 | Blue and coral mean below and above only with a sign, a word or a label. Within 5%, a price is grey. Links are blue only inside a sentence or alone at the end of a panel, and always underlined. Apart from prices, coral is for the app's mark, and for one main button at most on a screen with no prices | Answers Q-006 |
| DEC-022 | Settings says that copying a key leaves it on the clipboard. Once a key is saved, the app offers to clear it from there, and from Windows' clipboard history. Phase 3 checks how much Windows lets an app clear | Answers Q-008. The user has to copy the key to paste it, so the app can't prevent this |
| DEC-023 | The star is the watchlist, and there's no separate pin. So the watchlist comes in Phase 2, and only the limits wait for Phase 5. Hiding an item takes it off the watchlist | The plan had pinned items in Phase 2 and a watchlist in Phase 5, and both kept an item at the top |
| DEC-024 | Normal is the median of an item's daily prices over the last 30 days, or over the days there are. It's the same in every view. The dashboard's first number is the median of how far all 24 items are from normal. On screen, a median is "the middle" | The plan used "normal" without saying how it's worked out |
| DEC-025 | Price levels can come from Undermine, when no addon has them | The plan had them from addons only. This costs 1 point for each item opened |
| DEC-026 | An exported copy holds the lists, the settings and the addon prices. It leaves out the key and Undermine's prices. The app can't read a copy back in yet | The key is a secret, and a copy could keep Undermine's prices for over 30 days. Reading one back in is a new feature, left for later |
| DEC-027 | After **Delete everything**, the app reads nothing until the user picks **Start fresh** or opens it again | Otherwise the addon's prices would be back at once |
| DEC-028 | If the saved data won't open, the user can start with a new file. The old one is set aside, never deleted | It may be the only copy |

### Settled while building

From Phase 2.

| ID | Decision | Why |
|---|---|---|
| DEC-029 | egui draws with `glow`, not `wgpu` | Answers Q-003. The window opens in about 250 ms instead of 400 at best, and the program is smaller and uses less memory (V-018). The drawbacks: `glow` needs a real graphics driver, which a virtual machine may not have, and Apple has marked OpenGL, which it uses, as outdated. As long as the app draws only through egui, changing to `wgpu` later is one line in `Cargo.toml` |
| DEC-030 | The test port is a build feature, `test-port`, that's off by default. A release build with it doesn't compile, and CI searches the finished program for the port's code | For REQ-013. Code that isn't in the program can't be switched on, and the search would catch it coming in some other way |
| DEC-031 | The app reads saved files of up to 200 MB, with up to 200 tables inside each other | For REQ-009. The design already says 200 MB. A ForeverTrading file with 110 days of prices is about 20 MB, and one at the limit takes under a second (V-024). Lua itself stops at 200 tables, so the game can't read a deeper file either |
| DEC-032 | The fuzzer is libFuzzer, through the `libfuzzer-sys` crate. It's a program of its own in `tools/fuzz`, so the app doesn't depend on it. GitHub runs it on Linux, and checks its dependencies for everything but their licenses, because libFuzzer's own, NCSA, isn't on the app's list | For REQ-009. It learns from the code that each try reaches, so it gets deep into the reader within seconds (V-023). On Windows it would need more than Rust |
| DEC-033 | The saved data goes through the `rusqlite` crate, with SQLite built into the app | For DEC-003. Nobody has to install SQLite, and every computer has the same version. The crate is MIT, and SQLite is in the public domain. The program gets 1.7 MB bigger (V-029) |
| DEC-034 | The file is in `%LOCALAPPDATA%\Forever Trade Desk` on Windows, and in `~/Library/Application Support/Forever Trade Desk` on a Mac | For DEC-003. Windows' other folder for apps, `%APPDATA%`, can be copied to other computers on a work or school network. This one stays on the computer |
| DEC-035 | Prices are kept together by scan, not by item | For REQ-047 and REQ-051. Saving a scan takes 14 ms and writes 0.2 MB, instead of 280 ms and 60 MB. Reading 50 items took 30 ms instead of 10. It takes 29 now, with their fair prices (V-041). The window is still opening then |
| DEC-036 | If a source has two prices for an item at the same time, the one with more listed stays, or else the higher one | For REQ-020. The result can't depend on which came first, and the one with more listed saw more of the market |
| DEC-042 | A closing price counts for the UTC day of its day's last scan in the same file. Without one, the app goes by 8 p.m. If the player browsed after that and the app read it, the closing price counts from then. A price from a later scan doesn't move it, because that scan was with another account. The dates are taken as this computer's. If two accounts have one for the same day, the one with the later scan stays | For REQ-020 and REQ-022. ForeverTrading saves a date, but no time and no time zone, and an evening in America is already the next day in UTC. On a real file, 8 p.m. gives the right day for 3 of the 4 days with a known scan, and noon for 1. The drawbacks: an item that was gone by that last scan can count a day late, and a file from another time zone can be a day off. With two accounts in one market, a day can go by an older price, if one only browsed after the other's last scan |
| DEC-043 | Prices that ForeverTrading has under `?` are left out until it has moved them to their real market | For REQ-024. The addon wrote `?` when the game gave no realm name. The file can't tell which server that was, because someone can play on two, and a wrong guess would mix two markets for good. The addon finds out by itself when a character from there logs in. The app then gets the prices with the right name, and counts each day once |
| DEC-044 | A price that its addon doubts is kept apart from the prices, as when the addon last looked, when it first saw one so low, and how many were listed | For REQ-021 and REQ-037. ForeverTrading never saves the low price itself. Kept apart, a doubt can't get into a chart, a fair price or a daily price by mistake |
| DEC-045 | Of price levels, only the newest are kept, for each item and source | For REQ-034. They show what's for sale now, and ForeverTrading keeps no older ones either |
| DEC-046 | In the fair price, a past day without looks goes by its closing price, and today without looks by its newest prices (DEC-050). In the addon, only the time before an item's first look does | For REQ-027. The addon stops keeping looks once the player no longer follows an item, and drops them after 45 days. The app keeps them, so such an item would never have a fair price again. In a real file, it changes the newest fair price of 9 of 218 followed items |
| DEC-047 | A day's fair price is as of its last price, and goes by what one source had until then. The addon only works it out for now | For "Fair price, 7 days". It's worked out from the saved prices each time. So an old value can still change, if the app learns more about those days later, or if the computer gets another time zone. Usually that's the closing price, which can be from after the last price that the app had read |
| DEC-048 | The fair price needs a price from an earlier day in the 4 days before. Days are by this computer's clock, and a closing price counts as from noon | It starts on an item's second day of prices, and this is the same after a break. The addon already has one an hour after the first price, but that only goes by prices from the same day |
| DEC-049 | If two prices are equally in the middle, the lower one is the fair price | The same data has to give the same flags. In the addon it's up to how its numbers round, and the answer can change from one minute to the next. That's for 168 of 38,312 answers in a real file, and it takes the lower one in 151 of them |
| DEC-050 | For an item that the addon keeps no looks at, today's fair price goes by each newest price that the app has read today, with the most that were listed at once until then | The addon uses two at most, and not the newest one once the item is gone. It saves neither the others nor how many were listed at that moment. With the day's highest number instead of that, 2 of 1,274 fair prices in a real file are different. From the next day on, both go by the closing price. But that day's own fair price stays one that depends on how often the app read the file |

### Signals instead of sentences

The owner's change to the approved design, from 2026-12-30.

| ID | Decision | Why |
|---|---|---|
| DEC-037 | The app shows the market as numbers, thresholds and flags, and never explains it in sentences. Words are for labels, steps, notices, settings and Privacy | Facts and clear signals are more use than an explanation. The first design had a summary, reasons and warnings in sentences |
| DEC-038 | The thresholds start at 20%, and at 3 times the usual number for Many listed. [Fixed rules](#the-numbers-behind-the-signals) work out the numbers they're compared with | Answers Q-009, together with DEC-040. They're a starting point that's easy to remember, and the user can change them |
| DEC-039 | Buy and Sell come in Phase 5, once REQ-041's test has set their thresholds. Until then, the app leaves out both flags, their lines in Settings, and everything else that marks where they start | The design shows them, but nothing has shown yet that they make money. The other flags only state facts |
| DEC-040 | The notice about old prices shows once the market's newest price is 48 hours old | Answers the rest of Q-009. Skipping a day of play is normal, and the hover details always say how old a price is |
| DEC-041 | If the watchlist is empty when the app first reads ForeverTrading, it starts as a copy of the addon's, by item ID. After that, each keeps its own | Answers Q-007. The player has already picked those items, so the app saves them the clicks |

## Open questions

Answered so far: Q-003 by DEC-029, Q-005 by DEC-020, Q-006 by DEC-021, Q-007 by DEC-041, Q-008 by DEC-022, and
Q-009 by DEC-038 and DEC-040.

| ID | Question | Affects | Plan until it's answered |
|---|---|---|---|
| Q-001 | Undermine's API is for personal use, not for services. Does it agree that an open-source app is fine when each person uses their own key? Does the 30-day rule apply to its data? | REQ-018, REQ-026 | The owner asks Undermine before Phase 3. Until then, DEC-011 stands |
| Q-002 | What do real Auctionator and Goonberg Terminal files look like? | REQ-009, REQ-024 | The owner supplies one of each before Phase 4 |
| Q-004 | How long do we keep every observation? One scan is about 7,400 prices | REQ-020, REQ-049 | Measured: a scan adds about 0.15 MB, and a finished day 0.18 MB (V-035). With five scans a day, keeping everything is about 340 MB after a year, for one source. Proposed: every price for 30 days, then only the last one of each day. That's about 90 MB after a year. Daily prices stay the same, but a day's fair price goes by all of them, so it would be saved before they go. REQ-020 and the Privacy page's "Until you delete it" would change with it. Until the owner decides, nothing is deleted |
| Q-010 | Does Trades still need a lower limit for items with under a week of prices? They never get a Buy flag now, so nothing would use it | REQ-039 | Proposed: leave it out, in the design too. Decide before Phase 5 |

## Starting point for testing Buy and Sell

REQ-041's test starts from the thresholds in DEC-038. It can also try these untested guesses from a prototype as extra
conditions for Buy. One case to look at: when a price comes back down after a spike, it's under fair for a few days
without being cheap. In the prototype, confidence started at 1 and was multiplied by each of these that applied:

| Signal | Multiply by |
|---|---|
| 7 to 13 days of prices / under 7 days | 0.78 / 0.42 |
| 100 to 399 usually listed / under 100 | 0.88 / 0.65 |
| Price swing of 30 to 60% / over 60% | 0.9 / 0.7 |
| This week 5 to 12% under normal / over 12% under | 0.85 / 0.4 |
| This week 20 to 40% over normal / over 40% over | 0.85 / 0.55 |
| Undermine's week within 15% of fair / further away | 1.08 / 0.8 |
| Not on the watchlist | 0.8 |
| Price over 12 hours old | 0.5 |

0.75 or more on a watchlist item was **Epic**, 0.45 or more was **Rare**, and anything else was **Uncommon**. The app
has flags instead, so it doesn't show these ratings.
