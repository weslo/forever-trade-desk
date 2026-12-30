Forever Trade Desk is a small desktop window that shows what the auction house in World of Warcraft: Forever is
doing. It looks quiet, dark and close to the game's own panels: thin grey borders, small corners, one loud colour.

## Words

- Write short, plain sentences in sentence case. Say what happened, what still works, and what to do next.
- State the default: "Off by default."
- Don't sell, cheer or score. No exclamation marks.
- Never push anyone to buy. Say what the price is doing, and why.

| Write | Not |
|---|---|
| Prices are 7% below normal, and still falling. | Great time to buy! |
| It has doubled in a week. A bad time to buy. | Price alert: 96/100 |
| Undermine didn't accept this key. Copy it again. | Error 401 |
| ForeverTrading, scanned at 13:56 today, 12 minutes ago | Your latest scan |

Use one word for one thing:

- **Price** is what an item costs now. **None listed** means nobody is selling it.
- **Fair price** is the middle price over the last 4 days.
- **Normal** is the middle price over the last 30 days.
- **Compared to fair** is how far the price is from the fair price.
- **Listed** is how many are for sale.
- **Middle of all 24** is the item in the middle of the 24 on the dashboard. Half are above it and half are below.
- **Watch** is what the star does, and the **watchlist** is what it makes.

Call each source by its name. Never say "your scans": an addon's prices can include other players'.

Three times are easy to mix up. A price was *scanned* in the game, its file was *read* by the app, and Undermine was
*checked*. Give a price the time it was scanned, never the time its file was read.

Write money as `35g 00s`, `155g` or `87s 40c`: gold and silver, gold alone from 100g, silver and copper under 1g.
Leave 2px more than a normal space inside a price, and never split one over two lines. Use a true minus sign, a comma
for thousands, and local dates and times.

## Colour

- Stack three grounds, darkest on top: `page`, then `panel`, then `tooltip`. Separate them with borders, never
  with shadows.
- Keep `coral` rare. It's the mark, and at most one main button, and only on a screen that shows no prices.
- Use `gold` for section headings. Use `gold-value` for the price now and for whatever is chosen. Any other price is
  `text-soft`.
- Use `price-below` and `price-above` only on a number with a sign or a word, or on a chart mark with a label.
  At 5% or less from fair or normal, use `text-soft`. Go by the rounded number on screen.
- Never use red and green for prices.
- Use `blue` for a link only inside a sentence, and always underline it. In a table or next to a price, an item's
  name is `text-strong`, so blue there always means "below".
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

## Pointer and keyboard

- Give every number hover details: what it means, where it's from and how old it is. They open under what they explain,
  or above it when there's no room, and never cover it.
- A click anywhere on an item's row opens the item. A right-click has the rest.
- Everything works without a mouse. Tab goes through the controls in reading order, with a ring in `focus`. On an item's
  name, the hover details give the whole row at once.
- Say a shortcut in the hover details of the control it stands for.

| Key | Does |
|---|---|
| Ctrl+F, or Cmd+F on a Mac | Finds an item |
| Esc | Closes a menu, or goes back to the dashboard |
| 1, 2 and 3 | Show 7, 30 and 90 days |
| Left and right | Move along a chart, a day at a time |
| Up, down and Enter | Pick from a menu |

## When something goes wrong

- Show a notice only when there's something the user can do. All other news goes in the status line, and the prices stay
  on screen.
- Answer a press right under what was pressed, with a message.
- Try again without being asked, after 1, 5 and then every 15 minutes, and say when.
- Keep what the user typed.
- Before deleting, ask once in the same place. Put the safe button where the first one was, so a double click can't
  delete anything.
- After deleting, bring nothing back until the user says so.

## Charts

- Draw against normal, not from zero. Name the lines at their right ends, so there's little need for a legend.
- One thick line in `text-strong` says the thing. The others are thin, in `outline`, or in `text-muted` when they have
  a name.
- Fill between the thick line and normal with `price-below` or `price-above` at `wash`.
- Keep the market chart's scale fixed at 30% above and below. A line that goes further gets an arrow where it leaves,
  and dashes along the edge to its name and number.
- With less history than the view, show the days there are and say when they start.
- With one day, draw no line. Say that charts start with the second day.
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
