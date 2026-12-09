"""Media delete journey on the media scratch site.

Usage: python3 -I journey.py <php base> <rupal base> <out dir>

For each side: create.php makes a fresh image media item with its own file
(drush, the same code for both sides), the rows of the item are dumped,
the side's web UI deletes it as admin (GET /media/<mid>/delete, POST the
confirm form; login through the login form, logout through the confirm
form in `finally`), and the rows are dumped again. The dumps of both sides
are compared with the IDs and timestamps masked (rows.json per side and
step). Both sites get `Host: media-scratch`.
"""

import http.cookiejar
import json
import os
import re
import subprocess
import sys
import urllib.parse
import urllib.request

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
DB = HOST.replace("-", "_")
TABLES = [
    ("media", "mid"),
    ("media_revision", "mid"),
    ("media_field_data", "mid"),
    ("media_field_revision", "mid"),
    ("media__field_media_image", "entity_id"),
    ("media_revision__field_media_image", "entity_id"),
]


def drush(*args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (HOST, " ".join(args))
    return subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True).stdout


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


def dump(mid, fid):
    out = {}
    for table, col in TABLES:
        out[table] = sql("SELECT * FROM %s WHERE %s = %d" % (table, col, mid))
    out["file_managed"] = sql("SELECT * FROM file_managed WHERE fid = %d" % fid)
    out["file_usage"] = sql("SELECT * FROM file_usage WHERE fid = %d ORDER BY type, id" % fid)
    return out


def mask(rows, mid, fid):
    """IDs and per-run values as placeholders."""
    text = json.dumps(rows, sort_keys=True)
    keys = ("uuid", "created", "changed", "revision_created", "vid", "revision_id", "filename", "uri")
    data = json.loads(text)
    for table in data.values():
        for row in table:
            for k in list(row):
                if k in keys:
                    row[k] = "<%s>" % k
                if row[k] == str(mid):
                    row[k] = "<mid>"
                if row[k] == str(fid):
                    row[k] = "<fid>"
                if isinstance(row[k], str):
                    row[k] = re.sub(r"Journey (php|rupal)", "Journey <side>", row[k])
    return data


class Client:
    def __init__(self, base):
        self.base = base.rstrip("/")
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(self.jar), urllib.request.ProxyHandler({}), NoRedirect()
        )

    def request(self, path, data=None):
        body = urllib.parse.urlencode(data).encode() if data is not None else None
        req = urllib.request.Request(self.base + path, data=body, headers={"Host": HOST})
        try:
            with self.opener.open(req) as r:
                return r.status, r.read().decode("utf-8", "replace"), {k.lower(): v for k, v in r.headers.items()}
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace"), {k.lower(): v for k, v in e.headers.items()}

    def form(self, path, form_id, values, op):
        status, html, _ = self.request(path)
        if status != 200:
            raise SystemExit("GET %s: %s" % (path, status))
        m = re.search(r'<form[^>]*id="%s"(.*?)</form>' % re.escape(form_id.replace("_", "-")), html, re.S)
        if not m:
            raise SystemExit("no form %s on %s" % (form_id, path))
        fields = dict(re.findall(r'<input[^>]*name="(form_build_id|form_token|form_id)"[^>]*value="([^"]*)"', m.group(1)))
        fields.update(values)
        fields["op"] = op
        return self.request(path, fields)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def side(label, base, out):
    created = json.loads(drush("php:script", "rupal-spikes/media/create.php", "--", label).strip().splitlines()[-1])
    mid, fid = created["mid"], created["fid"]
    steps = {"1-created": dump(mid, fid)}
    client = Client(base)
    status, _, _ = client.form("/user/login", "user_login_form", {"name": "admin", "pass": "admin"}, "Log in")
    if status not in (302, 303):
        raise SystemExit("%s login: %s" % (label, status))
    try:
        status, _, headers = client.form("/media/%d/delete" % mid, "media_image_delete_form", {"confirm": "1"}, "Delete")
        steps["2-delete-status"] = {"status": [{"code": str(status), "location": headers.get("location", "")}]}
        steps["3-deleted"] = dump(mid, fid)
    finally:
        client.form("/user/logout/confirm", "user_logout_confirm", {}, "Log out")
    masked = {k: mask(v, mid, fid) for k, v in steps.items()}
    os.makedirs(out, exist_ok=True)
    json.dump({"mid": mid, "fid": fid, "steps": masked}, open(os.path.join(out, label + ".json"), "w"), indent=1, sort_keys=True)
    # The file of the journey (the media item is gone; the file stays, as in PHP).
    sql("DELETE FROM file_usage WHERE fid = %d" % fid)
    sql("DELETE FROM file_managed WHERE fid = %d" % fid)
    return masked


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    a = side("php", php, out)
    b = side("rupal", rupal, out)
    equal = 0
    total = 0
    for step in a:
        for table in a[step]:
            total += 1
            if a[step][table] == b.get(step, {}).get(table):
                equal += 1
            else:
                print("DIFF", step, table)
                print("  php:  ", json.dumps(a[step][table], sort_keys=True))
                print("  rupal:", json.dumps(b.get(step, {}).get(table), sort_keys=True))
    print("%d/%d tables equal" % (equal, total))


main()
