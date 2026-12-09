#!/usr/bin/env python3
"""Rupal's demo pictures: flat, top-down
illustrations of dishes and kitchen scenes, drawn from shapes with a fixed
seed, so every run writes the same files. Nothing is taken from a photo or
from Drupal's Umami content.

  python3 scripts/rupal-ui/demo-images.py modules/demo_umami/content/file

Writes `<name>.jpg` (1200x800, the 3:2 pictures of recipes and articles)
and `banner-kitchen.jpg` (2100x900, the 7:3 banner).
"""

import math
import os
import random
import sys

from PIL import Image, ImageDraw, ImageFilter

S = 2  # supersampling


def rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def shade(c, f):
    return tuple(max(0, min(255, int(v * f))) for v in c)


def table(d, w, h, base, rnd, kind="wood"):
    d.rectangle([0, 0, w, h], fill=base)
    if kind == "wood":
        y = 0
        while y < h:
            ph = rnd.randint(110, 170) * S
            c = shade(base, rnd.uniform(0.92, 1.06))
            d.rectangle([0, y, w, y + ph], fill=c)
            d.line([0, y, w, y], fill=shade(base, 0.8), width=2 * S)
            for _ in range(6):
                gy = y + rnd.randint(10, max(11, ph - 10))
                d.line([0, gy, w, gy + rnd.randint(-8, 8) * S], fill=shade(c, 0.95), width=S)
            y += ph
    elif kind == "linen":
        for x in range(0, w, 14 * S):
            d.line([x, 0, x, h], fill=shade(base, 0.97), width=S)
        for y in range(0, h, 14 * S):
            d.line([0, y, w, y], fill=shade(base, 0.97), width=S)
    elif kind == "tiles":
        t = 120 * S
        for x in range(0, w, t):
            for y in range(0, h, t):
                d.rectangle([x, y, x + t, y + t], outline=shade(base, 0.9), width=3 * S)


def shadow(img, box, radius=30, offset=(14, 18), alpha=90, ellipse=True):
    layer = Image.new("L", img.size, 0)
    ld = ImageDraw.Draw(layer)
    b = [box[0] + offset[0] * S, box[1] + offset[1] * S, box[2] + offset[0] * S, box[3] + offset[1] * S]
    if ellipse:
        ld.ellipse(b, fill=alpha)
    else:
        ld.rounded_rectangle(b, radius=24 * S, fill=alpha)
    layer = layer.filter(ImageFilter.GaussianBlur(radius * S // 2))
    img.paste((20, 15, 10), (0, 0), layer)


def plate(img, d, cx, cy, r, color=(250, 248, 243), rim=None):
    shadow(img, [cx - r, cy - r, cx + r, cy + r])
    d = ImageDraw.Draw(img)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=color)
    rim = rim or shade(color, 0.93)
    d.ellipse([cx - r * 0.8, cy - r * 0.8, cx + r * 0.8, cy + r * 0.8], fill=rim)
    d.ellipse([cx - r * 0.78, cy - r * 0.78, cx + r * 0.78, cy + r * 0.78], fill=color)
    return d


def blob(d, cx, cy, rx, ry, color, rnd, points=14):
    pts = []
    for i in range(points):
        a = 2 * math.pi * i / points
        k = rnd.uniform(0.82, 1.12)
        pts.append((cx + math.cos(a) * rx * k, cy + math.sin(a) * ry * k))
    d.polygon(pts, fill=color)


def leaf(d, cx, cy, size, angle, color):
    pts = []
    for i in range(24):
        t = i / 23 * math.pi
        x = math.cos(t) * size
        y = math.sin(t) * size * 0.38
        pts.append((x, y))
    pts += [(x, -y) for x, y in reversed(pts)]
    ca, sa = math.cos(angle), math.sin(angle)
    d.polygon([(cx + x * ca - y * sa, cy + x * sa + y * ca) for x, y in pts], fill=color)
    d.line([(cx - size * ca, cy - size * sa), (cx + size * ca, cy + size * sa)], fill=shade(color, 0.8), width=max(1, S))


def citrus(d, cx, cy, r, color):
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=shade(color, 0.85))
    d.ellipse([cx - r * 0.9, cy - r * 0.9, cx + r * 0.9, cy + r * 0.9], fill=(250, 245, 220))
    d.ellipse([cx - r * 0.82, cy - r * 0.82, cx + r * 0.82, cy + r * 0.82], fill=color)
    for i in range(8):
        a = 2 * math.pi * i / 8
        d.line([cx, cy, cx + math.cos(a) * r * 0.82, cy + math.sin(a) * r * 0.82], fill=(250, 245, 220), width=2 * S)


