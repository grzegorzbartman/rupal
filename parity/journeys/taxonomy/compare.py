"""Compare the step dumps of two journey runs: python3 -I compare.py <dir a> <label a> <dir b> <label b>

IDs are replaced by their order of appearance (so references between rows still have to
match), UUIDs and timestamps by '*', the label by 'X'; NULL/empty stays visible
(revision_user). `watchdog`: `wid` by order, `hostname` and `timestamp`
masked, the scheme and host of `location` and `referer` removed (PHP's is the DDEV host,
Rupal's the listen address), term IDs in `link` and `location` by order.
"""
import json
import os
import re
import sys

ID_KEYS = {"tid", "revision_id", "entity_id", "parent_target_id", "id"}
MASK = {"uuid", "changed", "created", "revision_created", "revision_timestamp", "timestamp", "hostname"}
TERM_PATH = re.compile(r"/taxonomy/term/(\d+)")
HOST = re.compile(r"^https?://[^/]+")
SER_STR = re.compile(r's:\d+:"([^"]*)";')


def norm(dump, label):
    ids = {}

    def idmap(v):
        if v in ("0", "NULL", ""):
            return v
        return ids.setdefault(v, "#%d" % (len(ids) + 1))

    out = {}
    for t, rows in dump.items():
        if t == "tids":
            continue
        nrows = []
        for r in rows:
            n = {}
            for k, v in r.items():
                if k in MASK:
                    v = "*" if v not in ("NULL", "") else v
                elif k in ID_KEYS:
                    v = idmap(("rev:" if k == "revision_id" else "") + v) if v not in ("0", "NULL", "") else v
                elif k == "revision_user":
                    v = "NULL" if v == "NULL" else "set:" + v
                elif k == "path" and v.startswith("/taxonomy/term/"):
                    v = "/taxonomy/term/" + idmap(v.rsplit("/", 1)[1])
                elif k == "wid":
                    v = idmap("wid:" + v)
                elif k == "variables":
                    # The label in a serialized string, with the length of the masked string.
                    v = SER_STR.sub(lambda m: 's:%d:"%s";' % (len(m.group(1).replace(label, "X").encode()),
                                                             m.group(1).replace(label, "X")), v)
                elif k in ("link", "location", "referer"):
                    v = TERM_PATH.sub(lambda m: "/taxonomy/term/" + idmap(m.group(1)), HOST.sub("", v))
                    v = v.replace(label, "X")
                elif isinstance(v, str):
                    v = v.replace(label, "X")
                n[k] = v
            nrows.append(n)
        out[t] = nrows
    return out


a_dir, la, b_dir, lb = sys.argv[1:5]
total = 0
for step in sorted(f for f in os.listdir(a_dir) if f.endswith(".json")):
    a = norm(json.load(open(os.path.join(a_dir, step))), la)
    b = norm(json.load(open(os.path.join(b_dir, step))), lb)
    for t in a:
        if a[t] == b.get(t):
            print("equal", step, t, len(a[t]))
        else:
            total += 1
            print("DIFF ", step, t, len(a[t]), len(b.get(t, [])))
            for i in range(max(len(a[t]), len(b.get(t, [])))):
                ra = a[t][i] if i < len(a[t]) else {}
                rb = b[t][i] if i < len(b.get(t, [])) else {}
                if ra != rb:
                    print("   row", i, {k: (ra.get(k), rb.get(k)) for k in sorted(set(ra) | set(rb)) if ra.get(k) != rb.get(k)})
print("differing tables:", total)
