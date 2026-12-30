A gauge shows how close a number is to its thresholds.

- The track is `line`, 8px tall. Each zone starts at its threshold and runs to the end. Its name and threshold are under it.
- A zone is dim while its flag is off: `price-below-dim`, `price-above-dim`, or `control-border` for the grey ones. When the flag is on, it’s `price-below`, `price-above` or `text-soft`, and its label is `text-strong` at 700.
- The mark is 3px wide in `text-strong`. A number past the end stays at the edge. The thin line in `text-muted` is the middle: fair, no change, or the usual number.
- For Buy and Sell, give the threshold as a price, because that’s what someone looks for in the game.
- With no number yet, draw the zones without a mark, and an en dash for the number.
- An item’s page has three in a row, in one panel: compared to fair, the fair price over 7 days, and listed against usual.
