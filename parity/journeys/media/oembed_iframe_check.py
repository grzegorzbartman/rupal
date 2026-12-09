"""The `media.oembed_iframe` route (`/media/oembed`) on PHP and Rupal, anonymous.

Usage: python3 -I oembed_iframe_check.py <php base> <rupal base>

Needs `oembed_node.py up` (and the fixture server). Takes the iframe `src`
from PHP's `/oembed-node` (the hash depends on the scratch site's private
key and hash salt) and requests on each side, twice (page cache MISS, then
HIT): the iframe with the right hash, the same URL with a wrong hash (400)
and a wrong `max_width` hash. Compares the status, the body and the
headers below. Prints `n/n equal`.
"""

import html
import os
import secrets
import re
import sys
import urllib.request

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
# Compared headers (not Date, Server, Content-Length, Vary).
HEADERS = [
    "content-type",
    "cache-control",
    "expires",
    "x-drupal-cache",
    "x-drupal-dynamic-cache",
    "content-language",
    "x-content-type-options",
    "x-frame-options",
    "x-generator",
]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect)


def get(base, path):
    req = urllib.request.Request(base + path, headers={"Host": HOST})
    try:
        resp = OPENER.open(req, timeout=60)
    except urllib.error.HTTPError as e:
        resp = e
    body = resp.read().decode("utf-8", "replace")
    headers = {h: resp.headers.get(h) for h in HEADERS}
    return resp.status, headers, body


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    php, rupal = sys.argv[1].rstrip("/"), sys.argv[2].rstrip("/")
    _, _, page = get(php, "/oembed-node")
    m = re.search(r'src="https?://[^/"]+(/media/oembed\?[^"]+)"', page)
    if not m:
        raise SystemExit("no iframe on /oembed-node")
    # A fresh extra parameter: not part of the hash, but of the page cache
    # ID, so the first request is a MISS on both sides.
    good = html.unescape(m.group(1)) + "&run=" + secrets.token_hex(4)
    paths = [
        good,
        re.sub(r"hash=[^&]*", "hash=wrong", good),
        good.replace("max_width=0", "max_width=10"),
    ]
    # All PHP requests first, then Rupal's: both write `cache_page` rows
    # with the same cid on the shared database, so interleaved requests
    # would replace each other's page cache items.
    requests = [(path, attempt) for path in paths for attempt in (1, 2)]
    php_side = [get(php, path) for path, _ in requests]
    rupal_side = [get(rupal, path) for path, _ in requests]
    total = equal = 0
    for (path, attempt), a, b in zip(requests, php_side, rupal_side):
        total += 1
        if a == b:
            equal += 1
            continue
        print("DIFF %s (request %d)" % (path, attempt))
        for label, x, y in (("status", a[0], b[0]), ("headers", a[1], b[1]), ("body", a[2], b[2])):
            if x != y:
                print("  %s\n    php:   %r\n    rupal: %r" % (label, x, y))
    print("%d/%d equal" % (equal, total))


main()
