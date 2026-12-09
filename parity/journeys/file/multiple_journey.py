#!/usr/bin/env python3
"""Multi-value file and image widgets (`FileWidget::formMultipleElements()`).

    multiple_journey.py --base <url> --host <host> --out <report.json>
        (--mysql-db <scratch db> | --sqlite <db.sqlite>) [--php-site <sites dir>]

Needs `article` with `field_image` (image, cardinality 3, alt required) and `field_files` (file,
unlimited, `file_generic`). PHP side: a scratch site of `standard` only:
`multiple-setup.php`; with `--php-site` the script refuses to run unless `<docroot>/sites/<dir>`
exists and the database answers. Rupal side: `crates/rupal-cli/tests/image_forms.rs`
`file_and_image_widgets_with_several_values_like_php` asserts the same facts on a SQLite
`standard` site with the same field settings.

Steps (no JavaScript), each recorded as facts (the upload inputs `files[...]`, the `fids` inputs
by delta with the file name, the `_weight` inputs by delta with their type):

1. the add form; 2-4. Upload of `a.png`, `b.png`, `c.png` into the empty slot of `field_image`;
5-6. Upload of `x.txt`, `y.txt` into `field_files`; 7. Remove of delta 0 of `field_image`;
8. Save with the alt texts and the weights of `field_files` swapped: the `node__field_image` and
`node__field_files` rows by delta (file names), `file_usage` of the node's files; 9. the edit
form.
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

def png(w, h):
    import struct
    import zlib
    rows = b"".join(b"\x00" + b"".join(bytes([x % 256, y % 256, 128]) for x in range(w)) for y in range(h))

    def chunk(kind, data):
        c = kind + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def attrs(tag):
    return {k: htmllib.unescape(v) for k, v in re.findall(r'([\w:-]+)="([^"]*)"', tag)}


def form_html(page, form_id):
    start = page.find(f'value="{form_id}"')
    if start < 0:
        return ""
    return page[page.rfind("<form", 0, start):page.find("</form>", start)]


def fields(form):
    """The values a browser posts (no buttons, unchecked boxes left out)."""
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


class Db:
    def __init__(self, a):
        self.a = a

    def rows(self, q):
        if self.a.sqlite:
            c = sqlite3.connect(self.a.sqlite)
            return [[str(x) for x in r] for r in c.execute(q).fetchall()]
        out = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot",
                              self.a.mysql_db, "-N", "-B", "-e", q],
                             check=True, capture_output=True, text=True).stdout
        return [line.split("\t") for line in out.splitlines() if line]

    def names(self):
        return {r[0]: r[1] for r in self.rows("SELECT fid, filename FROM file_managed")}

    def max_nid(self):
        r = self.rows("SELECT MAX(nid) FROM node")
        return int(r[0][0]) if r and r[0][0] not in (None, "NULL", "None") else 0


def widget(form, db):
    names = db.names()
    out = {}
    for field in ("field_image", "field_files"):
        uploads = sorted(re.findall(rf'name="files\[{field}_(\d+)\]', form))
        fids = {}
        for tag in re.findall(r"<input\b[^>]*>", form):
            a = attrs(tag)
            m = re.fullmatch(rf"{field}\[(\d+)\]\[fids\]", a.get("name", ""))
            if m and a.get("value"):
                fids[m.group(1)] = names.get(a["value"], a["value"])
        weights = {}
        for m in re.finditer(rf'<(input|select)\b[^>]*name="{field}\[(\d+)\]\[_weight\]"[^>]*>', form):
            tag = m.group(0)
            weights[m.group(2)] = "select" if m.group(1) == "select" else attrs(tag).get("type")
        removes = sorted(re.findall(rf'name="{field}_(\d+)_remove_button"', form))
        out[field] = {"upload_slots": uploads, "fids": fids, "weights": weights,
                      "remove_buttons": removes}
    return out


def post(s, base, path, **kw):
    r = s.post(base + path, allow_redirects=False, **kw)
    status = r.status_code
    while r.status_code in (301, 302, 303):
        loc = re.sub(r"^https?://[^/]+", "", r.headers["Location"])
        r = s.get(base + loc, allow_redirects=False)
    r.first_status = status
    return r


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--mysql-db")
    ap.add_argument("--sqlite")
    ap.add_argument("--php-site")
    ap.add_argument("--docroot", default="/home/dev/rupal-ref/web")
    a = ap.parse_args()
    if a.php_site and not os.path.isdir(os.path.join(a.docroot, "sites", a.php_site)):
        sys.exit(f"refused: sites/{a.php_site} does not exist")
    if bool(a.mysql_db) == bool(a.sqlite):
        sys.exit("give --mysql-db or --sqlite")
    db = Db(a)
    db.max_nid()  # the database answers
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    page = s.get(a.base + "/user/login").text
    login = dict(fields(form_html(page, "user_login_form")))
    r = s.post(a.base + "/user/login", data={**login, "name": "admin", "pass": "admin",
                                             "op": "Log in"}, allow_redirects=False)
    assert r.status_code in (302, 303), r.status_code
    report = {}
    add = "/node/add/article"
    form_id = "node_article_form"
    page = s.get(a.base + add).text
    form = form_html(page, form_id)
    report["1_add_form"] = widget(form, db)
    uploads = [("field_image", 0, "a.png", png(20, 10), "image/png"),
               ("field_image", 1, "b.png", png(21, 10), "image/png"),
               ("field_image", 2, "c.png", png(22, 10), "image/png"),
               ("field_files", 0, "x.txt", b"x\n", "text/plain"),
               ("field_files", 1, "y.txt", b"y\n", "text/plain")]
    for i, (field, delta, name, data, mime) in enumerate(uploads, start=2):
        post_data = [(k, v) for k, v in fields(form) if k != "title[0][value]"]
        post_data += [("title[0][value]", "Several"), (f"{field}_{delta}_upload_button", "Upload")]
        r = post(s, a.base, add, data=post_data, files={f"files[{field}_{delta}]": (name, data, mime)})
        form = form_html(r.text, form_id)
        report[f"{i}_upload_{name}"] = {"status": r.first_status, **widget(form, db)}
    # 7. Remove delta 0 of field_image.
    post_data = fields(form) + [("field_image_0_remove_button", "Remove")]
    r = post(s, a.base, add, data=post_data)
    form = form_html(r.text, form_id)
    report["7_remove_image_0"] = {"status": r.first_status, **widget(form, db)}
    # 8. Save: alt texts, field_files' weights swapped.
    post_data = [(k, v) for k, v in fields(form)
                 if not k.endswith("[_weight]") and not k.endswith("][alt]")]
    post_data += [("field_image[0][alt]", "Bee"), ("field_image[1][alt]", "Sea"),
                  ("field_image[0][_weight]", "0"), ("field_image[1][_weight]", "1"),
                  ("field_image[2][_weight]", "2"),
                  ("field_files[0][_weight]", "1"), ("field_files[1][_weight]", "0"),
                  ("field_files[2][_weight]", "2"), ("op", "Save")]
    before = db.max_nid()
    r = post(s, a.base, add, data=post_data)
    nid = db.max_nid()
    names = db.names()
    rows = {}
    for field in ("field_image", "field_files"):
        extra = ", field_image_alt" if field == "field_image" else ""
        rows[field] = [[int(x[0]), names.get(x[1], x[1])] + x[2:] for x in db.rows(
            f"SELECT delta, {field}_target_id{extra} FROM node__{field} "
            f"WHERE entity_id = {nid} ORDER BY delta")]
    usage = sorted([names.get(x[0], x[0]), x[1], x[2]] for x in db.rows(
        f"SELECT fid, type, count FROM file_usage WHERE id = {nid} AND type = 'node'"))
    report["8_save"] = {"status": r.first_status, "created": nid > before, "rows": rows,
                        "file_usage": usage}
    # 9. The edit form.
    page = s.get(a.base + f"/node/{nid}/edit").text
    report["9_edit_form"] = widget(form_html(page, "node_article_edit_form"), db)
    json.dump(report, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps(report, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
