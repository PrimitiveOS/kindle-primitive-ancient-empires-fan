#!/usr/bin/env python3
"""Draw an app icon on a white tile, 256 x 256, 8-bit gray: a black castle with a banner
(the second game), or with `shield` a shield with a cross (the first game).

Usage: python3 -I scripts/make-icon.py assets/icons/apps/ancient-empires.png
       python3 -I scripts/make-icon.py assets/icons/apps/ancient-empires-1.png shield
Then make the dark form with the launcher's tools/scripts/icon-forms.py.
Shapes are filled at 4x and averaged down, so the edges are anti-aliased. No packages needed.
"""
import struct
import sys
import zlib

S = 4
N = 256 * S
ink = bytearray(N * N)  # 1 where black


def rect(x0, y0, x1, y1, v=1):
    for y in range(int(y0 * S), int(y1 * S)):
        row = y * N
        for x in range(int(x0 * S), int(x1 * S)):
            ink[row + x] = v


def polygon(points, v=1):
    pts = [(x * S, y * S) for x, y in points]
    ys = [p[1] for p in pts]
    for y in range(int(min(ys)), int(max(ys)) + 1):
        cy = y + 0.5
        xs = []
        for i in range(len(pts)):
            (x0, y0), (x1, y1) = pts[i], pts[(i + 1) % len(pts)]
            if (y0 <= cy < y1) or (y1 <= cy < y0):
                xs.append(x0 + (cy - y0) * (x1 - x0) / (y1 - y0))
        xs.sort()
        for a, b in zip(xs[0::2], xs[1::2]):
            for x in range(int(a + 0.5), int(b + 0.5)):
                ink[y * N + x] = v


def disc(cx, cy, r, v=1):
    for y in range(int((cy - r) * S), int((cy + r) * S) + 1):
        for x in range(int((cx - r) * S), int((cx + r) * S) + 1):
            if (x / S - cx) ** 2 + (y / S - cy) ** 2 <= r * r:
                ink[y * N + x] = v


def merlons(x0, x1, y0, y1, width, gap):
    x = x0
    while x + width <= x1 + 0.01:
        rect(x, y0, x + width, y1)
        x += width + gap


def shield():
    polygon([(56, 40), (200, 40), (200, 128), (128, 224), (56, 128)])
    polygon([(72, 56), (184, 56), (184, 124), (128, 202), (72, 124)], 0)
    polygon([(84, 68), (172, 68), (172, 120), (128, 186), (84, 120)])
    rect(118, 68, 138, 190, 0)       # the cross, cut out
    rect(84, 100, 172, 120, 0)


def castle():
    # walls and towers
    rect(52, 132, 204, 214)              # curtain wall
    merlons(52, 204, 118, 132, 14, 9.6)  # its battlements
    rect(36, 92, 84, 214)                # left tower
    merlons(36, 84, 74, 92, 12, 6)
    rect(172, 92, 220, 214)              # right tower
    merlons(172, 220, 74, 92, 12, 6)
    rect(104, 100, 152, 132)             # keep
    merlons(104, 152, 84, 100, 12, 6)
    # gate: an arch cut out of the wall
    rect(110, 176, 146, 214, 0)
    disc(128, 176, 18, 0)
    # tower windows
    rect(55, 120, 65, 142, 0)
    rect(191, 120, 201, 142, 0)
    # banner on the keep
    rect(126, 30, 131, 84)
    polygon([(131, 32), (176, 44), (131, 58)])


if len(sys.argv) > 2 and sys.argv[2] == "shield":
    shield()
else:
    castle()

out = bytearray()
for y in range(256):
    out.append(0)  # filter: none
    for x in range(256):
        total = 0
        for sy in range(S):
            base = (y * S + sy) * N + x * S
            total += sum(ink[base:base + S])
        out.append(255 - round(255 * total / (S * S)))


def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 0, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(bytes(out), 9)) + chunk(b"IEND", b"")
with open(sys.argv[1], "wb") as f:
    f.write(png)
print(sys.argv[1])
