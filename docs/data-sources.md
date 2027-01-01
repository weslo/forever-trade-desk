# Data sources

What each source gives us, and how to read it. This is the one place for these facts. Everything was
checked on 2026-12-29 unless it says otherwise. Addons change their formats without notice, so check again
before writing or changing a reader. The requirements say
[how the app uses the sources together](plans/forever-trade-desk/REQUIREMENTS.md#how-the-sources-work-together).

- [Undermine Exchange](#undermine-exchange)
- [Days and times](#days-and-times)
- [Market names](#market-names)
- [Finding the game and its files](#finding-the-game-and-its-files)
- [How the game writes a saved file](#how-the-game-writes-a-saved-file)
- [ForeverTrading](#forevertrading)
- [Auctionator](#auctionator)
- [Goonberg Terminal](#goonberg-terminal)
- [Built-in items](#built-in-items)

## Undermine Exchange

[API docs](https://undermine.exchange/api.html) and [terms](https://undermine.exchange/terms.html) (last
updated 2026-12-14).

- Send GET requests to `https://api.undermine.exchange` with `Authorization: ApiKey <key>` and
  `Accept-Encoding: gzip`, which costs fewer points.
- Say what the app is in each one, which is our own rule (REQ-060):
  `User-Agent: forever-trade-desk/<version> (+https://github.com/weslo/forever-trade-desk)`.
- Every answer is wrapped: `{"request": {...}, "result": {...}}`. Prices are in copper. Times are in UTC.
- The limit is 3,000 points in any hour. The docs don't say what the answer is when you go over it.
- No key gives 401, and a malformed key gives 403.
- Forever's regions are `usf`, `euf`, `twf` and `krf`. Where a path says `:realm`, Forever uses a ruleset
  such as `pve-horde`.
- Forever keeps every item under `items`. The docs' `commodities` endpoints are for Retail only.
- There are no item names or qualities.

| Free endpoint | Points | Returns |
|---|---|---|
| `/v1/static/realms.json` | 1 | Every region and market, with names |
| `/v1/realm/:region/:realm/items.json` | 3 | Latest price and quantity of every item, and the `snapshot` time |
| `/v1/realm/:region/:realm/items/:id/now.json` | 1 | One item's price, quantity and price levels |
| `/v1/realm/:region/:realm/items/:id/daily.json` | 3 | `day`, `price` and `quantity` for every day it was seen |
| `/v1/realm/:region/:realm/items/:id/hourly.json` | 3 | The same for each snapshot of about the last 14 days |

What to watch for:

- `items.json` also lists items that **nobody is selling now**: `quantity` is 0, `price` is the last one, and
  `seen` says when it was last for sale. `hourly.json` carries the last price forward in the same way.
- New prices come about once an hour. The docs say that isn't guaranteed (checked 2026-12-30).
- A day's price is the price at the moment with the most units listed. It isn't a low, a close or an average.
- Undermine can stop the API or end anyone's access at any time, without notice (checked 2026-12-30). It promises
  nothing about accuracy.
- We don't know what it answers once a key has been turned off. Count every 401 and 403 as a refusal.
- The API is for personal or research use, and never for a service offered to others.

**The 30-day rule.** Undermine says its data comes partly from Blizzard's API, so using it may fall under
[Blizzard's API terms](https://www.blizzard.com/en-us/legal/a2989b50-5f16-43b1-abec-2ae17cc09dd6/blizzard-developer-api-terms-of-use).
Those say to refresh data at least every 30 days and to keep it no longer than that.

Not checked, because it needs a key: the list of markets (reported as 12 for `usf`: `pve`, `pvp`, `rp` and
`rppvp`, each with `-alliance`, `-horde` and `-neutral`) and the first day of history (reported as 2026-11-07).

## Days and times

| Source | A day starts | Time of a price |
|---|---|---|
| Undermine, `daily` | At midnight UTC | Not given |
| Undermine, `items`, `now`, `hourly` | | The snapshot's time, in UTC |
| ForeverTrading and Auctionator, daily | At local midnight, counted in 24-hour steps from 2020-01-01. During summer time that's 1 a.m. | ForeverTrading: not saved, but `scans` shows when that day's last scan was. Auctionator: not given |
| ForeverTrading, `snaps`, `books`, `scans` | | UTC |
| Goonberg Terminal | | UTC |

So the same date means different hours in different sources, and no file says which time zone its dates are in. In the
Americas, an evening scan already belongs to Undermine's next day. On real data, 90 daily closes differed from
Undermine by a median of 7.7% when matched by date, and by 3.9% when matched by the UTC day they were scanned on.

Undermine doesn't document its day. The UTC rule comes from
[its public collection code](https://github.com/erorus/shatari), and the numbers above agree with it.

## Market names

A market is a region, a ruleset and a faction. `Neutral` is Blackwater, the auction house both factions share.

| Ruleset | Undermine | ForeverTrading | Goonberg Terminal | Auctionator |
|---|---|---|---|---|
| Normal | `pve` | `normal` | `Normal` | `PvE` |
| PvP | `pvp` | `pvp` | `PvP` | `PvP` |
| Roleplay | `rp` | `roleplay` | `Roleplay` | `RP` |
| Roleplay PvP | `rppvp` | `roleplay-pvp` | `Roleplay PvP` | `RPPvP` |
| Hardcore | none | `hardcore` | `Hardcore` | `HC` |
| **Whole name, for example** | `euf`, `pve-alliance` | `eu-normal-Alliance` | `EU Normal - Alliance`, `EU Normal - Neutral AH` | `PvE` |

- **Auctionator's name has no region and no faction**, so its prices can't be matched without asking. If someone
  plays both factions or uses Blackwater, those prices are mixed together and can't be separated.
- ForeverTrading works its name out from a realm name such as `CAMWOW EU5 Realm 8 PvP`. Older files can say
  `?-Alliance` instead, from when the game gave no realm name. **The file can't tell which server that was**, even if
  it names only one other. Version 1.1.2027.1 finds out when a character from there logs in, and moves the data to the
  real name. For a day that's in both, the real name wins.
- A name that doesn't fit any of these patterns is a realm's own name. Ask which market it is.

## Finding the game and its files

- Windows registry: `HKLM\SOFTWARE\WOW6432Node\Blizzard Entertainment\World of Warcraft`, value `InstallPath`.
  It can point at the `_forever_` folder itself.
- Battle.net's own list: `%PROGRAMDATA%\Battle.net\Agent\product.db` on Windows and
  `/Users/Shared/Battle.net/Agent/product.db` on macOS. Its format isn't documented, but it's
  [protobuf](https://protobuf.dev/programming-guides/encoding/). Each field 1 is a product. In that, field 2 is its
  code, and field 3 its settings, where field 1 is the folder. The folder has `/` in it on Windows too, and it's World
  of Warcraft's, not the version's. Seen in one real list, on 2026-12-30.
- `.build.info` in the World of Warcraft folder lists what's installed. Forever is `wowf`, there and in Battle.net's
  list.
- The drives that Windows knows are in the registry too: `HKLM\SYSTEM\MountedDevices` has a value for each, such as
  `\DosDevices\C:`. For a built-in drive, it starts with `DMIO:ID:`, and for a card reader, it's the device's name. A
  disk with an older partition table is said to have 12 bytes there, but we haven't seen one.
- An addon is installed if it has a folder in `_forever_\Interface\AddOns`.
- Saved files are at `_forever_\WTF\Account\<account>\SavedVariables\<addon>.lua`.
- The game writes them only on `/reload`, logout or exit. It renames the old file to `.lua.bak` and writes a new
  one, so the file is missing for a moment.

## How the game writes a saved file

Counted in 72 real files from Forever on Windows, 30 MB in all.

- It's Lua, with `Name = value` for each name in the addon's `## SavedVariables`. The first line is empty, and every
  line ends with `\r\n`, the last one too.
- A value is `nil`, `true`, `false`, a number, text in double quotes, or a table.
- Each entry in a table has its own line, with a comma at the end: `["key"] = value,`, `[123] = value,` or, in a list,
  only `value,`. There are no comments and no indents.
- **Text is bytes.** The only escapes are `\"`, `\\`, `\n` and `\r`. Other control characters are written as they are.
  No text had a zero byte in it, so we don't know how the game writes one.
- The biggest file was 14.7 MB, the longest text 2.2 MB, and the most tables inside each other 10.
- If an addon saves an infinite number, the game writes something it can't read back, and the addon loses the whole
  file. That's from another addon's notes, and we haven't tried it.

## ForeverTrading

[Source](https://github.com/thewoolfi/ForeverTrading), Apache-2.0. Read at version 1.1.2027.1
(`4f85309`) and checked against a real file, the last time on 2026-12-30.

- The table is `ForeverTradingDB`. `realms["<market>"]` holds `days`, `today`, `snaps` and `books`, each keyed by
  item ID. `names["<language>"][<id>]` holds item names. The app takes the English one
  if it's there, and only names of up to 100 Latin or Cyrillic letters, because its fonts have no others.
- `watch[<id>]` is an item on the player's watchlist. `added` is the Unix time when they picked it. The addon's own
  alerts for it, `above`, `below`, `belowQty` and `state`, can be there too.
- **Skip negative item keys.** They're versions of one piece of gear.
- Each value is a string. Records are separated by `;`, fields by `,`, and numbers are base 36. A field can be
  empty.

| Table | Fields | Notes |
|---|---|---|
| `days` | day, open, high, low, close, quantity, auctions | One record a day, for finished days. Ends with `;` |
| `today` | The same, then a time | One record, with no `;` at the end. It's the newest day seen, which can be days ago |
| `snaps` | time, price, quantity, auctions, sellers | The last field can be missing |
| `books`, first record | time, auctions, quantity, sellers, source | **Source is a word**, such as `full`. Don't read it as a number |
| `books`, other records | price, quantity, auctions | Up to 30 price levels, cheapest first |

- Times are minutes since 2024-01-01 00:00 UTC (1704067200). Days are counted as under
  [Days and times](#days-and-times).
- `days` and `today` have the most that were listed at once that day. `snaps` has how many were listed at that moment.
- `scans` lists up to 300 scans, with plain Unix times in `t`. One with `history` stands for a past day from another
  player, and its time is made up.
- `meta.lastFull` is when the last complete scan was. Every price it found has that same time, in whole minutes. **An
  item last seen before that minute isn't for sale now.** An item with only `days` can be from any time of its last day,
  so the addon goes by the end of that day. A scan that finds under half as many items as usual doesn't count: its
  prices are saved, but it isn't in `scans`, and `lastFull` stays as it was. Read nothing else in `meta`, because it
  also holds a character's name.
- A record in `books` with no price levels means that nobody was selling the item when the player looked.
- The price isn't always the lowest listing. The addon passes over a few very cheap lots, but `books` still has them.
- `doubts[<id>]` marks an item whose new price looks too low to believe. It holds the Unix time when the addon first saw
  one so low. **The low price itself isn't saved.** Meanwhile, `today` has the new scan's time with the last price that
  the addon believed, and `snaps` gets nothing. The doubt ends when a scan an hour or more later still shows a low
  price, when the player opens the item, or when a complete scan doesn't find it. If the day ends first, that last
  price is saved as the day's close.
- Daily records can include prices from Auctionator, from TradeSkillMaster, and from guild or group members who
  share their scans. They don't say which. After a day from another player, an item can have `days` and no `today`.
- Each game account has its own file. If someone scans the same market on two, both have prices for the same days.
- `snaps` and `books` cover only some items: ones the player watches, owns, has opened, or uses in recipes. A setting
  keeps `snaps` for every item. It has up to 240 records for an item, and one for every 10 minutes of the clock at most.
  A later look in those 10 minutes replaces the one before.
- It keeps 90 days, and 45 days of `snaps`, unless the player changes that. The settings go from 30 to 180 days, and
  from 14 to 90 for `snaps`.
- When an item isn't one that `snaps` covers any more, it gets no new ones, and the old ones stay until they're too old
  to keep. `days` and `today` go on.
- `version` counts changes to the addon's settings, not to this format.
- Never read `chars`, `inv`, `owned`, `recipes`, `journal`, `peers` or `sales`. They hold names and belongings.

## Auctionator

All rights reserved, so learn the format and copy nothing. Read at version 346 (November 2026) in a public copy,
because its own repository isn't public. Version 361 is out now. **Not yet checked against a real file.**

- The table is `AUCTIONATOR_PRICE_DATABASE`. `__dbversion` is 8. Every other key is a market.
- **The whole market is one CBOR string**: `version` (2), then one entry per item key.
- Each item holds `m` (last lowest price), `h` (the day's highest lowest price), `l` (the day's lowest, only when it
  differs from `h`) and `a` (the most units seen that day). `h`, `l` and `a` are keyed by day number, as text.
- A plain item's key is its ID as text. Skip keys that start with `g:`, `gr:` or `p:`, which are gear and pets.
- Older files have a table per market, with one CBOR string or one plain table per item. An item can also be a table
  with `pending`, `old`, `buyoutPrice` and `available`.
- It keeps 21 days unless the player changes that.

## Goonberg Terminal

[Source](https://github.com/gusnino123/goonberg), GPL-2.0, so learn the format and copy nothing. Read at version
0.70.1 (`28dd45a`). **Not yet checked against a real file.**

- The table is `GoonbergTerminalDB`. `realms["<market>"].items[<id>]` holds one item.
- `hs` is its history: numbers joined by commas, four for each point.
  1. Time in Unix seconds. After the first point, it's the gap from the one before.
  2. Market price in copper. 0 means none were listed.
  3. Quantity listed.
  4. Estimated sales since the last scan. -1 marks a daily price from somewhere else.
- Those numbers are base 36, with `-` for negatives. One that starts with `!` is written out in decimal instead.
- **Its market price is the average of the cheapest 15% of units**, not the lowest price. `min` is the lowest, for the
  newest scan only. `d` holds price levels as price and quantity pairs. `n` is the item's name.
- Points can come from the player, their guild or Auctionator. Only `shared` and `src`, for the newest one, say which.
- Never read `gold`, `ledger`, `partner`, `syncPeers`, `lastShared`, `rulesets`, `looter` or `recipes`. They hold names
  and belongings.

## Built-in items

Names for the items the dashboard starts with. All 30 match the names ForeverTrading saved for those IDs.

Match items by ID, never by name. The same name can have more than one ID, and Forever's can differ from other
versions of the game: Heavy Thorium Bar is 251291.

| Kind | Items |
|---|---|
| Metals and stone | 12360 Arcanite Bar, 12363 Arcane Crystal, 251291 Heavy Thorium Bar, 11371 Dark Iron Bar |
| Herbs | 13468 Black Lotus, 13463 Dreamfoil, 8846 Gromsblood, 248821 Demonsage, 248823 Marefoil |
| Cloth and leather | 14342 Mooncloth, 14047 Runecloth, 15407 Cured Rugged Hide, 15409 Refined Deeprock Salt |
| Enchanting | 20725 Nexus Crystal, 14344 Large Brilliant Shard, 16203 Greater Eternal Essence, 16204 Illusion Dust |
| Flasks and potions | 13510 Flask of the Titans, 13511 Flask of Distilled Wisdom, 13512 Flask of Supreme Power, 274274 Flask of Natural Aggression, 274275 Flask of Natural Precision, 13444 Major Mana Potion, 13446 Major Healing Potion |
| Other | 274030 Malleable Essence of Nature, 12811 Righteous Orb, 20520 Dark Rune, 12820 Winterfall Firewater, 252487 Mystic Rugged Armor Kit, 14155 Mooncloth Bag |
