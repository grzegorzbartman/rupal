"""Content moderation journey on the scratch site.

JOURNEY_HOST=cm2-scratch python3 -I journey.py <base url> <label> <out dir>

PHP and Rupal serve the same scratch database one after the other
(`scratch.sh up`; article moderated by `editorial`). Steps, as admin:
  1-draft          node add form, "Save as" Draft (a new unpublished node)
  2-publish        edit form, "Change to" Published (default revision, published)
  3-new-draft      edit form, new title, "Change to" Draft: a pending revision; the
                   form redirects to the latest version page
  4-publish-latest the moderation control form of /node/<nid>/latest: Published
  5-archive        edit form, "Change to" Archived (default revision, unpublished)
After each step the rows of the node and of its `content_moderation_state` entity
are written to <out>/<step>.json, with the `watchdog` rows of type `content`
written by the journey. Each response is written to <out>/<step>.html. The node is
deleted at the end through the delete form (its rows and its moderation state go).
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

URI = "http://" + os.environ.get("JOURNEY_HOST", "cm2-scratch")


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush --uri=%s sql:query "%s"' % (URI, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


def rows(nid, wid):
    result = {}
    cms = "(SELECT id FROM content_moderation_state_field_data WHERE content_entity_type_id = 'node' AND content_entity_id = %s)" % nid
    for t, cond, order in (
        ("node", "nid = %s" % nid, "nid"),
        ("node_revision", "nid = %s" % nid, "vid"),
        ("node_field_data", "nid = %s" % nid, "nid"),
        ("node_field_revision", "nid = %s" % nid, "vid"),
        ("content_moderation_state", "id IN %s" % cms, "id"),
        ("content_moderation_state_revision", "id IN %s" % cms, "revision_id"),
        ("content_moderation_state_field_data", "id IN %s" % cms, "id"),
        ("content_moderation_state_field_revision", "id IN %s" % cms, "revision_id"),
        ("watchdog", "wid > %s AND type = 'content'" % wid, "wid"),
    ):
        c = cols(t)
        result[t] = [dict(zip(c, r)) for r in q("SELECT * FROM %s WHERE %s ORDER BY %s" % (t, cond, order))]
    return result


def submit(c, path, form_id, overrides, op, out, step):
    st, h, page = c.get(path)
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
    path_of = re.sub(r"^https?://[^/]+", "", loc)
    st, h, page = c.get(path_of)
    open(os.path.join(out, step + ".html"), "w").write(page)
    return loc


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    wid = q("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0]
    title = "cmj-%s" % label
    c = Client(base)
    c.login()
    nid = None
    try:
        submit(c, "/node/add/article", "node-article-form",
               {"title[0][value]": title, "moderation_state[0][state]": "draft"}, "Save", out, "1-draft")
        nid = q("SELECT nid FROM node_field_data WHERE title = '%s' ORDER BY nid DESC" % title)[0][0]

        def dump(step):
            json.dump(rows(nid, wid), open(os.path.join(out, step + ".json"), "w"), indent=1)

        dump("1-draft")
        edit = "/node/%s/edit" % nid
        submit(c, edit, "node-article-edit-form", {"moderation_state[0][state]": "published"}, "Save", out, "2-publish")
        dump("2-publish")
        loc = submit(c, edit, "node-article-edit-form",
                     {"title[0][value]": title + " v2", "moderation_state[0][state]": "draft"}, "Save", out, "3-new-draft")
        if not loc.endswith("/node/%s/latest" % nid):
            raise RuntimeError("3-new-draft: expected the latest version page, got %s" % loc)
        dump("3-new-draft")
        if os.environ.get("JOURNEY_KEEP"):
            print("kept node", nid)
            nid = None
            return
        submit(c, "/node/%s/latest" % nid, "content-moderation-entity-moderation-form",
               {"new_state": "published"}, "Apply", out, "4-publish-latest")
        dump("4-publish-latest")
        submit(c, edit, "node-article-edit-form", {"moderation_state[0][state]": "archived"}, "Save", out, "5-archive")
        dump("5-archive")
    finally:
        if nid:
            st, h, page = c.get("/node/%s/delete" % nid)
            f = c.form_fields(page, "node-article-delete-form")
            f["op"] = "Delete"
            st, h, _ = c.post("/node/%s/delete" % nid, f)
            print("delete", st)
            left = q("SELECT COUNT(*) FROM content_moderation_state_field_revision WHERE content_entity_id = %s" % nid)
            print("moderation state revisions left:", left[0][0])
        c.logout()


main()
