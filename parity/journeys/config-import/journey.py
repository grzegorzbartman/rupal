#!/usr/bin/env python3
"""The configuration import of the config module, the same
form posts on PHP and on Rupal (no JS: the batch pages are followed through
their <meta http-equiv="Refresh">). Prints one line per step with the
messages of the final page; run.sh compares both outputs and the databases.

Usage: journey.py <base url> <host header or -> <work dir> [steps...]
The work dir holds `lang/` (the language module's config of a PHP clone,
made by run.sh) and receives the archives."""
import html
import html.parser
import io
import re
import sys
import tarfile
import urllib.parse

import requests

BASE = sys.argv[1]
HOST = None if sys.argv[2] == "-" else sys.argv[2]
WORK = sys.argv[3]
STEPS = sys.argv[4:]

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
                self.cur["fields"].append([name, a.get("value", "")])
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
    """Redirects and the batch pages' meta refresh."""
    for _ in range(40):
        if r.status_code in (301, 302, 303):
            r = s.get(local(r.headers["Location"]), allow_redirects=False)
            continue
        m = re.search(r'<meta http-equiv="Refresh" content="0; URL=([^"]+)"', r.text)
        if m and "/batch" in m.group(1):
            r = s.get(local(html.unescape(m.group(1))), allow_redirects=False)
            continue
        return r
    raise SystemExit("too many redirects")


def get(path):
    return follow(s.get(BASE + path, allow_redirects=False))


def messages(text):
    msgs = re.findall(r'(?s)<div[^>]*(?:class="messages|r-message__content)[^>]*>(.*?)</div>\s*</div>', text)
    t = re.sub(r"<[^>]+>", " ", " ".join(msgs))
    t = html.unescape(re.sub(r"\s+", " ", t)).strip()
    # The headings of the message boxes ("Status message", "Error message").
    t = re.sub(r"\b(Status|Error|Warning) messages? ", "", t)
    # The close button of PHP's message boxes.
    return re.sub(r" ?\bHide\b", "", t).strip()


def form_of(text, form_id):
    p = Forms()
    p.feed(text)
    form = next((f for f in p.forms if f["id"] == form_id), None)
    if form is None:
        raise SystemExit(f"no form {form_id}: {[f['id'] for f in p.forms]}")
    return form


def post(page_text, path, form_id, values, button, files=None):
    form = form_of(page_text, form_id)
    data = []
    for name, value, *_ in form["fields"]:
        if name in values:
            continue
        if value is not None:
            data.append((name, value))
    data.extend(values.items())
    b = next((b for b in form["buttons"] if b[1] == button), None)
    if b is None:
        raise SystemExit(f"{path}: no button {button} in {form['buttons']}")
    data.append(b)
    action = form["action"] or path
    return follow(s.post(BASE + action, data=data, files=files, allow_redirects=False))


def report(step, r):
    title = re.search(r"(?s)<h1[^>]*>(.*?)</h1>", r.text)
    title = re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", title.group(1))).strip() if title else ""
    path = urllib.parse.urlsplit(r.url).path
    print(f"{step}: {r.status_code} {path} [{title}] :: {messages(r.text)}")
    sys.stdout.flush()
    if r.status_code >= 400:
        raise SystemExit(r.text[:3000])


