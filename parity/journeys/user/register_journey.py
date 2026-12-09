"""Admin user creation journey: user.admin_create (/admin/people/create).

Usage (as root, `python3 -I`): register_journey.py <base> <out dir> <new name>

Admin opens the form, posts it with a taken name and mismatched passwords, then creates the
user <new name> (mail <new name>@example.com, time zone Europe/Berlin, no notification).
The runner (run-register.sh) dumps the new user's rows and deletes the user afterwards.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402
from reset_journey import Journey  # noqa: E402
from edit_journey import fields_of, pairs, setf  # noqa: E402


def main():
    base, out, name = sys.argv[1:4]
    j = Journey(base, out)
    c = Client(base)
    c.login()
    try:
        loc, st, page = j.step(c, "80-create-form", "GET", "/admin/people/create")
        f = fields_of(page, "user-register-form")
        for k, v in [("name", "admin"), ("mail", name + "@example.com"),
                     ("pass[pass1]", "ureset-x-1"), ("pass[pass2]", "ureset-y-2"),
                     ("timezone", "Europe/Berlin")]:
            setf(f, k, v)
        f.append(["op", "Create new account"])
        j.step(c, "81-create-invalid", "POST", "/admin/people/create", pairs(f))
        st, h, page = c.get("/admin/people/create")
        f = fields_of(page, "user-register-form")
        for k, v in [("name", name), ("mail", name + "@example.com"),
                     ("pass[pass1]", "ureset-Create-7"), ("pass[pass2]", "ureset-Create-7"),
                     ("timezone", "Europe/Berlin")]:
            setf(f, k, v)
        f.append(["op", "Create new account"])
        loc, st, _ = j.step(c, "82-create", "POST", "/admin/people/create", pairs(f))
        j.step(c, "83-create-after", "GET", loc or "/admin/people/create")
        # The new uid differs between the sites (the auto-increment moves on).
        path = os.path.join(out, "83-create-after.main.html")
        text = open(path).read()
        open(path, "w").write(re.sub(r'href="/user/\d+"', 'href="/user/NEW"', text))
    finally:
        c.logout()
    c = Client(base)
    try:
        c.login(name, "ureset-Create-7")
        ok = "login ok"
    except RuntimeError as e:
        ok = "login failed: %s" % e
    else:
        c.logout()
    with open(os.path.join(out, "84-login-new-user.txt"), "w") as fh:
        fh.write(ok + "\n")


if __name__ == "__main__":
    main()
