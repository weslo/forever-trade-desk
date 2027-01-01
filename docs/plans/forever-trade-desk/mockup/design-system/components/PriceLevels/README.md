Price levels list how many are for sale at each price, cheapest first.

- Only today’s price is `gold-value`. Offers below it are `text-muted`: there are too few of them to be the price, and their hover details say so.
- Where Buy starts, the fair price, and where Sell starts are dashed lines across the table, in `price-below`, `text-muted` and `price-above`. Each sits between the levels it falls between.
- "Up to here" adds up everything listed at that price or less. What buying all of it would cost is in the hover details.
- Mark the price only when the levels are from the same look as the price now. Older ones keep `text-soft`, and the panel says when they’re from.
- When more are listed than the source has levels for, a last row in `text-muted` has the rest, without a bar: "Higher".
- Once a newer look finds nobody selling the item, its levels are gone, and the panel says "None listed".
- The bars are `outline`, 8px tall. The longest is the level with the most.
- Rows are `row-height-dense` tall, because nothing in them can be pressed.
