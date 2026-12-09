"""The cells of the page (`/rt-page`,
the view of `render_text_page.php`): PHP's page (the scratch site on its
themes) and Rupal's (the copy on Rupal's themes). The table markup differs
; each cell's content (the field output, trimmed) must be
byte-equal.

  python3 render_text_page.py <php base URL> <php host> <rupal base URL> [--login]

With `--login` both sides log in as admin/admin first (the edit and delete
entity links render only with access).
"""
import http.cookiejar
import re
import sys
import urllib.error
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def opener():
    jar = http.cookiejar.CookieJar()
    return urllib.request.build_opener(
        urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(jar), NoRedirect()
    )


def fetch(op, url, host, data=None):
    req = urllib.request.Request(url, data=data, headers={"Host": host})
    with op.open(req) as r:
        return r.read().decode("utf-8")


def login(op, base, host):
    html = fetch(op, base + "/user/login", host)
    build = re.search(r'name="form_build_id" value="([^"]+)"', html).group(1)
    body = urllib.parse.urlencode(
        {"name": "admin", "pass": "admin", "form_build_id": build, "form_id": "user_login_form", "op": "Log in"}
    ).encode()
    try:
        fetch(op, base + "/user/login", host, body)
    except urllib.error.HTTPError as e:
        if e.code not in (302, 303):
            raise


def cells(html):
    body = re.search(r"<tbody>(.*?)</tbody>", html, re.S)
    if not body:
        return []
    rows = re.findall(r"<tr[^>]*>(.*?)</tr>", body.group(1), re.S)
    return [[c.strip() for c in re.findall(r"<td[^>]*>(.*?)</td>", row, re.S)] for row in rows]


def main():
    php_base, host, rupal_base = sys.argv[1:4]
    php_op, rupal_op = opener(), opener()
    if "--login" in sys.argv:
        login(php_op, php_base, host)
        login(rupal_op, rupal_base, host)
    php = cells(fetch(php_op, php_base + "/rt-page", host))
    rupal = cells(fetch(rupal_op, rupal_base + "/rt-page", host))
    equal = total = 0
    if len(php) != len(rupal):
        print(f"rows: PHP {len(php)}, Rupal {len(rupal)}")
    for i, (a, b) in enumerate(zip(php, rupal)):
        if len(a) != len(b):
            print(f"row {i}: PHP {len(a)} cells, Rupal {len(b)}")
        for j, (x, y) in enumerate(zip(a, b)):
            total += 1
            if x == y:
                equal += 1
            else:
                print(f"row {i} cell {j}:\n  PHP:   {x!r}\n  Rupal: {y!r}")
    print(f"{equal}/{total} cells equal ({len(php)} rows)")
    sys.exit(0 if equal == total and total > 0 and len(php) == len(rupal) else 1)


main()
