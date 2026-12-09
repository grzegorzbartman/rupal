"""Rows of one node on the reference DB as JSON: python3 -I nform-rows.py <nid> <out.json>"""
import json
import os
import subprocess
import sys

# A sites-subdir scratch site: drush --uri, as in ../block/db.py.
URI = os.environ.get("JOURNEY_DRUSH_URI", "")
DRUSH = "ddev drush" + (" --uri=" + URI if URI else "")

nid = int(sys.argv[1])
TABLES = [
    ("node", "nid"), ("node_revision", "nid"), ("node_field_data", "nid"),
    ("node_field_revision", "nid"), ("node__body", "entity_id"),
    ("node_revision__body", "entity_id"), ("node__field_tags", "entity_id"),
    ("node_revision__field_tags", "entity_id"), ("taxonomy_index", "nid"),
    ("node_access", "nid"),
]


def q(sql):
    cmd = 'cd ~/rupal-ref && %s sql:query "%s"' % (DRUSH, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


result = {}
# A scratch site's article may have no body or tags field: skip absent tables.
EXISTING = {r[0] for r in q("SHOW TABLES")}
for t, key in TABLES:
    if t not in EXISTING:
        continue
    c = cols(t)
    order = ", ".join(x for x in ("vid", "revision_id", "delta") if x in c) or key
    rows = q("SELECT * FROM %s WHERE %s = %d ORDER BY %s" % (t, key, nid, order))
    result[t] = [dict(zip(c, r)) for r in rows]
for t, key in (("path_alias", "path"), ("path_alias_revision", "path")):
    c = cols(t)
    rows = q("SELECT * FROM %s WHERE %s = '/node/%d' ORDER BY revision_id" % (t, key, nid))
    result[t] = [dict(zip(c, r)) for r in rows]
tids = [r[0] for r in q("SELECT tid FROM taxonomy_term_field_data WHERE name LIKE 'nform-tag-%%%s' " % (sys.argv[3] if len(sys.argv) > 3 else ""))]
for t, key in (("taxonomy_term_data", "tid"), ("taxonomy_term_revision", "tid"), ("taxonomy_term_field_data", "tid"),
               ("taxonomy_term_field_revision", "tid"), ("taxonomy_term__parent", "entity_id"),
               ("taxonomy_term_revision__parent", "entity_id")):
    c = cols(t)
    rows = q("SELECT * FROM %s WHERE %s IN (%s)" % (t, key, ",".join(tids) or "0")) if tids else []
    result[t] = [dict(zip(c, r)) for r in rows]
json.dump(result, open(sys.argv[2], "w"), indent=1)
print({t: len(v) for t, v in result.items()})
