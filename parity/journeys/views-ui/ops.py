"""Views list operations journey: JOURNEY_HOST=<scratch host> python3 ops.py <base> <out dir> <step>.

Steps (each logs in, runs one operation, logs out):
  disable <id>         follows the Disable link of the views list (CSRF token)
  enable <id>          follows the Enable link
  duplicate <id> <new> posts the duplicate form (label "Copy of <id>")
  delete <id>          posts the delete confirm form
Writes the `<main>` of the page after the operation to <out>/<step>-<id>.main.html.
"""
import html
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client, main_canvas, normalize  # noqa: E402

base, out, step, vid = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
os.makedirs(out, exist_ok=True)
c = Client(base)
c.login()


def follow(st, h, page):
    loc = h.get("Location") or h.get("location")
    if st in (301, 302, 303) and loc:
        return c.get(re.sub(r"^https?://[^/]+", "", loc))
    return st, h, page


try:
    if step in ("disable", "enable"):
        st, h, page = c.get("/admin/structure/views")
        m = re.search(r'href="(/admin/structure/views/view/%s/%s\?token=[^"]+)"' % (re.escape(vid), step), page)
        if not m:
            raise RuntimeError("no %s link for %s" % (step, vid))
        st, h, page = c.get(html.unescape(m.group(1)))
        print(step, st, h.get("Location") or h.get("location"))
        st, h, page = follow(st, h, page)
    elif step == "duplicate":
        new = sys.argv[5]
        path = "/admin/structure/views/view/%s/duplicate" % vid
        st, h, page = c.get(path)
        f = c.form_fields(page, "view-duplicate-form")
        f.update({"label": "Copy of " + vid, "id": new, "op": "Duplicate"})
        st, h, page = c.post(path, f)
        print(step, st, h.get("Location") or h.get("location"))
    elif step == "delete":
        path = "/admin/structure/views/view/%s/delete" % vid
        st, h, page = c.get(path)
        f = c.form_fields(page, "view-delete-form")
        f.update({"confirm": "1", "op": "Delete"})
        st, h, page = c.post(path, f)
        print(step, st, h.get("Location") or h.get("location"))
        st, h, page = follow(st, h, page)
    with open(os.path.join(out, "%s-%s.main.html" % (step, vid)), "w") as fh:
        fh.write("STATUS %s\n" % st + normalize(main_canvas(page)))
finally:
    print("logout", c.logout())