def spoon(d, x, y, length, color=(190, 190, 195)):
    d.rounded_rectangle([x - 8 * S, y, x + 8 * S, y + length], radius=8 * S, fill=color)
    d.ellipse([x - 32 * S, y - 70 * S, x + 32 * S, y + 10 * S], fill=color)


def fork(d, x, y, length, color=(190, 190, 195)):
    d.rounded_rectangle([x - 8 * S, y, x + 8 * S, y + length], radius=8 * S, fill=color)
    d.rounded_rectangle([x - 26 * S, y - 20 * S, x + 26 * S, y + 14 * S], radius=10 * S, fill=color)
    for i in range(4):
        fx = x - 22 * S + i * 15 * S
        d.rounded_rectangle([fx - 3 * S, y - 90 * S, fx + 3 * S, y - 10 * S], radius=3 * S, fill=color)


def napkin(img, box, color):
    shadow(img, box, ellipse=False, alpha=50)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(box, radius=10 * S, fill=color)
    d.line([box[0], (box[1] + box[3]) // 2, box[2], (box[1] + box[3]) // 2], fill=shade(color, 0.9), width=3 * S)
    return d


def scatter(d, rnd, w, h, colors, n, rmin, rmax, avoid=None):
    for _ in range(n):
        x, y = rnd.uniform(0, w), rnd.uniform(0, h)
        if avoid and math.hypot(x - avoid[0], y - avoid[1]) < avoid[2]:
            continue
        r = rnd.uniform(rmin, rmax) * S
        d.ellipse([x - r, y - r, x + r, y + r], fill=rnd.choice(colors))


def dish(name, w, h, spec):
    rnd = random.Random(name)
    W, H = w * S, h * S
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    table(d, W, H, rgb(spec["table"]), rnd, spec.get("surface", "wood"))
    cx, cy, r = W * spec.get("x", 0.5), H * 0.5, H * spec.get("r", 0.36)
    if "napkin" in spec:
        d = napkin(img, [cx + r * 0.6, cy - r * 1.15, cx + r * 1.7, cy + r * 1.15], rgb(spec["napkin"]))
        fork(d, cx + r * 1.15, cy - r * 0.3, int(r * 1.1))
    d = plate(img, d, cx, cy, r, rgb(spec.get("plate", "#faf8f3")))
    food = [rgb(c) for c in spec["food"]]
    if spec.get("soup"):
        d.ellipse([cx - r * 0.74, cy - r * 0.74, cx + r * 0.74, cy + r * 0.74], fill=food[0])
        for i in range(3):
            a = rnd.uniform(0, 6.28)
            rr = r * rnd.uniform(0.1, 0.4)
            d.arc([cx - rr, cy - rr, cx + rr, cy + rr], math.degrees(a), math.degrees(a) + 200, fill=rgb("#fff4e0"), width=5 * S)
        scatter(d, rnd, W, H, food[1:], 60, 4, 8, None) if False else None
        for _ in range(40):
            a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.65)
            x, y = cx + math.cos(a) * rr, cy + math.sin(a) * rr
            d.ellipse([x - 5 * S, y - 3 * S, x + 5 * S, y + 3 * S], fill=rnd.choice(food[1:]))
    else:
        for _ in range(spec.get("pieces", 9)):
            a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.45)
            x, y = cx + math.cos(a) * rr, cy + math.sin(a) * rr
            s = r * rnd.uniform(0.14, 0.3)
            blob(d, x, y, s, s * rnd.uniform(0.6, 1.0), rnd.choice(food), rnd)
        for _ in range(spec.get("bits", 30)):
            a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.6)
            x, y = cx + math.cos(a) * rr, cy + math.sin(a) * rr
            s = rnd.uniform(4, 10) * S
            d.ellipse([x - s, y - s, x + s, y + s], fill=rnd.choice(food))
    for _ in range(spec.get("herbs", 6)):
        a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.55)
        leaf(d, cx + math.cos(a) * rr, cy + math.sin(a) * rr, rnd.uniform(14, 24) * S, rnd.uniform(0, 3.14), rgb(spec.get("herb", "#4e8a3a")))
    for side in spec.get("sides", []):
        sx, sy = W * side[1], H * side[2]
        if side[0] == "citrus":
            citrus(d, sx, sy, 60 * S, rgb(side[3]))
        elif side[0] == "spoon":
            spoon(d, sx, sy, int(H * 0.3))
        elif side[0] == "bowl":
            plate(img, d, sx, sy, 90 * S, rgb(side[3]))
            d = ImageDraw.Draw(img)
            d.ellipse([sx - 60 * S, sy - 60 * S, sx + 60 * S, sy + 60 * S], fill=rgb(side[4]))
        elif side[0] == "leaves":
            for i in range(7):
                leaf(d, sx + rnd.uniform(-60, 60) * S, sy + rnd.uniform(-60, 60) * S, 34 * S, rnd.uniform(0, 3.14), rgb(side[3]))
        elif side[0] == "glass":
            shadow(img, [sx - 80 * S, sy - 80 * S, sx + 80 * S, sy + 80 * S])
            d = ImageDraw.Draw(img)
            d.ellipse([sx - 80 * S, sy - 80 * S, sx + 80 * S, sy + 80 * S], fill=(235, 240, 242))
            d.ellipse([sx - 66 * S, sy - 66 * S, sx + 66 * S, sy + 66 * S], fill=rgb(side[3]))
            d.ellipse([sx - 30 * S, sy - 50 * S, sx + 10 * S, sy - 30 * S], fill=shade(rgb(side[3]), 1.25))
    return img.resize((w, h), Image.LANCZOS)


