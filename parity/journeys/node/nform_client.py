"""Small HTTP client for node form parity: login through the form, GET/POST, logout.

Usage as a module (python3 -I needs sys.path): see nform-capture.py.
Environment: JOURNEY_HOST sends that Host header (a sites-subdir scratch site).
"""
import html
import http.cookiejar
import os
import re
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class Client:
    def __init__(self, base):
        self.base = base.rstrip("/")
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPCookieProcessor(self.jar),
            NoRedirect(),
        )

    def request(self, method, path, data=None):
        url = path if path.startswith("http") else self.base + path
        body = None
        headers = {}
        # A sites-subdir scratch site is found by its host name.
        if os.environ.get("JOURNEY_HOST"):
            headers["Host"] = os.environ["JOURNEY_HOST"]
        if data is not None:
            body = urllib.parse.urlencode(data, doseq=True).encode()
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        req = urllib.request.Request(url, data=body, method=method, headers=headers)
        try:
            resp = self.opener.open(req, timeout=120)
            return resp.status, dict(resp.headers), resp.read().decode("utf-8", "replace")
        except urllib.error.HTTPError as e:
            return e.code, dict(e.headers), e.read().decode("utf-8", "replace")

    def get(self, path):
        return self.request("GET", path)

    def post(self, path, data):
        return self.request("POST", path, data)

    def form_fields(self, page, form_id):
        """Hidden fields of the form with the given id attribute (form_build_id, form_token, form_id)."""
        m = re.search(r'<form[^>]*id="%s"[^>]*>(.*?)</form>' % re.escape(form_id), page, re.S)
        if not m:
            raise RuntimeError("form %s not found" % form_id)
        out = {}
        for name in ("form_build_id", "form_token", "form_id"):
            mm = re.search(r'name="%s" value="([^"]*)"' % name, m.group(1))
            if mm:
                out[name] = html.unescape(mm.group(1))
        return out

    def login(self, name="admin", password="admin"):
        st, h, page = self.get("/user/login")
        f = self.form_fields(page, "user-login-form")
        f.update({"name": name, "pass": password, "op": "Log in"})
        st, h, _ = self.post("/user/login", f)
        if st not in (302, 303):
            raise RuntimeError("login failed: %s" % st)

    def logout(self):
        st, h, page = self.get("/user/logout/confirm")
        f = self.form_fields(page, "user-logout-confirm")
        f["op"] = "Log out"
        st, h, _ = self.post("/user/logout/confirm", f)
        return st

    def session_ids(self):
        return [c.value for c in self.jar]


def main_canvas(page):
    """The <main> element (outer HTML), or the whole page when there is none."""
    m = re.search(r"<main\b.*?</main>", page, re.S)
    return m.group(0) if m else page


def normalize(text):
    text = re.sub(r'form-[A-Za-z0-9_-]{43}', 'form-BUILD_ID', text)
    text = re.sub(r'(name="form_token" value=")[^"]*"', r'\1TOKEN"', text)
    text = re.sub(r'(data-drupal-selector="edit-[a-z0-9-]*-form-token"[^>]*value=")[^"]*"', r'\1TOKEN"', text)
    text = re.sub(r'(name="changed" value=")[^"]*"', r'\1CHANGED"', text)
    return text
