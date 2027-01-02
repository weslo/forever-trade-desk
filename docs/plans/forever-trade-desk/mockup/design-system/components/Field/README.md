A field takes one line of text, a number or a key.

- Give every field a label above it. In a row of settings, the start of the row is the label. The two search boxes have a placeholder instead, and it says what to type: "Find an item by name or ID".
- Put an amount the user can set in `gold-value`. A one-letter unit goes in `text-muted` inside the right edge. A longer one goes after the field.
- A number counts while it’s typed. A letter that can’t be part of it does nothing. In an empty field, the number the app started with counts, and the field shows it in `text-muted`.
- A key is always hidden while it’s typed or pasted, and is never shown again.
- Say what’s wrong right under the field, with a message. Keep what was typed.
- Show what a search finds while it’s typed, in a menu under the field. The first match is already picked, so Enter takes it.
