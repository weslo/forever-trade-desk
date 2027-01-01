The price now is always gold, and always in gold and silver.

- Write `35g 00s`, `155g` from 100g up, and `87s 40c` under 1g. Copper only shows under 1g.
- Use `gold-value` at 700 for the price now. Use `text-soft` at 400 for any other price, such as the fair price.
- When nobody is selling, write "Last" and the last price in `text-muted` at 400, and give the item the None listed flag. Leave out what only a price now can give. Sorted by price, these rows always come last.
- When the addon sets its newest price aside, show the last price there is, from any source, and give the item the Doubted flag until a newer one comes in. Its hover details say since when, also on days without flags.
