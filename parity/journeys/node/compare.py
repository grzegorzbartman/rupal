"""Compare two row dumps modulo IDs, UUIDs, timestamps and the journey label."""
import json
import sys

a = json.load(open(sys.argv[1]))
b = json.load(open(sys.argv[2]))
la = sys.argv[3] if len(sys.argv) > 3 else "php"
lb = sys.argv[4] if len(sys.argv) > 4 else "rupal"
MASK = {"tid", "revision_user", "nid", "vid", "uuid", "id", "revision_id", "entity_id", "changed", "created",
        "revision_timestamp", "revision_created", "path", "revision_default"}
MASK_KEEP = {"revision_default"}


def norm(rows, label):
    out = []
    for r in rows:
        r = {k: ("*" if k in MASK and k not in MASK_KEEP else v) for k, v in r.items()}
        for k in ("title", "alias", "revision_log", "revision_log_message", "name", "body_value"):
            if k in r and isinstance(r[k], str):
                r[k] = r[k].replace(label, "X")
        out.append(r)
    return out


diffs = 0
for t in a:
    x, y = norm(a[t], la), norm(b.get(t, []), lb)
    if x != y:
        diffs += 1
        print("==", t, len(x), len(y))
        for i in range(max(len(x), len(y))):
            rx = x[i] if i < len(x) else {}
            ry = y[i] if i < len(y) else {}
            if rx != ry:
                keys = sorted(set(rx) | set(ry))
                print("  row", i, {k: (rx.get(k), ry.get(k)) for k in keys if rx.get(k) != ry.get(k)})
    else:
        print("equal", t, len(x))
print("tables differing:", diffs)
