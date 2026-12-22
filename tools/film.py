#!/usr/bin/env python3
"""What changes between the frames of a film (dev/vm/ctl film, dev/vm/xp.sh film), as numbers.

  film.py NAME X Y W H [--edge ROW]

NAME is a film in extracted/screenshots/film/ (or its directory). For each frame that differs
from the one before inside the box: its time in ms, how many pixels changed, and the changed
pixels' bounding box. --edge ROW also prints, for each such frame, the first column of the box
in screen row ROW whose colour differs from the box's leftmost pixel in that row by more than
48: where a bar sliding in from the right begins (choose a row the bar's content leaves clear).

Timing is as fine as the frames: a few milliseconds apart, each stamped when asked for.
Needs Pillow and numpy (nix develop).
"""

import os
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
FILMS = os.path.join(os.path.dirname(HERE), "extracted", "screenshots", "film")


def frames(name):
    path = name if os.path.isdir(name) else os.path.join(FILMS, name)
    if not os.path.isdir(path):
        sys.exit(f"no film at {path}")
    names = sorted(f for f in os.listdir(path) if f.endswith(".ppm"))
    for f in names:
        yield int(f.removesuffix(".ppm")), os.path.join(path, f)


def edge(row, x, w):
    """The first column of the row's box that differs from its leftmost by more than 48."""
    ref = row[x].astype(int)
    i = x
    while i < x + w - 1 and np.abs(row[i].astype(int) - ref).max() <= 48:
        i += 1
    return i


def main(argv):
    if len(argv) not in (5, 7) or (len(argv) == 7 and argv[5] != "--edge"):
        sys.exit(__doc__.strip())
    name = argv[0]
    x, y, w, h = (int(v) for v in argv[1:5])
    edge_row = int(argv[6]) if len(argv) == 7 else None
    last = None
    for ms, path in frames(name):
        screen = np.asarray(Image.open(path).convert("RGB"))
        box = screen[y : y + h, x : x + w]
        line = f"{ms:6d} ms"
        if last is not None:
            changed = np.abs(box.astype(int) - last.astype(int)).max(axis=2) > 0
            if not changed.any():
                last = box
                continue
            ys, xs = np.nonzero(changed)
            line += (
                f"  {int(changed.sum()):6d} px changed in "
                f"{x + xs.min()},{y + ys.min()} {xs.max() - xs.min() + 1}x{ys.max() - ys.min() + 1}"
            )
        if edge_row is not None:
            line += f"  edge {edge(screen[edge_row], x, w)}"
        print(line)
        last = box


if __name__ == "__main__":
    main(sys.argv[1:])
