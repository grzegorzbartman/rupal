"""Media form journey on the media scratch site.

Usage: python3 -I form_journey.py <php base> <rupal base> <out dir> [image|document|audio|video]

The media type (default `image`) picks the source field: `image` uploads a
PNG through `image_image` (with the alt text), the others a small file
through `file_generic`. For `audio` and
`video` the thumbnail is the `audio.png`/`video.png` icon: when it has no
file entity yet, `Media::loadThumbnail()` creates one; the script dumps
that row (`thumbnail_file`) and deletes it after each side, so both sides
create it.

For each side, as admin, without JavaScript (the browser posts the whole
form; the Upload button is the `js-hide` submit button of the widget):

1. GET /media/add/image, POST the form with `form-<side>.png` and the Upload
   button (multipart): the rebuilt form shows the file and the alt field;
2. POST Save with the alt text: the new media item (name from the file,
   thumbnail = the image, `file_usage` count 2) and the redirect;
3. GET /media/<mid>/edit, POST Save with a new alt text and a revision log
   message (a new revision: the media type's `new_revision`);
4. delete through /media/<mid>/delete.

The rows of the media tables, `file_managed`, `file_usage` and the `media`
watchdog rows are dumped after each step and compared with IDs, UUIDs,
times, file names and the side's name masked. The <main> of the rebuilt
form (step 1) is compared too (form tokens, build IDs, fids and `itok`
masked). The script deletes its file and watchdog rows at the end.
Both sites get `Host: media-scratch`.
"""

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
FILES = os.environ.get("JOURNEY_FILES", "/home/dev/rupal-ref/web/sites/%s/files" % HOST)
PNG = os.path.join(
    os.environ.get("RUPAL_DRUPAL_ROOT", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "tmp", "drupal")),
    "core/tests/fixtures/files/image-test.png",
)
TYPE = sys.argv[4] if len(sys.argv) > 4 else "image"
SOURCE = {
    "image": "field_media_image",
    "document": "field_media_document",
    "audio": "field_media_audio_file",
    "video": "field_media_video_file",
}[TYPE]
EXT = {"image": "png", "document": "txt", "audio": "mp3", "video": "mp4"}[TYPE]
MIME = {"document": "text/plain", "audio": "audio/mpeg", "video": "video/mp4"}.get(TYPE)
THUMB = {"audio": "public://media-icons/generic/audio.png", "video": "public://media-icons/generic/video.png"}.get(TYPE)
TABLES = [
    ("media", "mid"),
    ("media_revision", "mid"),
    ("media_field_data", "mid"),
    ("media_field_revision", "mid"),
    ("media__" + SOURCE, "entity_id"),
    ("media_revision__" + SOURCE, "entity_id"),
]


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


def dump(mid, fids):
    out = {}
    for table, col in TABLES:
        out[table] = sql("SELECT * FROM %s WHERE %s = %d ORDER BY 2" % (table, col, mid))
    ids = ",".join(str(f) for f in fids)
    out["file_managed"] = sql("SELECT * FROM file_managed WHERE fid IN (%s) ORDER BY fid" % ids)
    out["file_usage"] = sql("SELECT * FROM file_usage WHERE fid IN (%s) ORDER BY fid, type, id" % ids)
    if THUMB:
        out["thumbnail_file"] = sql("SELECT * FROM file_managed WHERE uri = '%s'" % THUMB)
        out["thumbnail_usage"] = sql(
            "SELECT u.* FROM file_usage u JOIN file_managed f ON f.fid = u.fid WHERE f.uri = '%s' ORDER BY u.type, u.id" % THUMB)
    out["watchdog"] = sql(
        "SELECT type, message, variables, severity, link FROM watchdog WHERE type = 'media' AND variables LIKE '%%form-%s%%' ORDER BY wid"
        % LABEL[0]
    )
    return out


LABEL = ["x"]
THUMB_FID = []


def mask(data, mid, fid, label):
    keys = ("uuid", "created", "changed", "revision_created", "vid", "revision_id", "uri")
    data = json.loads(json.dumps(data))
    for table in data.values():
        for row in table:
            for k in list(row):
                v = row[k]
                if k in keys:
                    row[k] = "<%s>" % k
                elif k in ("mid", "entity_id", "id") and v == str(mid):
                    row[k] = "<mid>"
                elif (k == "fid" or k.endswith("target_id")) and v == str(fid):
                    row[k] = "<fid>"
                elif (k == "fid" or k == "thumbnail__target_id") and v in THUMB_FID:
                    row[k] = "<thumbnail fid>"
                elif isinstance(v, str):
                    v = v.replace("/media/%d/" % mid, "/media/<mid>/")
                    v = re.sub(r's:\d+:"([^"]*form-%s[^"]*)"' % label, lambda m: 's:N:"%s"' % m.group(1), v)
                    row[k] = v.replace("form-" + label, "form-<side>").replace("Form " + label, "Form <side>")
    return data


