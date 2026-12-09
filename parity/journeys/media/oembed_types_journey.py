#!/usr/bin/env python3
"""oEmbed `link` and `photo` resources and a non-integer `max_width`.

    oembed_types_journey.py --base <url> --host <host> --out <report.json>
        (--mysql-db <scratch db> | --sqlite <db.sqlite>) [--php-site <sites dir>]

Needs a `standard` site with `media` enabled (its optional config adds `remote_video`),
`media.settings:oembed_providers_url` = `<fixture base>/providers.json`, an `article` type with
`field_media` (an entity reference to media shown with `entity_reference_entity_view`:
`oembed_types_setup.php` on PHP, its config copied with `rupal config:import` on Rupal, plus an
`entity_reference_autocomplete` form component there), and `oembed_fixture_server.py` running
(no live network). PHP side: a scratch site only; with `--php-site` the script
refuses to run unless `<docroot>/sites/<dir>` exists and the database answers.

Per resource type (`link`, `photo`; the fixture server answers them for two YouTube watch
URLs): the add form `/media/add/remote_video` (no JavaScript) with the URL, the item's name and
source value (`--media-page` also reads `/media/<mid>`; Rupal does not port `standalone_url`,
media.md gap 5). Then an article per type that references the item (`--nodes
link=<nid>,photo=<nid>` names nodes made with drush, else the script adds them through
`/node/add/article`): the node page as admin and as anonymous, the `oembed` formatter's
output (the link's `href` and text; the image's `src`, `width`, `height`, `loading`, `alt`;
whether an oEmbed iframe is printed). Last, `/media/oembed` with `max_width=abc`: status,
content type and body (Symfony's `BadRequestException`: 400).
"""

import argparse
import html as htmllib
import json
import os
import re
import sqlite3
import subprocess
import sys

import requests

WATCH = {
    "link": "https://www.youtube.com/watch?v=rupalLink01",
    "photo": "https://www.youtube.com/watch?v=rupalPhoto1",
}
SOURCE = "field_media_oembed_video"


def attrs(tag):
    return {k: htmllib.unescape(v) for k, v in re.findall(r'([\w:-]+)="([^"]*)"', tag)}


def form_html(page, form_id):
    start = page.find(f'value="{form_id}"')
    if start < 0:
        return ""
    return page[page.rfind("<form", 0, start):page.find("</form>", start)]


def fields(form):
    out = []
    for tag in re.findall(r"<input\b[^>]*>", form):
        a = attrs(tag)
        name, kind = a.get("name"), a.get("type", "text")
        if not name or kind in ("submit", "button", "file", "image"):
            continue
        if kind in ("checkbox", "radio") and "checked" not in tag:
            continue
        out.append((name, a.get("value", "1" if kind == "checkbox" else "")))
    for m in re.finditer(r"<select\b[^>]*name=\"([^\"]+)\"[^>]*>(.*?)</select>", form, re.S):
        sel = re.search(r'<option[^>]*value="([^"]*)"[^>]*selected', m.group(2))
        if sel:
            out.append((m.group(1), sel.group(1)))
    for m in re.finditer(r"<textarea\b[^>]*name=\"([^\"]+)\"[^>]*>(.*?)</textarea>", form, re.S):
        out.append((m.group(1), htmllib.unescape(m.group(2))))
    return out


def post(s, base, path, **kw):
    r = s.post(base + path, allow_redirects=False, **kw)
    status = r.status_code
    while r.status_code in (301, 302, 303):
        loc = re.sub(r"^https?://[^/]+", "", r.headers["Location"])
        r = s.get(base + loc, allow_redirects=False)
    r.first_status = status
    return r


class Db:
    def __init__(self, a):
        self.a = a

    def rows(self, q):
        if self.a.sqlite:
            return [list(r) for r in sqlite3.connect(self.a.sqlite).execute(q).fetchall()]
        out = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot",
                              self.a.mysql_db, "-N", "-B", "-e", q],
                             check=True, capture_output=True, text=True).stdout
        return [line.split("\t") for line in out.splitlines() if line]

    def max_mid(self):
        r = self.rows("SELECT MAX(mid) FROM media")
        return int(r[0][0]) if r and r[0][0] not in (None, "NULL") else 0


