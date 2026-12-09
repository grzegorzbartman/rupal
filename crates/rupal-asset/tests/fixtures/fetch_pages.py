"""Fetch pages of the reference site and print their ajaxPageState.libraries (compressed).

Usage: python3 -I fetch_pages.py <out.json>
"""
import http.cookiejar
import json
import re
import sys
import urllib.parse
import urllib.request

BASE = "http://rupal-ref.ddev.site"
opener = urllib.request.build_opener(
    urllib.request.ProxyHandler({}),
    urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
)


def get(path):
    try:
        with opener.open(BASE + path, timeout=60) as r:
            return r.status, r.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")


def libs(html):
    m = re.search(r'<script type="application/json" data-drupal-selector="drupal-settings-json">(.*?)</script>', html, re.S)
    if not m:
        return None
    s = json.loads(m.group(1))
    return s.get("ajaxPageState", {}).get("libraries")


ANON = ["/", "/user/login", "/user/register", "/user/password", "/node/1", "/node/2", "/rss.xml", "/search", "/taxonomy/term/1", "/user/1", "/nonexistent-page"]
ADMIN = [
    "/", "/node/1", "/node/1/edit", "/node/1/delete", "/node/1/revisions", "/node/add", "/node/add/article", "/node/add/page",
    "/admin", "/admin/content", "/admin/content/files", "/admin/content/block", "/admin/structure", "/admin/structure/types",
    "/admin/structure/types/manage/article", "/admin/structure/types/manage/article/fields",
    "/admin/structure/types/manage/article/form-display", "/admin/structure/types/manage/article/display",
    "/admin/structure/types/manage/article/fields/add-field",
    "/admin/structure/types/manage/article/fields/node.article.body",
    "/admin/structure/block", "/admin/structure/block/add/system_powered_by_block/default_admin",
    "/admin/structure/block/library/default_admin", "/admin/structure/block-content",
    "/admin/structure/menu", "/admin/structure/menu/manage/main", "/admin/structure/menu/manage/main/add",
    "/admin/structure/taxonomy", "/admin/structure/taxonomy/manage/tags/overview", "/admin/structure/taxonomy/manage/tags/add",
    "/admin/structure/views", "/admin/structure/views/view/content", "/admin/structure/views/add",
    "/admin/structure/display-modes", "/admin/structure/contact",
    "/admin/people", "/admin/people/create", "/admin/people/permissions", "/admin/people/roles", "/admin/people/roles/manage/editor",
    "/admin/config", "/admin/config/system/site-information", "/admin/config/people/accounts", "/admin/config/content/formats",
    "/admin/config/content/formats/manage/basic_html", "/admin/config/content/formats/manage/full_html",
    "/admin/config/media/image-styles", "/admin/config/media/image-styles/manage/thumbnail", "/admin/config/media/file-system",
    "/admin/config/development/performance", "/admin/config/development/logging", "/admin/config/development/configuration",
    "/admin/config/regional/settings", "/admin/config/search/path", "/admin/config/search/path/add", "/admin/config/system/cron",
    "/admin/config/user-interface/navigation-block", "/admin/config/services/rss-publishing",
    "/admin/modules", "/admin/modules/uninstall", "/admin/appearance", "/admin/appearance/settings", "/admin/appearance/settings/default_admin",
    "/admin/reports", "/admin/reports/status", "/admin/reports/dblog", "/admin/reports/fields", "/admin/reports/views-plugins",
    "/admin/reports/updates", "/admin/help", "/admin/help/node", "/admin/index",
    "/user/1", "/user/1/edit", "/taxonomy/term/1", "/taxonomy/term/1/edit", "/search/node", "/admin/content/node",
    "/admin/structure/types/add", "/admin/config/workflow", "/admin/config/media",
]


def main():
    out = []
    for p in ANON:
        code, html = get(p)
        out.append({"user": "anonymous", "path": p, "status": code, "libraries": libs(html)})
    # Log in.
    code, html = get("/user/login")
    fbid = re.search(r'name="form_build_id" value="([^"]+)"', html).group(1)
    data = urllib.parse.urlencode({"name": "admin", "pass": "admin", "form_build_id": fbid, "form_id": "user_login_form", "op": "Log in"}).encode()
    opener.open(urllib.request.Request(BASE + "/user/login", data=data), timeout=60).read()
    for p in ADMIN:
        code, html = get(p)
        out.append({"user": "admin", "path": p, "status": code, "libraries": libs(html)})
    with open(sys.argv[1], "w") as f:
        json.dump(out, f, indent=1)
    for o in out:
        print(o["status"], o["user"], o["path"], "yes" if o["libraries"] else "-")


main()
