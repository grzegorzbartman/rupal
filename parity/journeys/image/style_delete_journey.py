#!/usr/bin/env python3
"""ImageStyleDeleteForm on a demo_umami site: delete an image style that a
responsive image style maps or that a
view uses (`thumbnail`: `views.view.media`, `media_library`:
`views.view.media_library`; revision 19). `--replacement ''` submits
"- No replacement -".

Runs one side and writes a JSON report: the delete page's "Configuration
updates"/"Configuration deletions" lists, the submit's redirect and
message, the `watchdog` warnings of the build and the submit, and the
config rows of the affected names before and after (uuids masked).

    style_delete_journey.py --base http://127.0.0.1:<port> --host <host>
        --db mysql:<database> | sqlite:<file>  --out <report.json>
        [--style medium_3_2_600x400] [--replacement medium]

PHP side: a demo_umami scratch site only: with `--php-site
<dir>` the script refuses to run unless `<docroot>/sites/<dir>` exists and
its database answers. Never the shared `db`.
"""

import argparse
import json
import os
import re
import sqlite3
import subprocess
import sys

import requests

AFFECTED = (
    "image.style.%",
    "responsive_image.styles.%",
    "core.entity_view_display.%",
    "core.entity_form_display.%",
    "views.view.%",
)


def rows(db, sql):
    kind, _, name = db.partition(":")
    if kind == "sqlite":
        con = sqlite3.connect(name)
        try:
            return [tuple(r) for r in con.execute(sql)]
        finally:
            con.close()
    if name == "db":
        sys.exit("refused: the shared reference database `db`")
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", name,
         "-N", "--raw", "-B", "-e", sql],
        check=True, capture_output=True, text=True,
    ).stdout
    return [tuple(line.split("\t")) for line in out.splitlines() if line]


def config(db):
    where = " OR ".join(f"name LIKE '{p}'" for p in AFFECTED)
    out = {}
    for name, data in rows(db, f"SELECT name, data FROM config WHERE collection = '' AND ({where})"):
        if isinstance(data, bytes):
            data = data.decode()
        out[name] = re.sub(r's:4:"uuid";s:36:"[^"]*";', 's:4:"uuid";s:36:"*";', data)
    return out


def warnings(db, after):
    return [
        (t, v)
        for _, t, v in rows(
            db,
            f"SELECT wid, type, message || '|' || variables FROM watchdog WHERE wid > {after} ORDER BY wid"
            if db.startswith("sqlite")
            else f"SELECT wid, type, CONCAT(message, '|', CONVERT(variables USING utf8mb4)) FROM watchdog WHERE wid > {after} ORDER BY wid",
        )
        if t in ("system", "image")
    ]


def max_wid(db):
    r = rows(db, "SELECT COALESCE(MAX(wid), 0) FROM watchdog")
    return int(r[0][0])


def text(html):
    return re.sub(r"\s+", " ", re.sub(r"(?s)<[^>]+>", " ", html)).strip()


def details(html, title):
    for block in re.findall(r"(?s)<details\b.*?</details>", html):
        summary = re.search(r"(?s)<summary[^>]*>(.*?)</summary>", block)
        if not summary or text(summary.group(1)) != title:
            continue
        lists = []
        for h, ul in re.findall(r"(?s)<h3[^>]*>(.*?)</h3>\s*<ul[^>]*>(.*?)</ul>", block):
            items = [text(i) for i in re.findall(r"(?s)<li[^>]*>(.*?)</li>", ul)]
            lists.append({"title": text(h), "items": items})
        return lists
    return None


def hidden(html, form_id):
    start = html.find(f'name="form_id" value="{form_id}"')
    form_start = html.rfind("<form", 0, start)
    form = html[form_start:html.find("</form>", start)]
    return dict(re.findall(r'name="(form_build_id|form_token|form_id)" value="([^"]*)"', form))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--db", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--style", default="medium_3_2_600x400")
    ap.add_argument("--replacement", default="medium")
    ap.add_argument("--php-site", help="PHP side: the sites/<dir> that must exist")
    ap.add_argument("--docroot", default="/home/dev/rupal-ref/web")
    ap.add_argument("--cookie", help="a session cookie name=value (Rupal: debug login)")
    a = ap.parse_args()
    if a.php_site:
        if not os.path.isdir(os.path.join(a.docroot, "sites", a.php_site)):
            sys.exit(f"refused: {a.docroot}/sites/{a.php_site} does not exist")
    rows(a.db, "SELECT 1 FROM config LIMIT 1")
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    if a.cookie:
        k, _, v = a.cookie.partition("=")
        s.cookies.set(k, v)
    else:
        page = s.get(a.base + "/user/login").text
        h = hidden(page, "user_login_form")
        r = s.post(a.base + "/user/login", data={**h, "name": "admin", "pass": "admin", "op": "Log in"},
                   allow_redirects=False)
        assert r.status_code in (302, 303), r.status_code
    before = config(a.db)
    wid = max_wid(a.db)
    url = f"{a.base}/admin/config/media/image-styles/manage/{a.style}/delete"
    page = s.get(url)
    report = {"get_status": page.status_code,
              "not_implemented": page.headers.get("X-Rupal-Not-Implemented-Reason")}
    html = page.text
    report["updates"] = details(html, "Configuration updates")
    report["deletions"] = details(html, "Configuration deletions")
    report["build_log"] = warnings(a.db, wid)
    wid = max_wid(a.db)
    h = hidden(html, "image_style_delete_form")
    r = s.post(url, data={**h, "replacement": a.replacement, "op": "Delete"}, allow_redirects=False)
    report["post_status"] = r.status_code
    report["location"] = re.sub(r"^https?://[^/]+", "", r.headers.get("Location", ""))
    report["submit_log"] = warnings(a.db, wid)
    follow = s.get(a.base + report["location"]).text if report["location"] else ""
    report["messages"] = re.findall(r"The image style .*? has been deleted\.", text(follow))
    after = config(a.db)
    report["removed"] = sorted(set(before) - set(after))
    report["changed"] = {n: after[n] for n in sorted(after) if n in before and before[n] != after[n]}
    json.dump(report, open(a.out, "w"), indent=1, sort_keys=True)
    print(json.dumps({k: report[k] for k in ("get_status", "post_status", "location", "removed")}))
    print("changed:", sorted(report["changed"]))


if __name__ == "__main__":
    main()
