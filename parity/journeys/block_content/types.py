"""Block type journey: add a block type with "Save", edit its
description, on the scratch site of journey.py (same environment variables).

python3 -I types.py <base url> <out.json>

Records the redirect of each step and the `block_content.type.bc_extra` config
row (without `uuid`). Compare two results with compare.py.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "block"))
import db  # noqa: E402
from forms import Client, submit  # noqa: E402


def state(step, loc):
    cfg = db.config("block_content.type.bc_extra").get("block_content.type.bc_extra")
    if cfg:
        cfg.pop("uuid", None)
    return {"step": step, "location": re.sub(r"^https?://[^/]+", "", loc), "config": cfg}


def main():
    base, out = sys.argv[1], sys.argv[2]
    c = Client(base)
    c.login()
    steps = []
    loc = submit(c, "/admin/structure/block-content/add", "block-content-type-add-form", {
        "label": "BC Extra",
        "id": "bc_extra",
        "description": "",
    }, "Save")
    steps.append(state("add", loc))
    loc = submit(c, "/admin/structure/block-content/manage/bc_extra", "block-content-type-edit-form", {
        "description": "Extra blocks.",
        "revision": "1",
    }, "Save")
    steps.append(state("edit", loc))
    c.logout()
    json.dump(steps, open(out, "w"), indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
