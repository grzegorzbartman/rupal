#!/usr/bin/env python3
"""Pixel difference of the content area (right of the sidebar) between the
pairs that scripts/rupal-ui/claro-compare.js wrote
(NN-<page>-drupal-reference.png, NN-<page>-rupal.png).

    scripts/rupal-ui/claro-diff.py [dir]

For each pair it crops the content region x 265..1280, y 0..800 (CSS pixels,
scaled by the device scale factor 2) and counts the pixels whose largest
channel difference is above 48 (of 255): anti-aliasing and sub-pixel shifts
below that are not counted. Prints a Markdown table, writes
NN-<page>-diff.png (changed pixels in red over a faded Rupal image), then the
table of measured values of measure.json (`*` marks a value that differs)."""
import json
import os
import sys

from PIL import Image, ImageChops

REGION = (265, 0, 1015, 800)  # x, y, width, height in CSS pixels
SCALE = 2
THRESHOLD = 48
PROPS = {
    "rect": "rect",
    "bgHex": "background",
    "colorHex": "color",
    "font-size": "font-size",
    "font-weight": "font-weight",
    "line-height": "line-height",
    "padding-top": "padding-top",
    "padding-left": "padding-left",
    "border-bottom": "border-bottom",
    "border-radius": "border-radius",
}

here = os.path.dirname(os.path.abspath(__file__))
d = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "..", "docs", "screenshots", "rupal", "claro")
rows = []
for name in sorted(os.listdir(d)):
    if not name.endswith("-rupal.png"):
        continue
    stem = name[: -len("-rupal.png")]
    ref = os.path.join(d, stem + "-drupal-reference.png")
    if not os.path.exists(ref):
        continue
    x, y, w, h = REGION
    box = (x * SCALE, y * SCALE, (x + w) * SCALE, (y + h) * SCALE)
    a = Image.open(ref).convert("RGB").crop(box)
    b = Image.open(os.path.join(d, name)).convert("RGB").crop(box)
    diff = ImageChops.difference(a, b)
    bands = diff.split()
    mx = ImageChops.lighter(ImageChops.lighter(bands[0], bands[1]), bands[2])
    mask = mx.point(lambda v: 255 if v > THRESHOLD else 0)
    changed = mask.histogram()[255]
    pct = 100.0 * changed / (mask.width * mask.height)
    faded = Image.blend(b, Image.new("RGB", b.size, (255, 255, 255)), 0.7)
    faded.paste((230, 20, 20), mask=mask)
    faded.save(os.path.join(d, stem + "-diff.png"), optimize=True)
    rows.append((stem, f"{w}x{h}", pct))
print("| Pair | Region (CSS px) | Pixels differing |")
print("|---|---|---|")
for stem, region, pct in rows:
    print(f"| {stem} | {region} | {pct:.2f}% |")

try:
    m = json.load(open(os.path.join(d, "measure.json")))
    elements = json.load(open(os.path.join(d, "elements.json")))
except (OSError, ValueError):
    m = None
if m and "drupal" in m and "rupal" in m:
    print()
    print("| Page | Element | Property | Drupal (reference) | Rupal |")
    print("|---|---|---|---|---|")
    for page, names in elements.items():
        for el in names:
            a = (m["drupal"].get(page) or {}).get(el)
            b = (m["rupal"].get(page) or {}).get(el)
            if a is None and b is None:
                continue
            a = a or {}
            b = b or {}
            for p, label in PROPS.items():
                va, vb = a.get(p, "-"), b.get(p, "-")
                if isinstance(va, list):
                    va = " ".join(str(v) for v in va)
                if isinstance(vb, list):
                    vb = " ".join(str(v) for v in vb)
                va = str(va).replace("|", "/")
                vb = str(vb).replace("|", "/")
                empty = lambda v: v in ("", "-", "0px") or v.startswith("0px none")
                if empty(va) and empty(vb):
                    continue
                if p == "bgHex" and va == vb == "#000000/0.00":
                    continue
                same = "" if va == vb else " *"
                print(f"| {page} | {el} | {label} | `{va}` | `{vb}`{same} |")
