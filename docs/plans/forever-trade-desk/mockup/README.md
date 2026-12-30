# The design

How Forever Trade Desk looks, what it does on screen and what it says. The owner approved it on 29 December 2026.

![The dashboard. It says prices are 7% below normal and still falling. Under that are a chart of 24 key commodities, what stands out, and a table of prices with the watchlist first.](pictures/Main.png)

Every price, amount, date and folder here is made up. The item names are real. A few other numbers are only examples
too, such as the 200 MB limit for a file, and version 1.2.

## What's saved here

| Folder | Holds | Saved from |
|---|---|---|
| [`canvas`](canvas) | Every screen and state, each on its own board | The [design canvas](https://claude.ai/artifact/CYWGu1rkJ24XcyXciMduGt), version `1798580558-ba6c` |
| [`design-system`](design-system/README.md) | The colours, type, parts and words they share | The [design system](https://claude.ai/artifact/WVbQiL6fFXuVNRit7EoPJB), version `1798580373-b684` |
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
| [Dashboard](pictures/Main.png) | The market in one sentence, 24 key commodities compared to normal, what stands out, and the table of prices | [Main](canvas/Main.dc.html) |
| [Dashboard, smallest window](pictures/Small.png) | The same, while Undermine can't be reached | [Small](canvas/Small.dc.html) |
| [Item](pictures/Item.png) | One item's price, daily chart, sources and price levels, with a warning that it's still falling | [Item](canvas/Item.dc.html) |
| [Item, smallest window](pictures/ItemSmall.png) | The same | [ItemSmall](canvas/ItemSmall.dc.html) |
| [An item with something missing](pictures/ItemStates.png) | Nobody is selling it, its addon doubts the price, only Undermine has it, it has no name yet, or it's the first day | [ItemStates](canvas/ItemStates.dc.html) |
| [The first scan](pictures/FirstScan.png) | The dashboard before there's anything to compare with | [FirstScan](canvas/FirstScan.dc.html) |
| [Game found, no prices](pictures/NoPrices.png) | The two ways to get prices: an addon, or an Undermine key | [NoPrices](canvas/NoPrices.dc.html) |
| [Game not found](pictures/NoGame.png) | Choosing its folder, or using a key instead | [NoGame](canvas/NoGame.dc.html) |
| [A key and no addon](pictures/Market.png) | Choosing a market, and clearing the copied key | [Market](canvas/Market.dc.html) |
| [Hover details and menus](pictures/Details.png) | What each kind of number says, the search, the market menu and the right-click menu | [Details](canvas/Details.dc.html) |
| [Settings](pictures/Settings.png), and [with Trades on](pictures/SettingsTrades.png) | The watchlist, hidden items, sources, the Undermine key, and the limits for trade ideas | [Settings](canvas/Settings.dc.html) |
| [Settings, smallest window](pictures/SettingsSmall.png) | The same | [SettingsSmall](canvas/SettingsSmall.dc.html) |
| [Privacy](pictures/Privacy.png), and [before deleting](pictures/PrivacyDelete.png) | What the app can contact, what it keeps and for how long, exporting, and deleting everything | [Privacy](canvas/Privacy.dc.html) |
| [Privacy, smallest window](pictures/PrivacySmall.png) | The same | [PrivacySmall](canvas/PrivacySmall.dc.html) |
| [When something goes wrong](pictures/Notices.png) | Each notice, each answer to a press, and the news in the line at the bottom | [Notices](canvas/Notices.dc.html) |
| [Little or nothing to show](pictures/Empty.png) | A quiet market, the first days, a search that finds nothing, and what's left after deleting everything | [Empty](canvas/Empty.dc.html) |
