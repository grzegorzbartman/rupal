"""Configuration translation save journey on the
loc-scratch site (parity/locale/site.sh + `drush en config_translation`).

Run as root from the repository root, with `rupal serve` on the scratch site
(parity/config_translation/run.sh has the command):
    python3 -I parity/config_translation/journey_save.py --php http://127.0.0.1:<web port> \
        --rupal http://127.0.0.1:8521

Each side logs in as admin and submits three forms:
1. edit German `system.site` (name and slogan changed): the `language.de`
   row is rewritten;
2. edit German `system.site` again with the source name and an empty
   slogan: the translation is empty, the row is deleted;
3. add Polish `system.maintenance` (`message`, a textarea): a new
   `language.pl` row.
After each step it records the HTTP status, the redirect, the status
messages of the next page and the `language.*` config rows of both names.
The `locales_*` tables are recorded too (count and checksum): PHP's
`LocaleConfigSubscriber` writes there, Rupal does not, so that
key is reported but not counted. Everything is restored after each side.
Exit code 1 on a difference.
"""

import argparse
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

# JOURNEY_DB, JOURNEY_HOST: another scratch site. On a site without a German
# `system.site` translation and without Polish (parity/multilingual):
# JOURNEY_SITE_OP=add (step 1 adds the translation) and JOURNEY_LANG2=de.
DB = ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N",
      os.environ.get("JOURNEY_DB", "loc_scratch"), "-e"]
HOST = os.environ.get("JOURNEY_HOST", "loc-scratch")
SITE_OP = os.environ.get("JOURNEY_SITE_OP", "edit")
LANG2 = os.environ.get("JOURNEY_LANG2", "pl")
NAMES = ("system.site", "system.maintenance")
LOCALE_TABLES = ("locales_source", "locales_target", "locales_location")


def sql(query):
    return subprocess.run(DB + [query], capture_output=True, text=True, check=True).stdout


def config_rows():
    names = ",".join(f"'{n}'" for n in NAMES)
    return sql(
        "SELECT collection, name, HEX(data) FROM config WHERE collection LIKE 'language.%' "
        f"AND name IN ({names}) ORDER BY collection, name"
    ).strip()


def locale_state():
    out = []
    for t in LOCALE_TABLES:
        out.append(sql(f"SELECT COUNT(*) FROM {t}").strip() + " " + sql(f"CHECKSUM TABLE {t}").split()[-1])
    return " | ".join(out)


def backup():
    for t in LOCALE_TABLES:
        sql(f"DROP TABLE IF EXISTS ctj_{t}")
        sql(f"CREATE TABLE ctj_{t} AS SELECT * FROM {t}")
    return config_rows()


def restore(rows):
    names = ",".join(f"'{n}'" for n in NAMES)
    sql(f"DELETE FROM config WHERE collection LIKE 'language.%' AND name IN ({names})")
    for line in rows.split("\n"):
        if line:
            c, n, d = line.split("\t")
            sql(f"INSERT INTO config (collection, name, data) VALUES ('{c}', '{n}', UNHEX('{d}'))")
    for t in LOCALE_TABLES:
        sql(f"DELETE FROM {t}")
        sql(f"INSERT INTO {t} SELECT * FROM ctj_{t}")
    for t in sql("SHOW TABLES LIKE 'cache%'").split():
        if t != "cachetags":
            sql(f"DELETE FROM {t}")


def drop_backup():
    for t in LOCALE_TABLES:
        sql(f"DROP TABLE IF EXISTS ctj_{t}")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def session(base):
    cookies = {}  # by hand: Host-addressed scratch site
    op = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())

    def send(path, data=None):
        req = urllib.request.Request(base + path, data=data)
        req.add_header("Host", HOST)
        if cookies:
            req.add_header("Cookie", "; ".join(f"{k}={v}" for k, v in cookies.items()))
        try:
            r = op.open(req)
            status, headers, body = r.status, r.headers, r.read().decode()
        except urllib.error.HTTPError as e:
            status, headers, body = e.code, e.headers, e.read().decode()
        for c in headers.get_all("Set-Cookie") or []:
            k, _, v = c.split(";")[0].partition("=")
            if v == "deleted":
                cookies.pop(k, None)
            else:
                cookies[k] = v
        return status, dict(headers), body

    return (lambda p: send(p)), (lambda p, f: send(p, urllib.parse.urlencode(f).encode()))


