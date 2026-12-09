"""Node form "Menu settings" journey (menu_ui `formNodeFormSubmit()`), PHP side.

JOURNEY_HOST=mui-scratch JOURNEY_DRUSH_URI=http://mui-scratch \
  python3 -I journey.py http://127.0.0.1:<web port> <out.json>

On a sites-subdir scratch site of `standard` (never the shared `db`):
1. add  - /node/add/page with "Provide a menu link" checked (title, description,
          parent `main:`, weight 3);
2. edit - the link title, weight -2 and parent "Home" (`main:standard.front_page`);
3. off  - "Provide a menu link" unchecked: the link is deleted;
4. on   - checked again with an empty link title (falls back to the node title);
5. node_delete - the node is deleted: its link is deleted (`entityPredelete()`).
After each step the raw rows of the node's links (`menu_link_content*`) and their
`menu_tree` rows. Rupal writes the same file from
`crates/rupal-cli/tests/node_menu_link.rs`, which compares its rows with this file
(committed as `crates/rupal-cli/tests/fixtures/node_menu_link/php.json`) after masking
IDs, UUIDs, mlids and timestamps (`RUPAL_MENU_UI_DUMP=<out.json>` writes Rupal's rows).
"""
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "block"))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402

TABLES = ["menu_link_content", "menu_link_content_data", "menu_link_content_revision",
          "menu_link_content_field_revision"]


def table(sql_table, where):
    cols = [r[0] for r in db.q("SHOW COLUMNS FROM %s" % sql_table)]
    out = []
    for r in db.q("SELECT * FROM %s WHERE %s" % (sql_table, where)):
        # drush sql:query prints NULL as "NULL" and a backslash doubled.
        out.append({k: (None if v == "NULL" else v.replace("\\\\", "\\")) for k, v in zip(cols, r)})
    return out


def rows(nid):
    uri = "'entity:node/%d', 'internal:/node/%d/latest'" % (nid, nid)
    ids = [r[0] for r in db.q("SELECT id FROM menu_link_content_data WHERE link__uri IN (%s) ORDER BY id" % uri)]
    out = {"links": {}, "menu_tree": []}
    for lid in ids:
        out["links"][lid] = {t: table(t, "id = %d" % int(lid)) for t in TABLES}
    out["menu_tree"] = table("menu_tree", "route_param_key = 'node=%d' ORDER BY mlid" % nid)
    # The parents of the tree rows by mlid (p1..p9 are compared as plugin IDs).
    used = {r["p%d" % i] for r in out["menu_tree"] for i in range(1, 10)}
    out["mlids"] = {r[0]: r[1] for r in db.q("SELECT mlid, id FROM menu_tree") if r[0] in used}
    return out


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    nid = None
    try:
        loc = submit(c, "/node/add/page", "node-page-form", {
            "title[0][value]": "MUI node",
            "menu[enabled]": "1",
            "menu[title]": "MUI link",
            "menu[description]": "MUI description",
            "menu[menu_parent]": "main:",
            "menu[weight]": "3",
        }, "Save")
        nid = int(re.search(r"/node/(\d+)", loc).group(1))
        print("node", nid)
        steps.append(["add", rows(nid)])
        submit(c, "/node/%d/edit" % nid, "node-page-edit-form", {
            "menu[title]": "MUI link edited",
            "menu[weight]": "-2",
            "menu[menu_parent]": "main:standard.front_page",
        }, "Save")
        steps.append(["edit", rows(nid)])
        submit(c, "/node/%d/edit" % nid, "node-page-edit-form", {"menu[enabled]": None}, "Save")
        steps.append(["off", rows(nid)])
        submit(c, "/node/%d/edit" % nid, "node-page-edit-form", {
            "menu[enabled]": "1",
            "menu[title]": "",
            "menu[description]": "",
            "menu[menu_parent]": "main:",
            "menu[weight]": "0",
        }, "Save")
        steps.append(["on", rows(nid)])
        submit(c, "/node/%d/delete" % nid, "node-page-delete-form", {}, "Delete")
        steps.append(["node_delete", rows(nid)])
    finally:
        print("logout", c.logout())
        json.dump({"nid": nid, "steps": steps}, open(out, "w"), indent=1, sort_keys=True)


main()
