#!/usr/bin/env python3
"""Convert Windows cursor resources in a PE file to Xcursor files. XP's default pointers (its
"Windows Default" scheme) are cursor groups in user32.dll.

Used by tools/extract-assets to build the winxp cursor theme from the user's own copy of
Windows XP. Standard library only.

  xcursor.py list FILE.dll                  the cursor groups, with their sizes and hotspots
  xcursor.py convert SOURCE OUT [--shadow] [--badge FILE.dll:BITMAP] [--png OUT.png]

SOURCE is FILE.dll:GROUP, a cursor group's number.
--shadow adds the shadow XP draws under each cursor that doesn't invert the screen.
--badge draws a bitmap over it, 11px right of the hotspot and down, as XP's shell shows what a
drop would do: BITMAP is the number of a bitmap resource, the image above its mask.
--png also saves the first frame, for looking at.

Monochrome cursors have an AND mask and an XOR image. Where the mask is set, a black pixel
leaves the screen alone and a white one inverts it (XP's cursors have no other color there).
Xcursor can't say that, so inverting pixels are drawn INVERT, black with 1 level of blue: the
patched wlroots (nix/patches/wlroots-cursor-invert.patch) inverts the screen there, and other
cursor code shows them black, as they look over white.
"""

import struct
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
pe_bitmap = __import__("pe-bitmap")

XCURSOR_IMAGE = 0xFFFD0002
INVERT = (0, 0, 1, 255)


