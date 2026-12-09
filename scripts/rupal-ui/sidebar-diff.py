#!/usr/bin/env python3
"""Pixel difference of the sidebar region between the pairs that
scripts/rupal-ui/sidebar-compare.js wrote (NN-<state>-drupal-reference.png,
NN-<state>-rupal.png).

    scripts/rupal-ui/sidebar-diff.py [dir]

For each pair it crops the sidebar region (in CSS pixels, scaled by the
device scale factor 2), and counts the pixels whose largest channel
difference is above 48 (of 255): anti-aliasing and sub-pixel shifts below
that are not counted. Prints a Markdown table and writes
NN-<state>-diff.png (changed pixels in red over a faded Rupal image)."""
import os
import sys

from PIL import Image, ImageChops

# State: (x, y, width, height) of the region in CSS pixels.
REGIONS = {
    "expanded": (0, 0, 265, 800),
    "submenu-structure": (0, 0, 521, 800),
    "collapsed": (0, 0, 73, 800),
    "hover-active": (0, 0, 265, 800),
    "mobile-drawer": (0, 0, 390, 844),
    "collapsed-tooltip": (0, 0, 130, 800),
    "collapsed-flyout": (0, 0, 329, 800),
    "focus": (0, 0, 265, 800),
}
# Parts of a region that show the page, not the sidebar: not counted
# (x, y, width, height in CSS pixels; the tooltip state's region is the
# collapsed sidebar and the tooltip next to it).
PAGE = {
    "collapsed-tooltip": [(73, 0, 57, 117), (73, 155, 57, 645), (128, 117, 2, 38)],
}
SCALE = 2
THRESHOLD = 48

here = os.path.dirname(os.path.abspath(__file__))
d = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "..", "docs", "screenshots", "rupal", "sidebar")
rows = []
for name in sorted(os.listdir(d)):
    if not name.endswith("-rupal.png"):
        continue
    stem = name[: -len("-rupal.png")]
    ref = os.path.join(d, stem + "-drupal-reference.png")
    if not os.path.exists(ref):
        continue
    state = stem.split("-", 1)[1]
    x, y, w, h = REGIONS.get(state, (0, 0, 265, 800))
    box = (x * SCALE, y * SCALE, (x + w) * SCALE, (y + h) * SCALE)
    a = Image.open(ref).convert("RGB").crop(box)
    b = Image.open(os.path.join(d, name)).convert("RGB").crop(box)
    diff = ImageChops.difference(a, b)
    bands = diff.split()
    mx = ImageChops.lighter(ImageChops.lighter(bands[0], bands[1]), bands[2])
    mask = mx.point(lambda v: 255 if v > THRESHOLD else 0)
    total = mask.width * mask.height
    for px, py, pw, ph in PAGE.get(state, []):
        mask.paste(0, ((px - x) * SCALE, (py - y) * SCALE, (px - x + pw) * SCALE, (py - y + ph) * SCALE))
        total -= pw * ph * SCALE * SCALE
    changed = mask.histogram()[255]
    pct = 100.0 * changed / total
    faded = Image.blend(b, Image.new("RGB", b.size, (255, 255, 255)), 0.7)
    faded.paste((230, 20, 20), mask=mask)
    faded.save(os.path.join(d, stem + "-diff.png"), optimize=True)
    rows.append((stem, f"{w}x{h}", pct))
print("| Pair | Region (CSS px) | Pixels differing |")
print("|---|---|---|")
for stem, region, pct in rows:
    print(f"| {stem} | {region} | {pct:.2f}% |")

# The measured values of measure.json (sidebar-compare.js), Drupal vs Rupal.
CHECKS = [
    ("expanded", "sidebar", ["rect", "bgHex", "font-family", "transition"]),
    ("expanded", "edge", ["border-right"]),
    ("expanded", "logo", ["rect", "border-radius"]),
    ("expanded", "item", ["rect", "colorHex", "font-size", "font-weight", "font-variation-settings", "line-height", "padding-top", "padding-left", "gap", "border-radius"]),
    ("expanded", "icon", ["rect"]),
    ("expanded", "active", ["bgHex", "colorHex"]),
    ("expanded", "chevron", ["rect"]),
    ("expanded", "footer", ["rect", "border-top"]),
    ("expanded", "collapse", ["rect", "border-top", "border-radius"]),
    ("hover", "item", ["bgHex", "colorHex", "outline"]),
    ("focus", "item", ["bgHex", "colorHex", "outline"]),
    ("submenu", "parent", ["colorHex", "outline"]),
    ("submenu", "flyout", ["rect", "bgHex", "padding-top", "box-shadow"]),
    ("submenu", "flyoutTitle", ["rect", "colorHex", "font-size", "line-height", "padding-left"]),
    ("submenu", "subItem", ["rect", "font-size", "padding-left"]),
    ("collapsed", "sidebar", ["rect"]),
    ("collapsed", "item", ["rect"]),
    ("collapsedHover", "tooltip", ["rect", "bgHex", "colorHex", "font-size", "font-weight", "padding-left", "border-radius"]),
    ("mobileClosed", "bar", ["rect", "bgHex"]),
    ("mobileOpen", "sidebar", ["rect", "transition"]),
    ("mobileOpen", "overlay", ["rect", "bgHex"]),
]
try:
    import json

    m = json.load(open(os.path.join(d, "measure.json")))
except (OSError, ValueError):
    m = None
if m and "drupal" in m and "rupal" in m:
    print()
    print("| State | Element | Property | Drupal (reference) | Rupal |")
    print("|---|---|---|---|---|")
    for state, el, props in CHECKS:
        a = (m["drupal"].get(state) or {}).get(el) or {}
        b = (m["rupal"].get(state) or {}).get(el) or {}
        for p in props:
            va, vb = a.get(p, "-"), b.get(p, "-")
            if isinstance(va, list):
                va = " ".join(str(v) for v in va)
            if isinstance(vb, list):
                vb = " ".join(str(v) for v in vb)
            va = str(va).replace("|", "/")
            vb = str(vb).replace("|", "/")
            same = "" if va == vb else " *"
            print(f"| {state} | {el} | {p} | `{va}` | `{vb}`{same} |")
