"""The controls of a form in a page, as JSON lines.

python3 -I content_settings_controls.py <page.html> [form id] > controls.json

Each control: name, kind (text, hidden, checkbox, radio, select, textarea, submit), value,
checked/selected state, disabled, and the option values of a select. `successful` lists the
name/value pairs a browser submits (checked boxes, selected options, enabled controls), without
form_build_id/form_token. Compare two outputs with `content_settings_compare.py`.
"""
import html.parser
import json
import sys


class Parser(html.parser.HTMLParser):
    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id = form_id
        self.depth = 0
        self.inside = False
        self.controls = []
        self.select = None
        self.option = None
        self.textarea = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            if self.inside:
                self.depth += 1
            elif self.form_id is None or a.get("id") == self.form_id:
                self.inside = True
                self.depth = 0
            return
        if not self.inside:
            return
        if tag == "input":
            kind = a.get("type", "text")
            self.controls.append({
                "name": a.get("name"),
                "kind": kind,
                "value": a.get("value", "on" if kind in ("checkbox", "radio") else ""),
                "checked": "checked" in a,
                "disabled": "disabled" in a,
            })
        elif tag == "select":
            self.select = {"name": a.get("name"), "kind": "select", "options": [],
                           "selected": [], "disabled": "disabled" in a,
                           "multiple": "multiple" in a}
        elif tag == "option" and self.select is not None:
            self.option = a.get("value")
            self.select["options"].append(self.option)
            if "selected" in a:
                self.select["selected"].append(self.option)
        elif tag == "textarea":
            self.textarea = {"name": a.get("name"), "kind": "textarea", "value": "",
                             "disabled": "disabled" in a}
        elif tag == "button":
            self.controls.append({"name": a.get("name"), "kind": "button",
                                  "value": a.get("value", ""), "disabled": "disabled" in a})

    def handle_endtag(self, tag):
        if tag == "form" and self.inside:
            if self.depth:
                self.depth -= 1
            else:
                self.inside = False
        elif tag == "select" and self.select is not None:
            if not self.select["selected"] and self.select["options"] and not self.select["multiple"]:
                self.select["selected"] = [self.select["options"][0]]
            self.controls.append(self.select)
            self.select = None
        elif tag == "textarea" and self.textarea is not None:
            self.controls.append(self.textarea)
            self.textarea = None

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea["value"] += data


def successful(controls):
    out = []
    for c in controls:
        if not c.get("name") or c.get("disabled"):
            continue
        if c["name"] in ("form_build_id", "form_token"):
            continue
        k = c["kind"]
        if k in ("checkbox", "radio"):
            if c["checked"]:
                out.append([c["name"], c["value"]])
        elif k == "select":
            for v in c["selected"]:
                out.append([c["name"], v])
        elif k in ("submit", "button", "image", "reset"):
            continue
        else:
            out.append([c["name"], c["value"]])
    return out


def main():
    page = open(sys.argv[1]).read()
    p = Parser(sys.argv[2] if len(sys.argv) > 2 else None)
    p.feed(page)
    controls = [c for c in p.controls if c.get("name") not in ("form_build_id", "form_token")]
    json.dump({"controls": controls, "successful": successful(p.controls)}, sys.stdout, indent=1)


if __name__ == "__main__":
    main()
