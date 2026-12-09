"""dblog clear-log journey on the dbl-scratch site.

NEVER run this against rupal-ref: it empties `watchdog`. Set up the scratch site
:
    su - dev -c "cd ~/rupal-ref && ddev drush site:install standard \
        --sites-subdir=dbl-scratch --db-url=mysql://root:root@db/dbl_scratch \
        --db-su=root --db-su-pw=root --account-name=admin --account-pass=admin -y"
Start `rupal serve` with the scratch settings and RUPAL_DATABASE_URL=.../dbl_scratch, then
as root from the repository root:
    python3 -I parity/dblog/journey_clear.py --php http://127.0.0.1:<web port> \
        --rupal http://127.0.0.1:8371

Each side: log in as admin, request two missing pages (two `page not found` rows), open the
"Top 'page not found' errors" page, then the clear-log form, submit it, follow the redirect.
Compared: the confirm POST status and redirect, the `watchdog` rows after the submit
(type, message, variables, severity, link; wid, timestamps and hostnames differ by
nature), and whether the status message "Database log cleared." is shown. Exit code 1 on a
difference.
"""

import argparse
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

DB = ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "dbl_scratch", "-e"]
HOST = "dbl-scratch"


def sql(query):
    out = subprocess.run(DB + [query], capture_output=True, text=True, check=True)
    return out.stdout


def watchdog():
    return sql("SELECT type, message, HEX(variables), severity, link FROM watchdog ORDER BY wid").strip()


def empty_caches():
    for t in sql("SHOW TABLES LIKE 'cache%'").split():
        if t != "cachetags":
            sql(f"DELETE FROM {t}")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def session(base):
    # Cookies by hand: the site answers for `Host: dbl-scratch`.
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

    return (lambda path: send(path)), (lambda path, fields: send(path, urllib.parse.urlencode(fields).encode()))


def hidden(html, name):
    m = re.search(r'name="%s" value="([^"]*)"' % name, html) or re.search(r'value="([^"]*)"[^>]*name="%s"' % name, html)
    return m.group(1) if m else ""


def run(base):
    get, post = session(base)
    _, _, h = get("/user/login")
    post("/user/login", {"name": "admin", "pass": "admin", "form_build_id": hidden(h, "form_build_id"),
                         "form_id": "user_login_form", "op": "Log in"})
    get("/dbl-missing-1")
    get("/dbl-missing-2")
    _, _, top = get("/admin/reports/page-not-found")
    top_rows = re.findall(r"<td>(\d+)</td>\s*<td>([^<]*)</td>", top)
    _, _, h = get("/admin/reports/dblog/confirm")
    fields = {
        "confirm": "1",
        "form_build_id": hidden(h, "form_build_id"),
        "form_token": hidden(h, "form_token"),
        "form_id": "dblog_confirm",
        "op": "Confirm",
    }
    status, headers, _ = post("/admin/reports/dblog/confirm", fields)
    location = headers.get("Location", headers.get("location", ""))
    location = re.sub(r"^https?://[^/]+", "", location)
    rows = watchdog()
    # The message is shown on the next page (the overview is a view: on Rupal it answers
    # 501, so read it from the help page, which prints the messages too).
    _, _, page = get("/admin/help/dblog")
    return {
        "top": repr(top_rows),
        "status": str(status),
        "location": location,
        "watchdog": rows,
        "message": str("Database log cleared." in page),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--php", required=True)
    ap.add_argument("--rupal", required=True)
    args = ap.parse_args()
    results = {}
    for side, base in (("php", args.php), ("rupal", args.rupal)):
        sql("DELETE FROM watchdog")
        empty_caches()
        results[side] = run(base)
    keys = ("top", "status", "location", "watchdog", "message")
    diffs = 0
    for key in keys:
        a, b = results["php"][key], results["rupal"][key]
        same = a == b
        diffs += 0 if same else 1
        print(f"{'equal' if same else 'DIFFERENT'}\t{key}")
        if not same:
            print(f"  php:   {a}")
            print(f"  rupal: {b}")
    print(f"php: {results['php']}")
    print(f"{len(keys) - diffs}/{len(keys)} equal")
    sys.exit(1 if diffs else 0)


if __name__ == "__main__":
    main()
