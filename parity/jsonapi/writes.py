#!/usr/bin/env python3
"""JSON:API write parity.

capture: python3 -I parity/jsonapi/writes.py capture --base URL --out DIR
         [--host jsonapi-scratch] [--requests parity/jsonapi/writes.jsonl]
  Logs in as admin and writer (each with the side's own login form), fetches
  each session's `/session/token`, then sends every request of the list in
  order. After each request it reads the content tables of the scratch
  database (`docker exec` into the MySQL container) and stores them with the
  response. The caller restores the same dump before each side.
compare: python3 -I parity/jsonapi/writes.py compare PHP_DIR RUPAL_DIR
  Status, compared headers, body (byte or JSON after the masks) and the rows
  after each request.

Request list: one JSON object per line (`#` lines are comments):
  {"user": "anon|admin|writer", "method": "POST", "path": "/jsonapi/...",
   "headers": {"Content-Type": "application/vnd.api+json",
               "X-CSRF-Token": "{token}"}, "body": {...} or "raw text"}
`{token}` is the user's `/session/token`; `body` objects are sent as JSON.
"""

import argparse
import base64
import hashlib
import html
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

HEADERS = ["content-type", "location", "allow", "cache-control", "x-drupal-dynamic-cache",
           "www-authenticate", "link", "x-drupal-cache"]
# Compared on error responses only: the
# first `Link` header (the 406's alternate links). A REST GET's `Link`
# headers (`EntityResource::addLinkHeaders()`, nine per node) are not ported.
ERROR_ONLY_HEADERS = ["link"]
DB_CONTAINER = os.environ.get("JSONAPI_DB_CONTAINER", "ddev-rupal-ref-db")
DB = os.environ.get("JSONAPI_DB", "jsonapi_scratch")
# The content tables that writes change, ordered by their keys.
TABLES = [
    ("node", "nid"),
    ("node_revision", "vid"),
    ("node_field_data", "nid, langcode"),
    ("node_field_revision", "vid, langcode"),
    ("node__body", "entity_id, delta"),
    ("node_revision__body", "revision_id, delta"),
    ("node__field_tags", "entity_id, delta"),
    ("node_revision__field_tags", "revision_id, delta"),
    ("node__field_image", "entity_id, delta"),
    ("node_revision__field_image", "revision_id, delta"),
    ("taxonomy_index", "nid, tid"),
    ("node_access", "nid, gid, realm"),
    ("path_alias", "id"),
    ("file_managed", "fid"),
    ("file_usage", "fid, type, id, module"),
    ("taxonomy_term_field_data", "tid"),
]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def opener():
    return urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())


def fetch(base, host, path, method="GET", data=None, headers=None):
    path = urllib.parse.quote(path, safe="/?&=%[]:,-_.~+")
    req = urllib.request.Request(base + path, method=method, data=data)
    req.add_header("Host", host)
    for k, v in (headers or {}).items():
        req.add_header(k, v)
    try:
        resp = opener().open(req, timeout=60)
        status, h, body = resp.status, resp.headers, resp.read()
    except urllib.error.HTTPError as e:
        status, h, body = e.code, e.headers, e.read()
    return status, h, body


def login(base, host, name):
    status, headers, body = fetch(base, host, "/user/login")
    m = re.search(r'name="form_build_id" value="([^"]+)"', body.decode("utf-8", "replace"))
    if not m:
        sys.exit("login form not found")
    data = urllib.parse.urlencode({
        "name": name, "pass": name, "form_build_id": html.unescape(m.group(1)),
        "form_id": "user_login_form", "op": "Log in",
    }).encode()
    status, headers, body = fetch(base, host, "/user/login", method="POST", data=data,
                                  headers={"Content-Type": "application/x-www-form-urlencoded"})
    for v in headers.get_all("Set-Cookie") or []:
        if v.startswith("SESS") or v.startswith("SSESS"):
            cookie = v.split(";", 1)[0]
            s, _, token = fetch(base, host, "/session/token", headers={"Cookie": cookie})
            if s != 200:
                sys.exit(f"/session/token: {s}")
            return cookie, token.decode()
    sys.exit(f"login of {name} failed: {status}")


