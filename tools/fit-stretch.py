#!/usr/bin/env python3
"""Find how XP stretched a bitmap: render it at a screenshot's size with each sampling rule and
count the pixels that differ.

  fit-stretch.py SHOT.png X Y W H BITMAP.png LEFT RIGHT TOP BOTTOM [--frame I/N] [--skip X0-X1]

BITMAP.png is the source image (tools/pe-bitmap.py save);
LEFT RIGHT TOP BOTTOM are its SizingMargins, kept unscaled; --frame picks one of N stacked
states. The box X Y W H is where XP drew it. Transparent and magenta pixels and the columns --skip X0-X1
(relative to the box: text, icons) aren't compared. For each axis, "floor", "centre" and "ceil"
sample the middle part as nearest neighbour does; XP's taskbar bitmaps fit "centre", which takes
the row or column under each pixel's centre, the lower one when the centre falls on an edge.
Needs Pillow (nix develop).
"""

import sys

from PIL import Image


def pixel(image, x, y):
    """A pixel of an RGB or RGBA image."""
    p = image.getpixel((x, y))
    assert isinstance(p, tuple)
    return p


def axis(n_src, n_dst, lo, hi, rule):
    mid_s, mid_d = n_src - lo - hi, n_dst - lo - hi
    pick = {
        "floor": lambda i: i * mid_s // mid_d,
        "centre": lambda i: ((2 * i + 1) * mid_s - 1) // (2 * mid_d),
        "ceil": lambda i: min(mid_s - 1, -(-i * mid_s // mid_d)),
    }[rule]
    return (
        list(range(lo)) + [lo + pick(i) for i in range(mid_d)] + [n_src - hi + j for j in range(hi)]
    )


def main(args):
    if len(args) < 10:
        sys.exit(__doc__.strip())
    shot = Image.open(args[0]).convert("RGB")
    x, y, w, h = (int(a) for a in args[1:5])
    src = Image.open(args[5]).convert("RGBA")
    left, right, top, bottom = (int(a) for a in args[6:10])
    if "--frame" in args:
        i, n = (int(v) for v in args[args.index("--frame") + 1].split("/"))
        fh = src.height // n
        src = src.crop((0, i * fh, src.width, (i + 1) * fh))
    skip = (0, 0)
    if "--skip" in args:
        skip = tuple(int(v) for v in args[args.index("--skip") + 1].split("-"))
    for rx in ("floor", "centre", "ceil"):
        for ry in ("floor", "centre", "ceil"):
            cols = axis(src.width, w, left, right, rx)
            rows = axis(src.height, h, top, bottom, ry)
            bad = 0
            for j in range(h):
                for i in range(w):
                    if skip[0] <= i <= skip[1]:
                        continue
                    p = pixel(src, cols[i], rows[j])
                    # Luna marks transparency with magenta when not saved with --transparent.
                    if (
                        p[3] == 255
                        and p[:3] != (255, 0, 255)
                        and pixel(shot, x + i, y + j) != p[:3]
                    ):
                        bad += 1
            print(f"columns {rx:6} rows {ry:6}: {bad} differ")


if __name__ == "__main__":
    main(sys.argv[1:])
