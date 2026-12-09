"""Views bulk form journey: two temporary
articles, then each node action of /admin/content's bulk form, then the
delete action with its confirm form (entity.node.delete_multiple_form).

python3 -I journey.py <base url> <label> <out dir>

After each step the rows of both nodes are written to
<out>/<label>-<step>-<n>.json (../node/rows.py) and the page after the
redirect to <out>/<label>-<step>.html. Compare PHP and Rupal with
../node/compare.py. Cleanup: README.md.
"""
import html
import os
import re
import subprocess
import sys
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client, main_canvas  # noqa: E402

ACTIONS = [
    ("unpublish", "node_unpublish_action"),
    ("publish", "node_publish_action"),
    ("sticky", "node_make_sticky_action"),
    ("unsticky", "node_make_unsticky_action"),
    ("promote", "node_promote_action"),
    ("demote", "node_unpromote_action"),
    ("save", "node_save_action"),
]


def hidden(page, form_id):
    m = re.search(r'<form[^>]*id="%s"[^>]*>(.*?)</form>' % re.escape(form_id), page, re.S)
    if not m:
        raise RuntimeError("form %s not found" % form_id)
    out = []
    for name in ("form_build_id", "form_token", "form_id"):
        mm = re.search(r'name="%s" value="([^"]*)"' % name, m.group(1))
        if mm:
            out.append((name, html.unescape(mm.group(1))))
    return out, m.group(1)


def messages(page):
    m = re.findall(r'messages__content">(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", x)).strip() for x in m]


def follow(c, loc):
    path = urllib.parse.urlsplit(loc)
    st, h, page = c.get(path.path + ("?" + path.query if path.query else ""))
    return st, page


def create(c, title):
    st, h, page = c.get("/node/add/article")
    fields, _ = hidden(page, "node-article-form")
    data = fields + [("title[0][value]", title), ("status[value]", "1"), ("op", "Save")]
    st, h, _ = c.post("/node/add/article", data)
    loc = h.get("Location") or h.get("location") or ""
    m = re.search(r"/node/(\d+)", loc)
    if not m:
        raise RuntimeError("create %s: %s %s" % (title, st, loc))
    return m.group(1)


def rows(nid, path):
    subprocess.run([sys.executable, "-I", os.path.join(HERE, "..", "node", "rows.py"), nid, path],
                   check=True, capture_output=True)


def bulk(c, listing, action, nids):
    st, h, page = c.get(listing)
    fields, form = hidden(page, "views-form-content-page-1")
    boxes = re.findall(r'name="(node_bulk_form\[\d+\])" value="([^"]*)"', form)
    if len(boxes) != len(nids):
        raise RuntimeError("expected %d rows, got %d" % (len(nids), len(boxes)))
    data = fields + [(n, html.unescape(v)) for n, v in boxes] + [("action", action),
                                                                ("op", "Apply to selected items")]
    st, h, body = c.post(listing, data)
    loc = h.get("Location") or h.get("location") or ""
    if st not in (302, 303):
        raise RuntimeError("bulk %s: %s %s" % (action, st, messages(body)))
    return loc


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    c = Client(base)
    c.login()
    try:
        listing = "/admin/content?title=" + urllib.parse.quote(label)
        if "--delete-only" in sys.argv:
            nids = open(os.path.join(out, label + "-nids.txt")).read().split()
            steps = []
        else:
            nids = [create(c, "%s node %d" % (label, i)) for i in (1, 2)]
            open(os.path.join(out, label + "-nids.txt"), "w").write(" ".join(nids))
            steps = ACTIONS
            for i, nid in enumerate(nids):
                rows(nid, os.path.join(out, "%s-create-%d.json" % (label, i)))
        print("nids", nids)
        for step, action in steps:
            loc = bulk(c, listing, action, nids)
            st, page = follow(c, loc)
            open(os.path.join(out, "%s-%s.html" % (label, step)), "w").write(main_canvas(page))
            print(step, "->", urllib.parse.urlsplit(loc).path, st, messages(page))
            for i, nid in enumerate(nids):
                rows(nid, os.path.join(out, "%s-%s-%d.json" % (label, step, i)))
        # Delete: the action stores the selection, the confirm form deletes.
        loc = bulk(c, listing, "node_delete_action", nids)
        u = urllib.parse.urlsplit(loc)
        confirm = u.path + "?" + u.query
        st, h, page = c.get(confirm)
        open(os.path.join(out, "%s-confirm.html" % label), "w").write(main_canvas(page))
        print("delete ->", confirm, st)
        fields, _ = hidden(page, "node-delete-multiple-confirm-form")
        st, h, body = c.post(confirm, fields + [("confirm", "1"), ("op", "Delete")])
        loc = h.get("Location") or h.get("location") or ""
        st2, page = follow(c, loc)
        open(os.path.join(out, "%s-deleted.html" % label), "w").write(main_canvas(page))
        print("confirm POST", st, urllib.parse.urlsplit(loc).path, messages(page))
        for i, nid in enumerate(nids):
            rows(nid, os.path.join(out, "%s-deleted-%d.json" % (label, i)))
    finally:
        print("logout", c.logout())


main()
