"""One-time login link journey: user.reset, user.reset.form, user.reset.login.

Usage (as root, `python3 -I`): reset_journey.py <base> <out dir> <temp uid> <hash salt file>

Both sites run on the shared reference database with the fixed parity clock (1767225600), so a
link made here (timestamp, login, uid, mail, password hash, salt) is valid on both. The script
logs the temporary user in through the link (its `login` changes to the clock time: reset it to 0
before the next run) and logs admin in through the login form; every session ends through the
logout confirm form. Writes `<case>.txt` (status, masked Location) and `<case>.main.html` files.
"""
import base64
import hashlib
import hmac
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client, main_canvas, normalize  # noqa: E402

CLOCK = 1767225600


def mysql(sql):
    out = subprocess.run(
        ["su", "-", "dev", "-c", 'cd ~/rupal-ref && ddev mysql -N -e "%s"' % sql],
        check=True, capture_output=True, text=True,
    ).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def user_hash(uid, timestamp, salt):
    login, mail, pw = mysql(
        "SELECT login, mail, pass FROM users_field_data WHERE uid = %d" % uid)[0]
    data = "%d:%s:%d:%s" % (timestamp, login, uid, mail)
    mac = hmac.new((salt + pw).encode(), data.encode(), hashlib.sha256).digest()
    return base64.b64encode(mac).decode().replace("+", "-").replace("/", "_").rstrip("=")


def mask(text, base):
    text = text.replace(base, "BASE")
    text = re.sub(r"pass-reset-token=[A-Za-z0-9_-]+", "pass-reset-token=TOKEN", text)
    text = re.sub(r"(/user/logout\?token=)[A-Za-z0-9_-]+", r"\1TOKEN", text)
    text = re.sub(r"(user/reset/\d+/\d+/)[A-Za-z0-9_-]{43}", r"\1HASH", text)
    text = re.sub(r'data-drupal-selector="form-[a-z0-9-]+"', 'data-drupal-selector="form-BUILD_ID"', text)
    return normalize(text)


class Journey:
    def __init__(self, base, out):
        self.base = base.rstrip("/")
        self.out = out
        os.makedirs(out, exist_ok=True)

    def record(self, case, status, headers, page=None):
        loc = headers.get("Location") or headers.get("location") or ""
        with open(os.path.join(self.out, case + ".txt"), "w") as f:
            f.write("%s %s\n" % (status, mask(loc, self.base)))
        if page is not None:
            with open(os.path.join(self.out, case + ".main.html"), "w") as f:
                f.write(mask(main_canvas(page), self.base) + "\n")
        return loc

    def step(self, client, case, method, path, data=None, keep_page=True):
        st, h, page = client.request(method, path, data)
        return self.record(case, st, h, page if keep_page else None), st, page


def form_post_fields(page):
    tag = re.search(r'<form[^>]*id="user-pass-reset"[^>]*>', page)
    m = tag and re.search(r'action="([^"]*)"', tag.group(0))
    if not m:
        raise RuntimeError("user-pass-reset form not found")
    fields = {}
    for name in ("form_build_id", "form_id"):
        mm = re.search(r'name="%s" value="([^"]*)"' % name, page)
        if mm:
            fields[name] = mm.group(1)
    fields["op"] = "Log in"
    return m.group(1).replace("&amp;", "&"), fields


def main():
    base, out, temp_uid, salt_file = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
    salt = open(salt_file).read().splitlines()[0].strip()
    j = Journey(base, out)
    sessions = []

    # 1. admin: valid link -> form -> log in -> message.
    c = Client(base)
    h1 = user_hash(1, CLOCK, salt)
    loc, st, _ = j.step(c, "01-valid-reset", "GET", "/user/reset/1/%d/%s" % (CLOCK, h1))
    loc, st, page = j.step(c, "02-valid-form", "GET", loc)
    action, fields = form_post_fields(page)
    loc, st, _ = j.step(c, "03-valid-login", "POST", action, fields)
    j.step(c, "04-after-login-user1", "GET", "/user/1")
    # The link again while logged in as the same user: log out, start again.
    loc, st, _ = j.step(c, "05-same-user-again", "GET", "/user/reset/1/%d/%s" % (CLOCK, h1))
    loc, st, _ = j.step(c, "06-same-user-restart", "GET", loc)
    loc, st, page = j.step(c, "07-same-user-form", "GET", loc)
    sessions.append(c)

    # 2. expired, invalid hash, unknown user, form without session.
    c = Client(base)
    old = CLOCK - 86401
    j.step(c, "10-expired", "GET", "/user/reset/1/%d/%s" % (old, user_hash(1, old, salt)))
    j.step(c, "11-expired-message", "GET", "/user/password")
    j.step(c, "12-invalid-hash", "GET", "/user/reset/1/%d/%s" % (CLOCK, "x" * 43))
    j.step(c, "13-invalid-message", "GET", "/user/password")
    j.step(c, "14-unknown-user", "GET", "/user/reset/999999/%d/%s" % (CLOCK, "x" * 43))
    j.step(c, "15-form-no-session", "GET", "/user/reset/1")
    j.step(c, "16-login-invalid", "POST", "/user/reset/1/%d/%s/login" % (CLOCK, "x" * 43), {"op": "Log in"})
    j.step(c, "17-login-invalid-message", "GET", "/user/password")
    sessions.append(c)

    # 3. logged in as admin, link of another user (valid, then invalid).
    c = Client(base)
    c.login()
    ht = user_hash(temp_uid, CLOCK, salt)
    j.step(c, "20-other-user-valid", "GET", "/user/reset/%d/%d/%s" % (temp_uid, CLOCK, ht))
    j.step(c, "21-other-user-message", "GET", "/user/1")
    j.step(c, "22-other-user-invalid", "GET", "/user/reset/%d/%d/%s" % (temp_uid, CLOCK, "y" * 43))
    j.step(c, "23-other-invalid-message", "GET", "/user/1")
    j.step(c, "24-form-logged-in", "GET", "/user/reset/%d" % temp_uid)
    c.logout()

    # 4. temporary user, first login (login = 0): "Set password", then the link is used.
    c = Client(base)
    loc, st, _ = j.step(c, "30-first-reset", "GET", "/user/reset/%d/%d/%s" % (temp_uid, CLOCK, ht))
    loc, st, page = j.step(c, "31-first-form", "GET", loc)
    action, fields = form_post_fields(page)
    j.step(c, "32-first-login", "POST", action, fields)
    j.step(c, "33-first-after", "GET", "/user/%d" % temp_uid)
    c.logout()
    c = Client(base)
    j.step(c, "34-used-link", "GET", "/user/reset/%d/%d/%s" % (temp_uid, CLOCK, ht))
    j.step(c, "35-used-message", "GET", "/user/password")
    sessions.append(c)

    # Log the admin session of case 1 out (it ended logged out: case 7 is anonymous).
    with open(os.path.join(out, "cookies.txt"), "w") as f:
        for s in sessions:
            for v in s.session_ids():
                f.write(v + "\n")


if __name__ == "__main__":
    main()
