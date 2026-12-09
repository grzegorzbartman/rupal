"""Cleanup after the block and menu journeys on the shared reference DB.

python3 -I cleanup.py <baseline cachetags.json> [--dry-run]

Deletes, by name or label only (the new `cachetags` rows of the journeys, compared with
the baseline of db.py cachetags <file>, are printed but kept: invalidation counters must
only grow):
- the `watchdog` rows of the journeys: `block` deletions of "bmenu Powered",
  `menu_link_content` deletions of "RJourney", `menu` notices of "RJourney menu" and the
  "Main navigation" updates (MenuForm save) after the baseline's max wid (second argument
  of --since, default: all);
- Rupal's cache rows (`serialized = 2`) of every cache bin.
Prints what it deletes.
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import db  # noqa: E402

JOURNEY_TAGS = [
    r"config:block\.block\.default_admin_.*",
    r"config:block_list",
    r"config:menu_list",
    r"config:system\.menu\.rjourney-menu",
    r"menu_link_content:\d+(:revisions)?",
    r"menu_link_content_list(:menu_link_content)?",
]


def main():
    base = json.load(open(sys.argv[1]))
    dry = "--dry-run" in sys.argv
    since = 0
    if "--since" in sys.argv:
        since = int(sys.argv[sys.argv.index("--since") + 1])
    now = db.cachetags()
    tags = sorted(t for t in now if t not in base and any(re.fullmatch(p, t) for p in JOURNEY_TAGS))
    print("new journey cachetags (kept):", tags)
    rows = db.q(
        "SELECT wid FROM watchdog WHERE wid > %d AND ("
        "(type = 'block' AND variables LIKE '%%bmenu Powered%%') OR "
        "(type = 'menu_link_content' AND variables LIKE '%%RJourney%%') OR "
        "(type = 'menu' AND (variables LIKE '%%RJourney menu%%' OR variables LIKE '%%Main navigation%%')))" % since)
    wids = [r[0] for r in rows]
    print("watchdog wids:", wids)
    bins = [r[0] for r in db.q(
        "SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
        "AND table_name LIKE 'cache%' AND table_name <> 'cachetags'")]
    counts = {b: int(db.q("SELECT COUNT(*) FROM %s WHERE serialized = 2" % b)[0][0]) for b in bins}
    print("rupal cache rows:", {b: n for b, n in counts.items() if n})
    if dry:
        return
    if wids:
        db.q("DELETE FROM watchdog WHERE wid IN (%s)" % ",".join(wids))
    for b, n in counts.items():
        if n:
            db.q("DELETE FROM %s WHERE serialized = 2" % b)


main()