def scene(name, w, h, spec):
    """Kitchen scenes of the articles: jars, herbs, bread, cups, a pan."""
    rnd = random.Random(name)
    W, H = w * S, h * S
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    table(d, W, H, rgb(spec["table"]), rnd, spec.get("surface", "wood"))
    for item in spec["items"]:
        kind, x, y = item[0], W * item[1], H * item[2]
        if kind == "jar":
            r = 110 * S
            shadow(img, [x - r, y - r, x + r, y + r])
            d = ImageDraw.Draw(img)
            d.ellipse([x - r, y - r, x + r, y + r], fill=(225, 232, 230))
            d.ellipse([x - r * 0.86, y - r * 0.86, x + r * 0.86, y + r * 0.86], fill=rgb(item[3]))
            for _ in range(50):
                a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.8)
                px, py = x + math.cos(a) * rr, y + math.sin(a) * rr
                d.ellipse([px - 5 * S, py - 5 * S, px + 5 * S, py + 5 * S], fill=shade(rgb(item[3]), rnd.uniform(0.75, 1.2)))
            d.arc([x - r * 0.7, y - r * 0.7, x + r * 0.7, y + r * 0.7], 200, 250, fill=(255, 255, 255), width=6 * S)
        elif kind == "herbs":
            for i in range(14):
                leaf(d, x + rnd.uniform(-90, 90) * S, y + rnd.uniform(-90, 90) * S, rnd.uniform(26, 42) * S, rnd.uniform(0, 3.14), shade(rgb(item[3]), rnd.uniform(0.85, 1.15)))
        elif kind == "bread":
            rx, ry = 220 * S, 130 * S
            shadow(img, [x - rx, y - ry, x + rx, y + ry])
            d = ImageDraw.Draw(img)
            d.ellipse([x - rx, y - ry, x + rx, y + ry], fill=rgb("#b87333"))
            d.ellipse([x - rx * 0.92, y - ry * 0.88, x + rx * 0.92, y + ry * 0.88], fill=rgb("#c98a45"))
            for i in range(4):
                sx = x - rx * 0.6 + i * rx * 0.4
                d.line([sx - 30 * S, y - ry * 0.5, sx + 30 * S, y + ry * 0.5], fill=rgb("#e8c48a"), width=10 * S)
            scatter(d, rnd, W, H, [rgb("#f3ead8")], 40, 2, 5)
        elif kind == "cup":
            r = 90 * S
            shadow(img, [x - r, y - r, x + r, y + r])
            d = ImageDraw.Draw(img)
            d.ellipse([x + r * 0.7, y - 30 * S, x + r * 1.35, y + 30 * S], outline=rgb(item[4]), width=14 * S)
            d.ellipse([x - r, y - r, x + r, y + r], fill=rgb(item[4]))
            d.ellipse([x - r * 0.8, y - r * 0.8, x + r * 0.8, y + r * 0.8], fill=rgb(item[3]))
            d.ellipse([x - r * 0.3, y - r * 0.2, x + r * 0.1, y + r * 0.1], fill=shade(rgb(item[3]), 1.3))
        elif kind == "pan":
            r = 230 * S
            d.rounded_rectangle([x + r * 0.9, y - 22 * S, x + r * 2.0, y + 22 * S], radius=20 * S, fill=(50, 50, 55))
            shadow(img, [x - r, y - r, x + r, y + r])
            d = ImageDraw.Draw(img)
            d.ellipse([x - r, y - r, x + r, y + r], fill=(55, 55, 60))
            d.ellipse([x - r * 0.88, y - r * 0.88, x + r * 0.88, y + r * 0.88], fill=(75, 75, 80))
            for _ in range(14):
                a, rr = rnd.uniform(0, 6.28), r * rnd.uniform(0, 0.6)
                s = r * rnd.uniform(0.1, 0.2)
                blob(d, x + math.cos(a) * rr, y + math.sin(a) * rr, s, s * 0.8, rgb(rnd.choice(item[3])), rnd)
        elif kind == "pumpkin":
            r = 120 * S * item[4]
            shadow(img, [x - r, y - r, x + r, y + r])
            d = ImageDraw.Draw(img)
            for i in range(6):
                a = 2 * math.pi * i / 6
                d.ellipse([x + math.cos(a) * r * 0.3 - r * 0.7, y + math.sin(a) * r * 0.3 - r * 0.7, x + math.cos(a) * r * 0.3 + r * 0.7, y + math.sin(a) * r * 0.3 + r * 0.7], fill=shade(rgb(item[3]), 0.92 + i * 0.02))
            d.ellipse([x - r * 0.12, y - r * 0.12, x + r * 0.12, y + r * 0.12], fill=rgb("#5b4a2a"))
        elif kind == "leaves":
            for i in range(9):
                leaf(d, x + rnd.uniform(-160, 160) * S, y + rnd.uniform(-120, 120) * S, rnd.uniform(30, 50) * S, rnd.uniform(0, 3.14), rgb(rnd.choice(item[3])))
        elif kind == "citrus":
            citrus(d, x, y, 70 * S, rgb(item[3]))
        elif kind == "board":
            bw, bh = 300 * S, 200 * S
            shadow(img, [x - bw, y - bh, x + bw, y + bh], ellipse=False, alpha=60)
            d = ImageDraw.Draw(img)
            d.rounded_rectangle([x - bw, y - bh, x + bw, y + bh], radius=30 * S, fill=rgb("#d9b483"))
            d.ellipse([x + bw * 0.82, y - 14 * S, x + bw * 0.92, y + 14 * S], fill=rgb(spec["table"]))
    return img.resize((w, h), Image.LANCZOS)


