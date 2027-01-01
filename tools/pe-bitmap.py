#!/usr/bin/env python3
"""Pull bitmap and icon resources out of a Windows PE file (.exe, .dll, .msstyles) and save them
as PNG, or convert a .bmp file to PNG (GTK reads PNG itself, BMP only with gdk-pixbuf's loaders).

Used by tools/extract-assets to take theme images from the user's own copy of Windows XP.
Standard library only.

  pe-bitmap.py list FILE                          list resource types and names
  pe-bitmap.py save FILE TYPE NAME OUT.png [--transparent RRGGBB] [--frame I/N]
                                             [--rows RANGES] [--cols RANGES]
                                             [--glyph NAME] [--fitted-glyph NAME]
                                             [--height H] [--width W]
                                             [--focus-rect X0,Y0,X1,Y1]
  pe-bitmap.py icon FILE NAME SIZE OUT.png [--transparent RRGGBB]
                                                 the deepest SIZExSIZE image of icon group NAME
  pe-bitmap.py bmp IN.bmp OUT.png
  pe-bitmap.py avi FILE NAME OUT.png             the frames of animation NAME (an AVI resource),
                                                 stacked, its first pixel's colour transparent
  pe-bitmap.py raw FILE TYPE NAME OUT            a resource as it is, such as photowiz.dll's GIFs
  pe-bitmap.py text FILE TYPE NAME               print a UTF-16 text resource (luna.msstyles'
                                                 TEXTFILE NORMALBLUE_INI: SizingMargins and so on)

TYPE is a resource type name (IMAGE, as luna.msstyles uses) or number (2 for BITMAP).
NAME is a resource name (BLUE_STARTBUTTON_BMP) or number (143).
--transparent makes one color fully transparent (Luna marks transparency with magenta).
--frame I/N keeps frame I (from 0) of N stacked vertically, as msstyles stores button states.
--focus-rect draws the dotted rectangle DrawFocusRect does, edges X0..X1 and Y0..Y1 inclusive:
  it XORs every other pixel, those where x + y is odd, with Luna's button face, #ECE9D8.
--xor RRGGBB XORs the whole image with a colour, at the end: the colour of the focus rectangle's
  dots over it, for GTK's CSS, which draws the dots itself.
--rows RANGES then builds the image from those rows, for example 0:16,17:31 (ends exclusive).
  A:B*N repeats a range N times. This is how extract-assets reproduces XP's stretching and
  tiling at a known final size.
--cols RANGES does the same with columns.
--glyph NAME draws bitmap NAME centred over the image, after --frame (taking the same frame of
  NAME's stacked frames) and before --rows and --cols. Its magenta is transparent. This is how
  XP draws a caption button: a background with a glyph on it.
--fitted-glyph NAME does the same after --rows and --cols, centring the glyph on the fitted
  image, as XP centres a combo box's glyph on its stretched button.
--height H then pads the image with transparent rows to H rows, and --width W with transparent
  columns to W columns: the gap between tiles, as between a progress bar's chunks.
"""

import struct
import sys
import zlib


class Pe:
    def __init__(self, path):
        with open(path, "rb") as f:
            self.data = f.read()
        d = self.data
        if d[:2] != b"MZ":
            sys.exit(f"{path}: not a PE file")
        pe = struct.unpack_from("<I", d, 0x3C)[0]
        if d[pe : pe + 4] != b"PE\0\0":
            sys.exit(f"{path}: not a PE file")
        nsections, opt_size = struct.unpack_from("<H12xH", d, pe + 6)
        opt = pe + 24
        magic = struct.unpack_from("<H", d, opt)[0]
        dirs = opt + (96 if magic == 0x10B else 112)  # PE32 or PE32+
        self.rsrc_rva = struct.unpack_from("<I", d, dirs + 2 * 8)[0]
        self.sections = []
        for i in range(nsections):
            s = opt + opt_size + i * 40
            vsize, va, rawsize, rawptr = struct.unpack_from("<IIII", d, s + 8)
            self.sections.append((va, max(vsize, rawsize), rawptr))
        if not self.rsrc_rva:
            sys.exit(f"{path}: no resources")
        self.rsrc = self.offset(self.rsrc_rva)

    def offset(self, rva):
        for va, size, raw in self.sections:
            if va <= rva < va + size:
                return rva - va + raw
        sys.exit(f"RVA {rva:#x} is outside every section")

    def _name(self, rel):
        n = struct.unpack_from("<H", self.data, self.rsrc + rel)[0]
        start = self.rsrc + rel + 2
        return self.data[start : start + 2 * n].decode("utf-16le")

    def _entries(self, rel):
        d = self.data
        named, ids = struct.unpack_from("<HH", d, self.rsrc + rel + 12)
        for i in range(named + ids):
            name, target = struct.unpack_from("<II", d, self.rsrc + rel + 16 + i * 8)
            key = self._name(name & 0x7FFFFFFF) if name & 0x80000000 else name
            yield key, bool(target & 0x80000000), target & 0x7FFFFFFF

    def resources(self):
        """Yield (type, name, bytes) for every resource, first language of each."""
        for rtype, is_dir, tdir in self._entries(0):
            if not is_dir:
                continue
            for name, is_dir2, ndir in self._entries(tdir):
                if not is_dir2:
                    continue
                for _lang, _, leaf in self._entries(ndir):
                    rva, size = struct.unpack_from("<II", self.data, self.rsrc + leaf)
                    off = self.offset(rva)
                    yield rtype, name, self.data[off : off + size]
                    break

    def find(self, rtype, name):
        want_type = int(rtype) if str(rtype).isdigit() else str(rtype).upper()
        want_name = int(name) if str(name).isdigit() else str(name).upper()
        for t, n, data in self.resources():
            t = t.upper() if isinstance(t, str) else t
            n = n.upper() if isinstance(n, str) else n
            if t == want_type and n == want_name:
                return data
        sys.exit(f"no resource {rtype}/{name}")


