"""Node journey: create, edit, delete an article through the forms.

python3 -I nform-journey.py <base url> <label> <out dir> [--no-delete]
Writes <out>/<label>-nid.txt and prints each step's status.
"""
import html
import json
import os
import re
import sys
from html.parser import HTMLParser

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from nform_client import Client  # noqa: E402


class FormFields(HTMLParser):
    """The successful controls of one form (no buttons), in document order."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id = form_id
        self.inside = False
        self.fields = []
        self.select = None
        self.textarea = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.inside = a.get("id") == self.form_id
            return
        if not self.inside:
            return
        if tag == "input":
            t = a.get("type", "text")
            if t in ("submit", "button", "image", "reset", "file"):
                return
            if t in ("checkbox", "radio") and "checked" not in a:
                return
            if "name" in a:
                self.fields.append([a["name"], a.get("value", "")])
        elif tag == "select" and "name" in a:
            self.select = [a["name"], None]
        elif tag == "option" and self.select is not None:
            if "selected" in a or self.select[1] is None:
                if "selected" in a or self.select[1] is None:
                    self.select[1] = a.get("value", "")
        elif tag == "textarea" and "name" in a:
            self.textarea = [a["name"], ""]

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data

    def handle_endtag(self, tag):
        if tag == "form":
            self.inside = False
        elif tag == "select" and self.select is not None:
            self.fields.append([self.select[0], self.select[1] or ""])
            self.select = None
        elif tag == "textarea" and self.textarea is not None:
            self.fields.append(self.textarea)
            self.textarea = None


def fields_of(page, form_id):
    p = FormFields(form_id)
    p.feed(page)
    return p.fields


def submit(c, path, form_id, overrides, op, drop=()):
    st, h, page = c.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s" % (path, st))
    fields = [f for f in fields_of(page, form_id) if f[0] not in drop]
    names = [f[0] for f in fields]
    for k, v in overrides.items():
        if k in names:
            fields[names.index(k)][1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, body = c.post(path, [tuple(f) for f in fields])
    loc = h.get("Location") or h.get("location") or ""
    print(path, "POST", st, loc)
    if st not in (302, 303):
        m = re.findall(r"messages__content.*?</div>", body, re.S) or re.findall(r"form-item__error-message.*?</div>", body, re.S)
        print("errors:", [re.sub(r"<[^>]+>", " ", x)[:300] for x in m][:3], body[:400])
        raise RuntimeError("submit failed")
    return loc


def lookup_nid(title):
    import subprocess
    uri = os.environ.get("JOURNEY_DRUSH_URI", "")
    drush = "ddev drush" + (" --uri=" + uri if uri else "")
    cmd = 'cd ~/rupal-ref && %s sql:query "SELECT nid FROM node_field_data WHERE title = \'%s\'"' % (drush, title)
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return out.stdout.split()[0]


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    no_delete = "--no-delete" in sys.argv
    os.makedirs(out, exist_ok=True)
    c = Client(base)
    c.login()
    try:
        nid_file = os.path.join(out, label + "-nid.txt")
        if "--delete-only" in sys.argv:
            nid = open(nid_file).read().strip()
        elif "--from-edit" in sys.argv:
            nid = open(nid_file).read().strip()
            submit(
                c,
                "/node/%s/edit" % nid,
                "node-article-edit-form",
                {
                    "title[0][value]": "nform journey " + label + " edited",
                    "revision": "1",
                    "revision_log[0][value]": "second log",
                },
                "Save",
            )
        else:
            loc = submit(
                c,
                "/node/add/article",
                "node-article-form",
                {
                    "title[0][value]": "nform journey " + label,
                    "revision_log[0][value]": "first log",
                    "path[0][alias]": "/nform-journey-" + label,
                    "status[value]": "1",
                    **({"body[0][value]": "<p>Body of " + label + "</p>",
                        "body[0][format]": "basic_html",
                        "field_tags[target_id]": "PHP, Rust"}
                       if "--full" in sys.argv else {}),
                },
                "Save",
            )
            m = re.search(r"/node/(\d+)", loc)
            nid = m.group(1) if m else lookup_nid("nform journey " + label)
            open(nid_file, "w").write(nid)
            st, h, page = c.get("/node/%s" % nid)
            msg = re.findall(r'<em class="placeholder">.*?</em>[^<]*', page)
            print("view", st, msg[:1])
            submit(
                c,
                "/node/%s/edit" % nid,
                "node-article-edit-form",
                {
                    "title[0][value]": "nform journey " + label + " edited",
                    "revision": "1",
                    "revision_log[0][value]": "second log",
                    **({"field_tags[target_id]": os.environ.get("JOURNEY_EDIT_TAGS", "Drupal (3), php")} if "--full" in sys.argv else {}),
                },
                "Save",
            )
        if not no_delete:
            submit(c, "/node/%s/delete" % nid, "node-article-delete-form", {}, "Delete")
        print("nid", nid)
    finally:
        print("logout", c.logout())


main()
