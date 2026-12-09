"""Field UI journey (Phase 5 exit criterion: content type, field) through the admin forms.

python3 -I journey.py <base url> <label> <out dir> [step ...]

Steps (all by default, in this order):
  type     /admin/structure/types/add: "R Journey" (rjourney), description, help, title label
           "Headline", preview disabled, options published + sticky + new revision, author
           info off, menu main
  text     add a "Plain text" field field_rj_text (string) with the defaults
  int      add a "Number" field field_rj_int (integer) with the defaults
  form     manage form display: field_rj_int before field_rj_text
  display  manage display (default): field_rj_int formatter number_unformatted, label inline
  deltext  delete the field field_rj_text
  deltype  delete the content type (and with it field_rj_int)

After each step fui_rows.py writes <out>/<label>-<step>.json (and <label>-baseline.json first).
Each page the journey reads is saved as <out>/<label>-<step>-<n>.html.
"""
import html
import html.parser
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
import fui_rows as rows  # noqa: E402

T = "/admin/structure/types"
M = T + "/manage/rjourney"


class FormParser(html.parser.HTMLParser):
    """The successful controls of one form (by id), with their default values."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id = form_id
        self.depth = 0
        self.inside = False
        self.fields = []  # (name, value)
        self.buttons = []  # (name, value)
        self.select = None
        self.select_first = None
        self.select_value = None
        self.textarea = None
        self.text = ""

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and a.get("id") == self.form_id:
            self.inside = True
            return
        if not self.inside:
            return
        name = a.get("name")
        if tag == "input" and name:
            t = a.get("type", "text")
            if t in ("checkbox", "radio"):
                if "checked" in a:
                    self.fields.append((name, a.get("value", "on")))
            elif t == "submit":
                self.buttons.append((name, a.get("value", "")))
            elif t not in ("button", "file", "image", "reset"):
                if "disabled" not in a:
                    self.fields.append((name, a.get("value", "")))
        elif tag == "select" and name:
            self.select = name
            self.select_first = None
            self.select_value = None
        elif tag == "option" and self.select:
            v = a.get("value", "")
            if self.select_first is None:
                self.select_first = v
            if "selected" in a:
                self.select_value = v
        elif tag == "textarea" and name:
            self.textarea = name
            self.text = ""

    def handle_endtag(self, tag):
        if tag == "form" and self.inside:
            self.inside = False
        elif tag == "select" and self.select:
            v = self.select_value if self.select_value is not None else self.select_first
            if v is not None:
                self.fields.append((self.select, v))
            self.select = None
        elif tag == "textarea" and self.textarea:
            self.fields.append((self.textarea, self.text.lstrip("\n")))
            self.textarea = None

    def handle_data(self, data):
        if self.textarea:
            self.text += data


def form_values(page, form_id):
    p = FormParser(form_id)
    p.feed(page)
    if not p.fields:
        raise RuntimeError("form %s not found" % form_id)
    return p.fields, p.buttons


class Journey:
    def __init__(self, base, label, out):
        self.c = Client(base)
        self.label = label
        self.out = out
        self.n = 0
        self.step = "start"
        self.log = []

    def save(self, page):
        self.n += 1
        with open(os.path.join(self.out, "%s-%s-%d.html" % (self.label, self.step, self.n)), "w") as f:
            f.write(page)

    def get(self, path):
        st, h, page = self.c.get(path)
        self.save(page)
        self.log.append((self.step, "GET", path, st, (h.get("Location") or h.get("location", ""))))
        if st != 200:
            raise RuntimeError("GET %s: %s" % (path, st))
        return page

    def submit(self, path, form_id, changes, button, remove=()):
        page = self.get(path)
        fields, buttons = form_values(page, form_id)
        data = [(k, v) for k, v in fields if k not in changes and k not in remove]
        for k, v in changes.items():
            if isinstance(v, list):
                data.extend((k, x) for x in v)
            elif v is not None:
                data.append((k, v))
        data.append(("op", button))
        st, h, body = self.c.post(path, data)
        self.save(body)
        loc = (h.get("Location") or h.get("location", ""))
        self.log.append((self.step, "POST", path, st, loc))
        if st not in (302, 303):
            errs = re.findall(r'<div[^>]*role="alert"[^>]*>(.*?)</div>', body, re.S)
            raise RuntimeError("POST %s: %s %s" % (path, st, [html.unescape(re.sub("<[^>]+>", "", e)).strip() for e in errs][:5]))
        return loc

    # Steps -------------------------------------------------------------

    def type(self):
        # menu_options: only main; the type is checked by machine name.
        self.submit(T + "/add", "node-type-add-form", {
            "name": "R Journey",
            "type": "rjourney",
            "description": "A content type of the fui journey.",
            "title_label": "Headline",
            "preview_mode": "0",
            "help": "Fill in the headline.",
            "options[status]": "status",
            "options[promote]": None,
            "options[sticky]": "sticky",
            "options[revision]": "revision",
            "display_submitted": None,
            "menu_options[main]": "main",
        }, "Save", remove=("options[promote]",))

    def add_field(self, group, name, label, field_type):
        loc = self.submit(M + "/fields/add-field/%s/true?entity_type=node" % group,
                          "field-ui-field-storage-add-form",
                          {"label": label, "field_name": name, "field_options_wrapper": field_type},
                          "Continue")
        path = re.sub(r"^https?://[^/]+", "", loc)
        self.submit(path, "field-config-edit-form", {}, "Save")

    def text(self):
        self.add_field("plain_text", "rj_text", "RJ Text", "string")

    def int(self):
        self.add_field("number", "rj_int", "RJ Int", "integer")

    def form(self):
        page = self.get(M + "/form-display")
        fields, _ = form_values(page, "entity-form-display-edit-form")
        w = dict(fields)
        a = int(w.get("fields[field_rj_text][weight]", "0"))
        b = int(w.get("fields[field_rj_int][weight]", "0"))
        self.submit(M + "/form-display", "entity-form-display-edit-form", {
            "fields[field_rj_text][weight]": str(b),
            "fields[field_rj_int][weight]": str(a),
        }, "Save")

    def display(self):
        self.submit(M + "/display/default", "entity-view-display-edit-form", {
            "fields[field_rj_int][type]": "number_unformatted",
            "fields[field_rj_int][label]": "inline",
        }, "Save")

    def deltext(self):
        self.submit(M + "/fields/node.rjourney.field_rj_text/delete", "field-config-delete-form", {}, "Delete")

    def deltype(self):
        self.submit(M + "/delete", "node-type-delete-form", {}, "Delete")


STEPS = ["type", "text", "int", "form", "display", "deltext", "deltype"]


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    steps = sys.argv[4:] or STEPS
    os.makedirs(out, exist_ok=True)
    j = Journey(base, label, out)
    bfile = os.path.join(out, "%s-baseline.json" % label)
    if not os.path.exists(bfile):
        with open(bfile, "w") as f:
            json.dump(rows.dump(10**12), f, indent=1, sort_keys=True)
    with open(bfile) as f:
        wid = json.load(f)["counts"]["max_wid"]
    j.c.login()
    try:
        for s in steps:
            j.step = s
            getattr(j, s)()
            d = rows.dump(wid)
            with open(os.path.join(out, "%s-%s.json" % (label, s)), "w") as f:
                json.dump(d, f, indent=1, sort_keys=True)
            print(s, "ok", len(d["config"]), "config", len(d["tables"]), "tables", flush=True)
    finally:
        print("logout", j.c.logout())
        with open(os.path.join(out, "%s-log.json" % label), "a") as f:
            json.dump(j.log, f)
            f.write("\n")


if __name__ == "__main__":
    main()
