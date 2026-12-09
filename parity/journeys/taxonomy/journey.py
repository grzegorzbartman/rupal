"""Taxonomy term journey: term forms on one site, rows after each step.

python3 -I journey.py <base url> <label> <out dir>

Steps (tags vocabulary, logged in as admin through the login form):
  1 create  "cmt2-tax-<label>-parent" with the alias /cmt2-tax-<label>-parent,
            then "cmt2-tax-<label>-child" with the parent selected
  2 edit    the child: new name, "Create new revision", a log message, a new alias
  3 delete  the parent (Term::postDelete() deletes the child too)
After each step the rows of the journey's terms (data, field data, revisions, parents,
path aliases) and the journey's `taxonomy` log rows (`watchdog`: "Created new term %term.",
"Updated term %term.", "The @entity-type %label has been deleted.") are written to
<out>/<step>.json (IDs kept; compare.py masks them).
Clean-up: step 3 deletes everything the journey made; `rows` of step 3 must be empty except
`watchdog`. The script deletes its `taxonomy` log rows (by label) in `finally`.
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import submit  # noqa: E402

TABLES = [
    ("taxonomy_term_data", "tid", "revision_id"),
    ("taxonomy_term_field_data", "tid", "tid"),
    ("taxonomy_term_revision", "tid", "revision_id"),
    ("taxonomy_term_field_revision", "tid", "revision_id"),
    ("taxonomy_term__parent", "entity_id", "entity_id, delta"),
    ("taxonomy_term_revision__parent", "entity_id", "revision_id, delta"),
]


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush sql:query "%s"' % sql.replace('"', '\\"')
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


def rows(label):
    tids = [r[0] for r in q(
        "SELECT DISTINCT tid FROM taxonomy_term_field_revision WHERE name LIKE 'cmt2-tax-%s-%%' ORDER BY tid" % label)]
    result = {"tids": tids}
    for t, key, order in TABLES:
        c = cols(t)
        rs = q("SELECT * FROM %s WHERE %s IN (%s) ORDER BY %s" % (t, key, ",".join(tids), order)) if tids else []
        result[t] = [dict(zip(c, r)) for r in rs]
    for t in ("path_alias", "path_alias_revision"):
        c = cols(t)
        rs = q("SELECT * FROM %s WHERE alias LIKE '/cmt2-tax-%s-%%' ORDER BY revision_id" % (t, label))
        result[t] = [dict(zip(c, r)) for r in rs]
    c = ["wid", "uid", "type", "message", "variables", "severity", "link", "location", "referer",
         "hostname", "timestamp"]
    rs = q("SELECT wid, uid, type, message, HEX(variables), severity, link, location, referer, hostname, "
           "timestamp FROM watchdog WHERE %s ORDER BY wid" % log_where(label))
    result["watchdog"] = [dict(zip(c, r[:4] + [bytes.fromhex(r[4]).decode("utf-8", "replace")] + r[5:]))
                          for r in rs]
    return result


def log_where(label):
    return "type = 'taxonomy' AND variables LIKE '%%cmt2-tax-%s-%%'" % label


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    c = Client(base)
    c.login()
    try:
        name = "cmt2-tax-%s-parent" % label
        submit(c, "/admin/structure/taxonomy/manage/tags/add", "taxonomy-term-tags-form",
               {"name[0][value]": name, "path[0][alias]": "/" + name}, "Save")
        parent = q("SELECT tid FROM taxonomy_term_field_data WHERE name = '%s'" % name)[0][0]
        child = "cmt2-tax-%s-child" % label
        submit(c, "/admin/structure/taxonomy/manage/tags/add", "taxonomy-term-tags-form",
               {"name[0][value]": child, "path[0][alias]": "/" + child, "parent[]": parent,
                "description[0][value]": "<p>child of %s</p>" % label}, "Save")
        tid = q("SELECT tid FROM taxonomy_term_field_data WHERE name = '%s'" % child)[0][0]
        json.dump(rows(label), open(os.path.join(out, "1-create.json"), "w"), indent=1)
        submit(c, "/taxonomy/term/%s/edit" % tid, "taxonomy-term-tags-form",
               {"name[0][value]": child + "-edited", "revision": "1",
                "revision_log_message[0][value]": "second log",
                "path[0][alias]": "/%s-edited" % child}, "Save")
        json.dump(rows(label), open(os.path.join(out, "2-edit.json"), "w"), indent=1)
        submit(c, "/taxonomy/term/%s/delete" % parent, "taxonomy-term-tags-delete-form", {}, "Delete")
        json.dump(rows(label), open(os.path.join(out, "3-delete.json"), "w"), indent=1)
    finally:
        print("logout", c.logout())
        q("DELETE FROM watchdog WHERE %s" % log_where(label))


main()
