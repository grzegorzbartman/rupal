"""oEmbed journey of the media scratch site:
add, edit and delete a `remote_video` media item through the forms, without
JavaScript, on PHP and on Rupal, with the recorded oEmbed fixtures.

Usage: python3 -I oembed_journey.py <php base> <rupal base> <out dir>

Start `oembed_fixture_server.py` first (port 8515, base
http://172.17.0.1:8515). The script sets `media.settings:
oembed_providers_url` of the scratch site to the fixture server and puts
the old value back at the end. Per side, as admin:

0. the `media`/`oembed_providers` key/value row is deleted, so each side
   fetches the provider list and writes the row itself;
1. POST /media/add/remote_video with the recorded YouTube URL: the media
   item (name from the resource title, `field_map` title => name), the
   thumbnail downloaded to public://oembed_thumbnails/<Y-m>/<hash>.jpg and
   its file entity, the key/value row (PHP serialized Provider/Endpoint
   objects; `expires` masked);
2. GET /media/<mid>/edit (its `<main>` is compared: the `oembed_textfield`
   widget with the URL), POST Save with a revision log message;
3. POST the delete form.

After each step the six media tables, the thumbnail's `file_managed` and
`file_usage` rows, the SHA-256 of the thumbnail file, the key/value row and
the `media` watchdog rows (newer than the start) are dumped and compared,
with IDs, UUIDs, times, `expires` and fids masked. The script deletes what
it made: the thumbnail rows and file, the watchdog rows, the key/value row.
Both sites get `Host: media-scratch`.
"""

import hashlib
import html.parser
import http.cookiejar
import json
import os
import re
import shlex
import subprocess
import sys
import urllib.parse
import urllib.request
import uuid

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
DB = HOST.replace("-", "_")
FILES = os.environ.get("JOURNEY_FILES", "/home/dev/rupal-ref/web/sites/%s/files" % HOST)
FIXTURE_BASE = os.environ.get("OEMBED_BASE", "http://172.17.0.1:8515")
WATCH = "https://www.youtube.com/watch?v=jNQXAC9IVRw"
SOURCE = "field_media_oembed_video"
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


def drush(*args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (HOST, " ".join(shlex.quote(a) for a in args))
    return subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True).stdout.strip()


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


THUMBS = "file_managed f WHERE f.uri LIKE 'public://oembed_thumbnails/%'"


def dump(mid, wid):
    out = {}
    for table, col in TABLES:
        out[table] = sql("SELECT * FROM %s WHERE %s = %d ORDER BY 2" % (table, col, mid))
    out["thumbnail_file"] = sql("SELECT f.* FROM " + THUMBS + " ORDER BY f.fid")
    out["thumbnail_usage"] = sql(
        "SELECT u.* FROM file_usage u JOIN " + THUMBS.replace(" WHERE ", " ON f.fid = u.fid WHERE ") + " ORDER BY u.type, u.id")
    out["thumbnail_sha256"] = []
    for row in out["thumbnail_file"]:
        path = os.path.join(FILES, row["uri"].replace("public://", "", 1))
        digest = hashlib.sha256(open(path, "rb").read()).hexdigest() if os.path.isfile(path) else "missing"
        out["thumbnail_sha256"].append({"uri": row["uri"], "sha256": digest})
    out["key_value"] = sql(
        "SELECT collection, name, value FROM key_value WHERE collection = 'media' AND name = 'oembed_providers'")
    out["watchdog"] = sql(
        "SELECT type, message, variables, severity, link FROM watchdog WHERE type = 'media' AND wid > %d ORDER BY wid" % wid)
    return out


THUMB_FID = []


def mask(data, mid):
    keys = ("uuid", "created", "changed", "revision_created", "vid", "revision_id", "timestamp")
    data = json.loads(json.dumps(data))
    for table in data.values():
        for row in table:
            for k in list(row):
                v = row[k]
                if k in keys:
                    row[k] = "<%s>" % k
                elif k in ("mid", "entity_id", "id") and v == str(mid):
                    row[k] = "<mid>"
                elif (k in ("fid", "thumbnail__target_id")) and v in THUMB_FID:
                    row[k] = "<thumbnail fid>"
                elif isinstance(v, str):
                    v = v.replace("/media/%d/" % mid, "/media/<mid>/")
                    row[k] = re.sub(r'(s:7:"expires";i:)\d+', r"\1<expires>", v)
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


