"""Makes the app's copies of its fonts, with digits that line up in columns. The fonts have them, but switched off, and
egui can't switch them on. `assets/fonts/README.md` says where the originals are from.

It needs fontTools: pip install fonttools

    python tools/fonts/line_up_digits.py <folder with the originals> assets/fonts
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont

FONTS = {
    "Inter[opsz,wght].ttf": "Inter.ttf",
    "AlegreyaSans-Regular.ttf": "AlegreyaSans-Regular.ttf",
    "AlegreyaSans-Medium.ttf": "AlegreyaSans-Medium.ttf",
    "AlegreyaSans-Bold.ttf": "AlegreyaSans-Bold.ttf",
}

# Digits as tall as capitals, then digits of one width. Inter's are always that tall.
FEATURES = ["lnum", "tnum"]


def swaps(font, feature):
    """Which shape the feature puts in place of which"""
    table = font["GSUB"].table
    records = table.FeatureList.FeatureRecord
    lookups = {n for record in records if record.FeatureTag == feature for n in record.Feature.LookupListIndex}
    found = {}
    for n in sorted(lookups):
        for part in table.LookupList.Lookup[n].SubTable:
            found.update(getattr(part, "ExtSubTable", part).mapping)
    return found


def lined_up(font):
    """The shape of each lined-up digit"""
    changes = [swaps(font, feature) for feature in FEATURES]
    shapes = {}
    for digit in range(ord("0"), ord("9") + 1):
        shape = font.getBestCmap()[digit]
        for change in changes:
            shape = change.get(shape, shape)
        shapes[digit] = shape
    widths = {font["hmtx"][shape][0] for shape in shapes.values()}
    assert len(widths) == 1, "The digits still have different widths"
    return shapes


def main():
    originals, copies = map(Path, sys.argv[1:])
    for original, copy in FONTS.items():
        # Opened twice, because a table that was read is written anew, and the others stay as they are
        shapes = lined_up(TTFont(originals / original))
        font = TTFont(originals / original, recalcBBoxes=False, recalcTimestamp=False)
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap.update(shapes)
        # It was a signature of the original
        if "DSIG" in font:
            del font["DSIG"]
        font.save(copies / copy)


main()