def main_of(page, label):
    m = re.search(r"<main.*?</main>", page, re.S)
    text = m.group(0) if m else page
    for a, b in [
        # The selector first: Html::getId() collapses `--`, so its length
        # varies with the random build ID.
        (r'(data-drupal-selector="form-)[a-z0-9_-]+', r"\1X"),
        (r"form-[A-Za-z0-9_-]{43}", "FORM_BUILD_ID"),
        (r'(name="form_token" value=")[^"]+', r"\1TOKEN"),
        (r"(itok=)[A-Za-z0-9_-]+", r"\1X"),
        (r"(token=)[A-Za-z0-9_-]+", r"\1X"),
        (r'(-file-)\d+(-filename)', r"\1N\2"),
        (r'(\[fids\]" value=")\d+', r"\1N"),
        (r'(name="created\[0\]\[value\]\[time\]" value=")[0-9:]+', r"\1T"),
        (r"(/entity_reference_autocomplete/user/default/)[^\"]+", r"\1KEY"),
    ]:
        text = re.sub(a, b, text)
    return text.replace("form-" + label, "form-<side>")


def side(label, base, out):
    LABEL[0] = label
    client = Client(base)
    status, _, _ = client.get_submit("/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, ("op", "Log in"))
    if status not in (302, 303):
        raise SystemExit("%s login: %s" % (label, status))
    steps, pages = {}, {}
    fid = mid = 0
    try:
        if TYPE == "image":
            data, mime = open(PNG, "rb").read(), "image/png"
        else:
            data, mime = b"Form journey document\n", MIME
        if THUMB and sql("SELECT fid FROM file_managed WHERE uri = '%s'" % THUMB):
            raise SystemExit("%s: the thumbnail file %s exists before the journey" % (label, THUMB))
        add = "/media/add/" + TYPE
        _, page, _ = client.request(add)
        status, page, _ = client.submit(
            add, page, "media-%s-add-form" % TYPE, {},
            ("%s_0_upload_button" % SOURCE, "Upload"),
            files={"files[%s_0]" % SOURCE: ("form-%s.%s" % (label, EXT), data, mime)},
        )
        pages["1-upload"] = main_of(page, label)
        m = re.search(r'name="%s\[0\]\[fids\]" value="(\d+)"' % SOURCE, page)
        if status != 200 or not m:
            raise SystemExit("%s upload: %s" % (label, status))
        fid = int(m.group(1))
        alt = {"%s[0][alt]" % SOURCE: "Form %s alt" % label} if TYPE == "image" else {}
        status, _, headers = client.submit(add, page, "media-%s-add-form" % TYPE, alt, ("op", "Save"))
        rows = sql("SELECT mid FROM media_field_data WHERE name = 'form-%s.%s'" % (label, EXT))
        if not rows:
            raise SystemExit("%s save: %s, no media item form-%s.%s" % (label, status, label, EXT))
        mid = int(rows[0]["mid"])
        steps["2-save-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["2-saved"] = dump(mid, [fid])
        values = {"revision_log_message[0][value]": "Form %s log" % label}
        if TYPE == "image":
            values["%s[0][alt]" % SOURCE] = "Form %s alt 2" % label
        status, _, headers = client.get_submit(
            "/media/%d/edit" % mid, "media-%s-edit-form" % TYPE, values, ("op", "Save"),
        )
        steps["3-edit-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["3-edited"] = dump(mid, [fid])
        status, _, headers = client.get_submit(
            "/media/%d/delete" % mid, "media-%s-delete-form" % TYPE, {"confirm": "1"}, ("op", "Delete"))
        steps["4-delete-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["4-deleted"] = dump(mid, [fid])
    finally:
        client.get_submit("/user/logout/confirm", "user-logout-confirm", {}, ("op", "Log out"))
        if fid:
            for row in sql("SELECT uri FROM file_managed WHERE fid = %d" % fid):
                path = os.path.join(FILES, row["uri"].replace("public://", "", 1))
                if os.path.isfile(path):
                    os.remove(path)
            sql("DELETE FROM file_usage WHERE fid = %d" % fid)
            sql("DELETE FROM file_managed WHERE fid = %d" % fid)
        sql("DELETE FROM watchdog WHERE type = 'media' AND variables LIKE '%%form-%s%%'" % label)
        del THUMB_FID[:]
        if THUMB:
            for row in sql("SELECT fid FROM file_managed WHERE uri = '%s'" % THUMB):
                THUMB_FID.append(row["fid"])
                sql("DELETE FROM file_usage WHERE fid = %s" % row["fid"])
                sql("DELETE FROM file_managed WHERE fid = %s" % row["fid"])
    masked = {k: mask(v, mid, fid, label) for k, v in steps.items()}
    os.makedirs(out, exist_ok=True)
    json.dump({"mid": mid, "fid": fid, "steps": masked}, open(os.path.join(out, label + ".json"), "w"), indent=1, sort_keys=True)
    for k, v in pages.items():
        open(os.path.join(out, "%s-%s.html" % (label, k)), "w").write(v)
    return masked, pages


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    a, pa = side("php", php, out)
    b, pb = side("rupal", rupal, out)
    equal = total = 0
    for step in a:
        for table in a[step]:
            total += 1
            if a[step][table] == b.get(step, {}).get(table):
                equal += 1
            else:
                print("DIFF", step, table)
                print("  php:  ", json.dumps(a[step][table], sort_keys=True))
                print("  rupal:", json.dumps(b.get(step, {}).get(table), sort_keys=True))
    for k in pa:
        total += 1
        if pa[k] == pb.get(k):
            equal += 1
        else:
            print("DIFF page", k, "(diff %s/php-%s.html %s/rupal-%s.html)" % (out, k, out, k))
    print("%d/%d equal" % (equal, total))


main()