def cleanup(wid):
    del THUMB_FID[:]
    for row in sql("SELECT f.fid, f.uri FROM " + THUMBS):
        THUMB_FID.append(row["fid"])
        path = os.path.join(FILES, row["uri"].replace("public://", "", 1))
        if os.path.isfile(path):
            os.remove(path)
        sql("DELETE FROM file_usage WHERE fid = %s" % row["fid"])
        sql("DELETE FROM file_managed WHERE fid = %s" % row["fid"])
    sql("DELETE FROM watchdog WHERE type = 'media' AND wid > %d" % wid)
    sql("DELETE FROM key_value WHERE collection = 'media' AND name = 'oembed_providers'")


def side(label, base, out):
    client = Client(base)
    if sql("SELECT f.fid FROM " + THUMBS):
        raise SystemExit("%s: an oEmbed thumbnail exists before the journey" % label)
    sql("DELETE FROM key_value WHERE collection = 'media' AND name = 'oembed_providers'")
    wid = int(sql("SELECT COALESCE(MAX(wid), 0) AS w FROM watchdog")[0]["w"])
    last_mid = int(sql("SELECT COALESCE(MAX(mid), 0) AS m FROM media")[0]["m"])
    status, _, _ = client.get_submit("/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, ("op", "Log in"))
    if status not in (302, 303):
        raise SystemExit("%s login: %s" % (label, status))
    steps, pages = {}, {}
    mid = 0
    try:
        status, page, headers = client.get_submit(
            "/media/add/remote_video", "media-remote-video-add-form",
            {"%s[0][value]" % SOURCE: WATCH}, ("op", "Save"))
        rows = sql("SELECT mid FROM media WHERE mid > %d AND bundle = 'remote_video'" % last_mid)
        if not rows:
            raise SystemExit("%s save: %s %s, no media item\n%s" % (
                label, status, headers.get("x-rupal-not-implemented-reason", ""), page[:300]))
        mid = int(rows[0]["mid"])
        steps["1-save-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["1-saved"] = dump(mid, wid)
        _, page, _ = client.request("/media/%d/edit" % mid)
        pages["edit"] = main_of(page, label).replace("/media/%d/" % mid, "/media/<mid>/")
        status, _, headers = client.get_submit(
            "/media/%d/edit" % mid, "media-remote-video-edit-form",
            {"revision_log_message[0][value]": "oEmbed %s log" % label}, ("op", "Save"))
        steps["2-edit-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["2-edited"] = dump(mid, wid)
        status, _, headers = client.get_submit(
            "/media/%d/delete" % mid, "media-remote-video-delete-form", {"confirm": "1"}, ("op", "Delete"))
        steps["3-delete-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["3-deleted"] = dump(mid, wid)
    finally:
        client.get_submit("/user/logout/confirm", "user-logout-confirm", {}, ("op", "Log out"))
        cleanup(wid)
    masked = {k: mask(v, mid) for k, v in steps.items()}
    text = json.dumps(masked).replace("oEmbed %s log" % label, "oEmbed <side> log")
    masked = json.loads(text)
    os.makedirs(out, exist_ok=True)
    json.dump({"mid": mid, "steps": masked}, open(os.path.join(out, label + ".json"), "w"), indent=1, sort_keys=True)
    for k, v in pages.items():
        open(os.path.join(out, "%s-%s.html" % (label, k)), "w").write(v)
    return masked, pages


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    old = drush("php:eval", "echo \\Drupal::config('media.settings')->get('oembed_providers_url');")
    drush("config:set", "media.settings", "oembed_providers_url", FIXTURE_BASE + "/providers.json", "-y")
    try:
        a, pa = side("php", php, out)
        b, pb = side("rupal", rupal, out)
    finally:
        drush("config:set", "media.settings", "oembed_providers_url", old, "-y")
    equal = total = 0
    for step in a:
        for table in a[step]:
            total += 1
            if a[step][table] == b.get(step, {}).get(table):
                equal += 1
            else:
                print("DIFF", step, table)
                print("  php:  ", json.dumps(a[step][table], sort_keys=True)[:3000])
                print("  rupal:", json.dumps(b.get(step, {}).get(table), sort_keys=True)[:3000])
    for k in pa:
        total += 1
        if pa[k] == pb.get(k):
            equal += 1
        else:
            print("DIFF page", k, "(diff %s/php-%s.html %s/rupal-%s.html)" % (out, k, out, k))
    print("%d/%d equal" % (equal, total))


main()
