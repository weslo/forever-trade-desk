# Requirements

- **State:** what's on `main` is approved. The owner approves a change by approving its pull request.
- **Updated:** 2027-01-01
- **Source:** the owner's private build plan of 2026-12-29, with [these changes](#changes-to-the-plan),
  [what the design settled](#settled-by-the-design), [what building it settled](#settled-while-building), and the
  owner's later choices: [signals instead of sentences](#signals-instead-of-sentences), and
  [Undermine for history, with our own fair price](#undermine-for-history-and-our-own-fair-price).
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
| REQ-060 | Every request says what the app is: its name, its version and a link to its GitHub page | A test reads whole requests. They have all three, and nothing that the Privacy page doesn't list | 3, 6 |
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
| REQ-018 | With a key, it collects from Undermine by itself while it's open: every item's newest price once an hour, and the whole daily history of each item it follows once a day. An item that's opened or starred gets its history at once. An opened one also gets its price levels, unless the app has some from the last hour | A test counts a day's requests. After a week with the app closed, no day is missing | 3 |
| REQ-019 | It counts Undermine points and slows down before the limit. Offline or refused, it carries on with saved data. When it can't reach Undermine, it [tries again by itself](mockup/design-system/README.md#when-something-goes-wrong). When Undermine refuses the key, it sends nothing more until the user adds a key or starts the app again | Tests cover a full budget, no network and a refusal | 3 |

## Prices from several sources

| ID | Requirement | Done when | Phase |
|---|---|---|---|
| REQ-020 | For each day, the app keeps an item's newest price from each source, with its market, time and quantity. A newer one replaces it. Once the day is over, the item has one price left for it (REQ-022) | Importing in any order gives the same result, and never brings back a price that was replaced | 2, 3 |
| REQ-021 | The current price is from the newest look, whichever source made it. If nobody was selling the item then, or the addon set its price aside, the app says so and shows the last price with its age, until any source has a newer one | Tested for each source, also when the one that says so has no price of its own for the item | 2, 3 |
| REQ-022 | The price of a finished day is Undermine's daily price. If the app has none, it's the one from the day's last look. Days are UTC days, and the screen shows local dates and times | Tested on both sides of UTC, and across a clock change | 2, 3 |
| REQ-023 | Each price is labelled with its source and what that source means by a price | Hovering shows it. ForeverTrading's prices aren't called "your scans", because they can include other players' | 2–4 |
| REQ-024 | Each addon's market is matched to Undermine's. It asks once, and only when the file can't tell | A market saved as `?` and its real name count as one, with no day counted twice | 2, 4 |
| REQ-025 | It warns when an addon's scan and Undermine's prices from the same day differ by a median of more than 25%, over every item both have, because the market or the units are probably wrong. Until the user has chosen, it goes by Undermine | Tested with prices in the wrong unit | 3 |
| REQ-026 | Undermine's data is fetched again or deleted within 30 days | Tested by moving the clock | 3 |
| REQ-059 | If Undermine's prices go, because the key is forgotten, Undermine is left out or nothing has come from it for 30 days, the app reads the addon files again. That brings back the days they still have | Tested for all three | 3 |
| REQ-027 | The fair price is our own: [the middle one of the last 3 daily prices, not counting today](#the-fair-price) | It matches examples worked out by hand: an odd day, missing days, a new item, and a day with ten scans | 2 |
| REQ-028 | Items are matched by ID. Names come from the addons, then the built-in list. Until one is known, it says "Item 12345" | Two items with one name stay apart | 2 |

### How the sources work together

Undermine is the history. A scan is the price right now, and it's only kept until the next one, or until its day is
over.

| When | What happens |
|---|---|
| Every hour | One request gets the newest price of every item in the market |
| Every day, after midnight UTC | One request for each item that the app follows gets its whole daily history. The app follows what's in the dashboard's table: the 24 and the watchlist |
| An item is opened or starred | One request gets its history, unless the app has it from today |
| The game saves an addon's file | Its newest scan is the price now, until there's a newer look from any source. It replaces what the addon had for the same items from earlier that day |
| A day is over | Each item keeps one price for it: Undermine's daily price, or else the newest one |

- The first three need a key, and only happen while the app is open. That leaves no gaps in an item's history, because
  each answer has every day that Undermine has.
- For 50 items, that's about 220 points in a day with the app always open. Undermine allows 3,000 in an hour. Asking for
  the newest prices more often would bring nothing new, because Undermine only gets them about once an hour.
- The history of every item in the market would take over 20,000 points a day. So for an item that the app doesn't
  follow, a finished day keeps the last look, for up to 30 days if it's Undermine's (REQ-026). That's enough to pick the
  24 busiest, and opening the item gets the rest.
- Without a key, the last scan of each day is the history.
- A day is over once the market has a price from a later one. The computer's clock isn't used.
- ForeverTrading judges three things before the app sees them:
  - The price it saves passes over a few very cheap lots. The app takes that price as it is, and the Sources table on
    an item's page says what it is. The item's price levels still show those lots, if the file has any.
  - If a new price looks too low to it, it doesn't save that one at all. The "Doubted" flag says so.
  - A scan that finds under half as many items as usual doesn't count as one of the whole market. So "None listed"
    waits for the next whole scan, or for Undermine.

### The fair price

It's what an item has cost lately, so that today's price has something to be compared with: **the middle one of the last
3 daily prices, not counting today.** Each part has a reason:

| Rule | Why |
|---|---|
| Each day counts once | Ten scans in one evening don't say more about the week than one does |
| Today doesn't count | A price can't be compared with itself. If today counted, a sudden drop would pull the fair price down too, and look smaller than it is |
| The middle one, not the average | One odd day, such as a spike, doesn't move it |
| 3 days | Prices drift, so the newest days say the most. Three is the fewest where one odd day can't decide |
| None from over a week ago | An old price says too little. An item that's rarely for sale has no fair price then, instead of a wrong one |

With only two such days, it's halfway between them, and with one, it's that day's price. "Today" is the UTC day of the
item's newest price.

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
| REQ-037 | It's honest about what it knows. With under 7 days of prices, or when the addon set its newest price aside, an item gets neither Buy nor Sell. While it's Falling, it doesn't get Buy. When nothing has a flag, the list shows what it looks for | Tested with a falling, a spiking and a flat market | 2, 5 |
| REQ-038 | **Settings:** watchlist, hidden items, thresholds, data sources, key and limits. Privacy has its own page | It matches the approved design | 2, 3, 5 |

### The numbers behind the signals

The design system has
[the flags, their starting thresholds and their order](mockup/design-system/README.md#numbers-thresholds-and-flags).
They go by these numbers:

| Number | How it's worked out |
|---|---|
| Compared to fair | The current price (REQ-021) against the fair price (REQ-027) |
| Fair price, 7 days | The fair price now against what the same rule gave 7 days ago |
| Listed, compared to usual | How many are listed now against the median of the daily quantities over the last 30 days |
| Days of prices | How many of the last 30 days have a price, from any source that's turned on |
| Middle of all 24 | The median of how far each of the 24 is from its normal price (DEC-024), now and 7 days ago. An item within 5% is near normal |

- An item's days are counted back from its own newest price, and the market's from the market's newest. The computer's
  clock isn't used, so the same data always gives the same flags.
- If there was no fair price 7 days ago, it's the one from the closest day that had one, at most 3 days away.
- The normal price and the usual number listed are medians over the item's last 30 days. Today counts too. With an even
  number of days, a median is halfway between the two in the middle, and a half is rounded up.
- The fair price, the normal price and the usual number listed start on an item's second day of prices.
- Percentages are rounded to whole numbers, and multiples to one decimal, before they're compared with a threshold.
- Buy, Sell, Falling, Rising and Many listed need 7 days of prices. If a number can't be worked out, its flags stay off.
- Buy also stays off when there's no telling whether the item is Falling. If the user turns Falling off, Buy doesn't go
  by it.
- The list of signals covers every item in the table, so also a watched one that isn't among the 24. Each counts once,
  under its first flag. "Doubted" and "1 of 7 days" aren't in the list, because they only say why there's no signal.
- The market's numbers and its chart are about the 24 alone. On a day without a price, an item counts with its last one.
- A change over 7, 30 or 90 days compares the price now with the one from that view's first day. Without one, it goes by
  the closest day that has a price, at most 3 days away. If there's none either, the change stays blank (DEC-059).

How much the dashboard shows depends on how many of the last 30 days have prices (DEC-060):

| Days | The market | Signals |
|---|---|---|
| 1 | What's ready now, and when the rest starts | What it looks for, and that they start on day 7 |
| 2 to 6 | The chart of those days, and how many are in the normal price | The same |
| 7 or more | The numbers, and the chart | Every item that has one |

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

A release build meets every target, on one fast Windows 11 computer with an NVIDIA card (V-095). Nobody has measured a
slower one or a Mac. No market has 90 days of history before February 2027, so that test uses generated data.

The dashboard opens in 199 ms, and in 209 at most. Nearly all of it is Windows getting the window and the graphics
driver ready, and the saved data loads at the same time. While other programs keep the graphics card busy, it's 265 ms,
and 279 at most (V-097). With the game running, it was 294 ms, and 341 at most, but by a script that slowed every start
by 70 ms or more (V-096). It hasn't been measured again since.

The first start of a new version is an exception. NVIDIA's driver then prepares how the window is drawn, which takes
longer, and the app keeps about 55 MB more until it closes. With an item's page open, that's over REQ-049's 100 MB
(V-075).

From a file with 90 days of prices, a new scan is on screen within 0.9 seconds (V-095): up to half a second until the
app notices the file, and 0.4 to read, save and show it. A slower computer may need longer than REQ-051's second.

| ID | What | Target | Phase |
|---|---|---|---|
| REQ-047 | Open to a usable dashboard, from saved data | under 300 ms | 2 |
| REQ-048 | CPU while idle | about 0%, with no repaints until a new day starts (DEC-074) | 2 |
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
| DEC-017 | Dropped with DEC-047. It said how code ported from ForeverTrading keeps its license | No code is ported any more |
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
| DEC-029 | egui draws with `glow`, not `wgpu` | Answers Q-003. The window opens about 200 ms sooner than with `wgpu` at its best, and the program is smaller and uses less than half the memory (V-100). The drawbacks: `glow` needs a real graphics driver, which a virtual machine may not have, and Apple has marked OpenGL, which it uses, as outdated. As long as the app draws only through egui, changing to `wgpu` later is one line in `Cargo.toml` |
| DEC-030 | The test port is a build feature, `test-port`, that's off by default. A release build with it doesn't compile, and CI searches the finished program for the port's code | For REQ-013. Code that isn't in the program can't be switched on, and the search would catch it coming in some other way |
| DEC-031 | The app reads saved files of up to 200 MB, with up to 200 tables inside each other | For REQ-009. The design already says 200 MB. A ForeverTrading file with 110 days of prices is about 20 MB, and one at the limit takes under a second (V-024). Lua itself stops at 200 tables, so the game can't read a deeper file either |
| DEC-032 | The fuzzer is libFuzzer, through the `libfuzzer-sys` crate. It's a program of its own in `tools/fuzz`, so the app doesn't depend on it. GitHub runs it on Linux, and checks its dependencies for everything but their licenses, because libFuzzer's own, NCSA, isn't on the app's list | For REQ-009. It learns from the code that each try reaches, so it gets deep into the reader within seconds (V-023). On Windows it would need more than Rust |
| DEC-033 | The saved data goes through the `rusqlite` crate, with SQLite built into the app | For DEC-003. Nobody has to install SQLite, and every computer has the same version. The crate is MIT, and SQLite is in the public domain. The program gets 1.7 MB bigger (V-029) |
| DEC-034 | The file is in `%LOCALAPPDATA%\Forever Trade Desk` on Windows, and in `~/Library/Application Support/Forever Trade Desk` on a Mac | For DEC-003. Windows' other folder for apps, `%APPDATA%`, can be copied to other computers on a work or school network. This one stays on the computer |
| DEC-035 | Prices are kept together by day, not by item | For REQ-047 and REQ-051. A scan changes only its own day, so saving one takes 17 ms with a year of prices (V-043). Kept by item, it took 280 ms and wrote 60 MB with only 90 days. Reading 50 items takes 13 ms, and the window is still opening then |
| DEC-036 | If an item has two prices from the same time, the one with more listed stays, or else the higher one | For REQ-020. The result can't depend on which came first, and the one with more listed saw more of the market |
| DEC-042 | A closing price counts for the UTC day of its date's last scan in the same file. If the file also has that price with its time, or the app has what that scan saw, that counts instead. Without a scan, a closing price counts from midnight UTC on its date, and only if the app has no other addon price from that date. The dates are taken as this computer's. If two accounts have one for the same date, the one with the later scan stays | For REQ-020 and REQ-022. ForeverTrading saves a date, but no time and no time zone, and an evening in America is already the next day in UTC. For items that the player follows, it also keeps each look with its time. In a real file, midnight UTC gives the right day for 3 of the 4 dates with a known scan. The drawbacks: an item that was gone by that last scan can count a day late, or on both days, and a file from another time zone can be a day off |
| DEC-043 | Prices that ForeverTrading has under `?` are left out until it has moved them to their real market | For REQ-024. The addon wrote `?` when the game gave no realm name. The file can't tell which server that was, because someone can play on two, and a wrong guess would mix two markets for good. The addon finds out by itself when a character from there logs in. The app then gets the prices with the right name, and counts each day once |
| DEC-044 | A price that its addon doubts is kept apart from the prices, as when the addon last looked, when it first saw one so low, and how many were listed | For REQ-021 and REQ-037. ForeverTrading never saves the low price itself. Kept apart, a doubt can't get into a chart, a fair price or a daily price by mistake |
| DEC-045 | Of price levels, only the newest are kept, for each item and source | For REQ-034. They show what's for sale now, and ForeverTrading keeps no older ones either |
| DEC-051 | A fair price is in whole copper, rounded down. A day can have one without a price of its own. If two days are as close to 7 days ago, the later one counts | For REQ-027. Halfway between two prices can be half a copper. The rule only needs the days before, so there's nearly always a fair price from 7 days ago |
| DEC-052 | Twice a second, the app looks at when each addon's file changed and how big it is. It doesn't ask the system to tell it | For REQ-016. A look takes half a millisecond, and it needs no other package. It works the same on Windows and on a Mac, and also while the game's folder isn't there. The drawback: the app can notice a new file half a second late |
| DEC-053 | A changed file is read at once, even if the game may still be writing it. If it isn't whole, the app tries again at the next look. It's only a problem if that fails too, and the file hasn't changed in between | For REQ-016 and REQ-051. The app can tell when a file isn't whole, because its table has no end. Waiting until a file has stopped changing would cost half a second every time |
| DEC-054 | A file that was read is remembered by its addon, when it changed and how big it is, and never by where it is. After an update of the app, it reads every file again | For REQ-015 and DEC-013. An account's folder can name the player. A new version may find more in a file than the one before |
| DEC-055 | The game's folder is only remembered if the user picked it. Otherwise the app finds it by itself, and looks again every 10 seconds. An exported copy leaves it out | For REQ-014. Looking takes a tenth of a millisecond (V-047). Without a click, it finds a game that has moved, and goes back to the right one when its drive was gone for a moment. The path can have the user's name in it |
| DEC-056 | Microsoft's `windows-registry` crate reads the registry, on Windows only | For REQ-014. Rust can't read it by itself, and our own code can't use `unsafe`. The crate is MIT or Apache-2.0, and what it needs was already in the app |
| DEC-058 | "Listed on most days" means on more than half of the market's days with prices, of the last 30. A hidden item doesn't take one of the 24 places. Until day 7, the built-in items are in the same order, by median price × median quantity, and ones that were never seen come last | For REQ-032. Counting the market's days, not the calendar's, means that days without a scan don't push items out. The rule for the order is the same one all along, so the table doesn't jump on day 7 |
| DEC-059 | A change over a view stays blank if there's no price from within 3 days of the view's first day | For REQ-031. With 10 days of prices, a change in the last 10 days under the head "30-day change" would be wrong |
| DEC-060 | With 2 to 6 days of prices, the dashboard shows the chart of those days, and the list of what the flags look for | For REQ-004 and REQ-037. No flag about prices can show before day 7, and an empty list would look like a quiet market |
| DEC-061 | A day on screen has the local date of its newest price. If only the day of that price is known, it has that day's own date. It's called "Today" only if it's today by the computer's clock, and "None listed" counts its days back from there too. If two days have the same date, the first one says when it ended, such as "Today, until 16:00" | For REQ-022. After a scan in the evening in America, the UTC day is already the next one, so its own date would be tomorrow's. With a scan that morning too, both days are from the same date |
| DEC-062 | The app shows the market that the user picked, or else the one with the newest price | For REQ-014's rule of asking only when there's no other way. Most people have one market. With two, the newest price is where they played last |
| DEC-063 | `rfd` opens the window for picking a folder, and eframe's own `clipboard` feature copies an item's name. On Windows, that feature needs two small crates, `clipboard-win` and `error-code`, under the Boost license. Only those two may have it | For REQ-014 and the menu of a row. Rust can do neither by itself, and our own code can't use `unsafe`. `rfd` is MIT. Boost's license is as free as MIT, and asks for nothing from a finished program |
| DEC-064 | The app takes an addon's name for an item only if its fonts can write it: up to 100 Latin or Cyrillic letters. An item without such a name has its built-in English one, or goes by its number | For REQ-028. The two fonts have no Korean or Chinese, so those names would be rows of empty boxes. The fonts that come with the computer could write them later |
| DEC-065 | Ctrl with +, − or 0 makes everything larger, smaller, or as it was, a tenth at a time. On a Mac, that's Cmd. It stops where a part would no longer have room, which is where the window shows as much as the smallest one does. After a restart, everything is its own size again | For REQ-057. Small text is hard to read for some people, and on some screens. egui can do it by itself, but it didn't stop |
| DEC-066 | What the user picks shows at once. If it can't be saved, it stays on screen, a notice says why, and the app tries again every 10 seconds and when it closes | For REQ-033 and REQ-036. The file can be busy for a moment, or the drive can be full. Nobody should have to click twice |
| DEC-067 | **Show on the dashboard** takes an item off the hidden list. If it isn't one of the busiest, it also gets a star. It gets none if it wasn't on the dashboard either when the user hid it, which the app knows until it closes | For REQ-033. Without the star, it still wouldn't be on the dashboard. And hiding an item by mistake, then showing it again, changes nothing |
| DEC-068 | The search finds a text anywhere in a name, or at the start of an ID. Capitals and apostrophes make no difference. An exact name or ID comes first, then the items on the dashboard, then the rest, 8 at most | For REQ-033. What's on the dashboard is most likely what the user means, and eight rows fit in the smallest window |
| DEC-069 | Enter in the search opens the item that the user moved to. If they haven't moved, it goes by the text that's there: if its results aren't there yet, the app opens the first one as soon as they are | For REQ-057. Otherwise a fast typist would open what the first few letters found, or nothing |
| DEC-070 | At 1280 × 900, an item's page shows everything at once, and only a long list of price levels scrolls. In a smaller window, the page scrolls as one, and nothing in it scrolls by itself | For REQ-034. With two things that scroll, one inside the other, the wheel does something else depending on where the pointer is |
| DEC-071 | The price levels mark the price in use only if they're from the same look as that price. When more are listed than the source has levels for, a last row has the rest: "Higher". Once a newer look finds nobody selling the item, there are none left | For REQ-034. ForeverTrading keeps 30 levels at most, and only for items that the player opened there. Older ones can't say which price is in use now, and what they list isn't for sale any more |
| DEC-072 | The table of sources lists each one that has a price for the item or has scanned its market, also if the app uses nothing from it | For REQ-023 and REQ-035. "Last scan 28 December" says why there's no price from today |
| DEC-073 | If the first click of a double click presses something, the second one can't press anything else. It counts as a double click for half a second, as in Windows. Holding Enter, Space or Esc is one press | For REQ-057. Many people double-click everything. What the first click opens is often in the same place, so the second one would press that too |
| DEC-074 | When a new day starts here, the window is drawn again with the right dates. The thread that looks at the addons' files notices it within half a second, or within 10 if the game isn't there | For REQ-048 and DEC-061. It compares the date at each look (DEC-052), so it also works after the computer was asleep or its clock was changed. A timer in the window would be hours late on a Mac that slept. The drawback: the notice about old prices goes by hours (DEC-040), so if nobody touches the window, it can come up to a day late |
| DEC-075 | A threshold is 1 to 999%, or 0.1 to 999 times the usual number, in at most three characters, such as "4.5". It counts while the user types. While its field is empty or has a 0 in it, the app's own number counts. That one is never saved | For REQ-058. There's no button to forget, and the flags show at once what a number does. A later version can bring a better number to everyone who left it alone |
| DEC-076 | The number beside a threshold counts every item with that flag, and its hover details name them. An item with two flags counts beside both, although the dashboard lists it once | For REQ-058. The threshold decides about all of them |
| DEC-077 | Leaving out an addon only stops the app from reading it. Its saved prices stay, and the app goes on with them. Ticked again, its file is read at once | For REQ-038. An addon only keeps the last weeks or months, so prices that are deleted here may be gone for good. Undermine's do go, because the app can't keep them for long without it (DEC-011) |
| DEC-078 | A copy goes to the Downloads folder at once, with the day in its name, and never takes another file's place. The app only asks for a folder if that one can't be used. It never saves one in the game's folder, also not through a link | For REQ-008 and REQ-011. It saves a click, and the downloads are easy to find |
| DEC-079 | **Delete everything** deletes all of the app's files, or none of them. If another program has one open, they all stay, and the app says what to do. Copies that the user saved with the app stay too, wherever they are. A copy of the app's own file that someone made by hand in its folder goes, because it's named like the app's files | For REQ-008. Otherwise some of the data could stay without anyone noticing. A copy that the user saved belongs to them |
| DEC-080 | When what has the keyboard goes away or turns off, the keyboard goes on to what takes its place, such as the next row. If nothing does, that's the open tab. After a click, it's nowhere | For REQ-057. From nowhere, Tab starts at the top again, and a screen reader has nothing to say |
| DEC-081 | If the saved data can't be opened, Settings only shows the notice that says so. The Privacy page still works | For REQ-008 and REQ-036. There's nothing to change then, but a damaged file can be deleted |

### Signals instead of sentences

The owner's change to the approved design, from 2026-12-30.

| ID | Decision | Why |
|---|---|---|
| DEC-037 | The app shows the market as numbers, thresholds and flags, and never explains it in sentences. Words are for labels, steps, notices, settings and Privacy | Facts and clear signals are more use than an explanation. The first design had a summary, reasons and warnings in sentences |
| DEC-038 | The thresholds start at 20%, and at 3 times the usual number for Many listed. [Fixed rules](#the-numbers-behind-the-signals) work out the numbers they're compared with | Answers Q-009, together with DEC-040. They're a starting point that's easy to remember, and the user can change them |
| DEC-039 | Buy and Sell come in Phase 5, once REQ-041's test has set their thresholds. Until then, the app leaves out both flags, their lines in Settings, and everything else that marks where they start | The design shows them, but nothing has shown yet that they make money. The other flags only state facts |
| DEC-040 | The notice about old prices shows once the market's newest price is 48 hours old | Answers the rest of Q-009. Skipping a day of play is normal, and the hover details always say how old a price is |
| DEC-041 | If the watchlist is empty when the app first reads ForeverTrading, it starts as a copy of the addon's, by item ID. That takes in every account's file that was there by then, also one that could only be read later that day. After that, each keeps its own | Answers Q-007. The player has already picked those items, so the app saves them the clicks |

### Undermine for history, and our own fair price

The owner's change from 2026-12-30, once the first addon could be imported.

| ID | Decision | Why |
|---|---|---|
| DEC-046 | Undermine is the main history. Scans are extra, and they give the price right now. Before this, addon prices came first and Undermine filled the gaps | Undermine has every day, whether or not anyone scanned. A scan is newer than Undermine's last hour, so it's the better one for deciding what to do now |
| DEC-047 | The fair price, the numbers and the flags are our own, worked out from [what they're for](#the-fair-price). An addon supplies data, never a formula or a rule | The first plan ported ForeverTrading's fair price. Ours is simple enough to check by hand. It won't match the number that the addon shows in the game |
| DEC-048 | Of each day, the app keeps only an item's newest price from each source. Once the day is over, only one of them is left: Undermine's daily price, or else the newest | Answers Q-004. No screen, flag or comparison needs two prices from the same source and day. One price for each item and day is about 73 MB a year at most (V-043), and much less with a key |
| DEC-049 | The app only collects while it's open | DEC-007 leaves out a tray icon and starting at login. Nothing is lost, because Undermine keeps every day |
| DEC-050 | Two sources are compared on one day's prices for the whole market, instead of over the same 7 days | After that day, only one of them is left |
| DEC-057 | Neither Phase 3 nor the first release waits for Undermine's OK. The app keeps to Undermine's terms, and every request says what the app is (REQ-060). If they object, work on that part stops until the owner decides | Answers Q-001. We may never hear from them. Their terms allow personal use with your own key, and they can end anyone's access without notice. So a refused key may be the only sign we get. The app stops asking then (REQ-019), and it works without Undermine (REQ-059). The 30-day rule stays either way (DEC-011) |

## Open questions

Answered so far: Q-001 by DEC-057, Q-003 by DEC-029, Q-004 by DEC-048, Q-005 by DEC-020, Q-006 by DEC-021, Q-007 by
DEC-041, Q-008 by DEC-022, and Q-009 by DEC-038 and DEC-040.

| ID | Question | Affects | Plan until it's answered |
|---|---|---|---|
| Q-002 | What do real Auctionator and Goonberg Terminal files look like? | REQ-009, REQ-024 | The owner supplies one of each before Phase 4 |
| Q-010 | Does Trades still need a lower limit for items with under a week of prices? They never get a Buy flag now, so nothing would use it | REQ-039 | Proposed: leave it out, in the design too. Decide before Phase 5 |
| Q-011 | Should an item still have its signals when nobody has seen it for a while? Its numbers go by its own newest price. So one that was last seen 40 days ago can still be Falling today, if no whole scan has come in since. After a whole scan, it's None listed | REQ-058 | Proposed: none once its newest price is more than 7 days older than the market's. Until that's decided, it keeps them |

## Starting point for testing Buy and Sell

REQ-041's test starts from the thresholds in DEC-038, and also tries a fair price from more or fewer days than 3. It can
try these untested guesses from a prototype too, as extra conditions for Buy. One case to look at: when a price comes
back down after a spike, it's under fair for a few days without being cheap. In the prototype, confidence started at 1
and was multiplied by each of these that applied:

| Signal | Multiply by |
|---|---|
| 7 to 13 days of prices / under 7 days | 0.78 / 0.42 |
| 100 to 399 usually listed / under 100 | 0.88 / 0.65 |
| Price swing of 30 to 60% / over 60% | 0.9 / 0.7 |
| This week 5 to 12% under normal / over 12% under | 0.85 / 0.4 |
| This week 20 to 40% over normal / over 40% over | 0.85 / 0.55 |
| Not on the watchlist | 0.8 |
| Price over 12 hours old | 0.5 |

0.75 or more on a watchlist item was **Epic**, 0.45 or more was **Rare**, and anything else was **Uncommon**. The app
has flags instead, so it doesn't show these ratings.
