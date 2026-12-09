#!/usr/bin/env python3
"""JSON:API parity capture and compare.

capture: python3 -I parity/jsonapi/capture.py capture --base URL --host HOST --out DIR
         [--cookie-file F] [--login] [--requests parity/jsonapi/requests.txt]
  Sends each request of the request set once (GET, no redirects) with the Host
  header HOST. Admin requests use the session cookie from --cookie-file; with
  --login the script logs in as admin/admin with the login form first and
  writes the cookie there. Both sides log in: the cookie name is the same
  (derived from the Host), but Rupal does not read the session rows that PHP
  writes (PHP `serialize()` data).
compare: python3 -I parity/jsonapi/capture.py compare PHP_DIR RUPAL_DIR
  Prints one line per request (byte-equal, json-equal or DIFF) and the counts.
"""

import argparse
import html
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

HEADERS = [
    "content-type",
    "cache-control",
    "x-drupal-cache",
    "x-drupal-dynamic-cache",
    # JsonApiRequestValidator's 400 errors carry the exception's `Link`.
    "link",
    # basic_auth's challenge (a site with basic_auth).
    "www-authenticate",
]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def opener():
    return urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())


def fetch(base, host, path, cookie=None, method="GET", data=None, ctype=None):
    path = urllib.parse.quote(path, safe="/?&=%[]:,-_.~+")
    req = urllib.request.Request(base + path, method=method, data=data)
    req.add_header("Host", host)
    if cookie:
        req.add_header("Cookie", cookie)
    if ctype:
        req.add_header("Content-Type", ctype)
    try:
        resp = opener().open(req, timeout=60)
        status, headers, body = resp.status, resp.headers, resp.read()
    except urllib.error.HTTPError as e:
        status, headers, body = e.code, e.headers, e.read()
    return status, headers, body


def login(base, host):
    status, headers, body = fetch(base, host, "/user/login")
    text = body.decode("utf-8", "replace")
    m = re.search(r'name="form_build_id" value="([^"]+)"', text)
    if not m:
        sys.exit("login form not found")
    data = urllib.parse.urlencode(
        {
            "name": "admin",
            "pass": "admin",
            "form_build_id": html.unescape(m.group(1)),
            "form_id": "user_login_form",
            "op": "Log in",
        }
    ).encode()
    status, headers, body = fetch(
        base, host, "/user/login", method="POST", data=data,
        ctype="application/x-www-form-urlencoded",
    )
    for v in headers.get_all("Set-Cookie") or []:
        if v.startswith("SESS") or v.startswith("SSESS"):
            return v.split(";", 1)[0]
    sys.exit(f"login failed: {status}")


def read_requests(path):
    out = []
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line.strip() or line.startswith("#"):
            continue
        user, url = line.split(" ", 1)
        out.append((user, url))
    return out


def capture(args):
    os.makedirs(args.out, exist_ok=True)
    cookie = None
    if args.login:
        cookie = login(args.base, args.host)
        with open(args.cookie_file, "w", encoding="utf-8") as f:
            f.write(cookie)
    elif args.cookie_file and os.path.exists(args.cookie_file):
        cookie = open(args.cookie_file, encoding="utf-8").read().strip()
    for i, (user, url) in enumerate(read_requests(args.requests)):
        c = cookie if user == "admin" else None
        status, headers, body = fetch(args.base, args.host, url, cookie=c)
        rec = {
            "user": user,
            "path": url,
            "status": status,
            "headers": {h: headers.get(h) for h in HEADERS},
            "body": body.decode("utf-8", "replace"),
        }
        with open(os.path.join(args.out, f"{i:03d}.json"), "w", encoding="utf-8") as f:
            json.dump(rec, f, indent=1, ensure_ascii=False)
            f.write("\n")
    print(f"captured {i + 1} requests into {args.out}")


# The only mask: PHP keys omitted items by a hash with a random salt per
# response (JsonApiDocumentTopLevelNormalizer::getLinkHash()).
ITEM_KEY = re.compile(r'"item--[A-Za-z0-9]{7}"')
# HTML error pages (404 under /jsonapi) carry the user login block: its
# `form_build_id` is random per response on both sides. Its
# `data-drupal-selector` (`Html::getId()`: lower case, `_` to `-`, runs of `-`
# joined) can be shorter than 43 characters.
FORM_BUILD_ID = re.compile(r'form-[A-Za-z0-9_-]{36,43}')


def mask(body):
    return FORM_BUILD_ID.sub('form-BUILD-ID', ITEM_KEY.sub('"item--HASH"', body))


# Documented differences: Rupal's record of
# these requests is compared with the file in `expected/` (the host of the
# `via` link masked as HOST), not with PHP's.
EXPECTED_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "expected")
VIA_HOST = re.compile(r'"href":"http:\\/\\/[^\\"]+?\\/')


def expected_records():
    out = {}
    if os.path.isdir(EXPECTED_DIR):
        for n in sorted(os.listdir(EXPECTED_DIR)):
            if n.endswith(".json"):
                e = json.load(open(os.path.join(EXPECTED_DIR, n), encoding="utf-8"))
                out[(e["user"], e["path"])] = e
    return out


def compare(args):
    """Body (byte / json / DIFF) and status+headers are reported separately."""
    names = sorted(n for n in os.listdir(args.php) if n.endswith(".json"))
    body = {"byte": 0, "json": 0, "DIFF": 0}
    heads = 0
    expected = expected_records()
    documented = 0
    for n in names:
        p = json.load(open(os.path.join(args.php, n), encoding="utf-8"))
        rp = os.path.join(args.rupal, n)
        r = json.load(open(rp, encoding="utf-8")) if os.path.exists(rp) else None
        what = []
        kind = "DIFF"
        e = expected.get((p["user"], p["path"]))
        if e is not None:
            # A documented difference: PHP's record is not compared.
            documented += 1
            p = e
            if r is not None:
                r = dict(r, body=VIA_HOST.sub(r'"href":"http:\\/\\/HOST\\/', r["body"]))
        if r is None:
            what.append("missing")
        else:
            if p["status"] != r["status"]:
                what.append(f"status {p['status']} != {r['status']}")
            for h in HEADERS:
                if p["headers"].get(h) != r["headers"].get(h):
                    what.append(f"{h}: {p['headers'].get(h)!r} != {r['headers'].get(h)!r}")
            if mask(p["body"]) == mask(r["body"]):
                kind = "byte"
            else:
                try:
                    if json.loads(mask(p["body"])) == json.loads(mask(r["body"])):
                        kind = "json"
                except ValueError:
                    pass
        body[kind] += 1
        if not what:
            heads += 1
        print(f"{n} body={kind:4} head={'ok' if not what else 'DIFF'} {p['user']:5} {p['path']}"
              + ("  [expected/]" if e is not None else "")
              + (f"  [{'; '.join(what)}]" if what else ""))
    total = len(names)
    print(f"\nbodies: {body['byte']}/{total} byte-equal, {body['json']} json-equal only, "
          f"{body['DIFF']} different; status+headers equal: {heads}/{total} "
          f"({documented} compared with expected/)")
    return 1 if body["DIFF"] or heads != total else 0


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("capture")
    c.add_argument("--base", required=True)
    c.add_argument("--host", default="jsonapi-scratch")
    c.add_argument("--out", required=True)
    c.add_argument("--cookie-file")
    c.add_argument("--login", action="store_true")
    c.add_argument("--requests", default=os.path.join(os.path.dirname(__file__), "requests.txt"))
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
