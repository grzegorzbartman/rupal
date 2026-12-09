"""Comment host journey on the comment scratch site.

JOURNEY_HOST=cmt4-scratch python3 -I host_journey.py <base url> <label> <out dir>

The life of a commented node through the node forms:
  1-create   admin creates an article through /node/add/article (the `comment_default`
             widget: "Comment settings", Open) -> `node__comment` and
             `node_revision__comment` rows, and the `comment_entity_statistics` row of
             `CommentStatistics::create()` (comment `hook_entity_insert()`)
  2-comment  admin posts a comment on it (statistics updated)
  3-hidden   admin sets the comments to Hidden through the node edit form
  4-delete   admin deletes the node: its comments and statistics go with it (comment
             `hook_entity_predelete()`)
After each step the rows of that node (its ID replaced by NID) are written to
<out>/<step>.json. Compare two runs with compare.py (cid/revision IDs by order,
timestamps masked).
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import submit  # noqa: E402

URI = "http://" + os.environ.get("JOURNEY_HOST", "cmt4-scratch")


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush --uri=%s sql:query "%s"' % (URI, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


def rows(nid):
    result = {}
    for t, cond, order in (
        ("node__comment", "entity_id = %s" % nid, "delta"),
        ("node_revision__comment", "entity_id = %s" % nid, "revision_id"),
        ("comment_entity_statistics", "entity_id = %s AND entity_type = 'node'" % nid, "field_name"),
        ("comment_field_data", "entity_id = %s AND entity_type = 'node'" % nid, "cid"),
    ):
        c = cols(t)
        found = []
        for r in q("SELECT * FROM %s WHERE %s ORDER BY %s" % (t, cond, order)):
            row = dict(zip(c, r))
            if row.get("entity_id") == nid:
                row["entity_id"] = "NID"
            found.append(row)
        result[t] = found
    return result


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    title = "cmt4-host-%s" % label
    c = Client(base)
    c.login()
    nid = None
    try:
        submit(c, "/node/add/article", "node-article-form", {"title[0][value]": title}, "Save")
        nid = q("SELECT nid FROM node_field_data WHERE title = '%s'" % title)[0][0]

        def dump(step):
            json.dump(rows(nid), open(os.path.join(out, step + ".json"), "w"), indent=1)

        dump("1-create")
        submit(c, "/comment/reply/node/%s/comment" % nid, "comment-form",
               {"subject[0][value]": "cmt4-%s-on-host" % label,
                "comment_body[0][value]": "<p>On the new host %s</p>" % label}, "Save")
        dump("2-comment")
        submit(c, "/node/%s/edit" % nid, "node-article-edit-form", {"comment[0][status]": "0"}, "Save")
        dump("3-hidden")
        submit(c, "/node/%s/delete" % nid, "node-article-delete-form", {}, "Delete")
        dump("4-delete")
    finally:
        print("logout", c.logout())


main()