def hidden(html, name, form_id):
    form = html[html.find(f'id="{form_id}"'):]
    m = re.search(r'name="%s" type="hidden" value="([^"]*)"' % name, form) or re.search(
        r'name="%s" value="([^"]*)"' % name, form) or re.search(r'value="([^"]*)"[^>]*name="%s"' % name, form)
    return m.group(1) if m else ""


def messages(page):
    return [re.sub(r"\s+", " ", m).strip() for m in re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S)]


STEPS = [
    ("/admin/config/system/site-information/translate/de/" + SITE_OP, "config-translation-%s-form" % SITE_OP,
     "config_translation_%s_form" % SITE_OP,
     {"translation[config_names][system.site][name]": "Rupal Seite",
      "translation[config_names][system.site][slogan]": "Ein neuer Slogan"}),
    ("/admin/config/system/site-information/translate/de/edit", "config-translation-edit-form", "config_translation_edit_form",
     {"translation[config_names][system.site][name]": "",
      "translation[config_names][system.site][slogan]": ""}),
    ("/admin/config/development/maintenance/translate/%s/add" % LANG2, "config-translation-add-form", "config_translation_add_form",
     {"translation[config_names][system.maintenance][message]": "@site jest w konserwacji.\nWracamy wkrótce."}),
]


def run(base):
    get, post = session(base)
    _, _, h = get("/user/login")
    s, _, _ = post("/user/login", {"name": "admin", "pass": "admin", "form_build_id": hidden(h, "form_build_id", "user-login-form"),
                                    "form_id": "user_login_form", "op": "Log in"})
    assert s == 303, f"login failed on {base}: {s}"
    out = []
    try:
        for path, html_id, form_id, values in STEPS:
            _, _, h = get(path)
            fields = dict(values)
            fields.update({
                "form_build_id": hidden(h, "form_build_id", html_id),
                "form_token": hidden(h, "form_token", html_id),
                "form_id": form_id,
                "op": "Save translation",
            })
            status, headers, _ = post(path, fields)
            location = re.sub(r"^https?://[^/]+", "", headers.get("Location", headers.get("location", "")))
            _, _, page = get(location or path)
            out.append({"status": status, "location": location, "messages": messages(page),
                        "config": config_rows(), "locale": locale_state()})
    finally:
        _, _, h = get("/user/logout/confirm")
        post("/user/logout/confirm", {"form_build_id": hidden(h, "form_build_id", "user-logout-confirm"),
                                      "form_token": hidden(h, "form_token", "user-logout-confirm"),
                                      "form_id": "user_logout_confirm", "op": "Log out"})
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--php", required=True)
    ap.add_argument("--rupal", required=True)
    args = ap.parse_args()
    before = backup()
    results = {}
    try:
        for side, base in (("php", args.php), ("rupal", args.rupal)):
            restore(before)
            results[side] = run(base)
    finally:
        restore(before)
        drop_backup()
    diffs = total = 0
    for i, (php, rupal) in enumerate(zip(results["php"], results["rupal"]), 1):
        for key in ("status", "location", "messages", "config", "locale"):
            a, b = php[key], rupal[key]
            same = a == b
            if key != "locale":
                total += 1
                diffs += 0 if same else 1
            print(f"step {i}\t{'equal' if same else 'DIFFERENT'}\t{key}{' (not counted)' if key == 'locale' else ''}")
            if not same:
                print(f"  php:   {a!r}")
                print(f"  rupal: {b!r}")
        print(f"  php messages: {php['messages']!r}; redirect: {php['location']!r}")
    print(f"{total - diffs}/{total} equal")
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
