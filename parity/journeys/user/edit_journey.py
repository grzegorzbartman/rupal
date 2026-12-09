"""User edit form journey: entity.user.edit_form on both sites.

Usage (as root, `python3 -I`): edit_journey.py <base> <out dir> <temp uid> <temp name> <hash salt file> <new temp password>

Steps: admin views /user/1/edit and /user/<temp>/edit, changes its own time zone to
Europe/Berlin (the runner restores it by SQL: Etc/UTC is not a select option), posts the temp
user's form with mismatched passwords and with a taken name; the temp user logs in through a
one-time link and sets a new password without the current one (pass-reset-token); then logs in
with it and tries to change the email address without the current password.
Never changes admin's password.
"""
import html.parser
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402
from reset_journey import CLOCK, Journey, form_post_fields, user_hash  # noqa: E402


class FormFields(html.parser.HTMLParser):
    """The successful controls of the form with the given id (no buttons)."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id = form_id
        self.inside = False
        self.fields = []
        self.select = None
        self.select_first = None
        self.select_value = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.inside = a.get("id") == self.form_id
            return
        if not self.inside:
            return
        if tag == "input":
            t = a.get("type", "text")
            if t in ("submit", "button", "file", "image", "reset") or "disabled" in a:
                return
            if t in ("checkbox", "radio") and "checked" not in a:
                return
            if a.get("name"):
                self.fields.append([a["name"], a.get("value", "on" if t == "checkbox" else "")])
        elif tag == "select":
            self.select = a.get("name")
            self.select_first = None
            self.select_value = None
        elif tag == "option" and self.select:
            if self.select_first is None:
                self.select_first = a.get("value", "")
            if "selected" in a:
                self.select_value = a.get("value", "")

    def handle_endtag(self, tag):
        if tag == "form":
            self.inside = False
        elif tag == "select" and self.select:
            self.fields.append([self.select, self.select_value if self.select_value is not None else self.select_first])
            self.select = None


def fields_of(page, form_id="user-form"):
    p = FormFields(form_id)
    p.feed(page)
    return p.fields


def pairs(fields):
    return [tuple(f) for f in fields]


def setf(fields, name, value):
    for f in fields:
        if f[0] == name:
            f[1] = value
            return fields
    fields.append([name, value])
    return fields


def main():
    base, out, temp, temp_name, salt_file, new_pass = sys.argv[1:7]
    temp = int(temp)
    salt = open(salt_file).read().splitlines()[0].strip()
    j = Journey(base, out)

    c = Client(base)
    c.login()
    try:
        admin_steps(j, c, temp)
    finally:
        c.logout()
    temp_steps(j, base, out, temp, temp_name, salt, new_pass)


def admin_steps(j, c, temp):
    loc, st, page = j.step(c, "50-admin-edit-own", "GET", "/user/1/edit")
    j.step(c, "51-admin-edit-temp", "GET", "/user/%d/edit" % temp)
    f = setf(fields_of(page), "timezone", "Europe/Berlin")
    f.append(["op", "Save"])
    loc, st, _ = j.step(c, "52-admin-timezone-post", "POST", "/user/1/edit", pairs(f))
    j.step(c, "53-admin-timezone-after", "GET", loc or "/user/1/edit")
    st, h, page = c.get("/user/%d/edit" % temp)
    f = fields_of(page)
    setf(f, "pass[pass1]", "ureset-a-1")
    setf(f, "pass[pass2]", "ureset-b-2")
    f.append(["op", "Save"])
    j.step(c, "54-admin-temp-mismatch", "POST", "/user/%d/edit" % temp, pairs(f))
    st, h, page = c.get("/user/%d/edit" % temp)
    f = setf(fields_of(page), "name", "admin")
    f.append(["op", "Save"])
    j.step(c, "55-admin-temp-name-taken", "POST", "/user/%d/edit" % temp, pairs(f))


def temp_steps(j, base, out, temp, temp_name, salt, new_pass):
    c = Client(base)
    ht = user_hash(temp, CLOCK, salt)
    loc, st, _ = j.step(c, "60-reset", "GET", "/user/reset/%d/%d/%s" % (temp, CLOCK, ht))
    loc, st, page = j.step(c, "61-reset-form", "GET", loc)
    action, fields = form_post_fields(page)
    loc, st, _ = j.step(c, "62-reset-login", "POST", action, fields)
    loc2, st, page = j.step(c, "63-edit-with-token", "GET", loc)
    f = fields_of(page)
    setf(f, "pass[pass1]", new_pass)
    setf(f, "pass[pass2]", new_pass)
    f.append(["op", "Save"])
    path = loc.replace(base, "")
    loc, st, _ = j.step(c, "64-set-password", "POST", path, pairs(f))
    j.step(c, "65-after-password", "GET", loc or path)
    c.logout()

    c = Client(base)
    try:
        c.login(temp_name, new_pass)
        ok = "login ok"
    except RuntimeError as e:
        ok = "login failed: %s" % e
    with open(os.path.join(out, "66-login-new-password.txt"), "w") as fh:
        fh.write(ok + "\n")
    st, h, page = c.get("/user/%d/edit" % temp)
    f = setf(fields_of(page), "mail", "ureset-other@example.com")
    f.append(["op", "Save"])
    j.step(c, "67-mail-without-current", "POST", "/user/%d/edit" % temp, pairs(f))
    c.logout()


if __name__ == "__main__":
    main()
