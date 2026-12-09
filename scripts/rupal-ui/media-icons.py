#!/usr/bin/env python3
"""Draws Rupal's media type icons.

`media_install()` copies the type icons into `media.settings:icon_base_uri`
(`public://media-icons/generic`). Drupal ships them in
`core/modules/media/images/icons`; Rupal draws its own with the same file
names (`audio.png`, `generic.png`, `no-thumbnail.png`, `video.png`, 180 x 180
RGBA), so media entities and config keep the same URIs.

Usage: python3 scripts/rupal-ui/media-icons.py crates/rupal-installer/files/media-icons
"""
import math
import struct
import sys
import zlib
from pathlib import Path

SIZE = 180
BG = (0xE8, 0xEB, 0xF2, 255)      # Rupal neutral 100
FG = (0x3B, 0x4A, 0x6B, 255)      # Rupal neutral 700
ACCENT = (0x2F, 0x5B, 0xD3, 255)  # Rupal blue 600


def png(pixels):
    raw = b"".join(b"\x00" + bytes(c for px in row for c in px) for row in pixels)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def canvas():
    px = [[(0, 0, 0, 0)] * SIZE for _ in range(SIZE)]
    # A rounded square background.
    r = 22
    for y in range(SIZE):
        for x in range(SIZE):
            dx = max(r - x, 0, x - (SIZE - 1 - r))
            dy = max(r - y, 0, y - (SIZE - 1 - r))
            if dx * dx + dy * dy <= r * r:
                px[y][x] = BG
    return px


def fill(px, test, color):
    for y in range(SIZE):
        for x in range(SIZE):
            if test(x + 0.5, y + 0.5):
                px[y][x] = color


def generic():
    px = canvas()
    # A sheet with a folded corner and three text lines.
    fill(px, lambda x, y: 50 <= x <= 130 and 34 <= y <= 146 and not (x > 106 and y < 34 + (x - 106)), FG)
    fill(px, lambda x, y: 108 <= x <= 130 and 36 <= y <= 58 and y >= 36 + (x - 108), BG)
    for top in (74, 96, 118):
        fill(px, lambda x, y, t=top: 64 <= x <= 116 and t <= y <= t + 8, BG)
    return px


def audio():
    px = canvas()
    # A note: two heads and a beam.
    fill(px, lambda x, y: (x - 66) ** 2 / 1.4 + (y - 126) ** 2 <= 260, FG)
    fill(px, lambda x, y: (x - 122) ** 2 / 1.4 + (y - 112) ** 2 <= 260, FG)
    fill(px, lambda x, y: 76 <= x <= 84 and 50 <= y <= 126, FG)
    fill(px, lambda x, y: 132 <= x <= 140 and 36 <= y <= 112, FG)
    fill(px, lambda x, y: 76 <= x <= 140 and 36 + (140 - x) * 14 / 64 <= y <= 52 + (140 - x) * 14 / 64, FG)
    return px


def video():
    px = canvas()
    # A play button.
    fill(px, lambda x, y: (x - 90) ** 2 + (y - 90) ** 2 <= 56 ** 2, ACCENT)
    fill(px, lambda x, y: x >= 74 and abs(y - 90) <= (118 - x) * 0.62, BG)
    return px


def no_thumbnail():
    px = canvas()
    # A picture frame with a mountain, crossed out.
    fill(px, lambda x, y: 36 <= x <= 144 and 48 <= y <= 132 and not (44 <= x <= 136 and 56 <= y <= 124), FG)
    fill(px, lambda x, y: 44 <= x <= 136 and y <= 124 and y >= 124 - (40 - abs(x - 80)) * 1.2, FG)
    fill(px, lambda x, y: (x - 116) ** 2 + (y - 74) ** 2 <= 81, FG)
    d = 1 / math.sqrt(2)
    fill(px, lambda x, y: abs((x - 90) * d - (y - 90) * d) <= 6 and (x - 90) ** 2 + (y - 90) ** 2 <= 76 ** 2, ACCENT)
    return px


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, draw in [("audio", audio), ("generic", generic), ("no-thumbnail", no_thumbnail), ("video", video)]:
        (out / f"{name}.png").write_bytes(png(draw()))


if __name__ == "__main__":
    main()
