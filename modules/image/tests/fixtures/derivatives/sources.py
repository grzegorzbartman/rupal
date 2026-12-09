"""Source images of the derivative fixtures.

Usage: python3 -I sources.py <drupal source dir> <out dir>

Writes 12 source images: synthetic ones (smooth gradients and shapes, so that the
decoded derivatives stay small in the repository) in each format GD reads, and
four images of the Drupal source. Deterministic (no random numbers).
"""
import math
import os
import shutil
import sys

from PIL import Image, ImageDraw


def gradient(w, h, mode="RGB"):
    img = Image.new(mode, (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            r = int(127 + 127 * math.sin(x / w * 6.2 + y / h * 1.3))
            g = int(127 + 127 * math.sin(y / h * 4.1 + 1.0))
            b = int(255 * (x + y) / (w + h))
            if mode == "RGBA":
                # Opaque center, transparent corners, a smooth ramp between.
                d = math.hypot(x - w / 2, y - h / 2) / math.hypot(w / 2, h / 2)
                a = max(0, min(255, int(255 * (1.3 - 1.6 * d))))
                px[x, y] = (r, g, b, a)
            else:
                px[x, y] = (r, g, b)
    return img


def shapes(img):
    d = ImageDraw.Draw(img)
    w, h = img.size
    d.ellipse((w * 0.1, h * 0.1, w * 0.45, h * 0.6), fill=(250, 240, 40) if img.mode == "RGB" else (250, 240, 40, 255))
    d.rectangle((w * 0.55, h * 0.3, w * 0.9, h * 0.85), fill=(20, 60, 160) if img.mode == "RGB" else (20, 60, 160, 200))
    d.line((0, h - 1, w - 1, 0), fill=(255, 255, 255) if img.mode == "RGB" else (255, 255, 255, 255), width=max(1, w // 100))
    return img


def main():
    drupal, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    shapes(gradient(1600, 1000)).save(os.path.join(out, "img-photo.jpg"), quality=85)
    shapes(gradient(640, 960)).save(os.path.join(out, "img-portrait.jpg"), quality=85)
    shapes(gradient(500, 400, "RGBA")).save(os.path.join(out, "img-alpha.png"))
    shapes(gradient(300, 200)).convert("P", palette=Image.ADAPTIVE, colors=64).save(os.path.join(out, "img-palette.gif"))
    shapes(gradient(1200, 400)).save(os.path.join(out, "img-banner.webp"), quality=80)
    shapes(gradient(2000, 300)).save(os.path.join(out, "img-wide.png"))
    shapes(gradient(64, 48)).save(os.path.join(out, "img-small.png"))
    shapes(gradient(150, 150)).convert("L").save(os.path.join(out, "img-gray.png"))
    for src, name in (
        ("core/modules/image/sample.png", "img-sample.png"),
        ("core/misc/druplicon.png", "img-druplicon.png"),
        ("core/modules/image/tests/fixtures/example_1.jpeg", "img-example.jpeg"),
        ("core/tests/fixtures/files/image-1.png", "img-image1.png"),
    ):
        shutil.copyfile(os.path.join(drupal, src), os.path.join(out, name))


if __name__ == "__main__":
    main()
