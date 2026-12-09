"""Translate form journey on the loc-scratch site.

Run as root from the repository root, with `rupal serve` on the scratch site
(parity/locale/run.sh has the command):
    python3 -I parity/locale/journey_translate.py --php http://127.0.0.1:<web port> \
        --rupal http://127.0.0.1:8491

Each side logs in as admin, opens /admin/config/regional/translate filtered to
two strings (`?langcode=de&string=...`), saves a changed German translation of
one string ("Skip to main content", existing translation: updated and marked
customized) and a new one of another (no translation yet: inserted), follows
the redirect and reads the status message. The script records the
`locales_target` rows of both strings and the page after each side and restores
the rows saved before the run. Exit code 1 on a difference.
"""

import argparse
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

# JOURNEY_DB, JOURNEY_HOST: another scratch site (parity/multilingual).
DB = ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N",
      os.environ.get("JOURNEY_DB", "loc_scratch"), "-e"]
HOST = os.environ.get("JOURNEY_HOST", "loc-scratch")
NEW = "Create new account"


def sql(query):
    return subprocess.run(DB + [query], capture_output=True, text=True, check=True).stdout


def lid(source):
    return sql(f"SELECT lid FROM locales_source WHERE source = '{source}' AND context = ''").split()[0]


def targets(lids):
    return sql(
        "SELECT lid, language, HEX(translation), customized FROM locales_target "
        f"WHERE lid IN ({','.join(lids)}) ORDER BY lid, language"
    ).strip()


def restore(rows, lids):
    sql(f"DELETE FROM locales_target WHERE lid IN ({','.join(lids)})")
    for line in rows.split("\n"):
        if line:
            l, lang, t, c = line.split("\t")
            sql(f"INSERT INTO locales_target (lid, language, translation, customized) VALUES ({l}, '{lang}', UNHEX('{t}'), {c})")
    for t in sql("SHOW TABLES LIKE 'cache%'").split():
        if t != "cachetags":
            sql(f"DELETE FROM {t}")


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


def run(base, lids):
    get, post = session(base)
    _, _, h = get("/user/login")
    s, _, _ = post("/user/login", {"name": "admin", "pass": "admin", "form_build_id": hidden(h, "form_build_id", "user-login-form"),
                                    "form_id": "user_login_form", "op": "Log in"})
    assert s == 303, f"login failed on {base}: {s}"
    path = "/admin/config/regional/translate?langcode=de&string=" + urllib.parse.quote("n")
    _, _, h = get(path)
    fields = {
        f"strings[{lids[0]}][translations][0]": "Zum Hauptinhalt springen",
        f"strings[{lids[1]}][translations][0]": "Neues Konto erstellen",
        "form_build_id": hidden(h, "form_build_id", "locale-translate-edit-form"),
        "form_token": hidden(h, "form_token", "locale-translate-edit-form"),
        "form_id": "locale_translate_edit_form",
        "op": "Save translations",
    }
    # Every other string of the filtered page keeps its value.
    form = h[h.find('id="locale-translate-edit-form"'):]
    for name, value in re.findall(r'name="(strings\[\d+\]\[translations\]\[\d+\])" rows="\d+">\n?(.*?)</textarea>', form, re.S):
        fields.setdefault(name, value.strip("\n"))
    status, headers, _ = post(path, fields)
    location = re.sub(r"^https?://[^/]+", "", headers.get("Location", headers.get("location", "")))
    _, _, page = get(location or path)
    i = page.find("The strings have been saved.")
    message = re.sub(r"\s+", " ", page[max(0, i - 200):i + 40]) if i >= 0 else ""
    return {"status": status, "location": location, "message": message}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--php", required=True)
    ap.add_argument("--rupal", required=True)
    args = ap.parse_args()
    lids = [lid("Skip to main content"), lid(NEW)]
    before = targets(lids)
    results = {}
    try:
        for side, base in (("php", args.php), ("rupal", args.rupal)):
            restore(before, lids)
            r = run(base, lids)
            r["targets"] = targets(lids)
            results[side] = r
    finally:
        restore(before, lids)
    diffs = 0
    for key in ("status", "location", "message", "targets"):
        a, b = results["php"][key], results["rupal"][key]
        same = a == b
        diffs += 0 if same else 1
        print(f"{'equal' if same else 'DIFFERENT'}\t{key}")
        if not same:
            print(f"  php:   {a!r}")
            print(f"  rupal: {b!r}")
    print(f"message: {results['php']['message']!r}; redirect: {results['php']['location']!r}")
    print(f"targets after PHP: {results['php']['targets']!r}")
    print(f"{4 - diffs}/4 equal")
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
