"""Block journey (Phase 5 exit criterion "blocks"), same steps on PHP and Rupal.

python3 -I journey.py <base url> <out.json>

Places "Powered by Drupal" (system_powered_by_block) in the default theme's
`content` region with a custom title, moves it to `highlighted` (block form),
limits it to the page /node/1 (visibility condition request_path, block
form), changes its weight (block layout form), disables, enables and
deletes it.
After each step: the block's config row (without uuid), the cache tags whose
invalidation counter grew, and whether the block shows on /node/1 and /node/2 for
anonymous users. Run PHP and Rupal one after the other on the shared
reference DB; compare with compare.py.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402

LABEL = "bmenu Powered"
THEME = "default_admin"


def front(base):
    out = {}
    for path in ("/node/1", "/node/2"):
        c = Client(base)
        st, h, page = c.get(path)
        out[path] = {"status": st, "shows": "bmenu Powered" in page and "https://www.drupal.org" in page}
    return out


def state(base, block_id, before):
    tags = db.cachetags()
    grown = sorted(t for t, n in tags.items() if n > before.get(t, 0))
    cfg = db.config("block.block." + block_id).get("block.block." + block_id)
    if cfg:
        cfg.pop("uuid", None)
    return {"config": cfg, "tags": grown, "front": front(base)}, tags


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    tags = db.cachetags()
    block_id = None
    try:
        loc = submit(c, "/admin/structure/block/add/system_powered_by_block/%s?region=content" % THEME,
                     "block-form", {"settings[label]": LABEL, "settings[label_display]": "visible"}, "Save block")
        m = re.search(r"block-placement=([a-z0-9-]+)", loc)
        st, h, page = c.get("/admin/structure/block")
        ids = re.findall(r'name="blocks\[([a-z0-9_]+)\]\[region\]"', page)
        block_id = [i for i in ids if i.replace("_", "-") == (m.group(1) if m else "")][0]
        print("placed", block_id, loc)
        s, tags = state(base, block_id, tags)
        steps.append(["place", s])

        submit(c, "/admin/structure/block/manage/%s" % block_id, "block-form", {"region": "highlighted"}, "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["region", s])

        # Visibility condition request_path (BlockForm vertical tabs).
        submit(c, "/admin/structure/block/manage/%s" % block_id, "block-form",
               {"visibility[request_path][pages]": "/node/1"}, "Save block")
        s, tags = state(base, block_id, tags)
        steps.append(["visibility", s])

        submit(c, "/admin/structure/block", "block-admin-display-form",
               {"blocks[%s][weight]" % block_id: "-3"}, "Save blocks")
        s, tags = state(base, block_id, tags)
        steps.append(["weight", s])

        for op in ("disable", "enable"):
            st, h, page = c.get("/admin/structure/block")
            href = re.search(r'href="(/admin/structure/block/manage/%s/%s\?[^"]*)"' % (block_id, op), page)
            st, h, _ = c.get(href.group(1).replace("&amp;", "&"))
            print(" GET", op, st, h.get("Location", ""))
            s, tags = state(base, block_id, tags)
            steps.append([op, s])

        submit(c, "/admin/structure/block/manage/%s/delete" % block_id, "block-delete-form", {}, "Remove")
        s, tags = state(base, block_id, tags)
        steps.append(["delete", s])
    finally:
        print("logout", c.logout())
        json.dump({"block_id": block_id, "steps": steps}, open(out, "w"), indent=1, sort_keys=True)


main()
