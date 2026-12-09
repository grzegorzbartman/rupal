"""Compare the step dumps of two workspaces journey runs:
python3 -I compare.py <dir a> <label a> <dir b> <label b>

Masks: the node and revision IDs (`nid`, `target_entity_id`; `vid`,
`target_entity_revision_id`), the workspace revision IDs (`revision_id`) and
the `watchdog` IDs (`wid`) are replaced by their order of appearance per
column family; `uuid`, timestamps and `hostname` by '*' (NULL/0 stay
visible); `/node/<nid>` in links and locations by `/node/#`; the run label
(`wsj-php`, and its machine name form `wsj_php` in the workspace ID) by 'X'.
"""
import json
import os
import re
import sys

NODE_IDS = {"nid", "target_entity_id"}
NODE_REVS = {"vid", "target_entity_revision_id"}
WS_REVS = {"revision_id"}
MASK = {"uuid", "changed", "created", "revision_timestamp", "timestamp", "hostname"}


def norm(dump, label):
    maps = {"n": {}, "v": {}, "r": {}, "w": {}}
    machine = label.replace("-", "_")

    def idmap(kind, v):
        if v in ("0", "NULL", ""):
            return v
        m = maps[kind]
        return m.setdefault(v, "#%s%d" % (kind, len(m) + 1))

    out = {}
    for t, rows in dump.items():
        nrows = []
        for r in rows:
            n = {}
            for k, v in r.items():
                if k in MASK:
                    v = "*" if v not in ("NULL", "", "0") else v
                elif k in NODE_IDS:
                    v = idmap("n", v)
                elif k in NODE_REVS:
                    v = idmap("v", v)
                elif k in WS_REVS:
                    v = idmap("r", v)
                elif k == "wid":
                    v = idmap("w", v)
                elif isinstance(v, str):
                    v = re.sub(r"/node/\d+", "/node/#", v).replace(label, "X").replace(machine, "X")
                    # serialized lengths change with the label
                    v = re.sub(r's:\d+:"([^"]*X[^"]*)"', r's:*:"\1"', v)
                n[k] = v
            nrows.append(n)
        out[t] = nrows
    return out


a_dir, la, b_dir, lb = sys.argv[1:5]
total = equal = 0
for step in sorted(f for f in os.listdir(a_dir) if f.endswith(".json")):
    a = norm(json.load(open(os.path.join(a_dir, step))), la)
    if not os.path.exists(os.path.join(b_dir, step)):
        print("MISSING", step)
        total += 1
        continue
    b = norm(json.load(open(os.path.join(b_dir, step))), lb)
    for t in a:
        if a[t] == b.get(t):
            equal += 1
            print("equal", step, t, len(a[t]))
        else:
            total += 1
            print("DIFF ", step, t, len(a[t]), len(b.get(t, [])))
            for i in range(max(len(a[t]), len(b.get(t, [])))):
                ra = a[t][i] if i < len(a[t]) else {}
                rb = b[t][i] if i < len(b.get(t, [])) else {}
                if ra != rb:
                    print("   row", i, {k: (ra.get(k), rb.get(k)) for k in sorted(set(ra) | set(rb)) if ra.get(k) != rb.get(k)})
# The live and workspace titles of step 5 and the live title after publish.
for f in ("5-views.titles",):
    pa, pb = os.path.join(a_dir, f), os.path.join(b_dir, f)
    if os.path.exists(pa) and os.path.exists(pb):
        ta = json.dumps(json.load(open(pa))).replace(la, "X")
        tb = json.dumps(json.load(open(pb))).replace(lb, "X")
        if ta == tb:
            equal += 1
            print("equal", f, ta)
        else:
            total += 1
            print("DIFF ", f, ta, tb)
print("equal tables: %d, differing tables: %d" % (equal, total))