def login():
    r = get("/user/login")
    r = post(r.text, "/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, "Log in")


SINGLE = "/admin/config/development/configuration/single/import"


def single(step, config_type, yaml, name="", custom_id="", confirm=True):
    r = get(SINGLE)
    r = post(r.text, SINGLE, "config-single-import-form",
             {"config_type": config_type, "config_name": name, "import": yaml, "custom_entity_id": custom_id},
             "Import")
    if confirm and 'name="confirm"' in r.text:
        report(step + " (question)", r)
        r = post(r.text, SINGLE, "config-single-import-form", {}, "Confirm")
    report(step, r)
    return r


def export_single(config_type, name):
    r = get(f"/admin/config/development/configuration/single/export/{config_type}/{name}")
    m = re.search(r'(?s)<textarea[^>]*name="export"[^>]*>(.*?)</textarea>', r.text)
    return html.unescape(m.group(1))


def step_single():
    single("single new image style", "image_style", "name: cfgimp_new\nlabel: 'Cfgimp new'\neffects: {}\n")
    site = export_single("system.simple", "system.site")
    site = re.sub(r"(?m)^slogan: .*$", "slogan: 'Imported slogan'", site)
    single("single changed simple config", "system.simple", site, name="system.site")
    large = export_single("image_style", "large")
    single("single changed entity", "image_style", large.replace("label: 'Large (480×480)'", "label: 'Large imported'"))
    single("single unchanged", "image_style", export_single("image_style", "large"))
    single("single invalid YAML", "image_style", "name: x\n  bad: indent\n")
    single("single missing ID", "image_style", "label: 'No ID'\n")
    single("single UUID mismatch", "image_style", re.sub(r"(?m)^uuid: .*$", "uuid: 0f7b2c7e-0000-4000-8000-000000000000", large))
    single("single dependency errors", "image_style",
           "uuid: 7b0c7d3e-3333-4333-8444-b55566667777\nname: cfgimp_deps\nlabel: Deps\ndependencies:\n  module:\n    - cfgimp_missing\n  config:\n    - image.style.nope\n    - image.style.gone\neffects: {}\n")
    single("single custom ID", "image_style", "name: x\nlabel: 'Custom'\neffects: {}\n", custom_id="cfgimp_custom")


def export_archive():
    r = s.get(BASE + "/admin/config/development/configuration/full/export-download")
    with tarfile.open(fileobj=io.BytesIO(r.content), mode="r:gz") as t:
        return {m.name: t.extractfile(m).read() for m in t.getmembers() if m.isfile()}


def make_archive(entries):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as t:
        for name, data in entries.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            t.addfile(info, io.BytesIO(data))
    return buf.getvalue()


def upload(step, archive):
    path = "/admin/config/development/configuration/full/import"
    r = get(path)
    r = post(r.text, path, "config-import-form", {}, "Upload",
             files={"files[import_tarball]": ("config.tar.gz", archive, "application/gzip")})
    report(step, r)
    return r


def sync_list(r):
    rows = re.findall(r'(?s)<h3[^>]*>(.*?)</h3>', r.text)
    rows = [re.sub(r"<[^>]+>", "", x).strip() for x in rows]
    return [x for x in rows if re.fullmatch(r"\d+ (new|changed|removed|renamed)", x)]


def step_full_other_site():
    entries = export_archive()
    entries["system.site.yml"] = re.sub(rb"(?m)^uuid: .*$", b"uuid: 6f1d2a7e-1111-4222-8333-944455556666",
                                        entries["system.site.yml"])
    r = upload("full upload (other site)", make_archive(entries))
    print(f"  sync headings: {sync_list(r)}; import button: {'value=\"Import all\"' in r.text}")


def with_language(entries):
    import os
    lang = os.path.join(WORK, "lang")
    for f in sorted(os.listdir(lang)):
        if f.startswith("language.") and f.endswith(".yml"):
            entries[f] = open(os.path.join(lang, f), "rb").read()
    ext = entries["core.extension.yml"].decode()
    if "  language: 0\n" not in ext:
        # The module list is sorted by weight, then by name.
        lines = ext.split("\n")
        start = lines.index("module:") + 1
        i = start
        while i < len(lines) and lines[i].startswith("  ") and lines[i].endswith(": 0") and lines[i].strip().split(":")[0] < "language":
            i += 1
        lines.insert(i, "  language: 0")
        ext = "\n".join(lines)
    entries["core.extension.yml"] = ext.encode()
    return entries


def step_full_language():
    entries = with_language(export_archive())
    entries["system.site.yml"] = re.sub(rb"(?m)^slogan: .*$", b"slogan: 'Full import'", entries["system.site.yml"])
    # A rename: the same UUID under another name.
    custom = entries.pop("image.style.cfgimp_custom.yml")
    entries["image.style.cfgimp_renamed.yml"] = custom.replace(b"name: cfgimp_custom", b"name: cfgimp_renamed")
    entries["image.style.cfgimp_full.yml"] = (b"uuid: 5a0c7d3e-2222-4333-8444-a55566667777\nlangcode: en\nstatus: true\n"
                                               b"dependencies: {}\nname: cfgimp_full\nlabel: 'Full'\neffects: {}\n")
    r = upload("full upload", make_archive(entries))
    print(f"  sync headings: {sync_list(r)}")
    names = sorted(set(re.findall(r'/admin/config/development/configuration/sync/diff/([^"?]+)', r.text)))
    print(f"  changes: {names}")
    r = post(r.text, "/admin/config/development/configuration", "config-admin-import-form", {}, "Import all")
    report("full import all", r)
    r = get("/admin/config/development/configuration")
    report("sync page after", r)


def step_full_dependency_error():
    entries = export_archive()
    entries["image.style.cfgimp_bad.yml"] = (b"uuid: 6a0c7d3e-2222-4333-8444-a55566667777\nlangcode: en\nstatus: true\n"
                                              b"dependencies:\n  module:\n    - cfgimp_missing\nname: cfgimp_bad\nlabel: 'Bad'\neffects: {}\n")
    entries["cfgimp_owner.settings.yml"] = b"x: 1\n"
    r = upload("full upload (errors)", make_archive(entries))
    r = post(r.text, "/admin/config/development/configuration", "config-admin-import-form", {}, "Import all")
    report("full import all (errors)", r)


def step_snapshot_warning():
    path = "/admin/config/system/site-information"
    r = get(path)
    r = post(r.text, path, "system-site-information-settings", {"site_slogan": "Changed after the import"},
             "Save configuration")
    report("site information saved", r)
    entries = export_archive()
    entries["image.style.cfgimp_later.yml"] = (b"uuid: 8a0c7d3e-2222-4333-8444-a55566667777\nlangcode: en\nstatus: true\n"
                                                b"dependencies: {}\nname: cfgimp_later\nlabel: 'Later'\neffects: {}\n")
    r = upload("full upload (snapshot warning)", make_archive(entries))
    r = get("/admin/config/development/configuration")
    report("sync page (snapshot warning)", r)


def png(width, height, rgb):
    """A small PNG (the same bytes on both sides)."""
    import struct
    import zlib

    def chunk(kind, data):
        c = kind + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(rgb) * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def theme_settings(step, path, files, values=None):
    r = get(path)
    r = post(r.text, path, "system-theme-settings", values or {}, "Save configuration", files=files)
    report(step, r)


def step_logo_favicon():
    logo = png(4, 3, (200, 30, 30))
    icon = png(2, 2, (10, 120, 200))
    theme_settings("global logo upload", "/admin/appearance/settings",
                   {"files[logo_upload]": ("cfgimp logo.png", logo, "image/png")})
    theme_settings("global logo upload again", "/admin/appearance/settings",
                   {"files[logo_upload]": ("cfgimp logo.png", logo, "image/png")})
    theme_settings("global favicon upload", "/admin/appearance/settings",
                   {"files[favicon_upload]": ("cfgimp-favicon.png", icon, "image/png")})
    theme_settings("stark logo and favicon upload", "/admin/appearance/settings/stark",
                   {"files[logo_upload]": ("cfgimp-stark.png", logo, "image/png"),
                    "files[favicon_upload]": ("cfgimp-stark-icon.png", icon, "image/png")})
    theme_settings("logo upload with a wrong extension", "/admin/appearance/settings",
                   {"files[logo_upload]": ("cfgimp-logo.txt", b"not an image", "text/plain")})


def format_form(step, format_id, values):
    path = f"/admin/config/content/formats/manage/{format_id}"
    r = get(path)
    r = post(r.text, path, "filter-format-edit-form", values, "Save configuration")
    report(step, r)


def step_ckeditor5():
    format_form("basic_html saved unchanged", "basic_html", {})
    format_form("basic_html renamed, nofollow", "basic_html", {
        "name": "Basic HTML edited",
        "filters[filter_html][settings][filter_html_nofollow]": "1",
    })
    format_form("full_html saved unchanged", "full_html", {})


login()
for step in STEPS:
    globals()[step]()
