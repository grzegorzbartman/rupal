#!/usr/bin/env python3
"""Language overview and delete submits on PHP and on Rupal.

Usage: delete_journey.py <base url> <host> <database> <out.json>

One side per run, on a scratch site prepared by `delete_setup.php` (PHP) or
a copy of that database (Rupal): the same five submits, and after each the
response, the messages of the page it lands on and the rows the submits
touch. `compare_delete.py` compares two outputs. Never run it on the shared
reference database.

Setup: `drush site:install standard --sites-subdir=lld-scratch`, `en language
locale dblog`, `language:add es`, `language:add nl`, `php:script delete_setup.php`; dump the
database; PHP: restore the dump, a new `$settings['deployment_identifier']` (APCu), run; Rupal: the dump in a second database, `rupal theme:enable rupal_front --default` and
`rupal_admin --admin`, `rupal serve` with the scratch `settings.php` and `RUPAL_DATABASE_URL`,
run with the same `Host`.
"""

import html
import http.cookiejar
import json
import re
import subprocess
import sys
import urllib.parse
import urllib.request

BASE, HOST, DB, OUT = sys.argv[1:5]
DB_CONTAINER = "ddev-rupal-ref-db"

MESSAGES = [
    "Configuration saved.",
    "The Dutch (nl) language has been removed.",
    "The Dutch (nl) language has been removed",
]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


jar = http.cookiejar.CookieJar()
opener = urllib.request.build_opener(
    urllib.request.ProxyHandler({}),
    urllib.request.HTTPCookieProcessor(jar),
    NoRedirect,
)


def request(method, path, data=None):
    url = path if path.startswith("http") else BASE + path
    parsed = urllib.parse.urlparse(url)
    # Every request goes to BASE with the scratch site's Host.
    url = BASE + parsed.path + (("?" + parsed.query) if parsed.query else "")
    body = urllib.parse.urlencode(data).encode() if data is not None else None
    req = urllib.request.Request(url, data=body, method=method)
    req.add_header("Host", HOST)
    if body is not None:
        req.add_header("Content-Type", "application/x-www-form-urlencoded")
    try:
        r = opener.open(req)
    except urllib.error.HTTPError as e:
        r = e
    text = r.read().decode("utf-8", "replace")
    return r.status, r.headers.get("Location"), text


def fields(page, form_id):
    start = page.find('id="%s"' % form_id)
    assert start >= 0, "no form " + form_id
    end = page.find("</form>", start)
    form = page[start:end]
    out = []
    for tag in re.findall(r"<input\b[^>]*>", form):
        name = re.search(r'\sname="([^"]*)"', tag)
        kind = re.search(r'\stype="([^"]*)"', tag)
        kind = kind.group(1) if kind else "text"
        if not name or kind in ("submit", "button", "image", "file"):
            continue
        if kind in ("checkbox", "radio") and " checked" not in tag:
            continue
        value = re.search(r'\svalue="([^"]*)"', tag)
        out.append((html.unescape(name.group(1)), html.unescape(value.group(1)) if value else ""))
    for name, inner in re.findall(r'(?s)<select\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</select>', form):
        options = re.findall(r"<option\b[^>]*>", inner)
        chosen = next((o for o in options if " selected" in o), options[0] if options else None)
        if chosen:
            value = re.search(r'\svalue="([^"]*)"', chosen)
            out.append((html.unescape(name), html.unescape(value.group(1)) if value else ""))
    return out


def replace(pairs, values):
    pairs = [(k, v) for k, v in pairs if k not in values]
    return pairs + list(values.items())


def sql(query):
    out = subprocess.run(
        ["docker", "exec", DB_CONTAINER, "mysql", "-uroot", "-proot", "-N", "-B", DB, "-e", query],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    return [line.split("\t") for line in out.splitlines()]


def rows():
    return {
        "config": sql(
            "SELECT collection, name, data FROM config WHERE name LIKE 'language.entity.%' "
            "OR name IN ('language.negotiation', 'system.site') OR name LIKE 'block.block.lld_%' "
            "OR collection LIKE 'language.%' ORDER BY collection, name"
        ),
        "locales_target": sql(
            "SELECT lid, language, translation FROM locales_target ORDER BY lid, language"
        ),
        "locale_file": sql("SELECT project, langcode FROM locale_file ORDER BY project, langcode"),
        "translation_status": sql(
            "SELECT name, value FROM key_value WHERE collection = 'locale.translation_status' "
            "AND name <> 'last-checked' ORDER BY name"
        ),
        "node_revision": sql("SELECT nid, vid, langcode FROM node_revision ORDER BY vid"),
        "node_field_data": sql("SELECT nid, langcode FROM node_field_data ORDER BY nid"),
        "watchdog": sql(
            "SELECT type, message, variables, severity FROM watchdog WHERE type = 'language' "
            "ORDER BY wid DESC LIMIT 1"
        ),
        "cache_locale_nl": sql("SELECT COUNT(*) FROM cache_default WHERE cid = 'locale:nl'"),
    }


def messages(location):
    if not location:
        return []
    _, _, page = request("GET", location)
    page = re.sub(r"</?em\b[^>]*>", "", page)
    text = html.unescape(re.sub(r"\s+", " ", re.sub(r"(?s)<[^>]+>", " ", page)))
    return [m for m in MESSAGES if m in text][:1]


def path_of(location):
    if not location:
        return None
    p = urllib.parse.urlparse(location)
    return p.path + (("?" + p.query) if p.query else "")


def login():
    _, _, page = request("GET", "/user/login")
    data = replace(fields(page, "user-login-form"), {"name": "admin", "pass": "admin", "op": "Log in"})
    status, location, _ = request("POST", "/user/login", data)
    assert status in (302, 303), status


def overview(values):
    _, _, page = request("GET", "/admin/config/regional/language")
    data = replace(
        fields(page, "language-admin-overview-form"),
        dict(values, op="Save configuration"),
    )
    status, location, _ = request("POST", "/admin/config/regional/language", data)
    return status, location


def delete(langcode):
    path = "/admin/config/regional/language/delete/" + langcode
    _, _, page = request("GET", path)
    data = replace(fields(page, "language-delete-form"), {"op": "Delete"})
    status, location, _ = request("POST", path, data)
    return status, location


login()
steps = []
for name, run in [
    ("weights", lambda: overview({"languages[nl][weight]": "-5", "languages[en][weight]": "3"})),
    ("default-es", lambda: overview({"site_default_language": "es"})),
    ("default-en", lambda: overview({"site_default_language": "en"})),
    ("unchanged", lambda: overview({})),
    ("delete-nl", lambda: delete("nl")),
]:
    status, location = run()
    steps.append(
        {
            "step": name,
            "status": status,
            "location": path_of(location),
            "messages": messages(location),
            "rows": rows(),
        }
    )
_, _, page = request("GET", "/user/logout/confirm")
request("POST", "/user/logout/confirm", replace(fields(page, "user-logout-confirm"), {"op": "Log out"}))
json.dump(steps, open(OUT, "w"), indent=1, ensure_ascii=False)
print("%d steps" % len(steps))
