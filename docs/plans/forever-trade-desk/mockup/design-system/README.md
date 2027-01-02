Forever Trade Desk is a small desktop window that shows what the auction house in World of Warcraft: Forever is
doing. It looks quiet, dark and close to the game's own panels: thin grey borders, small corners, one loud colour.

## Numbers, thresholds and flags

- Show the market as numbers, charts and flags. Never write a sentence about it: no summary, no reason, no advice.
- A flag means that one number passed its threshold. Keep the number and the threshold beside the flag or one hover
  away, so anyone can check it.
- Buy, Sell, Falling, Rising and Many listed have a threshold in Settings, where it can be changed or turned off. The
  other flags are always on.
- Turning a flag off also takes away what marks where it starts: in the gauges, on the chart, in the price levels and
  under the list of signals. Hover details then say "Off" in place of the threshold.
- Go by the rounded number on screen, so a flag never disagrees with the number beside it.
- A list shows an item's first flag, in the order below. The item's own page shows them all.
- When there's too little to judge by, that's a flag too: "Doubted" or "1 of 7 days". Buy and Sell stay off meanwhile.

| Flag | Shows when, to start with |
|---|---|
| Buy | The price is 20% or more below fair, and the item isn't Falling |
| Sell | The price is 20% or more above fair |
| None listed | Nobody is selling it |
| Falling, Rising | The fair price moved 20% or more in 7 days |
| Many listed | 3 times the usual number are for sale, or more |
| Doubted | The addon set its newest price aside, and nothing newer has come in |
| 1 of 7 days | There are fewer than 7 days of prices |

## Words

- Use words for names, labels and buttons. The label comes first, then the value: "Fair price 7g 05s".
- Write a sentence only when there's something to do or to choose: a step, a notice, a setting, or a fact on the
  Privacy page. Keep it short and plain, in sentence case. Say what happened, what still works, and what to do next.
- State the default: "Off by default."
- Don't sell, cheer or score. No exclamation marks.

| Write | Not |
|---|---|
| Middle of all 24 −7% | Prices are 7% below normal, and still falling. |
| Buy at 5g 67s or less | It's cheap now. A good time to buy. |
| Listed 2,905, usually about 3,600 | Fewer are for sale than usual. |
| Undermine didn't accept this key. Copy it again. | Error 401 |
| ForeverTrading at 13:56, 12 minutes ago | Your latest scan |

Use one word for one thing:

- **Price** is what an item costs now. When nobody is selling it, **Last** is what it cost when someone was.
- **Fair price** is the middle one of the last 3 daily prices, not counting today.
- **Normal** is the middle price over the last 30 days.
- **Compared to fair** is how far the price is from the fair price.
- **Buy at** and **Sell at** are the prices where those two flags start.
- **Listed** is how many are for sale. When nobody knows, its hover details say "No count", never 0.
- **Middle of all 24** is the item in the middle of the 24 on the dashboard. Half are above it and half are below.
- **Watch** is what the star does, and the **watchlist** is what it makes.

Call each source by its name. Never say "your scans": an addon's prices can include other players'. Undermine is the
history, and an addon has the price right now. Where both are named, Undermine comes first. When an addon has no price
for an item, the Sources table on its page says when it last scanned instead. The table also says what each one is used
for: "Price now", "Past days" or "Both", or "All prices" when no other source has any. While nobody is selling an item,
there's no price now.

Leaving a source out only stops the app from reading it. The prices it brought stay, and the status line says that it's
left out.

Three times are easy to mix up. A price was *scanned* in the game, its file was *read* by the app, and Undermine was
*checked*. Give a price the time it was scanned, never the time its file was read.

Write money as `35g 00s`, `155g` or `87s 40c`: gold and silver, gold alone from 100g, silver and copper under 1g.
Leave 2px more than a normal space inside a price, and never split one over two lines. Use a true minus sign, a comma
for thousands, one decimal for a multiple (`3.2×`), and local dates and times.

## Colour

- Stack three grounds, darkest on top: `page`, then `panel`, then `tooltip`. Separate them with borders, never
  with shadows.
- Keep `coral` rare. It's the mark, and at most one main button, and only on a screen that shows no prices.
- Fill only two flags: Buy with `price-below` and Sell with `price-above`. Every other flag is an outline, so the two
  that suggest a step stand out.
- Use `gold` for section headings. Use `gold-value` for the price now and for whatever is chosen. Any other price is
  `text-soft`.
- Anywhere else, use `price-below` and `price-above` only on a number with a sign or a word, or on a mark with a label.
  At 5% or less from fair or normal, use `text-soft`. Go by the rounded number on screen.
- Never use red and green for prices.
- Use `blue` for a link only inside a sentence or alone at the end of a panel, and always underline it. In a table or
  next to a price, an item's name is `text-strong`, so blue there always means "below".
- Use the `remove` colours only on a button that removes or deletes something.

## Type

- Set the frame in Inter: the title, the tabs, the search box, the market button and the status line.
- Set everything inside a panel in Alegreya Sans.
- Line up digits. Both fonts have lining, equal-width digits that are switched off at first. In the app, use font
  files that have them on. In a mockup, set `font-variant-numeric: lining-nums tabular-nums`.
- Align numbers right, under a head that's aligned right too.
- Go no smaller than `status`, 12px.
- A table's head is `small` at 500. The name of a group of rows, such as Watchlist, is `small` at 700 in
  `text-soft`.

## Shape and space

