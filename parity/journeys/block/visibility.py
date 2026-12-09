"""Block visibility journey on a two-language site.

python3 -I visibility.py <base url> <out.json>

On a multilingual scratch site (parity/multilingual/site.sh: English and
German with the prefix `de`, the article type, node 1). Places "Powered by
Drupal" in the default theme's `content` region, then through the block
form: the `language` condition (German only), German plus the
`entity_bundle:node` condition (article), English only with
`request_path` /node/1, the language condition emptied, and deletes the
block. After each step: the block's config row (without uuid) and the order of
its conditions, the cache
tags whose invalidation counter grew and, for anonymous users, whether the
block shows on /node/1, /de/node/1, /user/login and /de/user/login.
Compare with compare.py.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402

LABEL = "bvis Powered"
THEME = os.environ.get("JOURNEY_THEME", "default_admin")
PAGES = ("/node/1", "/de/node/1", "/user/login", "/de/user/login")


def pages(base):
    out = {}
    for path in PAGES:
        st, h, page = Client(base).get(path)
        out[path] = {"status": st, "shows": LABEL in page}
    return out


def state(base, block_id, before):
    tags = db.cachetags()
    grown = sorted(t for t, n in tags.items() if n > before.get(t, 0))
    cfg = db.config("block.block." + block_id).get("block.block." + block_id)
    if cfg:
        cfg.pop("uuid", None)
    # The stored order of the conditions (compare.py compares dicts).
    order = list((cfg or {}).get("visibility") or {})
    return {"config": cfg, "visibility_order": order, "tags": grown, "pages": pages(base)}, tags


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    tags = db.cachetags()
    block_id = None
    form = None
    try:
        loc = submit(c, "/admin/structure/block/add/system_powered_by_block/%s?region=content" % THEME,
                     "block-form", {"settings[label]": LABEL, "settings[label_display]": "visible"}, "Save block")
        m = re.search(r"block-placement=([a-z0-9-]+)", loc)
        st, h, page = c.get("/admin/structure/block")
        ids = re.findall(r'name="blocks\[([a-z0-9_]+)\]\[region\]"', page)
        block_id = [i for i in ids if i.replace("_", "-") == (m.group(1) if m else "")][0]
        form = "/admin/structure/block/manage/%s" % block_id
        st, h, page = c.get(form)
        names = sorted(set(re.findall(r'name="(visibility\[[^"]+)"', page)))
        s, tags = state(base, block_id, tags)
        s["form_fields"] = names
        steps.append(["place", s])

        submit(c, form, "block-form", {"visibility[language][langcodes][de]": "de"}, "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["language_de", s])

        submit(c, form, "block-form", {"visibility[entity_bundle:node][bundles][article]": "article"},
               "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["language_de_article", s])

        submit(c, form, "block-form", {"visibility[language][langcodes][de]": None,
                                       "visibility[language][langcodes][en]": "en",
                                       "visibility[entity_bundle:node][bundles][article]": None,
                                       "visibility[request_path][pages]": "/node/1"}, "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["language_en_path", s])

        submit(c, form, "block-form", {"visibility[language][langcodes][en]": None}, "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["language_none", s])

        submit(c, form + "/delete", "block-delete-form", {}, "Remove")
        s, tags = state(base, block_id, tags)
        steps.append(["delete", s])
    finally:
        print("logout", c.logout())
        json.dump({"block_id": block_id, "steps": steps}, open(out, "w"), indent=1, sort_keys=True)


main()
