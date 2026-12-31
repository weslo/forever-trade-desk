# Fonts

| File | Original | License |
|---|---|---|
| `Inter.ttf`, with every weight in it | `Inter[opsz,wght].ttf` from [Google Fonts](https://github.com/google/fonts/tree/dbfdcd6cf817c18d0ea706577a40d9c490f2d821/ofl/inter) | [SIL Open Font License](Inter-OFL.txt) |
| `AlegreyaSans-Regular.ttf`, `AlegreyaSans-Medium.ttf` and `AlegreyaSans-Bold.ttf` | The same names, from [Google Fonts](https://github.com/google/fonts/tree/3fc01a2455a31f5da6614954e8fb8203c1704114/ofl/alegreyasans) | [SIL Open Font License](AlegreyaSans-OFL.txt) |

These are changed copies: their digits line up in columns. The originals have those digits too, but switched off, and
egui can't switch them on. Everything else in the fonts is the same.

`tools/fonts/line_up_digits.py` makes the copies from the originals.
