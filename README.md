# Forever Trade Desk

A small desktop app for **World of Warcraft: Forever** that shows what the auction house is doing:
what things cost, what they usually cost, and what stands out today. Its history comes from
[Undermine Exchange](https://undermine.exchange), with your own free key. The price right now comes from
what your auction addons already save. Either one works alone, and everything stays on your computer.

**Status:** the [design](docs/plans/forever-trade-desk/mockup/README.md) is done, and the app is being built. So far it
shows the dashboard and a page for each item, with ForeverTrading's prices. A search finds any item by name or ID. In
Settings, you change your watchlist and when a flag shows. Undermine comes next.

## What it will do

- Open straight to a dashboard of the goods people trade most, with a chart, a price and a fair price
  for each.
- Pick up new prices by itself after you `/reload` or log out.
- With a key, keep its history up to date by itself, whenever it's open.
- Flag what stands out, such as a falling price or an item nobody is selling. Each flag shows the number
  behind it, and you can change its threshold or turn it off.
- Flag what to buy and sell too, once that has been tested over past prices.
- Keep your watchlist, starting with the one you have in ForeverTrading. If you turn it on, it will also say how
  many to buy and sell within your limits, and log your trades.
- Be as large as you need. Ctrl with + or − changes the size of everything, and Ctrl with 0 resets it. On a Mac, use
  Cmd.

There's no AI in the app. Every number comes from a fixed rule, so the same prices always give the
same answer.

It's for Windows first. A macOS version will build from the same code.

## Build it

There's no download yet. To build the app yourself:

1. Install [Rust](https://rust-lang.org/tools/install/).
2. Install your system's own build tools:
   - **Windows:** Microsoft's [C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/), with
     the C++ compiler and a Windows SDK. Rust's installer offers to get them for you.
   - **macOS:** Apple's command line tools, with `xcode-select --install`.
3. Get a copy of this repo, and run this in its folder:

   ```
   cargo run --release
   ```

The first time takes a few minutes.

## Addons it will read

In this order:

1. [ForeverTrading](https://github.com/thewoolfi/ForeverTrading)
2. [Auctionator](https://www.curseforge.com/wow/addons/auctionator)
3. [Goonberg Terminal](https://github.com/gusnino123/goonberg)

It finds the game by itself, in Battle.net's list of what's installed, the Windows registry or the usual folders. If
it can't, it asks you for the folder. Then it only reads the files that these addons save. It never changes anything
in the game's folder, and it never touches the running game.

## Privacy

- Nothing is uploaded. There are no accounts, servers, ads or usage tracking.
- Your prices, lists and settings are in one file on your computer. It's in `%LOCALAPPDATA%\Forever Trade Desk` on
  Windows, and in `~/Library/Application Support/Forever Trade Desk` on a Mac. On the app's Privacy page, you can save
  a copy, or delete it all.
- If you add an Undermine key, it's kept by Windows Credential Manager or macOS Keychain. It's sent to
  one place: Undermine, with each request, because Undermine issued it and checks it.
- Every request the app sends says which app it's from: its name, its version and a link to this page.
- The app takes prices from your addon files, not people. It skips character, seller and guild names.
- It can check GitHub for a new version, but only if you turn that on.

## Undermine Exchange

If you add a key, [Undermine's terms](https://undermine.exchange/terms.html) apply to you. Among other
things, they allow personal, non-commercial use and one key per person. Undermine can turn a key off at any
time. The app then goes on with the prices your addons save.

Undermine Exchange and Blizzard Entertainment didn't make this app and don't endorse it. Do you run Undermine
Exchange, and is something about this app a problem for you? Please
[open an Issue](https://github.com/weslo/forever-trade-desk/issues).

## More

- [Requirements](docs/plans/forever-trade-desk/REQUIREMENTS.md): what it will do, in detail
- [Implementation matrix](docs/plans/forever-trade-desk/IMPLEMENTATION-MATRIX.md): the build order and how far it's got
- [CONTRIBUTING.md](CONTRIBUTING.md): how to change the code, and the security and privacy rules in full
- [AGENTS.md](AGENTS.md): guidance for coding agents

## License

[MIT](LICENSE). The two fonts are other people's work, under
[the SIL Open Font License](assets/fonts/README.md).
