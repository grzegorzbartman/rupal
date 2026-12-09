#!/usr/bin/env python3
"""Image widget settings and upload errors, PHP vs Rupal.

Run as root from the repository root, on a scratch site of `standard` (never rupal-ref) made
with `settings-setup.php` (the `article` type with `field_image`: max_filesize 1 KB, alt field
required, title field on) and dumped once:

  JOURNEY_HOST=<site> python3 -I parity/journeys/file/settings_journey.py php <dump> <out>
  JOURNEY_HOST=<site> python3 -I parity/journeys/file/settings_journey.py rupal <dump> <out> <rupal url>
  python3 -I parity/journeys/file/settings_journey.py compare <out>

Each side restores the dump (and deletes the site's `2026-01` upload folder), logs in, then:
01 the add form (the help text's size limit), 02 an AJAX upload over `max_filesize`, 03 an
AJAX upload with a wrong extension (the error message of each response), 04 a Save without
JavaScript with a file over the limit, 05 the Upload button without JavaScript with a small
PNG (the alt and title inputs), 06 Save without the required alt text, 07 Save with alt and
title. Compared: status, the messages (texts of the error messages), the limit text, which
inputs the widget has, and the rows (node__field_image, file_managed, file_usage,
node_field_data) after each step. Start `rupal serve` (drupal-themes build) after the
restore of the Rupal side: this script restores, then waits for the URL.
"""

import html
import html.parser
import http.cookiejar
import json
import os
import re
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zlib

