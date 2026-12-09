"""Content translation journey.

Runs the four steps of a node translation through the forms, like a browser,
and dumps the database rows after each step:

  1. add the German translation (/de/node/1/translations/add/en/de) with a
     URL alias and a revision log,
  2. edit it (/de/node/1/edit: new revision),
  3. edit the English original with "Flag other translations as outdated",
  4. delete the German translation (/de/node/1/delete).

Usage (as root, from the repository root; python3 -I):
  parity/content_translation/journey.py <base url> <out.json>
Environment: JOURNEY_HOST (default ct-scratch), JOURNEY_STEPS (default 4),
CT_DB (default ct_scratch),
CT_DB_CONTAINER (default ddev-rupal-ref-db).

Run it on PHP and on Rupal from the same database snapshot
(parity/content_translation/README.md), then compare.py.
"""
import html
import html.parser
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../journeys/node"))
from nform_client import Client  # noqa: E402

DB = os.environ.get("CT_DB", "ct_scratch")
CONTAINER = os.environ.get("CT_DB_CONTAINER", "ddev-rupal-ref-db")

# The tables of the journey, with their order.
TABLES = [
    ("node", "nid"),
    ("node_field_data", "nid, langcode"),
    ("node_field_revision", "vid, langcode"),
    ("node_revision", "vid"),
    ("node__body", "entity_id, langcode, delta"),
    ("node_revision__body", "revision_id, langcode, delta"),
    ("path_alias", "id"),
    ("path_alias_revision", "revision_id"),
]


def sql(query):
    out = subprocess.run(
        ["docker", "exec", CONTAINER, "mysql", "-uroot", "-proot", "--batch", DB, "-e", query],
        capture_output=True, check=True, text=True,
    ).stdout
    lines = out.split("\n")
    if not lines or not lines[0]:
        return []
    head = lines[0].split("\t")
    rows = []
    for line in lines[1:]:
        if line == "":
            continue
        rows.append(dict(zip(head, line.split("\t"))))
    return rows


def dump(watchdog_from):
    out = {}
    for table, order in TABLES:
        out[table] = sql("SELECT * FROM %s ORDER BY %s" % (table, order))
    out["watchdog"] = sql(
        "SELECT * FROM watchdog WHERE wid > %d AND type IN ('content', 'node') ORDER BY wid" % watchdog_from
    )
    return out


class FormParser(html.parser.HTMLParser):
    """The successful controls of one form (like a browser submit)."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id = form_id
        self.inside = False
        self.depth = 0
        self.fields = []
        self.textarea = None
        self.select = None
        self.option = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and a.get("id") == self.form_id:
            self.inside = True
            return
        if not self.inside:
            return
        if tag == "input":
            kind = a.get("type", "text")
            name = a.get("name")
            if not name or kind in ("submit", "button", "image", "file") or "disabled" in a:
                return
            if kind in ("checkbox", "radio") and "checked" not in a:
                return
            self.fields.append([name, a.get("value", "on" if kind == "checkbox" else "")])
        elif tag == "textarea" and a.get("name"):
            self.textarea = [a["name"], ""]
            self.fields.append(self.textarea)
        elif tag == "select" and a.get("name"):
            self.select = {"name": a["name"], "first": None, "selected": None}
        elif tag == "option" and self.select is not None:
            self.option = a.get("value", "")
            if self.select["first"] is None:
                self.select["first"] = self.option
            if "selected" in a:
                self.select["selected"] = self.option

    def handle_endtag(self, tag):
        if tag == "form" and self.inside:
            self.inside = False
        elif tag == "textarea":
            self.textarea = None
        elif tag == "select" and self.select is not None:
            value = self.select["selected"] if self.select["selected"] is not None else self.select["first"]
            if value is not None:
                self.fields.append([self.select["name"], value])
            self.select = None

    def handle_data(self, data):
        if self.textarea is not None:
            # The first newline after <textarea> is not part of the value.
            self.textarea[1] += data


def form_fields(page, form_id):
    p = FormParser(form_id)
    p.feed(page)
    if not p.fields:
        raise RuntimeError("form %s not found" % form_id)
    for f in p.fields:
        if f[1].startswith("\n"):
            f[1] = f[1][1:]
    return p.fields


def submit(client, path, form_id, changes, op, log):
    st, h, page = client.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s" % (path, st))
    fields = form_fields(page, form_id)
    names = [f[0] for f in fields]
    for k, v in changes.items():
        if v is None:
            fields = [f for f in fields if f[0] != k]
        elif k in names:
            for f in fields:
                if f[0] == k:
                    f[1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, _ = client.post(path, [tuple(f) for f in fields])
    location = next((v for k, v in h.items() if k.lower() == "location"), "")
    messages = []
    if location:
        st2, _, page2 = client.get(re.sub(r"^https?://[^/]+", "", location))
        messages = [
            re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", m))).strip()
            for m in re.findall(r'<div class="messages__content">(.*?)</div>', page2, re.S)
        ]
    log.append({"path": path, "status": st, "location": re.sub(r"^https?://[^/]+", "", location), "messages": messages})
    if st not in (302, 303):
        raise RuntimeError("POST %s: %s" % (path, st))


def main():
    base, out = sys.argv[1], sys.argv[2]
    os.environ.setdefault("JOURNEY_HOST", "ct-scratch")
    start = sql("SELECT COALESCE(MAX(wid), 0) AS m FROM watchdog")[0]["m"]
    watchdog_from = int(start)
    client = Client(base)
    client.login()
    steps = []
    log = []
    # JOURNEY_STEPS=<n>: stop after n steps (a snapshot of that state).
    limit = int(os.environ.get("JOURNEY_STEPS", "4"))
    try:
        submit(client, "/de/node/1/translations/add/en/de", "node-article-form", {
            "title[0][value]": "Hallo Übersetzungswelt",
            "body[0][value]": "<p>Ein deutscher Text.</p>",
            "path[0][alias]": "/hallo-welt",
            "revision_log[0][value]": "de add",
        }, "Save (this translation)", log)
        steps.append(("add", dump(watchdog_from)))
        if len(steps) >= limit:
            return
        submit(client, "/de/node/1/edit", "node-article-edit-form", {
            "title[0][value]": "Hallo Welt bearbeitet",
            "revision_log[0][value]": "de edit",
        }, "Save (this translation)", log)
        steps.append(("edit", dump(watchdog_from)))
        if len(steps) >= limit:
            return
        submit(client, "/node/1/edit", "node-article-edit-form", {
            "body[0][value]": "<p>Changed English text.</p>",
            "content_translation[retranslate]": "1",
            "revision_log[0][value]": "en retranslate",
        }, "Save (this translation)", log)
        steps.append(("outdated", dump(watchdog_from)))
        if len(steps) >= limit:
            return
        submit(client, "/de/node/1/delete", "node-article-delete-form", {}, "Delete German translation", log)
        steps.append(("delete", dump(watchdog_from)))
    finally:
        client.logout()
        with open(out, "w") as f:
            json.dump({"steps": steps, "log": log}, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