- Give a panel a `panel` fill, a 2px `panel-border` and `radius-panel` corners.
- Make every control at least `control-height` tall, with `radius-control` corners. No corner is ever over 8px.
- Run rows and lines the full width of their panel. Never put a panel inside a panel.
- Keep a table's head in sight while its rows scroll, and give every column one head: the same table, never two.
- Scroll bars float. They take no room, and show only while the pointer is over a list that goes on.
- Design for a 1280 × 900 window. The smallest is 960 × 640. There the item's page, Settings and Privacy scroll as one
  page under the top bar. On the dashboard, only its lists scroll.
- Everything can be made larger, a tenth at a time, until the window shows only as much as the smallest one does.

## Pointer and keyboard

- Give every number and every flag hover details: the facts behind it, where it's from and how old it is. Each fact is a
  label and a value. They open under what they explain, or above it when there's no room, and never cover it.
- A click anywhere on an item's row opens the item. A right-click has the rest.
- Everything works without a mouse. Tab goes through the controls in reading order, with a ring in `focus`. On an item's
  name, the hover details give the whole row at once.
- When a row moves, the keyboard moves with it, and it stays in sight. When a row leaves, the keyboard goes on to "Undo",
  and back again. In Settings, it goes on to the next row.
- The keyboard is never nowhere. When what it's on goes away or turns off, and nothing takes its place, it goes on at the
  tab of the open page.
- Ctrl+F picks out what's in the search, so typing replaces it. Esc empties the search, and the keyboard goes back to where
  it was. Tab, or a click anywhere else, closes its menu and keeps what was typed.
- A double click presses one thing. When its first click opens something else in the same place, the second one does
  nothing there. Holding Enter, Space or Esc is one press too, and never presses what takes that control's place.
- Say a shortcut in the hover details of the control it stands for.

| Key | Does |
|---|---|
| Ctrl+F, or Cmd+F on a Mac | Finds an item |
| Esc | Closes a menu or the search, takes back a question, or goes back: from an item to where it was opened, and from there to the dashboard |
| 1, 2 and 3 | Show 7, 30 and 90 days |
| Left and right | Move along a chart, a day at a time |
| Up, down and Enter | Pick from a menu |
| Shift+F10, or the Menu key | Opens the menu of an item's row |
| Ctrl with +, − or 0, or Cmd on a Mac | Makes everything larger, smaller, or as it was |

## When something goes wrong

- Show a notice only when there's something the user can do. All other news goes in the status line, and the prices stay
  on screen.
- Answer a press right under what was pressed, with a message. When that's out of sight, scroll just far enough.
- Give the real reason when the app knows it: "It's damaged.", not "It may be damaged."
- When something can't be reached, try again without being asked, after 1, 5 and then every 15 minutes, and say when.
- When Undermine refuses the key, don't try again. Send nothing more until the user adds a key or starts the app again.
- Keep what the user typed.
- Before deleting, ask once in the same place, with the whole question in sight. Put the safe button where the first one
  was, so a double click can't delete anything.
- Delete everything or nothing. A copy that the user saved is theirs, and it's never deleted.
- After deleting, bring nothing back until the user says so.

## Charts

- Draw against normal, not from zero. Name the lines at their right ends, so there's little need for a legend.
- One thick line in `text-strong` says the thing. The others are thin, in `outline`, or in `text-muted` when they have
  a name.
- Fill between the thick line and normal with `price-below` or `price-above` at `wash`.
- Keep the market chart's scale fixed at 30% above and below. A line that goes further gets an arrow where it leaves,
  and dashes along the edge to its name and number.
- With less history than the view, show the days there are and say when they start: before the lines, or over them at the
  left if there's no room.
- With one day, draw no line. Show how many days there are as a bar, with a mark for the day each thing starts.
- With 2 to 6 days, draw those days, and show under them how many are in the normal price.
- On a day without a price, a line goes on at the last one, and the hover details call it "Last price".
- Days are UTC days, shown with local dates, so two of them can have the same date. Write it only once under the chart.
  In the hover details, the first one says when it ended: "Today, until 16:00".
- Names beside a chart move apart until none covers another. They never go more than 5px above the chart, where the
  figures are.
- On an item's chart, the price is one line, whichever source each day is from. The hover details name the source.
- The line ends in a dot, in `gold-value`, at the price now. Once nobody is selling the item, it ends in a ring at the
  last price. When that's from before the view, draw no lines, and say when it's from: "Last price on 12 October".
- On an item's chart, draw thin lines where Buy and Sell start, named at their right ends, with a `field` fill between
  them. The price is outside that band when it's far enough from fair for a flag.
- Under the pointer, show the day's numbers in hover details. The nearest line turns `gold-value` and gets its name. So
  does the line of the table row under the pointer.
- The left and right arrow keys move along the days, for anyone who doesn't use a mouse.

## Icons and the mark

- Draw icons as 1.4px to 1.5px outlines on a 16px grid, in `text-muted` or the colour of the words beside them.
- Start every notice and message with a sign: a cross when the app can't go on, a gold triangle when something's wrong,
  a gold question mark for a question, a gold tick when something worked, and a grey "i" for the rest.
- Put an icon next to words. The star is the only one that stands alone, and it has a name for screen readers.
- The mark is a pair of scales with one pan above and one below, because the app weighs prices against fair. Show it
  in `coral`, 14px or larger, and never redraw it with more detail.

## Only what the app can draw

- Use flat fills, lines, dashes, circles, plain polygons and text. No gradients, glow, blur, shadows or textures.
- Don't animate. The window redraws only when something changes. No spinners: say what's happening in words, and move a
  progress bar only when there's news.

## Keep this true

- This system and the canvas called Forever Trade Desk design change together. Change a colour, a size, a part or a
  rule here first, then on every board that uses it.
- Whoever changes the app changes both, in the same piece of work, and nobody has to ask. The steps are in the
  repo's `CONTRIBUTING.md`, under Design.
- Read the live version before you change it. The owner can edit both, and those edits stay.
