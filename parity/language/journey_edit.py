"""Language edit form journey on the lang-scratch site.

Run as root from the repository root, with `rupal serve` on the scratch site:
    python3 -I parity/language/journey_edit.py --php http://127.0.0.1:<web port> \
        --rupal http://127.0.0.1:8321

Each side logs in as admin (its own login form), saves the
edit form of `pl` with the name "Polski", follows the redirect and reads the
status message. The script records the `language.entity.*` config rows and the
last `watchdog` row after each side and restores the rows saved before the run,
so both sides start from the same data. Exit code 1 on a difference.
"""

import argparse
import http.cookiejar
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

# JOURNEY_DB, JOURNEY_HOST, JOURNEY_LANG2 (the language to edit), JOURNEY_LABEL
# (its new name): another scratch site (parity/multilingual).
DB = ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N",
      os.environ.get("JOURNEY_DB", "lang_scratch"), "-e"]
HOST = os.environ.get("JOURNEY_HOST", "lang-scratch")
LANG2 = os.environ.get("JOURNEY_LANG2", "pl")
LABEL = os.environ.get("JOURNEY_LABEL", "Polski")


def sql(query):
    out = subprocess.run(DB + [query], capture_output=True, text=True, check=True)
    return out.stdout


def config_rows():
    return sql("SELECT name, HEX(data) FROM config WHERE collection = '' AND name LIKE 'language.entity.%' ORDER BY name")


def restore(rows):
    for line in rows.strip().split("\n"):
        name, data = line.split("\t")
        sql(f"UPDATE config SET data = UNHEX('{data}') WHERE collection = '' AND name = '{name}'")
    for t in sql("SHOW TABLES LIKE 'cache%'").split():
        if t != "cachetags":
            sql(f"DELETE FROM {t}")


def last_watchdog():
    return sql("SELECT type, message, variables, severity, link FROM watchdog WHERE type = 'language' ORDER BY wid DESC LIMIT 1").strip()


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def session(base):
    # Cookies by hand: the site answers for `Host: lang-scratch` on 127.0.0.1,
    # so a cookie jar would reject the cookie domain.
    cookies = {}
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

    def get(path):
        return send(path)

    def post(path, fields):
        return send(path, urllib.parse.urlencode(fields).encode())

    return get, post


def hidden(html, name):
    m = re.search(r'name="%s" value="([^"]*)"' % name, html) or re.search(r'value="([^"]*)"[^>]*name="%s"' % name, html)
    return m.group(1) if m else ""


def run(base):
    get, post = session(base)
    _, _, h = get("/user/login")
    post("/user/login", {"name": "admin", "pass": "admin", "form_build_id": hidden(h, "form_build_id"),
                         "form_id": "user_login_form", "op": "Log in"})
    status, _, h = get("/admin/config/regional/language/edit/" + LANG2)
    fields = {
        "label": LABEL,
        "direction": "ltr",
        "form_build_id": hidden(h, "form_build_id"),
        "form_token": hidden(h, "form_token"),
        "form_id": "language_admin_edit_form",
        "op": "Save language",
    }
    status, headers, body = post("/admin/config/regional/language/edit/" + LANG2, fields)
    location = headers.get("Location", headers.get("location", ""))
    location = re.sub(r"^https?://[^/]+", "", location)
    _, _, page = get("/admin/config/regional/language")
    # The status message markup (BigPipe may stream it as a JSON string).
    i = page.find("has been updated")
    message = re.sub(r"\s+", " ", page[max(0, i - 300):i + 60]) if i >= 0 else ""
    return {"status": status, "location": location, "message": message}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--php", required=True)
    ap.add_argument("--rupal", required=True)
    args = ap.parse_args()
    before = config_rows()
    results = {}
    try:
        for side, base in (("php", args.php), ("rupal", args.rupal)):
            restore(before)
            r = run(base)
            r["config"] = "\n".join(n + "\t" + bytes.fromhex(h).decode() for n, h in (l.split("\t") for l in config_rows().strip().split("\n")))
            r["watchdog"] = re.sub(r"\t\d+\t", "\t", last_watchdog())
            results[side] = r
    finally:
        restore(before)
    diffs = 0
    for key in ("status", "location", "message", "config", "watchdog"):
        a, b = results["php"][key], results["rupal"][key]
        same = a == b
        diffs += 0 if same else 1
        print(f"{'equal' if same else 'DIFFERENT'}\t{key}")
        if not same:
            for x, y in zip(str(a).split("\n"), str(b).split("\n")):
                if x != y:
                    print(f"  php:   {x}")
                    print(f"  rupal: {y}")
    print(f"message: {results['php']['message']!r}; redirect: {results['php']['location']!r}")
    print(f"{5 - diffs}/5 equal")
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