DISHES = {
    "squash-soup": {"table": "#8a6a4f", "soup": True, "food": ["#e58a2e", "#6b8f3a", "#d9c27a", "#f2d49b"], "napkin": "#e8e1d3", "sides": [("citrus", 0.13, 0.25, "#f0c419")]},
    "lemon-chicken": {"table": "#6f5643", "food": ["#d9a25b", "#c78a3e", "#f2cf63", "#b5522f", "#e8b86a"], "napkin": "#3b5b7a", "sides": [("citrus", 0.12, 0.75, "#f0d419"), ("leaves", 0.14, 0.25, "#3f7a35")]},
    "mushroom-risotto": {"table": "#4d4a47", "surface": "linen", "food": ["#efe6cf", "#e6dcc0", "#8a6f55", "#4b7a3a", "#a58b6c"], "pieces": 14, "napkin": "#a33b2f"},
    "chickpea-curry": {"table": "#2f4b47", "food": ["#d9822b", "#c9662a", "#e8c06a", "#c23a2b"], "plate": "#f4efe6", "napkin": "#e9c46a", "sides": [("bowl", 0.14, 0.72, "#f4efe6", "#f6f1e7")]},
    "apple-crumble": {"table": "#7a5a45", "food": ["#c98a45", "#e0b070", "#b55a3a", "#f3e2c0"], "pieces": 12, "herbs": 0, "plate": "#3d6e8f", "sides": [("spoon", 0.15, 0.3), ("bowl", 0.85, 0.75, "#faf8f3", "#f8efd9")]},
    "oat-cookies": {"table": "#d9cdb8", "surface": "linen", "food": ["#6b4226", "#8a5a36", "#c9a06a", "#3b2414"], "pieces": 7, "herbs": 0, "plate": "#ffffff", "sides": [("glass", 0.84, 0.3, "#f7f4ee")]},
    "garden-salad": {"table": "#9b7b5f", "food": ["#6fae45", "#4b8a32", "#d94f3a", "#f2e6a0", "#a8d26a"], "pieces": 14, "herb": "#2f6b2a", "napkin": "#f2efe8", "sides": [("citrus", 0.13, 0.22, "#f29b1a")]},
    "berry-smoothie": {"table": "#e7ddd0", "surface": "tiles", "food": ["#9b2f5a", "#5b3a8a", "#d9566e", "#f2e6ee"], "soup": True, "plate": "#ffffff", "sides": [("glass", 0.15, 0.3, "#b23a6a"), ("leaves", 0.85, 0.75, "#3f7a35")]},
}

