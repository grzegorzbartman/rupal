#!/usr/bin/env python3
"""Configuration export on PHP and on Rupal: the YAML of
single items (`config.export_single`) and the full `config.tar.gz` download
(`config.export_download`), compared entry by entry. The Rupal copy has the
Rupal themes enabled: `core.extension`, `system.theme`, `block.block.*` and
the config of the Rupal themes are left out.

Usage: export_check.py <php base url> <php host> <rupal base url>"""
import html
import io
import re
import sys
import tarfile

import requests

PHP, HOST, RUPAL = sys.argv[1:4]
ITEMS = [
    ("system.simple", "system.site"),
    ("system.simple", "system.performance"),
    ("filter_format", "basic_html"),
    ("user_role", "content_editor"),
    ("image_style", "large"),
    ("date_format", "medium"),
]


def session(base, host=None):
    s = requests.Session()
    s.trust_env = False
    if host:
        s.headers["Host"] = host
    r = s.get(base + "/user/login")
    build = re.search(r'name="form_build_id" value="([^"]+)"', r.text).group(1)
    s.post(base + "/user/login", data={"name": "admin", "pass": "admin", "form_id": "user_login_form",
                                       "form_build_id": build, "op": "Log in"}, allow_redirects=False)
    return s


def skip(name):
    return (name in ("core.extension.yml", "system.theme.yml") or name.startswith("block.block.")
            or name.startswith("rupal_"))


def main():
    php = session(PHP, HOST)
    rupal = session(RUPAL)
    equal = differ = 0
    for kind, name in ITEMS:
        path = f"/admin/config/development/configuration/single/export/{kind}/{name}"
        out = []
        for s, base in ((php, PHP), (rupal, RUPAL)):
            t = s.get(base + path).text
            m = re.search(r'<textarea[^>]*name="export"[^>]*>(.*?)</textarea>', t, re.S)
            out.append(html.unescape(m.group(1)) if m else None)
        same = out[0] is not None and out[0] == out[1]
        equal += same
        differ += not same
        print(("EQUAL   " if same else "DIFFER  ") + f"single {kind} {name}")
    tars = []
    for s, base in ((php, PHP), (rupal, RUPAL)):
        r = s.get(base + "/admin/config/development/configuration/full/export-download")
        print(f"  download: {r.status_code} {r.headers.get('Content-Disposition') or r.headers.get('content-disposition')}"
              f" {r.headers.get('Content-Type')}")
        with tarfile.open(fileobj=io.BytesIO(r.content), mode="r:gz") as t:
            tars.append({m.name: t.extractfile(m).read() for m in t.getmembers() if m.isfile()})
    names = sorted(n for n in set(tars[0]) | set(tars[1]) if not skip(n))
    same_entries = [n for n in names if tars[0].get(n) == tars[1].get(n)]
    print(f"archive entries compared: {len(names)}, equal: {len(same_entries)}")
    for n in names:
        if tars[0].get(n) != tars[1].get(n):
            print(f"  DIFFER {n}: php {len(tars[0].get(n) or b'')} bytes, rupal {len(tars[1].get(n) or b'')} bytes")
    print(f"single items: {equal} equal, {differ} differ")


main()
