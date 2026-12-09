#!/usr/bin/env python3
"""The CKEditor 5 settings of the text format form and the image upload of
the editor: the same no-JS form posts and
upload requests on PHP and on Rupal. Prints one line per step with the
messages of the final page; after each step the editor and text format
config rows are dumped (dump.php) into <work dir>/<step>.json. run.sh
compares both outputs and the dumps.

Usage: journey.py <base url> <host header or -> <database> <work dir> [steps...]"""
import html
import html.parser
import json
import os
import re
import subprocess
import sys
import urllib.parse

import requests

BASE = sys.argv[1]
HOST = None if sys.argv[2] == "-" else sys.argv[2]
DB = sys.argv[3]
WORK = sys.argv[4]
STEPS = sys.argv[5:]
HERE = os.path.dirname(os.path.abspath(__file__))

s = requests.Session()
s.trust_env = False
s.cookies.set("big_pipe_nojs", "1")
if HOST:
    s.headers["Host"] = HOST


class Forms(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.forms = []
        self.cur = None
        self.select = None
        self.textarea = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.cur = {"id": a.get("id"), "action": a.get("action"), "fields": [], "buttons": []}
            self.forms.append(self.cur)
        if self.cur is None:
            return
        if tag == "input":
            t = a.get("type", "text")
            name = a.get("name")
            if not name:
                return
            if t == "submit":
                self.cur["buttons"].append((name, a.get("value", "")))
            elif t in ("checkbox", "radio"):
                if "checked" in a:
                    self.cur["fields"].append([name, a.get("value", "on")])
            elif t != "file":
                self.cur["fields"].append([name, a.get("value") or ""])
        elif tag == "select":
            self.select = [a.get("name"), None, None]
            self.cur["fields"].append(self.select)
        elif tag == "option" and self.select is not None:
            if self.select[2] is None:
                self.select[2] = a.get("value", "")
            if "selected" in a:
                self.select[1] = a.get("value", "")
        elif tag == "textarea":
            self.textarea = [a.get("name"), ""]
            self.cur["fields"].append(self.textarea)

    def handle_endtag(self, tag):
        if tag == "form":
            self.cur = None
        if tag == "select" and self.select is not None:
            if self.select[1] is None:
                self.select[1] = self.select[2]
            self.select = None
        if tag == "textarea":
            self.textarea = None

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data


def local(location):
    u = urllib.parse.urlsplit(location)
    return BASE + u.path + ("?" + u.query if u.query else "")


def follow(r):
    for _ in range(20):
        if r.status_code in (301, 302, 303):
            r = s.get(local(r.headers["Location"]), allow_redirects=False)
            continue
        return r
    raise SystemExit("too many redirects")


def get(path):
    return follow(s.get(BASE + path, allow_redirects=False))


def messages(text):
    msgs = re.findall(r'(?s)<div[^>]*(?:class="messages|r-message__content)[^>]*>(.*?)</div>\s*</div>', text)
    # rupal_base's status messages (the front-end theme).
    if not msgs:
        msgs = re.findall(r'(?s)<(?:p|li)[^>]*class="r-message__text"[^>]*>(.*?)</(?:p|li)>', text)
    t = re.sub(r"<[^>]+>", " ", " ".join(msgs))
    t = html.unescape(re.sub(r"\s+", " ", t)).strip()
    t = re.sub(r"\b(Status|Error|Warning) messages? ", "", t)
    return re.sub(r" ?\bHide\b", "", t).strip()


def form_of(text, form_id):
    p = Forms()
    p.feed(text)
    form = next((f for f in p.forms if f["id"] == form_id), None)
    if form is None:
        raise SystemExit(f"no form {form_id}: {[f['id'] for f in p.forms]}")
    return form


def fields(page_text, form_id):
    return {name: value for name, value, *_ in form_of(page_text, form_id)["fields"]}


def post(page_text, path, form_id, values, button):
    """The form's own fields, `values` replacing them (None: left out, an
    unchecked checkbox), the button."""
    form = form_of(page_text, form_id)
    data = []
    for name, value, *_ in form["fields"]:
        if name in values:
            continue
        if value is not None:
            data.append((name, value))
    data.extend((k, v) for k, v in values.items() if v is not None)
    b = next((b for b in form["buttons"] if b[1] == button), None)
    if b is None:
        raise SystemExit(f"{path}: no button {button} in {form['buttons']}")
    data.append(b)
    action = form["action"] or path
    return follow(s.post(BASE + action, data=data, allow_redirects=False))


def report(step, r):
    path = urllib.parse.urlsplit(r.url).path
    print(f"{step}: {r.status_code} {path} :: {messages(r.text)}")
    sys.stdout.flush()
    if r.status_code >= 400:
        raise SystemExit(r.text[:3000])


def dump(step):
    out = subprocess.run(["php", os.path.join(HERE, "dump.php"), DB], capture_output=True, text=True, check=True)
    with open(os.path.join(WORK, f"{step}.json"), "w") as f:
        f.write(out.stdout)


def login():
    r = get("/user/login")
    post(r.text, "/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, "Log in")


FORM = "filter-format-edit-form"


def format_form(step, change, format_id="basic_html"):
    """Loads the format form, lets `change(fields)` return the changed
    values, saves, prints the messages and dumps the config."""
    path = f"/admin/config/content/formats/manage/{format_id}"
    r = get(path)
    values = change(fields(r.text, FORM))
    r = post(r.text, path, FORM, values, "Save configuration")
    report(step, r)
    dump(step)


TOOLBAR = "editor[settings][toolbar][items]"
PLUGINS = "editor[settings][plugins]"


def toolbar_with(f, add=(), remove=(), after=None):
    items = json.loads(f[TOOLBAR])
    items = [i for i in items if i not in remove]
    for item in add:
        if after and after in items:
            items.insert(items.index(after) + 1, item)
        else:
            items.append(item)
    return json.dumps(items)


def step_unchanged():
    format_form("unchanged", lambda f: {})


def step_add_code_block():
    format_form("add code block", lambda f: {TOOLBAR: toolbar_with(f, add=["codeBlock"], after="code")})


def step_code_block_languages():
    format_form("code block languages", lambda f: {
        f"{PLUGINS}[ckeditor5_codeBlock][languages]": "php|PHP\nrust|Rust\nplaintext|Plain text",
    })


def step_headings():
    format_form("headings without 5 and 6", lambda f: {
        f"{PLUGINS}[ckeditor5_heading][enabled_headings][heading5]": None,
        f"{PLUGINS}[ckeditor5_heading][enabled_headings][heading6]": None,
    })


def step_list_reversed():
    format_form("list reversed", lambda f: {f"{PLUGINS}[ckeditor5_list][reversed]": "1"})


def step_source_add():
    key = f"{PLUGINS}[ckeditor5_sourceEditing][allowed_tags]"
    format_form("source editing adds abbr", lambda f: {key: f[key] + " <abbr title>"})


def step_source_redundant():
    key = f"{PLUGINS}[ckeditor5_sourceEditing][allowed_tags]"
    format_form("source editing redundant strong", lambda f: {key: f[key] + " <strong> <p class>"})


def step_source_self_xss():
    key = f"{PLUGINS}[ckeditor5_sourceEditing][allowed_tags]"
    format_form("source editing self-XSS", lambda f: {key: f[key] + " <span onclick style>"})


def step_invalid_item():
    format_form("invalid toolbar item", lambda f: {TOOLBAR: toolbar_with(f, add=["rupalNoSuchItem"])})


def step_empty_toolbar():
    format_form("empty toolbar", lambda f: {TOOLBAR: "[]"})


def step_image_settings():
    image = f"{PLUGINS}[ckeditor5_image]"
    format_form("image upload settings", lambda f: {
        f"{image}[directory]": "inline-images/journey",
        f"{image}[max_size]": "2 MB",
        f"{image}[max_dimensions][width]": "800",
        f"{image}[max_dimensions][height]": "600",
    })


def step_remove_blockquote():
    format_form("remove block quote", lambda f: {TOOLBAR: toolbar_with(f, remove=["blockQuote"])})


def step_image_off():
    format_form("image uploads off", lambda f: {f"{PLUGINS}[ckeditor5_image][status]": None})


def step_image_on():
    format_form("image uploads on", lambda f: {f"{PLUGINS}[ckeditor5_image][status]": "1"})


def step_full_html():
    format_form("full_html without table and line", lambda f: {
        TOOLBAR: toolbar_with(f, remove=["insertTable", "horizontalLine"]),
    }, "full_html")


def step_full_html_source():
    key = f"{PLUGINS}[ckeditor5_sourceEditing][allowed_tags]"
    format_form("full_html source editing adds abbr", lambda f: {key: f.get(key, "") + " <abbr title>"}, "full_html")


def png(width, height, rgb):
    """A small RGB PNG (the same bytes on both sides)."""
    import struct
    import zlib

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def upload_url(page):
    """The editor's upload URL of basic_html: PHP's drupalSettings
    (`drupalImageUpload.uploadUrl`) or Rupal's `data-r-editor`."""
    text = html.unescape(page).replace("\\/", "/")
    m = re.search(r"(/ckeditor5/upload-image/basic_html\?token=[A-Za-z0-9_-]+)", text)
    if not m:
        raise SystemExit("no upload URL on the node form")
    return m.group(1)


def upload(step, url, name, data, mime):
    r = s.post(BASE + url, files={"upload": (name, data, mime)}, headers={"Accept": "application/json"},
               allow_redirects=False)
    body = r.json() if r.status_code == 201 else None
    shown = {k: v for k, v in body.items() if k != "uuid"} if body else ""
    if body:
        shown["url"] = re.sub(r"/sites/ck5-(php|rust)/files/", "/sites/SITE/files/", shown["url"])
    print(f"{step}: {r.status_code} {json.dumps(shown, sort_keys=True)}")
    sys.stdout.flush()
    return body


NODE_FORM = "node-article-form"
EDIT_FORM = "node-article-edit-form"
BODY = "body[0][value]"


def body_img(nid):
    """The rendered `<img>` of the node's body."""
    r = get(f"/node/{nid}")
    imgs = re.findall(r"<img [^>]*data-entity-type=\"file\"[^>]*>", r.text)
    out = [re.sub(r"/sites/ck5-(php|rust)/files/", "/sites/SITE/files/", re.sub(r'data-entity-uuid="[^"]*"', 'data-entity-uuid="UUID"', i)) for i in imgs]
    print(f"node {nid} page: {r.status_code} {out}")
    sys.stdout.flush()


def step_image_upload():
    r = get("/node/add/article")
    url = upload_url(r.text)
    a = upload("upload png", url, "ck5-journey.png", png(40, 20, (200, 30, 30)), "image/png")
    upload("upload same name", url, "ck5-journey.png", png(16, 16, (30, 30, 200)), "image/png")
    upload("upload refused", url, "ck5-journey.txt", b"not an image", "text/plain")
    dump("image upload")
    img = (f'<img src="{a["url"]}" data-entity-uuid="{a["uuid"]}" data-entity-type="file" '
           f'alt="A test" width="40" height="20">')
    r = get("/node/add/article")
    r = post(r.text, "/node/add/article", NODE_FORM, {
        "title[0][value]": "CK5 image",
        BODY: f"<p>Image: {img}</p>",
        "body[0][format]": "basic_html",
    }, "Save")
    report("node with image", r)
    nid = re.search(r"/node/(\d+)", r.url).group(1)
    dump("node with image")
    body_img(nid)
    # A new revision (the article default): the usage counts again.
    r = get(f"/node/{nid}/edit")
    r = post(r.text, f"/node/{nid}/edit", EDIT_FORM, {}, "Save")
    report("node saved again", r)
    dump("node saved again")
    # No new revision, the image removed: one usage less.
    r = get(f"/node/{nid}/edit")
    r = post(r.text, f"/node/{nid}/edit", EDIT_FORM, {
        BODY: "<p>No image.</p>",
        "revision": None,
    }, "Save")
    report("node without image", r)
    dump("node without image")


login()
for step in STEPS:
    globals()[step]()