def read_requests(path):
    out = []
    for line in open(path, encoding="utf-8"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        out.append(json.loads(line))
    return out


# `--extra-rows` (uploads.jsonl): the users, the log entries
# of the channels that uploads and user deletes write, the session owners.
EXTRA_ROWS = [
    ("users_field_data", "SELECT uid, langcode, name, mail, status, created, changed, timezone"
                         " FROM users_field_data ORDER BY uid"),
    ("user__roles", "SELECT * FROM user__roles ORDER BY entity_id, delta"),
    ("users_data", "SELECT * FROM users_data ORDER BY uid, module, name"),
    ("watchdog", "SELECT uid, type, message, variables, severity FROM watchdog"
                 " WHERE type IN ('user', 'rest', 'content', 'jsonapi', 'file', 'image') ORDER BY wid"),
    ("sessions", "SELECT uid, COUNT(*) FROM sessions GROUP BY uid ORDER BY uid"),
]


# `--moderation-rows` (moderation.jsonl): the
# `content_moderation_state` entity tables.
MODERATION_ROWS = [
    (t, f"SELECT * FROM {t} ORDER BY {k}") for t, k in [
        ("content_moderation_state", "id"),
        ("content_moderation_state_revision", "revision_id"),
        ("content_moderation_state_field_data", "id, langcode"),
        ("content_moderation_state_field_revision", "revision_id, langcode"),
    ]
]


# `--comment-rows` (comment-delete.jsonl): the comment
# tables, the node's comment field and the `comment` log channel.
COMMENT_ROWS = [
    (t, f"SELECT * FROM {t} ORDER BY {k}") for t, k in [
        ("comment", "cid"),
        ("comment_field_data", "cid, langcode"),
        ("comment__comment_body", "entity_id, delta"),
        ("comment_entity_statistics", "entity_id, entity_type, field_name"),
        ("node__comment", "entity_id, delta"),
    ]
] + [("watchdog comment", "SELECT uid, type, message, variables, severity FROM watchdog"
                         " WHERE type = 'comment' ORDER BY wid")]


def rows(extra=False, files_dir=None, moderation=False, comment=False):
    queries = [(t, f"SELECT * FROM {t} ORDER BY {k}") for t, k in TABLES]
    if extra:
        queries += EXTRA_ROWS
    if moderation:
        queries += MODERATION_ROWS
    if comment:
        queries += COMMENT_ROWS
    sql = "; ".join(f"SELECT '== {t}'; {q}" for t, q in queries)
    out = subprocess.run(
        ["docker", "exec", DB_CONTAINER, "mysql", "-uroot", "-proot", "-N", "-B", DB, "-e", sql],
        capture_output=True, text=True, check=True).stdout
    tables = {}
    cur = None
    for line in out.splitlines():
        if line.startswith("== "):
            cur = line[3:]
            tables[cur] = []
        elif cur is not None:
            tables[cur].append(line)
    if files_dir:
        # The uploaded files: path below the public files, size, SHA-256.
        listing = []
        for root, _, names in os.walk(files_dir):
            for n in names:
                p = os.path.join(root, n)
                rel = os.path.relpath(p, files_dir)
                if rel.split(os.sep)[0] in ("css", "js", "php", "styles", "config_sync"):
                    continue
                with open(p, "rb") as f:
                    digest = hashlib.sha256(f.read()).hexdigest()[:16]
                listing.append(f"{rel}\t{os.path.getsize(p)}\t{digest}")
        tables["files"] = sorted(listing)
    return tables


def capture(args):
    os.makedirs(args.out, exist_ok=True)
    sessions = {"anon": (None, "")}
    for name in ("admin", "writer"):
        sessions[name] = login(args.base, args.host, name)
    i = -1
    for r in read_requests(args.requests):
        if "drush" in r:
            # Both sides share the database: drush changes it for both.
            subprocess.run(
                ["su", "-", "dev", "-c",
                 f"cd ~/rupal-ref && ddev drush --uri=http://{args.host} {r['drush']}"],
                capture_output=True, check=True)
            continue
        i += 1
        user = r["user"]
        if user.startswith("basic:"):
            # HTTP Basic credentials (basic_auth): `basic:<name>[:<password>]`
            # (the password defaults to the name); no session cookie.
            parts = user.split(":")
            name, password = parts[1], parts[2] if len(parts) > 2 else parts[1]
            cookie, token = None, ""
            basic = base64.b64encode(f"{name}:{password}".encode()).decode()
        else:
            cookie, token = sessions[user]
            basic = None
        headers = {k: v.replace("{token}", token) for k, v in r.get("headers", {}).items()}
        if cookie:
            headers["Cookie"] = cookie
        if basic:
            headers["Authorization"] = f"Basic {basic}"
        body = r.get("body")
        if "body_b64" in r:
            # Binary bodies (file uploads): base64 in the list.
            data = base64.b64decode(r["body_b64"])
        elif isinstance(body, (dict, list)):
            data = json.dumps(body).encode()
        elif body is None:
            data = None
        else:
            data = body.encode()
        status, h, resp = fetch(args.base, args.host, r["path"], method=r["method"],
                                data=data, headers=headers)
        rec = {
            "user": r["user"], "method": r["method"], "path": r["path"],
            "note": r.get("note", ""), "status": status,
            "headers": {k: h.get(k) for k in HEADERS},
            "body": resp.decode("utf-8", "replace"),
            "rows": rows(args.extra_rows, args.files_dir, args.moderation_rows,
                         args.comment_rows),
        }
        with open(os.path.join(args.out, f"{i:03d}.json"), "w", encoding="utf-8") as f:
            json.dump(rec, f, indent=1, ensure_ascii=False)
            f.write("\n")
    print(f"captured {i + 1} requests into {args.out}")


ITEM_KEY = re.compile(r'"item--[A-Za-z0-9]{7}"')
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
# UUIDs of the parity content and the clients' own IDs start with zeros.
FIXED = re.compile(r"^0[0-9a-f]000000-0000-4000-8000-")


class Masker:
    """Generated UUIDs become `UUID-<n>` in order of appearance per side."""

    def __init__(self):
        self.seen = {}

    def uuid(self, m):
        u = m.group(0)
        if FIXED.match(u):
            return u
        return self.seen.setdefault(u, f"UUID-{len(self.seen) + 1}")

    def text(self, s):
        return UUID.sub(self.uuid, ITEM_KEY.sub('"item--HASH"', s or ""))


def compare(args):
    names = sorted(n for n in os.listdir(args.php) if n.endswith(".json"))
    mp, mr = Masker(), Masker()
    base_p, base_r = {}, {}
    counts = {"status": 0, "head": 0, "byte": 0, "json": 0, "rows": 0}
    for n in names:
        p = json.load(open(os.path.join(args.php, n), encoding="utf-8"))
        rp = os.path.join(args.rupal, n)
        r = json.load(open(rp, encoding="utf-8")) if os.path.exists(rp) else None
        what = []
        if r is None:
            print(f"{n} missing")
            continue
        if p["status"] == r["status"]:
            counts["status"] += 1
        else:
            what.append(f"status {p['status']} != {r['status']}")
        hd = [h for h in HEADERS
              if (h not in ERROR_ONLY_HEADERS or p["status"] >= 400)
              and mp.text(p["headers"].get(h)) != mr.text(r["headers"].get(h))]
        if not hd:
            counts["head"] += 1
        for h in hd:
            what.append(f"{h}: {p['headers'].get(h)!r} != {r['headers'].get(h)!r}")
        pb, rb = mp.text(p["body"]), mr.text(r["body"])
        kind = "DIFF"
        if pb == rb:
            kind = "byte"
        else:
            try:
                if json.loads(pb) == json.loads(rb):
                    kind = "json"
            except ValueError:
                pass
        if kind != "DIFF":
            counts[kind] += 1
        prow = {t: [mp.text(x) for x in v] for t, v in p["rows"].items()}
        rrow = {t: [mr.text(x) for x in v] for t, v in r["rows"].items()}
        # Session rows per uid as the change since the first request: each
        # side's own logins before the list made different rows.
        for rows_, base in ((prow, base_p), (rrow, base_r)):
            if "sessions" in rows_:
                per_uid = dict(x.split("\t") for x in rows_["sessions"])
                if not base:
                    base.update(per_uid)
                rows_["sessions"] = sorted(
                    f"{u}\t{int(c) - int(base.get(u, 0))}" for u, c in per_uid.items()
                    if int(c) != int(base.get(u, 0)))
        rows_ok = prow == rrow
        if rows_ok:
            counts["rows"] += 1
        else:
            for t in prow:
                if prow[t] != rrow.get(t):
                    a, b = set(prow[t]), set(rrow.get(t, []))
                    what.append(f"rows {t}: php-only {sorted(a - b)[:3]} rupal-only {sorted(b - a)[:3]}")
        print(f"{n} {p['status']} body={kind:4} rows={'ok' if rows_ok else 'DIFF'} "
              f"{p['user']:6} {p['method']:6} {p['path']} {p.get('note', '')}"
              + (f"\n    [{'; '.join(what)}]" if what else ""))
    total = len(names)
    print(f"\n{total} requests: status {counts['status']}/{total}, headers {counts['head']}/{total}, "
          f"bodies {counts['byte']} byte-equal + {counts['json']} json-equal /{total}, "
          f"rows {counts['rows']}/{total}")
    ok = all(counts[k] == total for k in ("status", "head", "rows")) \
        and counts["byte"] + counts["json"] == total
    return 0 if ok else 1


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("capture")
    c.add_argument("--base", required=True)
    c.add_argument("--host", default="jsonapi-scratch")
    c.add_argument("--out", required=True)
    c.add_argument("--requests", default=os.path.join(os.path.dirname(__file__), "writes.jsonl"))
    c.add_argument("--extra-rows", action="store_true",
                   help="also the users, log entries and sessions (uploads.jsonl)")
    c.add_argument("--files-dir", help="list the files below this folder after each request")
    c.add_argument("--moderation-rows", action="store_true",
                   help="also the content_moderation_state tables (moderation.jsonl)")
    c.add_argument("--comment-rows", action="store_true",
                   help="also the comment tables (comment-delete.jsonl)")
    k = sub.add_parser("compare")
    k.add_argument("php")
    k.add_argument("rupal")
    args = ap.parse_args()
    if args.cmd == "capture":
        capture(args)
        return 0
    return compare(args)


if __name__ == "__main__":
    sys.exit(main())
