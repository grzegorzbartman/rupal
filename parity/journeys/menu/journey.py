"""Menu journey (Phase 5 exit criterion "menus"), same steps on PHP and Rupal.

python3 -I journey.py <base url> <out.json>

Adds the link "RJourney" (/node/1) to the `main` menu through
/admin/structure/menu/manage/main/add, reorders and disables it with the
menu edit form (MenuForm save: weight 7, enabled off), edits its title and
weight, deletes it; then adds the menu "RJourney menu" (rjourney-menu)
through /admin/structure/menu/add and deletes it again. After each link
step: its menu_link_content* rows and its menu_tree row (modulo IDs, UUID,
mlid and timestamps), a digest of the whole menu_tree (rows by plugin ID
without mlid/p columns) and the cache tags whose invalidation counter grew;
after each menu step the menu's config row (without uuid) and the tags.
The `<main>` of the menu delete page is written to <out.json>.delete.main.html.
Compare with ../block/compare.py.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "block"))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402
from nform_client import main_canvas, normalize  # noqa: E402

TITLE = "RJourney"
MENU_ID = "rjourney-menu"
MENU_LABEL = "RJourney menu"
MASK = {"id", "revision_id", "uuid", "revision_created", "mlid", "p1", "p2", "revision_user", "changed"}
TABLES = ["menu_link_content", "menu_link_content_data", "menu_link_content_revision",
          "menu_link_content_field_revision"]


def rows(lid):
    out = {}
    for t in TABLES:
        cols = [r[0] for r in db.q("SHOW COLUMNS FROM %s" % t)]
        data = db.q("SELECT * FROM %s WHERE id = %d" % (t, int(lid)))
        out[t] = [{k: ("*" if k in MASK else v) for k, v in zip(cols, r)} for r in data]
    return out


def tree():
    cols = [r[0] for r in db.q("SHOW COLUMNS FROM menu_tree")]
    data = [dict(zip(cols, r)) for r in db.q("SELECT * FROM menu_tree ORDER BY id")]
    by_mlid = {r["mlid"]: r["id"] for r in data}
    out = {}
    for r in data:
        rid = re.sub(r"menu_link_content:[0-9a-f-]{36}", "menu_link_content:UUID", r["id"])
        r = dict(r)
        for i in range(1, 10):
            m = r.pop("p%d" % i)
            r["p%d" % i] = by_mlid.get(m, m)
            if isinstance(r["p%d" % i], str):
                r["p%d" % i] = re.sub(r"menu_link_content:[0-9a-f-]{36}", "menu_link_content:UUID", r["p%d" % i])
        r.pop("mlid")
        r["id"] = rid
        r["metadata"] = re.sub(r'"entity_id";s:\d+:"\d+"', '"entity_id";ID', r["metadata"])
        out[rid] = r
    return out


def state(lid, before):
    tags = db.cachetags()
    grown = sorted(re.sub(r"menu_link_content:\d+", "menu_link_content:ID", t)
                   for t, n in tags.items() if n > before.get(t, 0))
    t = tree()
    return {"rows": rows(lid) if lid else None, "link_tree_row": t.get("menu_link_content:UUID"),
            "tree_size": len(t), "tags": grown}, tags, t


def menu_state(before):
    tags = db.cachetags()
    grown = sorted(t for t, n in tags.items() if n > before.get(t, 0))
    cfg = db.config("system.menu." + MENU_ID).get("system.menu." + MENU_ID)
    if cfg:
        cfg.pop("uuid", None)
    return {"config": cfg, "tags": grown}, tags


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    tags = db.cachetags()
    lid = None
    trees = {}
    resume = sys.argv[3] if len(sys.argv) > 3 else None
    try:
      if resume:
        lid = resume
        steps = json.load(open(out))["steps"][:1]
        trees = json.load(open(out))["trees"]
        tags = db.cachetags()
      else:
        loc = submit(c, "/admin/structure/menu/manage/main/add", "menu-link-content-menu-link-content-form",
                     {"title[0][value]": TITLE, "link[0][uri]": "/node/1", "menu_parent": "main:"}, "Save")
        lid = re.search(r"/menu/item/(\d+)/edit", loc).group(1)
        print("link", lid)
        s, tags, trees["add"] = state(lid, tags)
        steps.append(["add", s])
      if True:
        uuid = db.q("SELECT uuid FROM menu_link_content WHERE id = %d" % int(lid))[0][0]
        row = "links[menu_plugin_id:menu_link_content:%s]" % uuid
        submit(c, "/admin/structure/menu/manage/main", "menu-edit-form",
               {row + "[weight]": "7", row + "[enabled]": None}, "Save")
        s, tags, trees["overview"] = state(lid, tags)
        steps.append(["overview", s])
        submit(c, "/admin/structure/menu/item/%s/edit" % lid, "menu-link-content-menu-link-content-form",
               {"title[0][value]": TITLE + " edited", "weight[0][value]": "5"}, "Save")
        s, tags, trees["edit"] = state(lid, tags)
        steps.append(["edit", s])
        submit(c, "/admin/structure/menu/item/%s/delete" % lid,
               "menu-link-content-menu-link-content-delete-form", {}, "Delete")
        s, tags, trees["delete"] = state(lid, tags)
        steps.append(["delete", s])
        submit(c, "/admin/structure/menu/add", "menu-add-form",
               {"label": MENU_LABEL, "id": MENU_ID, "description": "bmenu journey"}, "Save")
        s, tags = menu_state(tags)
        steps.append(["menu_add", s])
        st, h, page = c.get("/admin/structure/menu/manage/%s/delete" % MENU_ID)
        with open(out + ".delete.main.html", "w") as f:
            f.write("STATUS %s\n" % st + normalize(main_canvas(page)))
        submit(c, "/admin/structure/menu/manage/%s/delete" % MENU_ID, "menu-delete-form", {}, "Delete")
        s, tags = menu_state(tags)
        steps.append(["menu_delete", s])
    finally:
        print("logout", c.logout())
        json.dump({"steps": steps, "trees": trees}, open(out, "w"), indent=1, sort_keys=True)
        print("link id", lid)


main()
