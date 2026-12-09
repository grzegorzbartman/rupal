#!/usr/bin/env python3
"""The image widget's `max_resolution`/`min_resolution`, one side.

    resolution_journey.py --base <url> --host <host> --out <report.json>
        [--php-site <sites dir>] [--files <public files dir>]

Needs an `article` type whose `field_image` (`image_image` widget) has max_resolution 50x50,
min_resolution 20x20 and no max_filesize. PHP side: a `standard` scratch site only: `settings-setup.php`, then the three settings with `drush php:eval`; with `--php-site`
the script refuses to run unless `<docroot>/sites/<dir>` exists. Rupal side:
`crates/rupal-cli/tests/image_forms.rs` sets the same settings on a `standard` site and asserts
the facts this script records.

Records: the help text line of the dimensions, the no-JS Upload of a 100x80 PNG (status
messages, the dimensions of the saved file), the Upload of a 10x30 PNG (error messages).
"""

import argparse
import json
import os
import re
import struct
import sys
import zlib

import requests


def png(w, h):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    raw = b"".join(b"\x00" + bytes(v for x in range(w) for v in (x % 256, y % 256, 128)) for y in range(h))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def text(html):
    return re.sub(r"\s+", " ", re.sub(r"(?s)<[^>]+>", " ", html)).strip()


def hidden(html, form_id):
    start = html.find(f'value="{form_id}"')
    form = html[html.rfind("<form", 0, start):html.find("</form>", start)]
    return dict(re.findall(r'name="(form_build_id|form_token|form_id)" value="([^"]*)"', form))


def messages(html):
    return re.findall(r"(The (?:resized )?image (?:was resized|is too small|exceeds)[^<]*(?:<em class=\"placeholder\">[^<]*</em>[^<]*)*)", html)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--php-site")
    ap.add_argument("--docroot", default="/home/dev/rupal-ref/web")
    a = ap.parse_args()
    if a.php_site and not os.path.isdir(os.path.join(a.docroot, "sites", a.php_site)):
        sys.exit(f"refused: sites/{a.php_site} does not exist")
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    page = s.get(a.base + "/user/login").text
    r = s.post(a.base + "/user/login", data={**hidden(page, "user_login_form"), "name": "admin",
                                             "pass": "admin", "op": "Log in"}, allow_redirects=False)
    assert r.status_code in (302, 303), r.status_code
    report = {}
    page = s.get(a.base + "/node/add/article").text
    m = re.search(r"Images [^<]*(?:<strong>[^<]*</strong>[^<]*)+", page)
    report["help"] = m.group(0).strip() if m else None
    for name, (w, h) in (("big", (100, 80)), ("small", (10, 30))):
        page = s.get(a.base + "/node/add/article").text
        data = {**hidden(page, "node_article_form"), "title[0][value]": name,
                "field_image_0_upload_button": "Upload"}
        r = s.post(a.base + "/node/add/article", data=data,
                   files={"files[field_image_0]": (f"{name}.png", png(w, h), "image/png")})
        report[name] = {"status": r.status_code, "messages": messages(r.text)}
        img = re.search(r'<a href="([^"]*/' + name + r'(?:_\d+)?\.png)"', r.text)
        if img:
            href = img.group(1)
            local = "/" + href.lstrip("/")
            if href.startswith("//") and os.path.isfile(local):
                # A Rupal site with an absolute `file_public_path` links the
                # file by its path: read it from the disk.
                body = open(local, "rb").read()
            else:
                body = s.get(href if href.startswith("http") else a.base + href).content
            if body[:8] == b"\x89PNG\r\n\x1a\n":
                report[name]["dimensions"] = list(struct.unpack(">II", body[16:24]))
    json.dump(report, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps(report, indent=1))


if __name__ == "__main__":
    main()
