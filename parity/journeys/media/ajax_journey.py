"""AJAX upload and remove of the media forms on the media scratch site.

Usage: python3 -I ajax_journey.py <php base> <rupal base> <out dir>

For each side, as admin: the AJAX requests of ajax.js for the Upload and
Remove buttons of `file_generic` (/media/add/document) and `image_image`
(/media/add/image, with the alt element in the response): multipart POSTs
of the whole form with `_triggering_element_name`, `_drupal_ajax` and
`ajax_page_state` to `?element_parents=<field>/widget/0&ajax_form=1&
_wrapper_format=drupal_ajax`. Remove first uploads without JavaScript.
The JSON commands (`settings`, `update_build_id`, `insert` replaceWith)
are compared with random HTML ID suffixes, build IDs, fids, `itok` and
the side's file name masked; status and content type too. The script
deletes the temporary files it made (rows and files).
Both sites get `Host: media-scratch`.
"""

import difflib
import html.parser
import http.cookiejar
import json
import os
import re
import subprocess
import sys
import urllib.parse
import urllib.request
import uuid

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
DB = HOST.replace("-", "_")


def sql(query):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-B", DB, "-e", query],
        capture_output=True, text=True, check=True,
    ).stdout
    lines = out.splitlines()
    if not lines:
        return []
    head = lines[0].split("\t")
    return [dict(zip(head, line.split("\t"))) for line in lines[1:]]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


class FormParser(html.parser.HTMLParser):
    """The successful controls of one form, like a browser without JS."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id, self.inside, self.fields = form_id, False, []
        self.textarea = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.inside = a.get("id") == self.form_id
        elif self.inside and tag == "input" and a.get("name"):
            t = a.get("type", "text")
            if t in ("checkbox", "radio"):
                if "checked" in a:
                    self.fields.append((a["name"], a.get("value", "on")))
            elif t not in ("submit", "button", "file"):
                self.fields.append((a["name"], a.get("value", "")))
        elif self.inside and tag == "textarea":
            self.textarea = [a.get("name"), ""]

    def handle_endtag(self, tag):
        if tag == "form":
            self.inside = False
        elif tag == "textarea" and self.textarea:
            self.fields.append(tuple(self.textarea))
            self.textarea = None

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data


class Client:
    def __init__(self, base):
        self.base = base.rstrip("/")
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
            urllib.request.ProxyHandler({}), NoRedirect(),
        )

    def request(self, path, body=None, ctype=None):
        headers = {"Host": HOST}
        if ctype:
            headers["Content-Type"] = ctype
        req = urllib.request.Request(self.base + path, data=body, headers=headers)
        try:
            with self.opener.open(req) as r:
                return r.status, r.read().decode("utf-8", "replace"), {k.lower(): v for k, v in r.headers.items()}
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace"), {k.lower(): v for k, v in e.headers.items()}

    def submit(self, path, page, form_id, values, button, files=None):
        p = FormParser(form_id)
        p.feed(page)
        over = dict(values)
        fields = [(n, over.pop(n, v)) for n, v in p.fields] + list(over.items()) + [button]
        if files is None:
            return self.request(path, urllib.parse.urlencode(fields).encode(), "application/x-www-form-urlencoded")
        b = "----journey" + uuid.uuid4().hex
        body = b""
        for n, v in fields:
            body += ('--%s\r\nContent-Disposition: form-data; name="%s"\r\n\r\n' % (b, n)).encode() + v.encode() + b"\r\n"
        for n, (fname, data, mime) in files.items():
            body += ('--%s\r\nContent-Disposition: form-data; name="%s"; filename="%s"\r\nContent-Type: %s\r\n\r\n'
                     % (b, n, fname, mime)).encode() + data + b"\r\n"
        body += ("--%s--\r\n" % b).encode()
        return self.request(path, body, "multipart/form-data; boundary=" + b)

    def get_submit(self, path, form_id, values, button):
        status, page, _ = self.request(path)
        if status != 200:
            raise SystemExit("GET %s: %s" % (path, status))
        return self.submit(path, page, form_id, values, button)




FILES = os.environ.get("JOURNEY_FILES", "/home/dev/rupal-ref/web/sites/%s/files" % HOST)
PNG = os.path.join(
    os.environ.get("RUPAL_DRUPAL_ROOT", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tmp", "drupal")),
    "core/tests/fixtures/files/image-test.png",
)
CASES = [
    # (name, media type, source field, operation)
    ("document-upload", "document", "field_media_document", "upload"),
    ("document-remove", "document", "field_media_document", "remove"),
    ("image-upload", "image", "field_media_image", "upload"),
    ("image-remove", "image", "field_media_image", "remove"),
]


def multipart(fields, files):
    b = "----ajax" + uuid.uuid4().hex
    body = b""
    for n, v in fields:
        body += ('--%s\r\nContent-Disposition: form-data; name="%s"\r\n\r\n' % (b, n)).encode() + (v or "").encode() + b"\r\n"
    for n, (fname, data, mime) in files.items():
        body += ('--%s\r\nContent-Disposition: form-data; name="%s"; filename="%s"\r\nContent-Type: %s\r\n\r\n'
                 % (b, n, fname, mime)).encode() + data + b"\r\n"
    body += ("--%s--\r\n" % b).encode()
    return body, "multipart/form-data; boundary=" + b


def settings_of(page):
    m = re.search(r'<script type="application/json" data-drupal-selector="drupal-settings-json">(.*?)</script>', page, re.S)
    return json.loads(m.group(1)) if m else {}


def case(client, label, media_type, field, op):
    """One AJAX request like ajax.js (jquery.form: the whole form,
    multipart); `remove` first uploads without JavaScript. Returns the
    response and the fids it made."""
    path = "/media/add/" + media_type
    form_id = "media-%s-add-form" % media_type
    if media_type == "image":
        name, data, mime = "ajax-%s.png" % label, open(PNG, "rb").read(), "image/png"
    else:
        name, data, mime = "ajax-%s.txt" % label, b"AJAX journey\n", "text/plain"
    files = {"files[%s_0]" % field: (name, data, mime)}
    _, page, _ = client.request(path)
    if op == "remove":
        status, page, _ = client.submit(path, page, form_id, {}, ("%s_0_upload_button" % field, "Upload"), files=files)
        if status != 200:
            raise SystemExit("%s no-JS upload: %s" % (label, status))
    aps = settings_of(page).get("ajaxPageState", {})
    p = FormParser(form_id)
    p.feed(page)
    fields = list(p.fields) + [
        ("_triggering_element_name", "%s_0_%s_button" % (field, op)),
        ("_triggering_element_value", "Upload" if op == "upload" else "Remove"),
        ("_drupal_ajax", "1"),
        ("ajax_page_state[theme]", aps.get("theme", "")),
        ("ajax_page_state[theme_token]", aps.get("theme_token", "")),
        ("ajax_page_state[libraries]", aps.get("libraries", "")),
    ]
    body, ctype = multipart(fields, files if op == "upload" else {})
    q = urllib.parse.urlencode({"element_parents": "%s/widget/0" % field, "ajax_form": "1", "_wrapper_format": "drupal_ajax"})
    status, resp, headers = client.request(path + "?" + q, body, ctype)
    fids = [int(m.group(1)) for m in re.finditer(r'\[fids\]" value="(\d+)', page)]
    try:
        commands = json.loads(resp)
    except ValueError:
        commands = None
    for c in commands or []:
        for m in re.finditer(r'\[fids\]" value="(\d+)', str(c.get("data", ""))):
            fids.append(int(m.group(1)))
    return {"status": status, "content-type": headers.get("content-type", ""), "commands": commands, "raw": resp}, fids


def norm(text):
    """Random `Html::getUniqueId()` suffixes (and the lower-cased selector of
    the upload input), build IDs, fids, the side's file name."""
    text = re.sub(r"--[A-Za-z0-9_-]{11}(?=--|[^A-Za-z0-9_-])", "--R", text)
    text = re.sub(r'(-upload)-[a-z0-9-]{6,11}(\\?")', r"\1-r\2", text)
    for a, b in [
        (r"form-[A-Za-z0-9_-]{43}", "FORM_BUILD_ID"),
        (r"(-file-)\d+(-filename)", r"\1N\2"),
        (r'(\[fids\]\\?" value=\\?")\d+', r"\1N"),
        (r"(itok=)[A-Za-z0-9_-]+", r"\1X"),
        (r"ajax-(php|rupal)", "ajax-SIDE"),
    ]:
        text = re.sub(a, b, text)
    return text


