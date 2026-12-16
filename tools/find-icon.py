#!/usr/bin/env python3
"""Find which icon of a Windows PE file (shell32.dll ...) XP draws at a spot of a screenshot.

  find-icon.py SCREENSHOT.png X Y FILE...

X, Y is roughly the icon's top-left corner (within 4px). Every 16, 24, 32 and 48px icon of each
FILE is compared with the screenshot's pixels where the icon is opaque; the best three are
printed with their exact position and mean error per pixel (0 for an exact match).
Standard library only. Use it to map XP's icons to names in tools/extract-assets.
"""

import importlib.util
import struct
import sys
import zlib
from pathlib import Path

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("pe_bitmap", Path(__file__).with_name("pe-bitmap.py"))
assert spec and spec.loader
pe_bitmap = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pe_bitmap)


def read_png(path):
    """Rows of (r, g, b) from an 8-bit RGB or RGBA PNG."""
    data = Path(path).read_bytes()
    pos, idat = 8, b""
    while pos < len(data):
        (n,) = struct.unpack_from(">I", data, pos)
        kind, body = data[pos + 4 : pos + 8], data[pos + 8 : pos + 8 + n]
        if kind == b"IHDR":
            width, height, _depth, color = struct.unpack_from(">IIBB", body)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    bpp = {2: 3, 6: 4}[color]
    stride, raw = width * bpp, zlib.decompress(idat)
    rows, prev = [], bytearray(stride)
    for y in range(height):
        kind, line = (
            raw[y * (stride + 1)],
            bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)]),
        )
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b, c = prev[x], prev[x - bpp] if x >= bpp else 0
            if kind == 1:
                line[x] = (line[x] + a) & 255
            elif kind == 2:
                line[x] = (line[x] + b) & 255
            elif kind == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append([tuple(line[x * bpp : x * bpp + 3]) for x in range(width)])
        prev = line
    return rows


def icons(path):
    """Yield (group, size, opaque pixels as (x, y, rgb)) for each icon's deepest image per size."""
    pe = pe_bitmap.Pe(path)
    for rtype, name, group in pe.resources():
        if rtype != 14:
            continue
        best = {}
        for i in range(struct.unpack_from("<H", group, 4)[0]):
            w, _, _, _, _, bpp, _, image = struct.unpack_from("<BBBBHHIH", group, 6 + i * 14)
            if w in (16, 24, 32, 48) and (w not in best or bpp > best[w][0]):
                best[w] = (bpp, image)
        for size, (_, image) in best.items():
            w, h, rows = pe_bitmap.decode_icon(pe.find(3, image))
            yield (
                name,
                size,
                [
                    (x, y, rows[y][x][:3])
                    for y in range(h)
                    for x in range(w)
                    if rows[y][x][3] == 255
                ],
            )


def main(argv):
    if len(argv) < 4:
        sys.exit(__doc__.strip())
    shot, x0, y0 = read_png(argv[0]), int(argv[1]), int(argv[2])
    results = []
    for path in argv[3:]:
        for name, size, opaque in icons(path):
            if len(opaque) < size * size // 6:
                continue
            # Place it by a sample of its pixels, then score every pixel there.
            sample = opaque[:: max(1, len(opaque) // 30)]
            placed = min(
                (
                    (
                        sum(
                            sum(abs(p - q) for p, q in zip(shot[oy + y][ox + x], c))
                            for x, y, c in sample
                        ),
                        ox,
                        oy,
                    )
                    for oy in range(max(0, y0 - 4), min(len(shot) - size, y0 + 5))
                    for ox in range(max(0, x0 - 4), min(len(shot[0]) - size, x0 + 5))
                ),
                default=None,
            )
            if placed is None:  # too big to fit there, e.g. a 48px icon near the screen's edge
                continue
            _, ox, oy = placed
            err = sum(
                sum(abs(p - q) for p, q in zip(shot[oy + y][ox + x], c)) for x, y, c in opaque
            )
            results.append((err / len(opaque), Path(path).name, name, size, ox, oy))
    for err, file, name, size, ox, oy in sorted(results)[:3]:
        print(f"{file} icon {name}, {size}px, at {ox},{oy}: error {err:.1f}")


if __name__ == "__main__":
    main(sys.argv[1:])
