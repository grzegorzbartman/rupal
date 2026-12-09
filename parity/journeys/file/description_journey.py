#!/usr/bin/env python3
"""The `file_generic` widget's display and description inputs.

    description_journey.py --base <url> --host <host> --out <report.json>
        (--mysql-db <scratch db> | --sqlite <db.sqlite>) [--php-site <sites dir>]

Needs a `standard` site with `media` enabled (its optional config adds the `document` type with
`field_media_document`, `file_generic`) and `description_field` on, `display_field` on,
`display_default` off. PHP side: a scratch site only: `drush en media`, then
`drush cset field.field.media.document.field_media_document settings.description_field true`
and `drush cset field.storage.media.field_media_document settings.display_field true`; with
`--php-site` the script refuses to run unless `<docroot>/sites/<dir>` exists and the database
answers. Rupal side: a SQLite site with the same settings
(`crates/rupal-cli/tests/image_forms.rs` asserts the same facts).

Steps (no JavaScript), each recorded: the widget's inputs (the display input's type and checked
state, the description input and its maxlength), the status messages, and the
`media__field_media_document` row of the new item (`display`, `description`):

1. the add form; 2. Upload of `doc-a.txt`; 3. Save with a description and the display
checkbox unchecked; 4. the edit form; 5. Save with the checkbox checked and a new description;
6. a Save with the file in the same POST (no Upload: the hidden display input of the empty
widget is the default).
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

FIELD = "field_media_document"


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


def widget(form):
    display = [attrs(t) | {"checked": "checked" in t} for t in re.findall(r"<input\b[^>]*>", form)
               if f'name="{FIELD}[0][display]"' in t]
    desc = [attrs(t) for t in re.findall(r"<input\b[^>]*>", form)
            if f'name="{FIELD}[0][description]"' in t]
    return {
        "display": [{"type": d.get("type"), "checked": d["checked"], "value": d.get("value", "")}
                    for d in display],
        "description": [{"value": d.get("value", ""), "maxlength": d.get("maxlength")} for d in desc],
        "has_file": f'name="{FIELD}_0_remove_button"' in form,
    }


def messages(page):
    text = re.sub(r"\s+", " ", re.sub(r"(?s)<[^>]+>", " ", page))
    return re.findall(r"Document .{1,80}? has been (?:created|updated)\.", text)


def post(s, base, path, **kw):
    """A POST that follows redirects on `base` (the Location names the Host)."""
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
            c = sqlite3.connect(self.a.sqlite)
            return [list(r) for r in c.execute(q).fetchall()]
        out = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot",
                              self.a.mysql_db, "-N", "-B", "-e", q],
                             check=True, capture_output=True, text=True).stdout
        return [line.split("\t") for line in out.splitlines() if line]

    def item(self, mid):
        r = self.rows(f"SELECT {FIELD}_display, {FIELD}_description FROM media__{FIELD} "
                      f"WHERE entity_id = {int(mid)}")
        return [[int(x[0]), x[1]] for x in r]

    def max_mid(self):
        r = self.rows("SELECT MAX(mid) FROM media")
        return int(r[0][0]) if r and r[0][0] not in (None, "NULL") else 0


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
    db.max_mid()  # the database answers
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    page = s.get(a.base + "/user/login").text
    login = dict(fields(form_html(page, "user_login_form")))
    r = s.post(a.base + "/user/login", data={**login, "name": "admin", "pass": "admin",
                                             "op": "Log in"}, allow_redirects=False)
    assert r.status_code in (302, 303), r.status_code
    report = {}
    add = "/media/add/document"
    form_id = "media_document_add_form"
    page = s.get(a.base + add).text
    report["1_add_form"] = widget(form_html(page, form_id))
    # 2. Upload without JavaScript.
    data = fields(form_html(page, form_id)) + [(f"{FIELD}_0_upload_button", "Upload")]
    r = post(s, a.base, add, data=data,
             files={f"files[{FIELD}_0]": ("doc-a.txt", b"Document A\n", "text/plain")})
    form = form_html(r.text, form_id)
    report["2_upload"] = {"status": r.first_status, **widget(form)}
    # 3. Save: a description, the display checkbox unchecked.
    data = [(k, v) for k, v in fields(form) if k != f"{FIELD}[0][display]"]
    data = [(k, v) for k, v in data if k != f"{FIELD}[0][description]"]
    data += [(f"{FIELD}[0][description]", "The first description"), ("op", "Save")]
    before = db.max_mid()
    r = post(s, a.base, add, data=data)
    mid = db.max_mid()
    report["3_save"] = {"status": r.first_status, "created": mid > before,
                        "messages": messages(r.text), "row": db.item(mid)}
    # 4. The edit form.
    edit = f"/media/{mid}/edit"
    page = s.get(a.base + edit).text
    form = form_html(page, "media_document_edit_form")
    report["4_edit_form"] = widget(form)
    # 5. Save with the checkbox checked and a new description.
    data = [(k, v) for k, v in fields(form)
            if k not in (f"{FIELD}[0][display]", f"{FIELD}[0][description]")]
    data += [(f"{FIELD}[0][display]", "1"), (f"{FIELD}[0][description]", "The second one"),
             ("op", "Save")]
    r = post(s, a.base, edit, data=data)
    report["5_save_edit"] = {"status": r.first_status, "messages": messages(r.text),
                             "row": db.item(mid)}
    # 6. The file and Save in one POST.
    page = s.get(a.base + add).text
    data = fields(form_html(page, form_id)) + [("op", "Save")]
    before = db.max_mid()
    r = post(s, a.base, add, data=data,
             files={f"files[{FIELD}_0]": ("doc-b.txt", b"Document B\n", "text/plain")})
    mid2 = db.max_mid()
    report["6_save_with_file"] = {"status": r.first_status, "created": mid2 > before,
                                  "messages": messages(r.text), "row": db.item(mid2)}
    json.dump(report, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps(report, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
