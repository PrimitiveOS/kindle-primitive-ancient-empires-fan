#!/usr/bin/env python3
"""Make a Launcher tile from an Android release's own launcher icon.

Usage: python3 -I scripts/apk-icon.py <release.apk> <out.png>

The icon is the original game's art, so it is not kept in this repository: run
this at install time and copy the result into the app folder (`icon.png`).
It takes the largest `ic_launcher.png`, finds the pixel-art grid, and draws it
in grey on a white 256 x 256 tile at a whole-number scale, so it stays sharp.
Standard library only.
"""
import struct
import sys
import zipfile
import zlib


def decode(data):
    pos, idat = 8, b""
    while pos < len(data):
        length, = struct.unpack(">I", data[pos:pos + 4])
        kind, body = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            w, h, depth, color, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or color not in (2, 6) or interlace:
                raise SystemExit("expected an 8-bit RGB or RGBA picture without interlacing")
        elif kind == b"IDAT":
            idat += body
    bpp = 4 if color == 6 else 3
    raw, stride = zlib.decompress(idat), w * bpp
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        prev = line
    pixels = [[tuple(r[x * bpp:x * bpp + bpp]) + ((255,) if bpp == 3 else ()) for x in range(w)] for r in rows]
    return w, h, pixels


def grid(pixels, w, h):
    """The art pixel's size and where the grid starts, from where colours change.

    The releases scaled their pixel art by a fraction with smoothing (13.5
    screen pixels to an art pixel), so the grid is fitted to the colour edges."""
    edges = []
    for y in range(0, h, max(1, h // 24)):
        row = pixels[y]
        edges += [x for x in range(1, w) if sum(abs(row[x][i] - row[x - 1][i]) for i in range(3)) > 60]
    best = (0.0, w, 0.0)
    period = 8.0
    while period <= 32.0:
        offset = 0.0
        while offset < period:
            hits = 0
            for e in edges:
                d = (e - offset) % period
                if min(d, period - d) <= 1.0:
                    hits += 1
            score = hits / max(1, len(edges))
            # a coarser grid wins a tie: finer grids also fit the edges of coarse ones
            if score > best[0] + 0.02 or (score >= best[0] - 0.02 and period > best[1] and score > 0.9):
                best = (score, period, offset)
            offset += 0.5
        period += 0.5
    return best[1], best[2]


def main():
    apk, out = sys.argv[1], sys.argv[2]
    with zipfile.ZipFile(apk) as z:
        names = [n for n in z.namelist() if n.endswith("/ic_launcher.png") and n.startswith("res/")]
        best = max(names, key=lambda n: z.getinfo(n).file_size)
        w, h, px = decode(z.read(best))
    cell, offset = grid(px, w, h)
    aw = int((w - offset) / cell)
    ah = int((h - offset) / cell)
    centre = lambda i: min(w - 1, int(offset + (i + 0.5) * cell))
    art = [[px[centre(y)][centre(x)] for x in range(aw)] for y in range(ah)]
    scale = max(1, 240 // max(aw, ah))
    ox, oy = (256 - aw * scale) // 2, (256 - ah * scale) // 2
    tile = [[255] * 256 for _ in range(256)]
    for y in range(ah):
        for x in range(aw):
            r, g, b, a = art[y][x]
            luma = (r * 299 + g * 587 + b * 114) // 1000
            v = (luma * a + 255 * (255 - a)) // 255
            for yy in range(oy + y * scale, oy + (y + 1) * scale):
                tile[yy][ox + x * scale:ox + (x + 1) * scale] = [v] * scale
    raw = b"".join(b"\0" + bytes(row) for row in tile)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 0, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    with open(out, "wb") as f:
        f.write(png)
    print(f"{out}: {best}, art {aw}x{ah} ({cell} px each) at {scale}x")


main()
