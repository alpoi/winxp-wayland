#!/usr/bin/env python3
"""Check a cursor against XP's: draw an Xcursor file over XP's screen without the pointer, at
the pointer's position, and compare that with XP's screen with the pointer there. Checks the
image, the hotspot and the shadow at once, and inverting pixels (tools/xcursor.py's INVERT) as
the patched wlroots draws them: check those over dark and mid backgrounds too, not only white.

  cursor-diff.py CURSOR WITH.png WITHOUT.png X Y

CURSOR is an Xcursor file (the first image is used), as tools/xcursor.py writes. WITH.png is
XP's screen with the pointer at X,Y, WITHOUT.png the same screen with the pointer elsewhere:

  dev/vm/xp.sh move X Y; dev/vm/xp.sh screenshot with
  dev/vm/xp.sh move 799 0; dev/vm/xp.sh screenshot without

Prints the largest channel difference and how many pixels differ by more than 1 level (XP
rounds its blending), and a map of those pixels. Needs Pillow (nix develop).
"""

import struct
import sys

from PIL import Image

INVERT = 0xFF000001  # premultiplied ARGB: tools/xcursor.py's inverting pixels


def read_xcursor(path):
    """The first image of an Xcursor file: width, height, hotspot and straight RGBA rows."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:4] != b"Xcur":
        sys.exit(f"{path}: not an Xcursor file")
    hsize, _, ntoc = struct.unpack_from("<III", data, 4)
    for i in range(ntoc):
        kind, _, pos = struct.unpack_from("<III", data, hsize + i * 12)
        if kind != 0xFFFD0002:
            continue
        _, _, _, _, width, height, xhot, yhot, _ = struct.unpack_from("<9I", data, pos)
        pixels = struct.unpack_from(f"<{width * height}I", data, pos + 36)
        rows = [pixels[y * width : (y + 1) * width] for y in range(height)]
        return width, height, xhot, yhot, rows
    sys.exit(f"{path}: no image")


def rgb(image, x, y):
    """A pixel of an RGB image."""
    p = image.getpixel((x, y))
    assert isinstance(p, tuple)
    return p


def main(argv):
    if len(argv) != 5:
        sys.exit(__doc__.strip())
    width, height, xhot, yhot, rows = read_xcursor(argv[0])
    with_pointer = Image.open(argv[1]).convert("RGB")
    without = Image.open(argv[2]).convert("RGB")
    ox, oy = int(argv[3]) - xhot, int(argv[4]) - yhot
    worst, off, lines = 0, 0, []
    for y in range(height):
        line = ""
        for x in range(width):
            sx, sy = ox + x, oy + y
            if not (0 <= sx < without.width and 0 <= sy < without.height):
                line += " "
                continue
            argb = rows[y][x]
            a = argb >> 24
            src = (argb >> 16 & 255, argb >> 8 & 255, argb & 255)  # premultiplied
            bg = rgb(without, sx, sy)
            if argb == INVERT:
                ours = [255 - c for c in bg]
            else:
                ours = [s + c * (255 - a) / 255 for s, c in zip(src, bg)]
            diff = max(abs(o - t) for o, t in zip(ours, rgb(with_pointer, sx, sy)))
            worst = max(worst, diff)
            if diff > 1:
                off += 1
                line += "#"
            else:
                line += "." if a else " "
        lines.append(line.rstrip())
    print(f"max difference {worst:.1f} levels, {off} pixels off by more than 1")
    if off:
        print("\n".join(lines).rstrip("\n"))


if __name__ == "__main__":
    main(sys.argv[1:])
