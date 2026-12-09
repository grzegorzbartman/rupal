"""Capture the node form pages as admin: python3 nform-capture.py <base url> <out dir> [paths...]"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from nform_client import Client, main_canvas, normalize  # noqa: E402

base, out = sys.argv[1], sys.argv[2]
paths = sys.argv[3:] or ["/node/add", "/node/add/article", "/node/add/page", "/node/1/edit", "/node/1/delete"]
os.makedirs(out, exist_ok=True)
c = Client(base)
c.login()
for p in paths:
    st, h, page = c.get(p)
    name = p.strip("/").replace("/", "_") or "front"
    with open(os.path.join(out, name + ".html"), "w") as f:
        f.write(page)
    with open(os.path.join(out, name + ".main.html"), "w") as f:
        f.write("STATUS %s %s\n" % (st, h.get("Location", "")) + normalize(main_canvas(page)))
    print(p, st, h.get("Location", ""), len(page))
print("logout", c.logout())
