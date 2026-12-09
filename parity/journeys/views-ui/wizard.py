"""Views UI wizard journey: JOURNEY_HOST=<scratch host> [WIZ=<json overrides>] python3 wizard.py <base> <out dir>.

Posts the add view form (`views_ui.add`) with the node wizard, then saves the
edit page, the view page and the views list (`<main>` normalized).
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client, main_canvas, normalize  # noqa: E402

base, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
c = Client(base)
c.login()
try:
    st, h, page = c.get("/admin/structure/views/add")
    f = c.form_fields(page, "view-add-form")
    f.update({
        "label": "Articles VUI", "id": "vui_articles", "description": "",
        "show[wizard_key]": "node", "show[type]": "article", "show[sort]": "node_field_data-created:DESC",
        "page[create]": "1", "page[title]": "Articles VUI", "page[path]": "vui-articles",
        "page[style][style_plugin]": "default", "page[style][row_plugin]": "fields",
        "page[items_per_page]": "10", "page[pager]": "1",
        "page[link_properties][parent]": "admin:", "page[link_properties][title]": "",
        "page[feed_properties][path]": "", "page[feed_properties][row_plugin]": "node_rss",
        "block[title]": "", "block[style][style_plugin]": "default", "block[style][row_plugin]": "titles_linked",
        "block[items_per_page]": "5", "op": "Save and edit",
    })
    import json
    over = json.loads(os.environ.get("WIZ", "{}"))
    for k, v in over.items():
        if v is None:
            f.pop(k, None)
        else:
            f[k] = v
    vid = f["id"]
    st, h, page = c.post("/admin/structure/views/add", f)
    print("wizard", st, h.get("Location"))
    if st >= 500: print(page[:3000])
    open(os.path.join(out, "wizard.main.html"), "w").write(normalize(main_canvas(page)))
    for p in ["/admin/structure/views/view/" + vid, "/" + f.get("page[path]", "x"), "/admin/structure/views"]:
        st, h, page = c.get(p)
        name = p.strip("/").replace("/", "_")
        open(os.path.join(out, name + ".html"), "w").write(page)
        open(os.path.join(out, name + ".main.html"), "w").write("STATUS %s\n" % st + normalize(main_canvas(page)))
        print(p, st)
finally:
    print("logout", c.logout())
