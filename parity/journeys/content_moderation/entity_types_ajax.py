"""Workflow entity types form AJAX journey: GET the form, POST Save via AJAX.
usage: wf_ajax.py <base url> <host> <out.json> [bundles comma list] [button Save|Cancel] [entity type]"""
import sys, re, json, urllib.request, urllib.parse, urllib.error, http.cookiejar, os
base, host, out = sys.argv[1], sys.argv[2], sys.argv[3]
bundles = [b for b in (sys.argv[4] if len(sys.argv) > 4 else "article").split(",") if b]
button = sys.argv[5] if len(sys.argv) > 5 else "Save"
et = sys.argv[6] if len(sys.argv) > 6 else "node"
site = os.environ.get("SITE_DIR")
if site is not None and not os.path.isdir(site):
    sys.exit(f"refusing: {site} missing")
cj = http.cookiejar.CookieJar()


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


op = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(cj), NoRedirect())


def req(path, data=None, headers=None):
    h = {"Host": host}
    h.update(headers or {})
    body = urllib.parse.urlencode(data, doseq=True).encode() if data is not None else None
    r = urllib.request.Request(base + path, data=body, headers=h)
    try:
        resp = op.open(r)
    except urllib.error.HTTPError as e:
        resp = e
    return resp.status, resp.read().decode()


def field(html, name):
    for tag in re.findall(r"<input[^>]*>", html):
        if f'name="{name}"' in tag:
            m = re.search(r'value="([^"]*)"', tag)
            return m.group(1) if m else ""
    return None


s, login = req("/user/login")
data = {"name": "admin", "pass": "admin", "form_id": "user_login_form",
        "form_build_id": field(login, "form_build_id"), "op": "Log in"}
s, _ = req("/user/login", data)
assert s in (302, 303), s
path = f"/admin/config/workflow/workflows/manage/editorial/type/{et}"
try:
    s, page = req(path)
    assert s == 200, (s, page[:300])
    fields = {k: field(page, k) for k in ("form_build_id", "form_token", "form_id")}
    opts = re.findall(r'name="bundles\[([^\]]+)\]"', page)
    data = dict(fields)
    for b in bundles:
        data[f"bundles[{b}]"] = b
    data.update({"_triggering_element_name": "op", "_triggering_element_value": button, "_drupal_ajax": "1"})
    s, body = req(path + "?ajax_form=1&_wrapper_format=drupal_ajax", data)
    try:
        cmds = json.loads(body)
    except Exception:
        cmds = body[:3000]
    json.dump({"status": s, "options": opts, "commands": cmds, "build_id": fields["form_build_id"]},
              open(out, "w"), indent=1, sort_keys=True)
    print(s, json.dumps(cmds)[:1500])
finally:
    s, lo = req("/user/logout/confirm")
    tok = field(lo, "form_build_id")
    if tok:
        req("/user/logout/confirm", {"form_id": "user_logout_confirm", "form_build_id": tok,
                                     "form_token": field(lo, "form_token"), "op": "Log out"})
