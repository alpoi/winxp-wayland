#!/usr/bin/env python3
"""Compare a region of two screenshots (XP's and ours), or find the text in one, as numbers.

  screen-diff.py diff A.png B.png X Y W H [--at BX,BY] [--zoom OUT.png]
      Count pixels that differ between A's box at X,Y and B's box at the same place (or at
      BX,BY), with a histogram of the largest channel difference. --zoom saves the two boxes
      one above the other, 8x, for a look when the numbers aren't enough.
  screen-diff.py ink IMAGE.png X Y W H [--dark] [--threshold T]
      The text's ink in the box: its bounding box and the column runs (light text by default,
      --dark for dark text), to compare glyph positions between two screenshots.

Screenshots: dev/vm/xp.sh screenshot and dev/vm/ctl screenshot (both 800x600, 1:1). Needs
Pillow (nix develop).
"""

import sys

from PIL import Image


def box(args, i):
    return tuple(int(a) for a in args[i : i + 4])


def option(args, name, default=None):
    return args[args.index(name) + 1] if name in args else default


def diff(args):
    a, b = (Image.open(p).convert("RGB") for p in args[:2])
    x, y, w, h = box(args, 2)
    bx, by = (int(v) for v in option(args, "--at", f"{x},{y}").split(","))
    hist = {}
    for j in range(h):
        for i in range(w):
            p, q = a.getpixel((x + i, y + j)), b.getpixel((bx + i, by + j))
            if p != q:
                d = max(abs(c - e) for c, e in zip(p, q))
                hist[d] = hist.get(d, 0) + 1
    total = sum(hist.values())
    print(f"{total} of {w * h} pixels differ", end="")
    if total:
        big = sum(n for d, n in hist.items() if d > 64)
        print(f"; {big} by more than 64; largest {max(hist)}; by size {dict(sorted(hist.items())[:8])}")
    else:
        print()
    out = option(args, "--zoom")
    if out:
        both = Image.new("RGB", (w, 2 * h + 1))
        both.paste(a.crop((x, y, x + w, y + h)), (0, 0))
        both.paste(b.crop((bx, by, bx + w, by + h)), (0, h + 1))
        both.resize((w * 8, (2 * h + 1) * 8), Image.NEAREST).save(out)
        print(f"zoom: {out}")


def ink(args):
    im = Image.open(args[0]).convert("RGB")
    x, y, w, h = box(args, 1)
    t = int(option(args, "--threshold", "90" if "--dark" in args else "225"))
    is_ink = (lambda p: max(p) < t) if "--dark" in args else (lambda p: min(p) > t)
    pts = [(i, j) for j in range(y, y + h) for i in range(x, x + w) if is_ink(im.getpixel((i, j)))]
    if not pts:
        sys.exit("no ink in the box")
    xs, ys = sorted({p[0] for p in pts}), [p[1] for p in pts]
    runs, start = [], xs[0]
    for prev, cur in zip(xs, xs[1:] + [None]):
        if cur != prev + 1:
            runs.append(f"{start}-{prev}" if prev > start else str(start))
            if cur is not None:
                start = cur
    print(f"ink x {xs[0]}..{xs[-1]}, y {min(ys)}..{max(ys)}")
    print("columns", " ".join(runs))


def main(args):
    if not args or args[0] not in ("diff", "ink"):
        sys.exit(__doc__.strip())
    (diff if args[0] == "diff" else ink)(args[1:])


if __name__ == "__main__":
    main(sys.argv[1:])