HOST = os.environ.get("JOURNEY_HOST", "jafb-scratch")
DB = HOST.replace("-", "_")
FILES = "/home/dev/rupal-ref/web/sites/%s/files" % HOST
HERE = os.path.dirname(os.path.abspath(__file__))
# A 2x2 PNG (under 1 KB) and the journey picture (20 KB, over the limit).
def png(width, height):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))
    raw = b"".join(b"\x00" + b"\x10\x80\xf0" * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


SMALL_PNG = png(3, 2)
BIG_PNG = open(os.path.join(HERE, "upl-picture.png"), "rb").read()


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


def restore(dump):
    subprocess.run(["rm", "-rf", os.path.join(FILES, "2026-01")], check=True)
    with open(dump, "rb") as f:
        subprocess.run(["docker", "exec", "-i", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", DB],
                       stdin=f, check=True, capture_output=True)
    for t in sql("SELECT table_name AS t FROM information_schema.tables WHERE table_schema = DATABASE() "
                 "AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"):
        sql("DELETE FROM %s" % t["t"])


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


class FormParser(html.parser.HTMLParser):
    """The successful controls of one form, like a browser without JS."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id, self.inside, self.fields = form_id, False, []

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

    def handle_endtag(self, tag):
        if tag == "form":
            self.inside = False


def multipart(fields, files):
    b = "----journey" + uuid.uuid4().hex
    body = b""
    for n, v in fields:
        body += ('--%s\r\nContent-Disposition: form-data; name="%s"\r\n\r\n' % (b, n)).encode() + (v or "").encode() + b"\r\n"
    for n, (fname, data, mime) in files.items():
        body += ('--%s\r\nContent-Disposition: form-data; name="%s"; filename="%s"\r\nContent-Type: %s\r\n\r\n'
                 % (b, n, fname, mime)).encode() + data + b"\r\n"
    body += ("--%s--\r\n" % b).encode()
    return body, "multipart/form-data; boundary=" + b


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
            with self.opener.open(req, timeout=120) as r:
                return r.status, r.read().decode("utf-8", "replace"), {k.lower(): v for k, v in r.headers.items()}
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace"), {k.lower(): v for k, v in e.headers.items()}

    def submit(self, path, page, form_id, values, extra, files):
        p = FormParser(form_id)
        p.feed(page)
        over = dict(values)
        fields = [(n, over.pop(n, v)) for n, v in p.fields] + list(over.items()) + extra
        body, ctype = multipart(fields, files)
        return self.request(path, body, ctype)


def login(c):
    status, page, _ = c.request("/user/login")
    p = FormParser("user-login-form")
    p.feed(page)
    fields = dict(p.fields)
    fields.update({"name": "admin", "pass": "admin", "op": "Log in"})
    status, _, _ = c.request("/user/login", urllib.parse.urlencode(fields).encode(),
                             "application/x-www-form-urlencoded")
    if status not in (302, 303):
        raise SystemExit("login: %s" % status)


UPLOAD_ERROR = re.compile(r"The specified file .*?</ul>", re.S)
REQUIRED = re.compile(r"[A-Z][^<>]{0,80}? field is required\.")


def text(fragment):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", fragment))).strip()


def messages(page):
    return [text(m) for m in UPLOAD_ERROR.findall(page)] + sorted(set(REQUIRED.findall(page)))


def widget_facts(page):
    return {
        "limit": re.findall(r"([\d.]+ [KMGT]?B) limit", page),
        "alt_input": bool(re.search(r'name="field_image\[0\]\[alt\]"', page)),
        "title_input": bool(re.search(r'name="field_image\[0\]\[title\]"', page)),
        "fids": re.findall(r'name="field_image\[0\]\[fids\]"[^>]*value="(\d*)"', page)
        + re.findall(r'value="(\d+)"[^>]*name="field_image\[0\]\[fids\]"', page),
    }


def rows():
    return {
        "node_field_data": sql("SELECT nid, vid, type, title, status FROM node_field_data ORDER BY nid"),
        "node__field_image": sql("SELECT entity_id, revision_id, delta, field_image_target_id AS fid, "
                                 "field_image_alt AS alt, field_image_title AS title, "
                                 "field_image_width AS width, field_image_height AS height "
                                 "FROM node__field_image ORDER BY entity_id"),
        "file_managed": sql("SELECT fid, uid, filename, uri, filemime, filesize, status, created "
                            "FROM file_managed ORDER BY fid"),
        "file_usage": sql("SELECT fid, module, type, id, count FROM file_usage ORDER BY fid"),
    }


def side(label, base, out):
    os.makedirs(out, exist_ok=True)
    c = Client(base)
    login(c)
    steps = []

    def record(name, status, page, extra=None):
        rec = {"step": name, "status": status, "messages": messages(page), "widget": widget_facts(page),
               "rows": rows()}
        rec.update(extra or {})
        steps.append(rec)
        with open(os.path.join(out, "%s-%s.html" % (label, name)), "w", encoding="utf-8") as f:
            f.write(page)

    form = "/node/add/article"
    status, page, _ = c.request(form)
    record("01-form", status, page)
    form_page = page
    ajax_path = form + "?element_parents=field_image/widget/0&ajax_form=1&_wrapper_format=drupal_ajax"
    ajax_extra = [("_triggering_element_name", "field_image_0_upload_button"),
                  ("_triggering_element_value", "Upload"), ("_drupal_ajax", "1")]
    for name, file in [("02-ajax-too-large", ("upl-picture.png", BIG_PNG, "image/png")),
                       ("03-ajax-extension", ("upl-notes.txt", b"plain text\n", "text/plain"))]:
        status, body, headers = c.submit(ajax_path, form_page, "node-article-form",
                                         {"title[0][value]": "Settings journey"}, ajax_extra,
                                         {"files[field_image_0]": file})
        try:
            commands = json.loads(body)
            data = "".join(cmd.get("data") or "" for cmd in commands if isinstance(cmd.get("data"), str))
        except ValueError:
            data = body
        record(name, status, data, {"content_type": headers.get("content-type", "").split(";")[0]})
    status, page, _ = c.submit(form, form_page, "node-article-form", {"title[0][value]": "Settings journey"},
                               [("op", "Save")], {"files[field_image_0]": ("upl-picture.png", BIG_PNG, "image/png")})
    record("04-save-too-large", status, page)
    status, page, _ = c.submit(form, form_page, "node-article-form", {"title[0][value]": "Settings journey"},
                               [("field_image_0_upload_button", "Upload")],
                               {"files[field_image_0]": ("upl-small.png", SMALL_PNG, "image/png")})
    record("05-upload", status, page)
    status, page, _ = c.submit(form, page, "node-article-form", {"title[0][value]": "Settings journey"},
                               [("op", "Save")], {})
    record("06-save-without-alt", status, page)
    status, page, headers = c.submit(form, page, "node-article-form",
                                     {"title[0][value]": "Settings journey", "field_image[0][alt]": "Alt text",
                                      "field_image[0][title]": "Image title"}, [("op", "Save")], {})
    record("07-save", status, page, {"location": re.sub(r"^https?://[^/]+", "", headers.get("location", ""))})
    with open(os.path.join(out, "%s.json" % label), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print("%s: %d steps" % (label, len(steps)))


def compare(out):
    php = json.load(open(os.path.join(out, "php.json"), encoding="utf-8"))
    rupal = json.load(open(os.path.join(out, "rupal.json"), encoding="utf-8"))
    equal = 0
    for p, r in zip(php, rupal):
        diffs = [k for k in p if k != "step" and p[k] != r.get(k)]
        if not diffs:
            equal += 1
        print("%-22s %s" % (p["step"], "equal" if not diffs else "DIFF " + ", ".join(diffs)))
        for k in diffs:
            print("   php:   %s\n   rupal: %s" % (json.dumps(p[k])[:600], json.dumps(r.get(k))[:600]))
    print("\nsteps equal: %d/%d" % (equal, len(php)))
    return 0 if equal == len(php) == len(rupal) else 1


def main():
    mode = sys.argv[1]
    if mode == "compare":
        return compare(sys.argv[2])
    dump, out = sys.argv[2], sys.argv[3]
    restore(dump)
    if mode == "php":
        subprocess.run(["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev drush --uri=http://%s cr" % HOST],
                       check=True, capture_output=True)
        port = subprocess.run(["docker", "port", "ddev-rupal-ref-web", "80/tcp"], capture_output=True,
                              text=True, check=True).stdout.splitlines()[0].rsplit(":", 1)[1]
        side("php", "http://127.0.0.1:%s" % port, out)
    else:
        base = sys.argv[4]
        for _ in range(120):
            try:
                urllib.request.build_opener(urllib.request.ProxyHandler({})).open(base + "/", timeout=5)
                break
            except urllib.error.HTTPError:
                break
            except OSError:
                time.sleep(1)
        side("rupal", base, out)
    restore(dump)
    return 0


if __name__ == "__main__":
    sys.exit(main())
