"""Full-page diff of the comment pages, PHP against Rupal.

JOURNEY_HOST=cmt3-scratch python3 -I pages.py <php base> <rupal base> <out dir>

Both sites serve the scratch database; run `seed.py` first for the node with three
comments. Masks: form build IDs and tokens. Prints the status and the number of
differing lines per page, and the cache headers that differ (names compared
case-insensitively); writes `<out>/<page>.diff`.
"""
import difflib
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402

HEADERS = ("x-drupal-cache", "x-drupal-dynamic-cache", "cache-control", "content-type")


def norm(h):
    h = re.sub(r'(form-|token=)[A-Za-z0-9_-]{20,}', r'\1X', h)
    return re.sub(r'name="(form_build_id|form_token)" value="[^"]*"', r'name="\1" value="X"', h)


def fetch(base, login, paths):
    c = Client(base)
    if login:
        c.login()
    out = {}
    try:
        for name, path in paths:
            st, h, b = c.get(path)
            out[name] = (st, norm(b), {k.lower(): v for k, v in h.items()})
    finally:
        if login:
            c.logout()
    return out


php, rupal, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
anon = [("reply-anon", "/comment/reply/node/1/comment"), ("node1-anon", "/node/1"),
        ("reply2-anon", "/comment/reply/node/1/comment/2")]
admin = [("reply-admin", "/comment/reply/node/1/comment"), ("node1-admin", "/node/1"),
         ("reply2-admin", "/comment/reply/node/1/comment/2"),
         ("admin-comments", "/admin/content/comment"), ("approval", "/admin/content/comment/approval")]
res = {}
for side, base in (("php", php), ("rupal", rupal)):
    res[side] = fetch(base, False, anon)
    res[side].update(fetch(base, True, admin))
for name, _ in anon + admin:
    p, r = res["php"][name], res["rupal"][name]
    d = [line for line in difflib.unified_diff(p[1].splitlines(), r[1].splitlines(), lineterm="", n=0)
         if line[:1] in "+-" and line[:3] not in ("+++", "---")]
    hx = {k: (p[2].get(k), r[2].get(k)) for k in HEADERS if p[2].get(k) != r[2].get(k)}
    print(name, "php", p[0], "rupal", r[0], "differing lines", len(d), "headers", hx,
          r[2].get("x-rupal-not-implemented", ""))
    open(os.path.join(out, name + ".diff"), "w").write("\n".join(d))
