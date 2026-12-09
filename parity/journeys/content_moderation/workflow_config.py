"""Workflow admin forms: the saved config of PHP and Rupal.

JOURNEY_HOST=cm2-scratch python3 -I workflow_config.py <php base url> <rupal base url> <out dir>

PHP and Rupal serve the same scratch database (`scratch.sh up`). The script keeps the
`workflows.workflow.editorial` config row, runs the steps as admin on PHP, writes the config
rows after each step, puts the row back (and deletes `workflows.workflow.second`), empties the
cache bins (never `cachetags`), then does the same on Rupal and compares:
  1-add-state         add state `review` (label Review, not published)
  2-edit-state        label "In review", default revision on
  3-add-transition    add transition `to_review` from Draft to In review
  4-edit-transition   label "Send to review", from Draft and Published
  5-delete-transition delete `to_review`
  6-delete-state      delete `review`
  7-add-workflow      add workflow `second` (content moderation); its UUID is masked
  8-delete-workflow   delete `second`
The redirect of each submit is compared too.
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
from forms import submit  # noqa: E402

URI = "http://" + os.environ.get("JOURNEY_HOST", "cm2-scratch")
W = "/admin/config/workflow/workflows"
E = W + "/manage/editorial"
NAMES = ("workflows.workflow.editorial", "workflows.workflow.second")


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush --uri=%s sql:query "%s"' % (URI, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def rows():
    got = {r[0]: bytes.fromhex(r[1]).decode() for r in q(
        "SELECT name, HEX(data) FROM config WHERE collection = '' AND name IN ('%s')" % "','".join(NAMES))}
    return {n: re.sub(r's:4:"uuid";s:36:"[^"]*"', 's:4:"uuid";s:36:"[uuid]"', got[n]) if n in got else None
            for n in NAMES}


def empty_caches():
    for (t,) in q("SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
                  "AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"):
        q("DELETE FROM %s" % t)


STEPS = [
    ("1-add-state", E + "/add_state", "workflow-state-add-form", {"label": "Review", "id": "review"}, "Save", ()),
    ("2-edit-state", E + "/state/review", "workflow-state-edit-form",
     {"label": "In review", "type_settings[default_revision]": "1"}, "Save", ()),
    ("3-add-transition", E + "/add_transition", "workflow-transition-add-form",
     {"label": "To review", "id": "to_review", "from[draft]": "draft", "to": "review"}, "Save", ()),
    ("4-edit-transition", E + "/transition/to_review", "workflow-transition-edit-form",
     {"label": "Send to review", "from[published]": "published"}, "Save", ()),
    ("5-delete-transition", E + "/transition/to_review/delete", "workflow-transition-delete-form", {}, "Delete", ()),
    ("6-delete-state", E + "/state/review/delete", "workflow-state-delete-form", {}, "Delete", ()),
    ("7-add-workflow", W + "/add", "workflow-add-form",
     {"label": "Second", "id": "second", "workflow_type": "content_moderation"}, "Save", ()),
    ("8-delete-workflow", W + "/manage/second/delete", "workflow-delete-form", {}, "Delete", ()),
]


def run(base):
    c = Client(base)
    c.login()
    out = {}
    try:
        for name, path, form_id, values, op, drop in STEPS:
            loc = submit(c, path, form_id, values, op, drop)
            out[name] = {"location": re.sub(r"^https?://[^/]+", "", loc), "config": rows()}
    finally:
        c.logout()
    return out


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    (orig,) = q("SELECT HEX(data) FROM config WHERE collection = '' AND name = 'workflows.workflow.editorial'")[0]

    def restore():
        q("UPDATE config SET data = UNHEX('%s') WHERE collection = '' AND name = 'workflows.workflow.editorial'" % orig)
        q("DELETE FROM config WHERE collection = '' AND name = 'workflows.workflow.second'")
        empty_caches()

    result = {}
    for side, base in (("php", php), ("rupal", rupal)):
        try:
            result[side] = run(base)
        finally:
            restore()
        with open(os.path.join(out, side + ".json"), "w") as f:
            json.dump(result[side], f, indent=1, sort_keys=True)
    equal = 0
    for name, *_ in STEPS:
        a, b = result["php"][name], result["rupal"][name]
        same = a == b
        equal += same
        print(name, "equal" if same else "DIFFER")
        if not same:
            for key in ("location",):
                if a[key] != b[key]:
                    print("  location:", a[key], "|", b[key])
            for n in NAMES:
                if a["config"][n] != b["config"][n]:
                    print("  %s:\n    php:   %s\n    rupal: %s" % (n, a["config"][n], b["config"][n]))
    print("%d/%d steps equal (config rows and redirects)" % (equal, len(STEPS)))
    sys.exit(0 if equal == len(STEPS) else 1)


if __name__ == "__main__":
    main()