SCENES = {
    "pantry-staples": {"table": "#7d5e45", "items": [("jar", 0.22, 0.3, "#e0b84a"), ("jar", 0.5, 0.28, "#c45a2a"), ("jar", 0.78, 0.32, "#efe6cf"), ("jar", 0.33, 0.72, "#7a4a2a"), ("jar", 0.66, 0.72, "#e6c38a")]},
    "fresh-herbs": {"table": "#e9e3d6", "surface": "linen", "items": [("herbs", 0.25, 0.4, "#3f7a35"), ("herbs", 0.55, 0.6, "#5e9b3d"), ("herbs", 0.8, 0.35, "#2f5e2a"), ("citrus", 0.15, 0.78, "#f0d419")]},
    "home-bread": {"table": "#5a4636", "items": [("board", 0.5, 0.5), ("bread", 0.5, 0.5), ("herbs", 0.12, 0.2, "#6f8f3a")]},
    "autumn-market": {"table": "#6b4d3a", "items": [("leaves", 0.5, 0.5, ["#c8642a", "#e0a03a", "#a33b2f"]), ("pumpkin", 0.3, 0.45, "#e07a2a", 1.0), ("pumpkin", 0.68, 0.6, "#d9a23a", 0.8), ("pumpkin", 0.82, 0.25, "#b5522f", 0.6)]},
    "one-pan": {"table": "#3d4a52", "items": [("pan", 0.38, 0.5, ["#d9822b", "#4b8a32", "#c23a2b", "#f2cf63"]), ("herbs", 0.85, 0.75, "#4b8a32")]},
    "warm-drinks": {"table": "#8a6a4f", "items": [("cup", 0.25, 0.35, "#5a3520", "#f4efe6"), ("cup", 0.6, 0.6, "#c58a3a", "#2f4b47"), ("cup", 0.85, 0.28, "#7a3a2a", "#e9c46a")]},
}

BANNER = {"table": "#5a4636", "items": [("board", 0.5, 0.5), ("bread", 0.42, 0.48), ("citrus", 0.66, 0.42, "#f0d419"), ("herbs", 0.75, 0.66, "#3f7a35"), ("jar", 0.15, 0.3, "#e0b84a"), ("jar", 0.88, 0.25, "#c45a2a"), ("cup", 0.13, 0.75, "#5a3520", "#f4efe6")]}


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    for name, spec in DISHES.items():
        dish(name, 1200, 800, spec).save(os.path.join(out, f"{name}.jpg"), quality=78, optimize=True, progressive=True)
    for name, spec in SCENES.items():
        scene(name, 1200, 800, spec).save(os.path.join(out, f"{name}.jpg"), quality=78, optimize=True, progressive=True)
    scene("banner-kitchen", 2100, 900, BANNER).save(os.path.join(out, "banner-kitchen.jpg"), quality=75, optimize=True, progressive=True)


if __name__ == "__main__":
    main()