def side(label, base, out):
    client = Client(base)
    status, _, _ = client.get_submit("/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, ("op", "Log in"))
    if status not in (302, 303):
        raise SystemExit("%s login: %s" % (label, status))
    results, fids = {}, []
    try:
        for name, media_type, field, op in CASES:
            r, f = case(client, label, media_type, field, op)
            fids += f
            results[name] = r
            open(os.path.join(out, "%s-%s.json" % (label, name)), "w").write(r["raw"])
    finally:
        client.get_submit("/user/logout/confirm", "user-logout-confirm", {}, ("op", "Log out"))
        for fid in sorted(set(fids)):
            for row in sql("SELECT uri FROM file_managed WHERE fid = %d AND status = 0" % fid):
                path = os.path.join(FILES, row["uri"].replace("public://", "", 1))
                if os.path.isfile(path):
                    os.remove(path)
                sql("DELETE FROM file_usage WHERE fid = %d" % fid)
                sql("DELETE FROM file_managed WHERE fid = %d" % fid)
    return results


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    a = side("php", php, out)
    b = side("rupal", rupal, out)
    equal = 0
    for name, _, _, _ in CASES:
        x, y = a[name], b[name]
        if x["commands"] is None or y["commands"] is None:
            print("DIFF %s: status php %s rupal %s (%s)" % (name, x["status"], y["status"], y["raw"][:200]))
            continue
        nx = norm(json.dumps(x["commands"], indent=1))
        ny = norm(json.dumps(y["commands"], indent=1))
        if (x["status"], x["content-type"], nx) == (y["status"], y["content-type"], ny):
            equal += 1
            print("equal %s (%s)" % (name, ", ".join(c["command"] for c in x["commands"])))
        else:
            print("DIFF %s (diff %s/php-%s.json %s/rupal-%s.json)" % (name, out, name, out, name))
            for line in difflib.unified_diff(nx.splitlines(), ny.splitlines(), "php", "rupal", lineterm="", n=0):
                print("  " + line[:300])
    print("%d/%d equal" % (equal, len(CASES)))


main()
