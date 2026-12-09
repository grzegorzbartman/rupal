"""Writes scenario.json of the load/save parity test (run once; the JSON is committed)."""
import json
import os


def u(n):
    return "00000000-0000-4000-8000-%012d" % n


CHANGES = [
    ("node", 3, {"title": "LS article 2"}),
    ("user", 2, {"name": "ls-user-2"}),
    ("taxonomy_term", 1, {"name": "LS term 2"}),
    ("comment", 5, {"subject": "LS comment 2"}),
    ("file", 6, {"filename": "ls-doc-2.txt"}),
    ("media", 7, {"name": "LS media 2"}),
    ("block_content", 8, {"info": "LS block 2"}),
    ("menu_link_content", 9, {"title": "LS link 2"}),
    ("path_alias", 10, {"alias": "/ls-article-2"}),
    ("content_moderation_state", 4, {"moderation_state": "published"}),
    ("workspace", 11, {"label": "LS Stage 2"}),
]

ops = []
t = 1796300000
for et, n, v in CHANGES:
    ops.append({"entity_type": et, "uuid": u(n), "time": t, "values": {}})
    t += 100
    ops.append({"entity_type": et, "uuid": u(n), "time": t, "values": v})
    t += 100

here = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(here, "scenario.json"), "w") as f:
    json.dump({
        "comment": "Load/save parity (Phase 3 exit criterion): for each core content entity type, "
                   "load the PHP-created entity of content.php by UUID (content_moderation_state: "
                   "the UUID of its moderated node; saved through it like "
                   "ContentModerationState::save()) and save it unchanged, then with one change. "
                   "load_save.php runs it with PHP, tests/live_load_save.rs with Rust.",
        "ops": ops,
    }, f, indent=1)
    f.write("\n")