def decode_cursor(data):
    """A cursor image: a DIB of twice the height, the XOR image then the AND mask. Returns
    width, height, rows of (r, g, b, a), and whether any pixel inverts the screen."""
    hsize, width, height2, _planes, bpp, _, _, _, _, ncolors = struct.unpack_from(
        "<IiiHHIIiiI", data, 0
    )
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        sys.exit("PNG cursor images are not supported")
    height = height2 // 2
    image = data[:8] + struct.pack("<i", height) + data[12:]
    width, height, rows, has_alpha = pe_bitmap.decode_dib(image, file_header=False)
    if has_alpha:
        return width, height, rows, False
    colors = (ncolors or 1 << bpp) if bpp <= 8 else 0
    pos = hsize + colors * 4 + (width * bpp + 31) // 32 * 4 * height
    stride = (width + 31) // 32 * 4
    out, inverts = [], False
    for y in range(height):
        mask = data[pos + (height - 1 - y) * stride :]
        row = []
        for x, p in enumerate(rows[y]):
            if not mask[x // 8] >> (7 - x % 8) & 1:
                row.append(p)
            elif p[:3] == (0, 0, 0):
                row.append((0, 0, 0, 0))
            elif p[:3] == (255, 255, 255):
                row.append(INVERT)
                inverts = True
            else:
                sys.exit(f"a mask pixel of color {p[:3]}: only white (inverting) is supported")
        out.append(row)
    return width, height, out, inverts


def pe_cursor(path, group):
    """Frames of cursor group GROUP in a PE file: [(width, height, xhot, yhot, rows, delay,
    inverts)]."""
    pe = pe_bitmap.Pe(path)
    data = pe.find(12, group)
    count = struct.unpack_from("<H", data, 4)[0]
    frames = []
    for i in range(count):
        _w, _h2, _planes, _bpp, _size, image = struct.unpack_from("<HHHHIH", data, 6 + i * 14)
        res = pe.find(1, image)
        xhot, yhot = struct.unpack_from("<HH", res, 0)
        width, height, rows, inverts = decode_cursor(res[4:])
        frames.append((width, height, xhot, yhot, rows, 0, inverts))
    return frames[:1]  # one image per group, of the size the system uses


def load(source):
    path, _, group = source.rpartition(":")
    return pe_cursor(path, group)


# XP's pointer shadow, fitted to its screen (the arrow over Bliss, every pixel within rounding):
# the cursor's shape, moved 3px right and 1px down, blurred by this kernel (a 3x3 box, twice),
# as black of alpha sum/256: 81/256 under the cursor's middle.
SHADOW_OFFSET = (3, 1)
SHADOW_KERNEL = [1, 2, 3, 2, 1]


def shadow(frame):
    """Draw XP's pointer shadow (on by default) behind the cursor. The image grows by the
    shadow's reach, as XP's does (the arrow's shadow ends below its 32 rows). XP draws none
    under a cursor that inverts the screen, such as the I-beam (measured)."""
    width, height, xhot, yhot, rows, delay, inverts = frame
    if inverts:
        return frame
    shape = [[p[3] > 0 for p in row] for row in rows]
    ox, oy = SHADOW_OFFSET
    r = len(SHADOW_KERNEL) // 2
    out = []
    for y in range(height + oy + r):
        row = []
        for x in range(width + ox + r):
            p = rows[y][x] if y < height and x < width else (0, 0, 0, 0)
            if p[3]:
                row.append(p)
                continue
            total = 0
            for ky, wy in enumerate(SHADOW_KERNEL):
                sy = y - oy + ky - r
                if 0 <= sy < height:
                    for kx, wx in enumerate(SHADOW_KERNEL):
                        sx = x - ox + kx - r
                        if 0 <= sx < width and shape[sy][sx]:
                            total += wy * wx
            row.append((0, 0, 0, round(total * 255 / 256)))
        out.append(row)
    return (width + ox + r, height + oy + r, xhot, yhot, out, delay, inverts)


# Where XP's shell draws the badge, from the hotspot (measured on its screen).
BADGE_OFFSET = 11


def badge(frame, source):
    """Draw a bitmap of SOURCE, FILE:NUMBER, over the cursor. Its mask, below its image, is all
    black in XP's: the whole image shows."""
    width, height, xhot, yhot, rows, delay, inverts = frame
    path, _, number = source.rpartition(":")
    w, h2, image, _ = pe_bitmap.decode_dib(pe_bitmap.Pe(path).find(2, number), False)
    out = [list(row) for row in rows]
    for y in range(h2 // 2):
        for x in range(w):
            out[yhot + BADGE_OFFSET + y][xhot + BADGE_OFFSET + x] = (*image[y][x][:3], 255)
    return (width, height, xhot, yhot, out, delay, inverts)


def write_xcursor(path, frames, nominal):
    """An Xcursor file of NOMINAL size (XCURSOR_SIZE picks it); frames animate in order."""
    header = struct.pack("<4sIII", b"Xcur", 16, 0x10000, len(frames))
    toc, chunks = b"", b""
    pos = 16 + 12 * len(frames)
    for width, height, xhot, yhot, rows, delay, _ in frames:
        pixels = bytearray()
        for row in rows:
            for r, g, b, a in row:
                # premultiplied ARGB, little-endian
                pixels += struct.pack(
                    "<I",
                    a << 24 | (r * a // 255) << 16 | (g * a // 255) << 8 | b * a // 255,
                )
        chunk = struct.pack(
            "<IIIIIIIII",
            36,
            XCURSOR_IMAGE,
            nominal,
            1,
            width,
            height,
            xhot,
            yhot,
            delay,
        ) + bytes(pixels)
        toc += struct.pack("<III", XCURSOR_IMAGE, nominal, pos)
        chunks += chunk
        pos += len(chunk)
    with open(path, "wb") as f:
        f.write(header + toc + chunks)


def main(argv):
    if len(argv) == 2 and argv[0] == "list":
        pe = pe_bitmap.Pe(argv[1])
        for t, n, _ in pe.resources():
            if t == 12:
                frame = pe_cursor(argv[1], n)[0]
                print(f"{n}\t{frame[0]}x{frame[1]}\thotspot {frame[2]},{frame[3]}")
        return
    if len(argv) < 3 or argv[0] != "convert":
        sys.exit(__doc__.strip())
    _, source, out, *opts = argv
    frames = load(source)
    nominal = frames[0][0]
    if "--badge" in opts:
        frames = [badge(f, opts[opts.index("--badge") + 1]) for f in frames]
    if "--shadow" in opts:
        frames = [shadow(f) for f in frames]
    write_xcursor(out, frames, nominal)
    if "--png" in opts:
        width, height, _, _, rows, *_ = frames[0]
        pe_bitmap.write_png(opts[opts.index("--png") + 1], width, height, rows)


if __name__ == "__main__":
    main(sys.argv[1:])
