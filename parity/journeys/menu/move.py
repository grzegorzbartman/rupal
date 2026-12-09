"""Menu move journey, same steps on PHP and Rupal.

python3 -I move.py <base url> <out.json>

On a scratch site prepared with move_setup.php (the `promoted_content`
view with a normal menu link in `main`). Adds the content links "RMove
parent" (top level of `main`), "RMove child" under the static link Home
(`standard.front_page`) and "RMove grandchild" under the child; moves Home
under "RMove parent" (MenuLinkEditForm: `moveChildren()`, deeper), then to
the top of `footer` (another menu), then back to the top of `main`; edits
the views link (ViewsMenuLinkForm: title, description, weight, parent
"RMove parent"); deletes "RMove child" (its child goes to Home); resets
Home (MenuLinkResetForm). Then adds the
menu "RMove menu" (`rmove-menu`) with "RMove M parent" and "RMove M child"
under it and deletes the menu (`deleteLinksInMenu()`); adds the article
"RMove node" with the link "RMove node link" (top of `main`) and "RMove node
child" under it, and deletes the node (`entityPredelete()`: the link goes,
its child gets the link's parent in `menu_tree` and in its entity). After
each step: the `menu_tree` rows of `main`, `footer` and `rmove-menu` (mlids
and `p1`..`p9` as plugin IDs, UUIDs masked),
`core.menu.static_menu_link_overrides`, the `menu` option of the view's
page display, the `parent` of the content links (UUIDs as link titles) and
the cache tags whose invalidation counter grew, with the increase. Compare with ../block/compare.py.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "block"))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402

UUID = re.compile(r"menu_link_content:[0-9a-f-]{36}")
VIEWS_LINK = "views_view:views.promoted_content.page_1"
TITLES = ["RMove parent", "RMove child", "RMove grandchild"]


def masked(s, names):
    for uuid, name in names.items():
        s = s.replace(uuid, "menu_link_content:" + name)
    return UUID.sub("menu_link_content:UUID", s)


def names():
    out = {}
    for uuid, title in db.q("SELECT m.uuid, d.title FROM menu_link_content m JOIN menu_link_content_data d "
                             "ON d.id = m.id WHERE d.title LIKE 'RMove%'"):
        out["menu_link_content:" + uuid] = title
    return out


def tree(n):
    cols = ["id", "menu_name", "parent", "depth", "has_children", "weight", "enabled", "expanded",
            "title", "description"] + ["p%d" % i for i in range(1, 10)]
    data = [dict(zip(["mlid"] + cols, r)) for r in db.q(
        "SELECT mlid, %s FROM menu_tree WHERE menu_name IN ('main', 'footer', 'rmove-menu') "
        "OR parent LIKE 'menu_link_content:%%' "
        "ORDER BY id" % ", ".join(cols))]
    all_ids = {r[0]: r[1] for r in db.q("SELECT mlid, id FROM menu_tree")}
    out = {}
    for r in data:
        r.pop("mlid")
        for i in range(1, 10):
            m = r["p%d" % i]
            r["p%d" % i] = masked(all_ids.get(m, m), n)
        r["parent"] = masked(r["parent"], n)
        out[masked(r.pop("id"), n)] = r
    return out


def state(before):
    tags = db.cachetags()
    grown = {re.sub(r"menu_link_content:\d+", "menu_link_content:ID", t): k - before.get(t, 0)
             for t, k in tags.items() if k > before.get(t, 0)}
    n = names()
    view = db.config("views.view.promoted_content").get("views.view.promoted_content", {})
    menu = view.get("display", {}).get("page_1", {}).get("display_options", {}).get("menu")
    parents = {title: masked(p, n) for title, p in db.q(
        "SELECT title, parent FROM menu_link_content_data WHERE title LIKE 'RMove%' ORDER BY title")}
    overrides = db.config("core.menu.static_menu_link_overrides").get("core.menu.static_menu_link_overrides")
    return {"tree": tree(n), "overrides": json.loads(masked(json.dumps(overrides), n)),
            "view_menu": json.loads(masked(json.dumps(menu), n)), "entity_parents": parents,
            "tags": grown}, tags


def option(page, label):
    """The value of the parent option whose label ends with `label`."""
    for value, text in re.findall(r'<option value="([^"]*)"[^>]*>([^<]*)</option>', page):
        if text.strip().lstrip("-").strip() == label:
            return value.replace("&amp;", "&")
    raise RuntimeError("no option " + label)


def add_link(c, title, parent, menu="main", uri="/node/1"):
    path = "/admin/structure/menu/manage/%s/add" % menu
    st, h, page = c.get(path)
    value = menu + ":" if parent is None else option(page, parent)
    submit(c, path, "menu-link-content-menu-link-content-form",
           {"title[0][value]": title, "link[0][uri]": uri, "menu_parent": value}, "Save")


def edit_static(c, link, parent_label=None, parent_value=None, extra=None):
    path = "/admin/structure/menu/link/%s/edit" % link
    st, h, page = c.get(path)
    value = parent_value if parent_value is not None else option(page, parent_label)
    fields = {"menu_parent": value}
    fields.update(extra or {})
    submit(c, path, "menu-link-edit", fields, "Save")


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    tags = db.cachetags()
    try:
        add_link(c, "RMove parent", None)
        add_link(c, "RMove child", "Home")
        add_link(c, "RMove grandchild", "RMove child")
        s, tags = state(tags)
        steps.append(["add", s])
        edit_static(c, "standard.front_page", "RMove parent")
        s, tags = state(tags)
        steps.append(["move_under_parent", s])
        edit_static(c, "standard.front_page", parent_value="footer:")
        s, tags = state(tags)
        steps.append(["move_to_footer", s])
        edit_static(c, "standard.front_page", parent_value="main:")
        s, tags = state(tags)
        steps.append(["move_back", s])
        edit_static(c, VIEWS_LINK, "RMove parent",
                    extra={"title": "RMove Promoted", "description": "RMove description", "weight": "3"})
        s, tags = state(tags)
        steps.append(["views_edit", s])
        child = db.q("SELECT id FROM menu_link_content_data WHERE title = 'RMove child'")[0][0]
        submit(c, "/admin/structure/menu/item/%s/delete" % child,
               "menu-link-content-menu-link-content-delete-form", {}, "Delete")
        s, tags = state(tags)
        steps.append(["delete_child", s])
        submit(c, "/admin/structure/menu/link/standard.front_page/reset", "menu-link-reset-confirm", {}, "Reset")
        s, tags = state(tags)
        steps.append(["reset", s])
        submit(c, "/admin/structure/menu/add", "menu-add-form",
               {"label": "RMove menu", "id": "rmove-menu", "description": ""}, "Save")
        add_link(c, "RMove M parent", None, "rmove-menu")
        add_link(c, "RMove M child", "RMove M parent", "rmove-menu")
        s, tags = state(tags)
        steps.append(["menu_with_links", s])
        submit(c, "/admin/structure/menu/manage/rmove-menu/delete", "menu-delete-form", {}, "Delete")
        s, tags = state(tags)
        steps.append(["menu_delete", s])
        submit(c, "/node/add/article", "node-article-form",
               {"title[0][value]": "RMove node", "status[value]": "1"}, "Save")
        nid = db.q("SELECT nid FROM node_field_data WHERE title = 'RMove node'")[0][0]
        add_link(c, "RMove node link", None, "main", "/node/%s" % nid)
        add_link(c, "RMove node child", "RMove node link")
        s, tags = state(tags)
        steps.append(["node_with_link", s])
        submit(c, "/node/%s/delete" % nid, "node-article-delete-form", {}, "Delete")
        s, tags = state(tags)
        steps.append(["node_delete", s])
    finally:
        print("logout", c.logout())
        json.dump({"steps": steps}, open(out, "w"), indent=1, sort_keys=True)


main()
