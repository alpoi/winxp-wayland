#!/usr/bin/env python3
"""How wide XP (GDI) draws text in a TrueType font at a pixel size: the sum of the glyphs'
hinted advances from the font's hdmx table. The shell and labwc lay text out the same way
(Pango is patched to, see nix/patches/pango-hinted-advances.patch), so this is the width to
expect from both, for example to check a truncation or a centring without running XP.

  text-width.py FONT.ttf PIXELS TEXT...

Tahoma 8pt is 11 pixels at 96 DPI. Standard library only.
"""

import struct
import sys


def tables(data):
    (count,) = struct.unpack_from(">H", data, 4)
    return {
        data[12 + 16 * i : 16 + 16 * i].decode(): struct.unpack_from(">I", data, 20 + 16 * i)[0]
        for i in range(count)
    }


def glyph_index(data, cmap):
    """A function from code point to glyph, from the Windows Unicode BMP subtable (format 4)."""
    (n,) = struct.unpack_from(">H", data, cmap + 2)
    for i in range(n):
        platform, encoding, offset = struct.unpack_from(">HHI", data, cmap + 4 + 8 * i)
        if (platform, encoding) == (3, 1):
            sub = cmap + offset
            break
    else:
        sys.exit("no Windows Unicode cmap")
    (seg2,) = struct.unpack_from(">H", data, sub + 6)
    seg = seg2 // 2
    ends = struct.unpack_from(f">{seg}H", data, sub + 14)
    starts = struct.unpack_from(f">{seg}H", data, sub + 16 + seg2)
    deltas = struct.unpack_from(f">{seg}h", data, sub + 16 + 2 * seg2)
    ranges = sub + 16 + 3 * seg2

    def lookup(c):
        for k in range(seg):
            if starts[k] <= c <= ends[k]:
                (r,) = struct.unpack_from(">H", data, ranges + 2 * k)
                if r == 0:
                    return (c + deltas[k]) & 0xFFFF
                (g,) = struct.unpack_from(">H", data, ranges + 2 * k + r + 2 * (c - starts[k]))
                return (g + deltas[k]) & 0xFFFF if g else 0
        return 0

    return lookup


def main(args):
    if len(args) < 3:
        sys.exit(__doc__.strip())
    with open(args[0], "rb") as f:
        data = f.read()
    ppem = int(args[1])
    t = tables(data)
    if "hdmx" not in t:
        sys.exit("the font has no hdmx table: GDI computes its widths from the hinted outlines")
    hdmx = t["hdmx"]
    records, size = struct.unpack_from(">hI", data, hdmx + 2)
    record = next(
        (hdmx + 8 + i * size for i in range(records) if data[hdmx + 8 + i * size] == ppem), None
    )
    if record is None:
        sys.exit(f"no hdmx record for {ppem} pixels")
    glyph = glyph_index(data, t["cmap"])
    for text in args[2:]:
        widths = [data[record + 2 + glyph(ord(c))] for c in text]
        print(f"{sum(widths):4}  {text!r}  ({' '.join(f'{c}{w}' for c, w in zip(text, widths))})")


if __name__ == "__main__":
    main(sys.argv[1:])