def decode_dib(data, file_header):
    """Decode a BMP (file_header=True) or a bare DIB, as BITMAP resources are. Returns
    (width, height, rows of (r, g, b, a) tuples, has_alpha)."""
    if file_header:
        if data[:2] != b"BM":
            sys.exit("not a BMP")
        data = data[14:]
    hsize, width, height, _planes, bpp, compression, _, _, _, ncolors = struct.unpack_from(
        "<IiiHHIIiiI", data, 0
    )
    # BI_RGB, BI_RLE8, BI_RLE4, or BI_BITFIELDS with the usual masks
    if compression not in (0, 1, 2, 3):
        sys.exit(f"unsupported BMP compression {compression}")
    top_down = height < 0
    height = abs(height)
    palette = []
    pos = hsize + (12 if compression == 3 and hsize == 40 else 0)
    if bpp <= 8:
        for i in range(ncolors or (1 << bpp)):
            b, g, r = data[pos + i * 4 : pos + i * 4 + 3]
            palette.append((r, g, b, 255))
        pos += len(palette) * 4
    if compression in (1, 2):
        rows = [[palette[i] for i in row] for row in decode_rle(data[pos:], width, height, bpp)]
        rows.reverse()
        return width, height, rows, False
    stride = (width * bpp + 31) // 32 * 4
    rows = []
    for y in range(height):
        row = data[pos + y * stride : pos + (y + 1) * stride]
        out = []
        for x in range(width):
            if bpp == 32:
                b, g, r, a = row[x * 4 : x * 4 + 4]
                out.append((r, g, b, a))
            elif bpp == 24:
                b, g, r = row[x * 3 : x * 3 + 3]
                out.append((r, g, b, 255))
            elif bpp in (1, 4, 8):
                per = 8 // bpp
                byte = row[x // per]
                shift = (per - 1 - x % per) * bpp
                out.append(palette[(byte >> shift) & ((1 << bpp) - 1)])
            else:
                sys.exit(f"unsupported BMP depth {bpp}")
        rows.append(out)
    if not top_down:
        rows.reverse()
    # 32-bit bitmaps with an all-zero alpha channel are really opaque.
    has_alpha = bpp == 32 and any(p[3] for row in rows for p in row)
    if bpp == 32 and not has_alpha:
        rows = [[(r, g, b, 255) for r, g, b, _ in row] for row in rows]
    return width, height, rows, has_alpha


def decode_rle(data, width, height, bpp, before=None):
    """Decode BI_RLE8 (bpp 8) or BI_RLE4 (bpp 4) to rows of palette indices, bottom row first.
    Pixels a delta skips stay as in the rows BEFORE, an animation's last frame, or index 0."""
    rows = [list(row) for row in before] if before else [[0] * width for _ in range(height)]
    x = y = pos = 0

    def put(index):
        nonlocal x
        if x < width and y < height:
            rows[y][x] = index
        x += 1

    while pos + 1 < len(data):
        count, value = data[pos], data[pos + 1]
        pos += 2
        if count:  # a run: count pixels of value (RLE4: its two nibbles in turn)
            for i in range(count):
                put(value if bpp == 8 else (value >> 4 if i % 2 == 0 else value & 15))
        elif value == 0:  # end of line
            x, y = 0, y + 1
        elif value == 1:  # end of bitmap
            break
        elif value == 2:  # delta
            x, y = x + data[pos], y + data[pos + 1]
            pos += 2
        else:  # absolute: value literal pixels, padded to a word
            nbytes = value if bpp == 8 else (value + 1) // 2
            for i in range(value):
                byte = data[pos + (i if bpp == 8 else i // 2)]
                put(byte if bpp == 8 else (byte >> 4 if i % 2 == 0 else byte & 15))
            pos += nbytes + nbytes % 2
    return rows


def decode_avi(data):
    """The frames of an AVI resource (RLE8, as shell32's are): (width, height, list of rows)."""
    header = data.index(b"strf") + 8
    hsize, width, height, _, bpp, compression, _, _, _, ncolors = struct.unpack_from(
        "<IiiHHIIiiI", data, header
    )
    if (bpp, compression) != (8, 1):
        sys.exit(f"unsupported AVI: {bpp} bits, compression {compression}")
    palette = []
    for i in range(ncolors or 256):
        b, g, r = data[header + hsize + i * 4 : header + hsize + i * 4 + 3]
        palette.append((r, g, b, 255))
    pos, rows, frames = data.index(b"movi") + 4, None, []
    while data[pos : pos + 2] == b"00":
        size = struct.unpack_from("<I", data, pos + 4)[0]
        rows = decode_rle(data[pos + 8 : pos + 8 + size], width, height, bpp, rows)
        frames.append([[palette[i] for i in row] for row in reversed(rows)])
        pos += 8 + size + size % 2
    return width, height, frames


def decode_icon(data):
    """Decode an ICON resource: a DIB of twice the height, the image then a 1-bit AND mask
    (transparent where set), which 32-bit images with an alpha channel don't need."""
    hsize, width, height2, _planes, bpp, _, _, _, _, ncolors = struct.unpack_from(
        "<IiiHHIIiiI", data, 0
    )
    height = height2 // 2
    image = data[:8] + struct.pack("<i", height) + data[12:]
    width, height, rows, has_alpha = decode_dib(image, file_header=False)
    if has_alpha:
        return width, height, rows
    colors = (ncolors or 1 << bpp) if bpp <= 8 else 0
    pos = hsize + colors * 4 + (width * bpp + 31) // 32 * 4 * height
    stride = (width + 31) // 32 * 4
    for y in range(height):
        mask = data[pos + (height - 1 - y) * stride :]
        rows[y] = [
            (0, 0, 0, 0) if mask[x // 8] >> (7 - x % 8) & 1 else p for x, p in enumerate(rows[y])
        ]
    return width, height, rows


def save_icon(pe, name, size, out, transparent=None):
    """Save the deepest SIZExSIZE image of icon group NAME, the colour `transparent` (r, g, b)
    made so. Returns False if it has none."""
    group = pe.find(14, name)
    count = struct.unpack_from("<H", group, 4)[0]
    best = None
    for i in range(count):
        w, _, _, _, _, bpp, _, image = struct.unpack_from("<BBBBHHIH", group, 6 + i * 14)
        if (w or 256) == size and (best is None or bpp > best[0]):
            best = (bpp, image)
    if best is None:
        return False
    width, height, rows = decode_icon(pe.find(3, best[1]))
    if transparent:
        rows = [[(0, 0, 0, 0) if p[:3] == transparent else p for p in row] for row in rows]
    write_png(out, width, height, rows)
    return True


def pick(items, spec):
    """Items selected by RANGES: comma-separated START:END, each optionally *COUNT."""
    out = []
    for part in spec.split(","):
        span, _, count = part.partition("*")
        start, end = map(int, span.split(":"))
        out += items[start:end] * int(count or 1)
    return out


def write_png(path, width, height, rows):
    raw = b"".join(b"\0" + bytes(c for p in row for c in p) for row in rows)

    def chunk(kind, body):
        return (
            struct.pack(">I", len(body))
            + kind
            + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
        )

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 9)))
        f.write(chunk(b"IEND", b""))


def main(argv):
    if len(argv) >= 2 and argv[0] == "list":
        for t, n, data in Pe(argv[1]).resources():
            print(f"{t}\t{n}\t{len(data)}")
        return
    if argv[:1] == ["icon"] and (len(argv) == 5 or len(argv) == 7 and argv[5] == "--transparent"):
        transparent = tuple(bytes.fromhex(argv[6])) if len(argv) == 7 else None
        if not save_icon(Pe(argv[1]), argv[2], int(argv[3]), argv[4], transparent):
            sys.exit(f"icon {argv[2]} has no {argv[3]}px image")
        return
    if len(argv) == 4 and argv[0] == "text":
        sys.stdout.write(Pe(argv[1]).find(argv[2], argv[3]).decode("utf-16-le").lstrip("\ufeff"))
        return
    if len(argv) == 5 and argv[0] == "raw":
        with open(argv[4], "wb") as f:
            f.write(Pe(argv[1]).find(argv[2], argv[3]))
        return
    if len(argv) == 4 and argv[0] == "avi":
        width, height, frames = decode_avi(Pe(argv[1]).find("AVI", argv[2]))
        # As the animation control does with ACS_TRANSPARENT.
        key = frames[0][0][0]
        rows = [[(0, 0, 0, 0) if p == key else p for p in row] for rows in frames for row in rows]
        write_png(argv[3], width, height * len(frames), rows)
        return
    if len(argv) == 3 and argv[0] == "bmp":
        with open(argv[1], "rb") as f:
            width, height, rows, _ = decode_dib(f.read(), file_header=True)
        write_png(argv[2], width, height, rows)
        return
    if len(argv) < 5 or argv[0] != "save":
        sys.exit(__doc__.strip())
    _, path, rtype, name, out, *opts = argv
    data = Pe(path).find(rtype, name)
    # Type 2 (BITMAP) resources are bare DIBs; msstyles IMAGE resources are whole .bmp files.
    width, height, rows, _ = decode_dib(data, file_header=data[:2] == b"BM")
    if "--frame" in opts:
        index, count = map(int, opts[opts.index("--frame") + 1].split("/"))
        height //= count
        rows = rows[index * height : (index + 1) * height]

    def glyph(option):
        """Draw the bitmap named by OPTION centred over rows, taking the same --frame."""
        gdata = Pe(path).find(rtype, opts[opts.index(option) + 1])
        gwidth, gheight, grows, _ = decode_dib(gdata, file_header=gdata[:2] == b"BM")
        if "--frame" in opts:
            gheight //= count
            grows = grows[index * gheight : (index + 1) * gheight]
        ox, oy = (width - gwidth) // 2, (height - gheight) // 2
        out = [list(row) for row in rows]
        for y, grow in enumerate(grows):
            for x, p in enumerate(grow):
                if p[:3] != (255, 0, 255) and p[3]:
                    under = out[oy + y][ox + x]
                    alpha = p[3] + under[3] * (255 - p[3]) / 255
                    out[oy + y][ox + x] = (
                        *(
                            round(c + (u - c) * under[3] * (255 - p[3]) / 255 / alpha)
                            for c, u in zip(p[:3], under[:3])
                        ),
                        round(alpha),
                    )
        return out

    if "--glyph" in opts:
        rows = glyph("--glyph")
    if "--rows" in opts:
        rows = pick(rows, opts[opts.index("--rows") + 1])
        height = len(rows)
    if "--cols" in opts:
        spec = opts[opts.index("--cols") + 1]
        rows = [pick(row, spec) for row in rows]
        width = len(rows[0])
    if "--fitted-glyph" in opts:
        rows = glyph("--fitted-glyph")
    if "--transparent" in opts:
        key = bytes.fromhex(opts[opts.index("--transparent") + 1])
        rows = [[(0, 0, 0, 0) if bytes(p[:3]) == key else p for p in row] for row in rows]
    if "--focus-rect" in opts:
        x0, y0, x1, y1 = map(int, opts[opts.index("--focus-rect") + 1].split(","))
        rows = [list(row) for row in rows]
        edge = {(x, y) for x in range(x0, x1 + 1) for y in (y0, y1)}
        edge |= {(x, y) for x in (x0, x1) for y in range(y0, y1 + 1)}
        for x, y in edge:
            if (x + y) % 2:
                r, g, b, a = rows[y][x]
                rows[y][x] = (r ^ 0xEC, g ^ 0xE9, b ^ 0xD8, a)
    if "--xor" in opts:
        key = bytes.fromhex(opts[opts.index("--xor") + 1])
        rows = [[(*(c ^ k for c, k in zip(p, key)), p[3]) for p in row] for row in rows]
    if "--height" in opts:
        pad = int(opts[opts.index("--height") + 1]) - height
        rows = rows + [[(0, 0, 0, 0)] * width for _ in range(pad)]
        height += pad
    if "--width" in opts:
        pad = int(opts[opts.index("--width") + 1]) - width
        rows = [list(row) + [(0, 0, 0, 0)] * pad for row in rows]
        width += pad
    write_png(out, width, height, rows)


if __name__ == "__main__":
    main(sys.argv[1:])
