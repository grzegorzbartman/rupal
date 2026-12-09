"""Form helpers of the entity form journeys (a copy of parity/journeys/node/journey.py's, which runs on import)."""
import re
from html.parser import HTMLParser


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
