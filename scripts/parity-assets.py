#!/usr/bin/env python3
"""CSS/JS aggregation parity (docs/guides/assets.md).

For each page: the stylesheet and script URLs of PHP and Rupal must be
byte-equal (aggregate file names, hashes and query strings), and the body
of each aggregate URL served by Rupal must be byte-equal to the body that
PHP serves for the same URL.

Usage: scripts/parity-assets.py [--php URL] [--rupal URL] [--login] PATH...
With --login both sites log in as admin/admin through the login form (one
cookie jar per site) and log out with the logout confirm form at the end
(logged-in admin pages).
Exit status 1 when a page differs.
"""
import argparse
import hashlib
import html
import http.cookiejar
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
OPENERS = {}
ASSET = re.compile(r'<(?:link|script)\b[^>]*?\s(?:href|src)="([^"]+)"')


def request(url, data=None):
    """A request with the `Host` of RUPAL_PARITY_HOST (a sites-subdir scratch site)."""
    host = os.environ.get("RUPAL_PARITY_HOST")
    return urllib.request.Request(url, data=data, headers={"Host": host} if host else {})


def get(url):
    base = re.match(r"https?://[^/]+", url).group(0)
    opener = OPENERS.get(base, OPENER)
    try:
        with opener.open(request(url), timeout=60) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def _post_form(base, path, form_id, fields):
    _, page = get(base + path)
    page = page.decode("utf-8", "replace")
    m = re.search(r'name="form_build_id" value="([^"]+)"', page)
    if not m:
        raise SystemExit(f"no form_build_id on {base}{path}")
    data = dict(fields, form_build_id=m.group(1), form_id=form_id)
    t = re.search(r'name="form_token" value="([^"]+)"', page)
    if t:
        data["form_token"] = t.group(1)
    try:
        OPENERS[base].open(request(base + path, urllib.parse.urlencode(data).encode()), timeout=60)
    except urllib.error.HTTPError as e:
        if e.code != 303:
            raise SystemExit(f"{form_id} on {base}: HTTP {e.code}")


def login(base):
    OPENERS[base] = urllib.request.build_opener(
        urllib.request.ProxyHandler({}),
        urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
        _NoRedirect,
    )
    _post_form(base, "/user/login", "user_login_form", {"name": "admin", "pass": "admin", "op": "Log in"})


def logout(base):
    _post_form(base, "/user/logout/confirm", "user_logout_confirm", {"op": "Log out"})


def assets(body):
    out = []
    for m in ASSET.finditer(body.decode("utf-8", "replace")):
        url = html.unescape(m.group(1))
        if re.search(r"\.(css|js)(\?|$)", url):
            out.append(url)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--php", default="http://rupal-ref.ddev.site")
    ap.add_argument("--rupal", default="http://127.0.0.1:8088")
    ap.add_argument("--login", action="store_true")
    ap.add_argument("paths", nargs="+")
    args = ap.parse_args()
    if args.login:
        login(args.php)
        login(args.rupal)
        try:
            return check(args)
        finally:
            logout(args.php)
            logout(args.rupal)
    return check(args)


def check(args):
    failed = False
    for path in args.paths:
        _, php_body = get(args.php + path)
        _, rupal_body = get(args.rupal + path)
        php_assets, rupal_assets = assets(php_body), assets(rupal_body)
        tags_equal = php_assets == rupal_assets
        aggregates = [u for u in php_assets if re.search(r"/(css|js)/(css|js)_", u)]
        bodies_equal = 0
        notes = []
        for url in aggregates:
            php_status, php_agg = get(args.php + url)
            rupal_status, rupal_agg = get(args.rupal + url)
            if (php_status, php_agg) == (rupal_status, rupal_agg):
                bodies_equal += 1
            else:
                notes.append(
                    f"  body differs: {url.split('?')[0]} php {php_status} {len(php_agg)} "
                    f"{hashlib.sha256(php_agg).hexdigest()[:12]} rupal {rupal_status} {len(rupal_agg)} "
                    f"{hashlib.sha256(rupal_agg).hexdigest()[:12]}"
                )
        if not tags_equal:
            failed = True
            for i, (a, b) in enumerate(zip(php_assets + [""] * len(rupal_assets), rupal_assets + [""] * len(php_assets))):
                if a != b:
                    notes.append(f"  tag {i}:\n    php   {a}\n    rupal {b}")
        if bodies_equal != len(aggregates):
            failed = True
        print(
            f"{path}: tags {'equal' if tags_equal else 'DIFFER'} ({len(php_assets)} PHP, {len(rupal_assets)} Rupal), "
            f"aggregate bodies {bodies_equal}/{len(aggregates)} equal"
        )
        for n in notes:
            print(n)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
