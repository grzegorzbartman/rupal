#!/usr/bin/env python3
"""REST export parity: anonymous GETs of the wizard
views of setup.php on the scratch site, twice each (cold, then the page
cache), with the status, the cache and type headers and the body.

  capture.py capture <base url> <out file> [--host vrest-scratch]
  capture.py compare <php file> <rupal file>

`compare` prints one line per request and "n/n equal" of the REST export
responses (the exit status), then the known gaps (none. The errors of the routes in a data format are
counted: the router's 403 and 406 in `json`/`xml` (serialization's
`DefaultExceptionSubscriber`), a format without an encoder (plain text of
`FinalExceptionSubscriber::on4xx()`), the router's 404 in `json`, and the
HTML 406 page of a path without `_format` (with its `Link` header).
Masked: in the body only the login block's random `form_build_id` of the
HTML 406 page (`form-` and up to 43 characters, also lower case in
`data-drupal-selector`); of the headers only `Content-Type`,
`Cache-Control`, `X-Drupal-Cache`, `X-Drupal-Dynamic-Cache`, `Vary`
(without nginx's `Accept-Encoding`), `Allow`, `Link` and
`X-Rupal-Not-Implemented` are kept (dates, ETag and Last-Modified differ by
time).
"""

import json
import re
import sys
import urllib.error
import urllib.request

PATHS = [
    "/vr-rest?_format=json",
    "/vr-rest?_format=xml",
    "/vr-both/rest?_format=json",
    "/vr-both/rest?_format=xml",
    "/vr-block?_format=json",
    "/vr-json?_format=json",
    # The errors.
    "/vr-rest",
    "/vr-json?_format=xml",
    "/vr-users/rest?_format=json",
    "/vr-users/rest?_format=xml",
    "/vr-users/rest",
    "/vr-rest?_format=hal_json",
    "/vr-nothing?_format=json",
]
# Not ported: reported, not counted.
GAPS = []
HEADERS = [
    "content-type",
    "cache-control",
    "x-drupal-cache",
    "x-drupal-dynamic-cache",
    "vary",
    "allow",
    "link",
    "x-rupal-not-implemented",
]


# The login block's `form_build_id` is random per response on both sides.
FORM_BUILD_ID = re.compile(r'form-[A-Za-z0-9_-]{30,43}(?=")')


def masked(body):
    return FORM_BUILD_ID.sub("form-XXX", body)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def fetch(base, host, path):
    opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}), NoRedirect()
    )
    req = urllib.request.Request(base + path, headers={"Host": host})
    try:
        resp = opener.open(req, timeout=60)
        status, headers, body = resp.status, resp.headers, resp.read()
    except urllib.error.HTTPError as e:
        status, headers, body = e.code, e.headers, e.read()
    kept = {h: headers.get(h) for h in HEADERS if headers.get(h) is not None}
    # nginx's gzip `Vary: Accept-Encoding` is a web server difference.
    if "vary" in kept:
        vary = [v.strip() for v in kept["vary"].split(",") if v.strip() != "Accept-Encoding"]
        if vary:
            kept["vary"] = ", ".join(vary)
        else:
            del kept["vary"]
    return {"status": status, "headers": kept, "body": body.decode("utf-8", "replace")}


def capture(base, out, host):
    rows = []
    for path in PATHS + GAPS:
        for attempt in (1, 2):
            r = fetch(base, host, path)
            r["path"] = path
            r["attempt"] = attempt
            rows.append(r)
    with open(out, "w", encoding="utf-8") as f:
        json.dump(rows, f, indent=1, ensure_ascii=False)
        f.write("\n")


def compare(php_file, rupal_file):
    with open(php_file, encoding="utf-8") as f:
        php = json.load(f)
    with open(rupal_file, encoding="utf-8") as f:
        rupal = json.load(f)
    equal = counted = gaps_equal = gaps = 0
    for a, b in zip(php, rupal):
        diffs = []
        if a["status"] != b["status"]:
            diffs.append(f"status {a['status']} != {b['status']}")
        if a["headers"] != b["headers"]:
            diffs.append(f"headers {a['headers']} != {b['headers']}")
        if masked(a["body"]) != masked(b["body"]):
            diffs.append("body differs")
        gap = a["path"] in GAPS
        label = f"{'gap  ' if gap else ''}{a['path']} #{a['attempt']}"
        if gap:
            gaps += 1
            gaps_equal += not diffs
        else:
            counted += 1
            equal += not diffs
        if diffs:
            print(f"DIFF {label}: " + "; ".join(diffs))
        else:
            print(f"ok   {label}")
    print(f"{equal}/{counted} equal (known gaps: {gaps_equal}/{gaps} equal)")
    return 0 if equal == counted and len(php) == len(rupal) else 1


def main():
    if sys.argv[1] == "capture":
        host = "vrest-scratch"
        if "--host" in sys.argv:
            host = sys.argv[sys.argv.index("--host") + 1]
        capture(sys.argv[2], sys.argv[3], host)
        return 0
    return compare(sys.argv[2], sys.argv[3])


if __name__ == "__main__":
    sys.exit(main())