def rendered(page, watch):
    out = {"iframe": "media-oembed-content" in page}
    links = [(attrs(m.group(1)).get("href"), re.sub(r"\s+", " ", m.group(2)).strip())
             for m in re.finditer(r"<a\b([^>]*)>(.*?)</a>", page, re.S)
             if attrs(m.group(1)).get("href") == watch]
    out["links"] = links
    imgs = [attrs(t) for t in re.findall(r"<img\b[^>]*>", page) if "/photos/7.png" in t]
    out["images"] = [{k: i.get(k) for k in ("src", "width", "height", "loading", "alt")}
                     for i in imgs]
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--mysql-db")
    ap.add_argument("--sqlite")
    ap.add_argument("--php-site")
    ap.add_argument("--docroot", default="/home/dev/rupal-ref/web")
    ap.add_argument("--media-page", action="store_true")
    ap.add_argument("--nodes")
    a = ap.parse_args()
    if a.php_site and not os.path.isdir(os.path.join(a.docroot, "sites", a.php_site)):
        sys.exit(f"refused: sites/{a.php_site} does not exist")
    if bool(a.mysql_db) == bool(a.sqlite):
        sys.exit("give --mysql-db or --sqlite")
    db = Db(a)
    db.max_mid()
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    page = s.get(a.base + "/user/login").text
    login = dict(fields(form_html(page, "user_login_form")))
    r = s.post(a.base + "/user/login", data={**login, "name": "admin", "pass": "admin",
                                             "op": "Log in"}, allow_redirects=False)
    assert r.status_code in (302, 303), r.status_code
    report = {}
    mids = {}
    for kind, watch in WATCH.items():
        add = "/media/add/remote_video"
        page = s.get(a.base + add).text
        form = form_html(page, "media_remote_video_add_form")
        data = [(k, v) for k, v in fields(form) if k != f"{SOURCE}[0][value]"]
        data += [(f"{SOURCE}[0][value]", watch), ("op", "Save")]
        before = db.max_mid()
        r = post(s, a.base, add, data=data)
        mid = db.max_mid()
        step = {"status": r.first_status, "created": mid > before}
        if mid > before:
            step["row"] = db.rows(
                f"SELECT d.name, v.{SOURCE}_value FROM media_field_data d JOIN media__{SOURCE} v "
                f"ON v.entity_id = d.mid WHERE d.mid = {mid}")
            if a.media_page:
                view = s.get(a.base + f"/media/{mid}")
                step["view_status"] = view.status_code
                step["view"] = rendered(view.text, watch)
        mids[kind] = mid
        report[kind] = step
    given = dict(x.split("=") for x in a.nodes.split(",")) if a.nodes else {}
    for kind, watch in WATCH.items():
        nid = given.get(kind)
        if nid is None:
            page = s.get(a.base + "/node/add/article").text
            form = form_html(page, "node_article_form")
            name = db.rows(f"SELECT name FROM media_field_data WHERE mid = {mids[kind]}")[0][0]
            data = [(k, v) for k, v in fields(form)
                    if k not in ("title[0][value]", "field_media[0][target_id]")]
            data += [("title[0][value]", f"oEmbed {kind} node"),
                     ("field_media[0][target_id]", f"{name} ({mids[kind]})"), ("op", "Save")]
            r = s.post(a.base + "/node/add/article", data=data, allow_redirects=False)
            assert r.status_code == 303, (
                r.status_code, r.headers.get("X-Rupal-Not-Implemented-Reason"),
                re.findall(r'(?s)role="alert".{0,600}', r.text)[:1])
            nid = re.search(r"/node/(\d+)", r.headers["Location"]).group(1)
        given[kind] = nid
        page = s.get(a.base + f"/node/{nid}")
        report[f"node_{kind}"] = {"status": page.status_code, "view": rendered(page.text, watch)}
    anon = requests.Session()
    anon.trust_env = False
    anon.headers["Host"] = a.host
    for kind, watch in WATCH.items():
        page = anon.get(a.base + f"/node/{given[kind]}")
        report[f"node_{kind}_anonymous"] = {"status": page.status_code,
                                            "view": rendered(page.text, watch)}
    r = s.get(a.base + "/media/oembed", params={"url": WATCH["photo"], "max_width": "abc",
                                                "max_height": "0", "hash": "x"})
    report["iframe_max_width_abc"] = {"status": r.status_code, "body": r.text,
                                      "type": r.headers.get("Content-Type")}
    json.dump(report, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps(report, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
