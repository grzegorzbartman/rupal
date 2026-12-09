"""Views UI edit journey: the no-JS title form,
Save and Cancel of the edit page, and the shared tempstore row.

  edit.py <base> <out> apply <view> <display> <title>   POST the nojs title form (Apply)
  edit.py <base> <out> save <view> <display>            POST "Save" on the edit page
  edit.py <base> <out> cancel <view> <display>          POST "Cancel" on the edit page
  edit.py <base> <out> get <view> <display>             GET the edit page

Each step logs in as admin, saves the pages to <out>, prints the status and the
redirect, and logs out through the confirm form (also on error). Compare
the tempstore row (`key_value_expire`, collection `tempstore.shared.views`) and the
`views.view.<view>` config row after each step on both sides (README.md).
Environment: JOURNEY_HOST sends that Host header (a sites-subdir scratch site).
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "node"))
from nform_client import Client  # noqa: E402

base, out, step, view, display = sys.argv[1:6]
os.makedirs(out, exist_ok=True)


def save(name, page):
    with open(os.path.join(out, name), "w") as f:
        f.write(page)


def post(c, path, form_id, fields, name):
    st, h, page = c.get(path)
    f = c.form_fields(page, form_id)
    f.update(fields)
    st, h, page = c.post(path, f)
    loc = h.get("Location") or h.get("location")
    print(json.dumps({"step": step, "status": st, "location": loc}))
    save(name + ".post.html", page)
    if loc:
        st, h, page = c.get(re.sub(r"^https?://[^/]+", "", loc))
        save(name + ".after.html", page)


c = Client(base)
c.login()
try:
    edit = "/admin/structure/views/view/%s/edit/%s" % (view, display)
    if step == "apply":
        title = sys.argv[6]
        path = "/admin/structure/views/nojs/display/%s/%s/title" % (view, display)
        post(c, path, "views-ui-edit-display-form--2", {"title": title, "op": "Apply"}, "apply")
    elif step == "save":
        post(c, edit, "view-edit-form", {"op": "Save"}, "save")
    elif step == "cancel":
        post(c, edit, "view-edit-form", {"op": "Cancel"}, "cancel")
    elif step == "get":
        st, h, page = c.get(edit)
        print(json.dumps({"step": step, "status": st}))
        save("get.html", page)
    else:
        raise SystemExit("unknown step " + step)
finally:
    c.logout()
