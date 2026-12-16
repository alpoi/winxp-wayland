#!/usr/bin/env python3
"""Write fontconfig rules that smooth fonts only where their gasp tables allow, as XP does.

  gasp-fontconfig.py OUT.conf FONT.ttf...

XP's standard font smoothing greys a glyph's edges only at the sizes (ppem) its font's gasp
table flags GASP_DOGRAY, and leaves out the hints where GASP_GRIDFIT is missing. Tahoma, for
one, is drawn solid from 9 to 16 ppem: 8pt text, the size of XP's menus and dialogs, has no
grey pixels. fontconfig knows nothing of gasp, so this turns each font's table into rules on
its file and pixel size. FreeType rounds the pixel size to a whole ppem, as GDI does, so a
range of ppems is a range of pixel sizes 0.5 either side. Fonts without a gasp table get no
rules. Run by tools/extract-assets; winxp-session includes the result.
"""

import os
import struct
import sys
from xml.sax.saxutils import escape

GRIDFIT, DOGRAY = 1, 2


def gasp(path):
    """The font's gasp ranges: (maxPPEM, flags), ascending. None without a table."""
    with open(path, "rb") as f:
        data = f.read()
    (count,) = struct.unpack(">H", data[4:6])
    for i in range(count):
        tag, _, offset, _ = struct.unpack(">4sIII", data[12 + 16 * i : 28 + 16 * i])
        if tag == b"gasp":
            (n,) = struct.unpack(">H", data[offset + 2 : offset + 4])
            return [
                struct.unpack(">HH", data[offset + 4 + 4 * j : offset + 8 + 4 * j])
                for j in range(n)
            ]
    return None


def rules(path):
    ranges = gasp(path)
    if not ranges:
        return []
    # The folder and name, so a copy of the font elsewhere (another version) isn't matched.
    name = escape("/" + "/".join(os.path.abspath(path).split(os.sep)[-3:]))
    out, low = [], 0
    for high, flags in ranges:
        edits = []
        if not flags & DOGRAY:
            edits.append('<edit name="antialias" mode="assign"><bool>false</bool></edit>')
        if not flags & GRIDFIT:
            edits.append('<edit name="hinting" mode="assign"><bool>false</bool></edit>')
        if edits:
            tests = [f'<test name="file" compare="contains"><string>{name}</string></test>']
            if low:
                tests.append(
                    f'<test name="pixelsize" compare="more_eq"><double>{low + 0.5}</double></test>'
                )
            if high < 0xFFFF:
                tests.append(
                    f'<test name="pixelsize" compare="less"><double>{high + 0.5}</double></test>'
                )
            out.append(f"  <!-- {os.path.basename(path)}: ppem {low + 1} to {high} -->")
            out.append('  <match target="font">')
            out += ["    " + t for t in tests + edits]
            out.append("  </match>")
        low = high
    return out


def main(args):
    if len(args) < 2:
        sys.exit(__doc__)
    lines = [r for font in args[1:] for r in rules(font)]
    with open(args[0], "w") as f:
        f.write('<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n')
        f.write("<!-- Written by winxp-wayland's tools/gasp-fontconfig.py -->\n<fontconfig>\n")
        f.write("\n".join(lines) + "\n</fontconfig>\n")


if __name__ == "__main__":
    main(sys.argv[1:])
