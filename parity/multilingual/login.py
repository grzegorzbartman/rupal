"""Login and interface language journey on the two-language scratch site
(parity/multilingual/README.md).

  python3 -I parity/multilingual/login.py <base url> <out.json>

Logs in as admin through /de/user/login (the German login form), opens
pages in both interface languages (/de/node/1, /de/admin/content,
/node/1, /de/admin/config/regional/language), logs out through
/de/user/logout/confirm. Writes the status of each request and the
`<html lang>` of each page; run.sh compares the database after it.
Environment: JOURNEY_HOST (the scratch site's host name).
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../journeys/node"))
from nform_client import Client  # noqa: E402

PAGES = ["/de/node/1", "/de/admin/content", "/node/1", "/de/admin/config/regional/language"]


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    log = []
    st, _, page = c.get("/de/user/login")
    fields = c.form_fields(page, "user-login-form")
    fields.update({"name": "admin", "pass": "admin", "op": "Anmelden" if "Anmelden" in page else "Log in"})
    st, h, _ = c.post("/de/user/login", fields)
    location = next((v for k, v in h.items() if k.lower() == "location"), "")
    log.append(["POST /de/user/login", st, re.sub(r"^https?://[^/]+", "", location)])
    if st != 303:
        raise SystemExit("login failed: %s" % st)
    for p in PAGES:
        st, _, page = c.get(p)
        m = re.search(r'<html lang="([^"]+)"', page)
        log.append(["GET " + p, st, m.group(1) if m else ""])
    st, _, page = c.get("/de/user/logout/confirm")
    fields = c.form_fields(page, "user-logout-confirm")
    op = re.search(r'id="edit-submit"[^>]*value="([^"]*)"', page) or re.search(r'value="([^"]*)"[^>]*id="edit-submit"', page)
    fields["op"] = op.group(1) if op else "Log out"
    st, h, _ = c.post("/de/user/logout/confirm", fields)
    location = next((v for k, v in h.items() if k.lower() == "location"), "")
    log.append(["POST /de/user/logout/confirm", st, re.sub(r"^https?://[^/]+", "", location)])
    with open(out, "w") as f:
        json.dump(log, f, indent=1)
    for line in log:
        print("\t".join(str(x) for x in line))


if __name__ == "__main__":
    main()
