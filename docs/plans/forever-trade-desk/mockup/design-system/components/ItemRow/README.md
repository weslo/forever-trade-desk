An item row puts everything about one item’s price on one line.

- Order the columns by what people ask: whether it has a flag, what it costs, what it should cost, how far apart those are, how it got there, how many there are.
- Only the flag, the price and how far it is from fair have colour. Everything else is `text-soft`.
- Watched items come first, under their own group name. Both groups share one table and one head, and the head stays in sight.
- A click anywhere on the row opens the item. The star in front adds it to the watchlist. A right-click has the rest.
- A row under the pointer gets a `field` fill, and its line in the market chart turns `gold-value`.
- Leave a cell blank when there’s no number for it, such as a change since a time without prices. Its hover details say why.
- When an item leaves the table, a line with "Undo" takes its place. That’s after hiding it, and after taking the star off one that was only there because of it.
- When none of the busiest items has a price yet, their group says how to get some: “Open the auction house in the game and let it scan. Then type /reload, or log out.”
- Clicking a column’s head sorts by it, and its name and arrow turn `gold-value`. Clicking twice more goes back to the busiest first. Sorted by signal, items without a flag come last.
- Rows are `row-height` tall, with a `row-line` between them.
