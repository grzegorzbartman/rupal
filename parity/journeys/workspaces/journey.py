"""Workspaces journey on the scratch site.

JOURNEY_HOST=ws-scratch python3 -I journey.py <base url> <label> <out dir>

PHP and Rupal serve the same scratch database one after the other
(`scratch.sh up`). Steps, as admin:
  1-node        node add form in Live: a published article
  2-add         workspace add form, "Save" (no switch)
  3-activate    the activate form of the workspace (the session's workspace)
  4-edit        node edit form in the workspace: a new title (a pending revision
                tracked by the workspace)
  5-views       the node page in the workspace and in Live (a second session):
                the workspace title and the live title
  6-publish     the publish form ("Publish 1 item to Live")
  7-live        the switch-to-live form; the node page in Live
After each step the rows of the node, of the workspace and of its associations
and the journey's `watchdog` rows (types `content`, `workspaces`) are written
to <out>/<step>.json; each page to <out>/<step>*.html. At the end the node is
deleted through its delete form (in Live) and the workspace with Drush.
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import fields_of  # noqa: E402

URI = "http://" + os.environ.get("JOURNEY_HOST", "ws-scratch")


def drush(args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=%s %s" % (URI, args)
    return subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True).stdout


def q(sql):
    out = drush('sql:query "%s"' % sql.replace('"', '\\"'))
    return [line.split("\t") for line in out.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


def rows(nid, ws, wid):
    result = {}
    for t, cond, order in (
        ("node", "nid = %s" % nid, "nid"),
        ("node_revision", "nid = %s" % nid, "vid"),
        ("node_field_data", "nid = %s" % nid, "nid"),
        ("node_field_revision", "nid = %s" % nid, "vid"),
        ("workspace", "id = '%s'" % ws, "id"),
        ("workspace_revision", "id = '%s'" % ws, "revision_id"),
        ("workspace_association", "workspace = '%s'" % ws, "target_entity_revision_id"),
        ("workspace_association_revision", "workspace = '%s'" % ws, "target_entity_revision_id"),
        ("watchdog", "wid > %s AND type IN ('content', 'workspaces')" % wid, "wid"),
    ):
        c = cols(t)
        result[t] = [dict(zip(c, r)) for r in q("SELECT * FROM %s WHERE %s ORDER BY %s" % (t, cond, order))]
    return result


def submit(c, path, form_id, overrides, op, out, step):
    st, h, page = c.get(path)
    open(os.path.join(out, step + "-form.html"), "w").write(page)
    if st != 200:
        raise RuntimeError("GET %s: %s %s" % (path, st, h.get("X-Rupal-Not-Implemented-Reason", "")))
    fields = fields_of(page, form_id)
    names = [f[0] for f in fields]
    for k, v in overrides.items():
        if k in names:
            fields[names.index(k)][1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, body = c.post(path, [tuple(f) for f in fields])
    loc = h.get("Location") or h.get("location") or ""
    print(step, path, "POST", st, loc)
    if st not in (302, 303):
        open(os.path.join(out, step + "-error.html"), "w").write(body)
        raise RuntimeError("submit failed")
    st, h, page = c.get(re.sub(r"^https?://[^/]+", "", loc))
    print(step, "GET", loc, st, h.get("X-Rupal-Not-Implemented-Reason", ""))
    open(os.path.join(out, step + ".html"), "w").write(page)
    return loc


def title_of(page):
    m = re.search(r"<h1[^>]*>(.*?)</h1>", page, re.S)
    return re.sub(r"<[^>]+>", "", m.group(1)).strip() if m else None


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    wid = q("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0]
    title = "wsj-%s" % label
    ws = "wsj_%s" % label.replace("-", "_")
    c = Client(base)
    c.login()
    live = Client(base)
    live.login()
    nid = None
    created = False
    try:
        submit(c, "/node/add/article", "node-article-form", {"title[0][value]": title}, "Save", out, "1-node")
        nid = q("SELECT nid FROM node_field_data WHERE title = '%s' ORDER BY nid DESC" % title)[0][0]

        def dump(step):
            json.dump(rows(nid, ws, wid), open(os.path.join(out, step + ".json"), "w"), indent=1)

        dump("1-node")
        submit(c, "/admin/config/workflow/workspaces/add", "workspace-add-form",
               {"label": "WSJ " + label, "id": ws}, "Save", out, "2-add")
        created = True
        dump("2-add")
        manage = "/admin/config/workflow/workspaces/manage/" + ws
        submit(c, manage + "/activate", "workspace-activate-form", {}, "Confirm", out, "3-activate")
        dump("3-activate")
        submit(c, "/node/%s/edit" % nid, "node-article-edit-form", {"title[0][value]": title + " in ws"}, "Save", out, "4-edit")
        dump("4-edit")
        st, h, page = c.get("/node/%s" % nid)
        open(os.path.join(out, "5-views-workspace.html"), "w").write(page)
        ws_title = title_of(page)
        st2, h2, page = live.get("/node/%s" % nid)
        open(os.path.join(out, "5-views-live.html"), "w").write(page)
        live_title = title_of(page)
        print("5-views", st, ws_title, "|", st2, live_title)
        json.dump({"workspace": [st, ws_title], "live": [st2, live_title]}, open(os.path.join(out, "5-views.titles"), "w"))
        if ws_title != title + " in ws" or live_title != title:
            raise RuntimeError("5-views: workspace %r, live %r" % (ws_title, live_title))
        submit(c, manage + "/publish", "workspace-publish-form", {}, "Publish 1 item to Live", out, "6-publish")
        dump("6-publish")
        st, h, page = live.get("/node/%s" % nid)
        open(os.path.join(out, "6-publish-live.html"), "w").write(page)
        print("6-publish live title", st, title_of(page))
        submit(c, "/admin/config/workflow/workspaces/switch-to-live", "switch-to-live-form", {}, "Confirm", out, "7-live")
        dump("7-live")
    finally:
        if nid:
            st, h, page = live.get("/node/%s/delete" % nid)
            f = live.form_fields(page, "node-article-delete-form")
            f["op"] = "Delete"
            st, h, _ = live.post("/node/%s/delete" % nid, f)
            print("delete node", st)
        if created:
            print(drush("entity:delete workspace %s" % ws).strip())
        c.logout()
        live.logout()


main()
