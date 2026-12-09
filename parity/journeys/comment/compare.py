"""Compare the step dumps of two comment journey runs:
python3 -I compare.py <dir a> <label a> <dir b> <label b>

`cid`, `pid`, `entity_id` of comment rows and `revision_id` are replaced by their order
of appearance; `uuid` and timestamps by '*' (NULL/0 stay visible); the label by 'X'.
`thread` stays: it must be equal.
"""
import json
import os
import sys

ID_KEYS = {"cid", "pid", "revision_id"}
MASK = {"uuid", "changed", "created", "last_comment_timestamp"}


def norm(dump, label):
    ids = {}

    def idmap(v):
        if v in ("0", "NULL", ""):
            return v
        return ids.setdefault(v, "#%d" % (len(ids) + 1))

    out = {}
    for t, rows in dump.items():
        nrows = []
        for r in rows:
            n = {}
            for k, v in r.items():
                if k in MASK:
                    v = "*" if v not in ("NULL", "", "0") else v
                elif k in ID_KEYS or (k == "entity_id" and t == "comment__comment_body"):
                    v = idmap(v)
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
