"""Content block journey, same steps on PHP and Rupal.

JOURNEY_HOST=bc-scratch JOURNEY_DRUSH_URI=http://bc-scratch \
  python3 -I journey.py <base url> <out.json>

On a sites-subdir scratch site of the `standard` profile (the `basic` block type exists): from the block library's "Add content block"
action (`/block/add?theme=default_admin&region=content`, one block type: a
redirect to `/block/add/basic` with the query) create "BC Journey" with a
body (with `theme` in the query the submit button is "Save and configure"
and the save redirects to the block placement form of `block_content:<uuid>`
with the `region`); place it in
`content`; check the front page as anonymous; edit the block (new info and
body); delete it (the placed block is deleted with it).

After each step: the rows of the six block_content tables (all columns;
`uuid` and the time columns masked), the placed block's config row (without
`uuid`), the redirect target, and whether the front page shows the block.
Compare two results with ../block/compare.py or `diff`.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "block"))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402

THEME = "default_admin"
TABLES = [
    ("block_content", "id"),
    ("block_content_field_data", "id"),
    ("block_content_revision", "revision_id"),
    ("block_content_field_revision", "revision_id"),
    ("block_content__body", "entity_id"),
    ("block_content_revision__body", "revision_id"),
]
MASK = {"uuid", "changed", "revision_created"}


def rows():
    out = {}
    for table, key in TABLES:
        cols = [r[0] for r in db.q("SHOW COLUMNS FROM %s" % table)]
        data = db.q("SELECT * FROM %s ORDER BY %s" % (table, key))
        out[table] = [
            {c: ("MASK" if c in MASK else v) for c, v in zip(cols, r)} for r in data
        ]
    return out


def front(base, step=""):
    c = Client(base)
    st, h, page = c.get("/")
    # BC_FRONT_DIR: keep the anonymous front page of each step (full-page parity).
    if os.environ.get("BC_FRONT_DIR"):
        open(os.path.join(os.environ["BC_FRONT_DIR"], "front-%s.html" % step), "w").write(page)
    return {"status": st, "shows": "BC Journey" in page, "body": "Hello block" in page or "Edited body" in page}


def placed():
    cfg = db.config("block.block.")
    out = {}
    for name, data in cfg.items():
        if str(data.get("plugin", "")).startswith("block_content:"):
            data.pop("uuid", None)
            data["plugin"] = "block_content:UUID"
            data.get("settings", {})["id"] = "block_content:UUID"
            data.get("dependencies", {}).get("content", []).clear()
            out[name] = data
    return out


def state(base, step, loc=""):
    loc = re.sub(r"block_content(%3A|:)[0-9a-f-]{36}", "block_content:UUID", loc)
    loc = re.sub(r"^https?://[^/]+", "", loc)
    return {"step": step, "location": loc, "rows": rows(), "placed": placed(), "front": front(base, step)}


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    st, h, _ = c.get("/block/add?theme=%s&region=content" % THEME)
    location = {k.lower(): v for k, v in h.items()}.get("location", "")
    add = re.sub(r"^https?://[^/]+", "", location)
    steps.append({"step": "add page", "status": st, "location": add})
    loc = submit(c, add, "block-content-basic-form", {
        "info[0][value]": "BC Journey",
        "body[0][value]": "<p>Hello block</p>",
        "body[0][format]": "basic_html",
    }, "Save and configure")
    steps.append(state(base, "create", loc))
    place = re.sub(r"^https?://[^/]+", "", loc)
    loc = submit(c, place, "block-form", {}, "Save block")
    steps.append(state(base, "place", loc))
    # The ID of the new block (the content block list is a view; read the row).
    bid = db.q("SELECT MAX(id) FROM block_content")[0][0]
    loc = submit(c, "/admin/content/block/%s" % bid, "block-content-basic-edit-form", {
        "info[0][value]": "BC Journey edited",
        "body[0][value]": "<p>Edited body</p>",
    }, "Save")
    steps.append(state(base, "edit", loc))
    loc = submit(c, "/admin/content/block/%s/delete" % bid, "block-content-basic-delete-form", {}, "Delete")
    steps.append(state(base, "delete", loc))
    c.logout()
    json.dump(steps, open(out, "w"), indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
