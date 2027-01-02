# The design

How Forever Trade Desk looks, what it does on screen and what it says. The owner approved it on 1 January 2027.

![The dashboard. A row of numbers says that the middle of 24 key commodities is 7% below normal, over a chart of all of them. Beside it is a list of signals, such as Buy, Sell and Falling, each with its number. Under both is a table of prices, with the watchlist first.](pictures/Main.png)

Every price, amount, date and folder here is made up, and version 1.2 is only an example. Three things are real: the
item names, the 200 MB limit for a file, and 7 November, the first day Undermine has.

Buy, Sell and the Trades page come in Phase 5. Until then, the app leaves out those two flags and everything that marks
where they start ([DEC-039](../REQUIREMENTS.md#signals-instead-of-sentences)).

## What's saved here

| Folder | Holds | Saved from |
|---|---|---|
| [`canvas`](canvas) | Every screen and state, each on its own board | The [design canvas](https://claude.ai/artifact/CYWGu1rkJ24XcyXciMduGt), version `1798861488-9cb8` |
| [`design-system`](design-system/README.md) | The colours, type, parts and words they share | The [design system](https://claude.ai/artifact/WVbQiL6fFXuVNRit7EoPJB), version `1798839449-6dd8` |
| [`pictures`](pictures) | What each board looks like | |

The live versions are private claude.ai artifacts that only the owner can open. These files are exact copies, and they
don't run on their own. Two are left out: the design system's index, which says nothing about the design, and the
canvas's own copy of `tokens.json`.

[Design](../../../../CONTRIBUTING.md#design) in the contributing guide says how to change all this, and when to save
it here again.

## The boards

The app opens at 1280 × 900. Its smallest window is 960 × 640.

| Board | Shows | Source |
|---|---|---|
| [Dashboard](pictures/Main.png) | How far 24 key commodities are from normal, every item with a signal, and the table of prices | [Main](canvas/Main.dc.html) |
| [Dashboard, smallest window](pictures/Small.png) | The same, while Undermine can't be reached | [Small](canvas/Small.dc.html) |
| [Every signal](pictures/Signals.png) | Each flag with its number and its threshold, and how it looks on an item's page | [Signals](canvas/Signals.dc.html) |
| [Item](pictures/Item.png) | One item's price, how close it is to each threshold, its daily chart, sources and price levels | [Item](canvas/Item.dc.html) |
| [Item, smallest window](pictures/ItemSmall.png) | The same | [ItemSmall](canvas/ItemSmall.dc.html) |
| [An item with something missing](pictures/ItemStates.png) | Nobody is selling it, its addon doubts the price, nothing was scanned today, it has no name yet, or it's the first day | [ItemStates](canvas/ItemStates.dc.html) |
| [The first scan](pictures/FirstScan.png) | The dashboard before there's anything to compare with | [FirstScan](canvas/FirstScan.dc.html) |
| [Game found, no prices](pictures/NoPrices.png) | The two ways to get prices: an Undermine key, or an addon | [NoPrices](canvas/NoPrices.dc.html) |
| [Game not found](pictures/NoGame.png) | Choosing its folder, or using a key instead | [NoGame](canvas/NoGame.dc.html) |
| [A key and no addon](pictures/Market.png) | Choosing a market, and clearing the copied key | [Market](canvas/Market.dc.html) |
| [Hover details and menus](pictures/Details.png) | The facts behind each kind of number, the search, the market menu and the right-click menu | [Details](canvas/Details.dc.html) |
| [Settings](pictures/Settings.png), and [with Trades on](pictures/SettingsTrades.png) | The watchlist, hidden items, sources, the threshold for each flag, the Undermine key, and the limits for trades | [Settings](canvas/Settings.dc.html) |
| [Settings, smallest window](pictures/SettingsSmall.png) | The same | [SettingsSmall](canvas/SettingsSmall.dc.html) |
| [Settings in this version](pictures/SettingsNow.png) | What the app has until Undermine, Buy, Sell and Trades come in | [SettingsNow](canvas/SettingsNow.dc.html) |
| [Privacy](pictures/Privacy.png), and [before deleting](pictures/PrivacyDelete.png) | What the app can contact, what it keeps and for how long, exporting, and deleting everything | [Privacy](canvas/Privacy.dc.html) |
| [Privacy, smallest window](pictures/PrivacySmall.png) | The same | [PrivacySmall](canvas/PrivacySmall.dc.html) |
| [Privacy in this version](pictures/PrivacyNow.png) | What the app has until Undermine comes in | [PrivacyNow](canvas/PrivacyNow.dc.html) |
| [When something goes wrong](pictures/Notices.png) | Each notice, each answer to a press, and the news in the line at the bottom | [Notices](canvas/Notices.dc.html) |
| [Little or nothing to show](pictures/Empty.png) | A quiet market, the first days, an addon that's left out, a search that finds nothing, Settings without the game, and what's left after deleting everything | [Empty](canvas/Empty.dc.html) |
