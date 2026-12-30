A flag says which threshold a number has passed, in one to three words.

- Fill Buy with `price-below` and Sell with `price-above`, at 700. Give every other flag an `outline` edge and no fill, at 500.
- Never show a flag without its number. It’s in the same row, or in the hover details, with the threshold.
- In a list, show the first that fits, in this order: Buy, Sell, None listed, Falling, Rising, Many listed. On the item’s own page, show them all beside its name.
- “Doubted” and “1 of 7 days” take the place of Buy and Sell while there’s too little to judge by.
- Don’t add a flag without a number behind it, a threshold, and its own line in Settings.
- It’s `flag-height` tall, with 7px on each side. It can’t be pressed.
