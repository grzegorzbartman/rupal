"""Block presence of the bwf_* blocks on pages, anonymous and as admin.
usage: presence.py <base url> <host> <out.json>"""
import sys, re, json, os, urllib.request, urllib.parse, urllib.error, http.cookiejar

base, host, out = sys.argv[1], sys.argv[2], sys.argv[3]
site = os.environ.get("SITE_DIR")
if site is not None and not os.path.isdir(site):
    sys.exit(f"refusing: {site} missing")
PAGES = ["/", "/node/1", "/node/2", "/node/1/edit", "/node/add/article", "/node/add/page",
         "/taxonomy/term/1", "/taxonomy/term/1/edit", "/admin/structure/taxonomy/manage/tags/add",
         "/user/1", "/user/login", "/does-not-exist"]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def opener():
    return urllib.request.build_opener(urllib.request.ProxyHandler({}),
                                       urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()), NoRedirect())


def req(op, path, data=None):
    body = urllib.parse.urlencode(data).encode() if data is not None else None
    r = urllib.request.Request(base + path, data=body, headers={"Host": host})
    try:
        resp = op.open(r)
    except urllib.error.HTTPError as e:
        resp = e
    return resp.status, resp.read().decode(errors="replace")


def field(html, name):
    for tag in re.findall(r"<input[^>]*>", html):
        if f'name="{name}"' in tag:
            m = re.search(r'value="([^"]*)"', tag)
            return m.group(1) if m else ""
    return None


def scan(op):
    res = {}
    for p in PAGES:
        s, html = req(op, p)
        res[p] = [s, sorted(set(re.findall(r">\s*BWF ([a-z_]+)\s*<", html)))]
    return res


result = {"anonymous": scan(opener())}
op = opener()
s, login = req(op, "/user/login")
s, _ = req(op, "/user/login", {"name": "admin", "pass": "admin", "form_id": "user_login_form",
                                 "form_build_id": field(login, "form_build_id"), "op": "Log in"})
assert s in (302, 303), s
try:
    result["admin"] = scan(op)
finally:
    s, lo = req(op, "/user/logout/confirm")
    if field(lo, "form_build_id"):
        req(op, "/user/logout/confirm", {"form_id": "user_logout_confirm", "form_build_id": field(lo, "form_build_id"),
                                          "form_token": field(lo, "form_token"), "op": "Log out"})
json.dump(result, open(out, "w"), indent=1, sort_keys=True)
for who, pages in result.items():
    for p, (s, blocks) in pages.items():
        print(who, p, s, " ".join(blocks))
