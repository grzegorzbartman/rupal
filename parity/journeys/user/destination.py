#!/usr/bin/env python3
"""The `destination` query (`RedirectDestination::get()`,
`RedirectResponseSubscriber::checkRedirectUrl()`): as admin, the Edit/Delete
links of `/admin/content`, the node delete form with `?destination=` (form
action, redirect), the comment reply form with `?destination=` (redirect),
a form page without one (the plain redirect), then the logout.

Usage: python3 -I destination.py <base> <host> <db> <nid> <out.json>
(a sites-subdir scratch site reached by `Host`; its MySQL
database `<db>` in `ddev-rupal-ref-db`). Writes the statuses,
the `Location`s, the form actions and the links with a destination.
<nid> is a node with comments open (deleted by the journey: `<nid>+1`). Run PHP first, restore the database dump, then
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



steps = []
nid = int(NID)
try:
    st, loc, page = request("GET", "/user/login")
    action, fields = form_fields(page, "user-login-form")
    fields.update({"name": "admin", "pass": "admin"})
    st, loc, _ = request("POST", "/user/login?destination=/admin/content", fields)
    steps.append({"step": "login with destination", "status": st, "location": loc})
    st, loc, page = request("GET", "/admin/content")
    links = sorted(set(html.unescape(h) for h in re.findall(r'href="([^"]*destination=[^"]*)"', page)))
    steps.append({"step": "admin/content", "status": st, "destination_links": links[:12]})
    st, loc, page = request("GET", f"/node/{nid + 1}/delete?destination=/admin/content")
    action, fields = form_fields(page, r"node-[a-z_]+-delete-form")
    steps.append({"step": "delete form", "status": st, "action": action})
    st, loc, page = request("POST", action, fields)
    steps.append({"step": "delete submit", "status": st, "location": loc,
                  "messages": messages(page)})
    path = f"/comment/reply/node/{nid}/comment?destination=/node/{nid + 2}"
    st, loc, page = request("GET", path)
    action, fields = form_fields(page, r"comment-form")
    steps.append({"step": "reply form", "status": st, "action": action})
    fields["comment_body[0][value]"] = "Destination reply"
    fields["comment_body[0][format]"] = "basic_html"
    fields["op"] = "Save"
    fields["subject[0][value]"] = "Destination reply"
    st, loc, page = request("POST", action, fields)
    steps.append({"step": "reply submit", "status": st, "location": loc,
                  "messages": messages(page)})
    st, loc, page = request("GET", f"/comment/reply/node/{nid}/comment")
    action, fields = form_fields(page, r"comment-form")
    fields["comment_body[0][value]"] = "Plain reply"
    fields["comment_body[0][format]"] = "basic_html"
    fields["op"] = "Save"
    fields["subject[0][value]"] = "Plain reply"
    st, loc, page = request("POST", action, fields)
    steps.append({"step": "reply without destination", "status": st, "action": action,
                  "location": loc})
finally:
    st, _, page = request("GET", "/user/logout/confirm")
    action, fields = form_fields(page, "user-logout-confirm")
    st, loc, _ = request("POST", action or "/user/logout/confirm", fields)
    steps.append({"step": "logout", "status": st, "location": loc})

rows = {
    "comments": sql("SELECT cid, pid, uid, subject, thread, status FROM comment_field_data ORDER BY cid"),
    "nodes": sql("SELECT nid, title FROM node_field_data ORDER BY nid"),
}
json.dump({"steps": steps, "rows": rows}, open(OUT, "w"), indent=1)
print(json.dumps(steps, indent=1))
