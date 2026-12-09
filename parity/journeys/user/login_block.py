#!/usr/bin/env python3
"""The login block on another page (`user_login_block`, `hook_user_login`,
`hook_user_logout`): a wrong password and a login submitted through the
block on `/node/<nid>`, then the logout through the confirm form.

Usage: python3 -I login_block.py <base> <host> <db> <nid> <out.json>
(a sites-subdir scratch site reached by `Host`; its MySQL
database `<db>` in `ddev-rupal-ref-db`). Writes the statuses, the
`Location`s, the messages of the pages and the rows that changed (`watchdog`
of the `user` channel, `flood`, the login/access times of uid 1, the
session rows of uid 1). Run PHP first, restore the database dump, then
Rupal, and compare the two files (`diff`).
"""

import html
import json
import re
import subprocess
import sys
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


BASE, HOST, DB, NID, OUT = sys.argv[1:6]
opener = urllib.request.build_opener(NoRedirect, urllib.request.ProxyHandler({}))
cookies = {}


def request(method, path, data=None):
    headers = {"Host": HOST}
    if cookies:
        headers["Cookie"] = "; ".join(f"{k}={v}" for k, v in cookies.items())
    body = urllib.parse.urlencode(data).encode() if data is not None else None
    if body is not None:
        headers["Content-Type"] = "application/x-www-form-urlencoded"
    req = urllib.request.Request(BASE + path, data=body, headers=headers, method=method)
    try:
        r = opener.open(req)
    except urllib.error.HTTPError as e:
        r = e
    for c in r.headers.get_all("Set-Cookie") or []:
        k, v = c.split(";", 1)[0].split("=", 1)
        if v == "deleted" or "Max-Age=0" in c or "1970" in c:
            cookies.pop(k, None)
        else:
            cookies[k] = v
    return r.status, r.headers.get("Location", ""), r.read().decode("utf-8", "replace")


def sql(query):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", DB, "-e", query],
        capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines()]


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", x))).strip() for x in m]


def form_fields(page, form_id):
    m = re.search(r'<form[^>]*id="%s"[^>]*>(.*?)</form>' % form_id, page, re.S)
    if not m:
        return "", {}
    fields = {}
    for name, value in re.findall(r'<input[^>]*name="([^"]+)"[^>]*value="([^"]*)"', m.group(1) if m else ""):
        fields[html.unescape(name)] = html.unescape(value)
    tag = re.search(r'<form[^>]*id="%s"[^>]*>' % form_id, page)
    action = re.search(r'action="([^"]*)"', tag.group(0)) if tag else None
    return html.unescape(action.group(1)) if action else "", fields


wid0 = int(sql("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0])
fid0 = int(sql("SELECT COALESCE(MAX(fid), 0) FROM flood")[0][0])
steps = []
page_path = f"/node/{NID}"
try:
    st, loc, page = request("GET", page_path)
    action, fields = form_fields(page, "user-login-form")
    steps.append({"step": "view", "status": st, "action": action})
    fields.update({"name": "admin", "pass": "wrong"})
    st, loc, page = request("POST", action, fields)
    action, fields = form_fields(page, "user-login-form")
    steps.append({"step": "wrong password", "status": st, "location": loc,
                  "messages": messages(page), "action": action,
                  "name_value": fields.get("name")})
    fields.update({"name": "admin", "pass": "admin"})
    st, loc, page = request("POST", action, fields)
    steps.append({"step": "login", "status": st, "location": loc,
                  "session": bool(cookies)})
    st, _, page = request("GET", loc.replace("http://" + HOST, "")) if loc else (0, "", "")
    steps.append({"step": "after login", "status": st, "messages": messages(page),
                  "logged_in": "user-logged-in" in page})
finally:
    st, _, page = request("GET", "/user/logout/confirm")
    action, fields = form_fields(page, "user-logout-confirm")
    st, loc, _ = request("POST", action or "/user/logout/confirm", fields)
    steps.append({"step": "logout", "status": st, "location": loc})

rows = {
    "watchdog": sql(f"SELECT uid, type, message, variables, severity, location, referer FROM watchdog "
                    f"WHERE wid > {wid0} AND type = 'user' ORDER BY wid"),
    "flood": sql(f"SELECT event, identifier, timestamp, expiration FROM flood WHERE fid > {fid0} ORDER BY fid"),
    "uid1": sql("SELECT login, access FROM users_field_data WHERE uid = 1"),
    "sessions_uid1": sql("SELECT COUNT(*) FROM sessions WHERE uid = 1"),
}
json.dump({"steps": steps, "rows": rows}, open(OUT, "w"), indent=1)
print(json.dumps(steps, indent=1))
