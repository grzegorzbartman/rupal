"""Compares the PHP and Rupal runs of journey.py step by step.

python3 -I -B compare.py <out dir> [php label] [rupal label]

Per step: the config rows of fields and displays (unserialized without `uuid`, and the
serialized bytes with the UUID masked: key order and value types count; `_core` kept),
the `SHOW CREATE TABLE` of the dedicated tables (byte-equal), the field_ui tempstore names, and
the requests of the step (method, path, status, redirect, status messages, form errors).
Prints one line per step and the differences; exits 1 when a step differs.
"""
import json
import os
import sys


def diff(a, b, path=""):
    out = []
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            out += diff(a.get(k, "<none>"), b.get(k, "<none>"), path + "/" + str(k))
    elif isinstance(a, str) and isinstance(b, str) and a != b:
        # Serialized rows: the first differing byte with some context.
        i = next((n for n, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        out.append("%s: at %d php ...%s... rupal ...%s..." % (path, i, a[max(0, i - 60):i + 60],
                                                             b[max(0, i - 60):i + 60]))
    elif a != b:
        out.append("%s: php %s rupal %s" % (path, json.dumps(a)[:400], json.dumps(b)[:400]))
    return out


def requests(log, step):
    keys = ("m", "path", "status", "location", "messages", "errors")
    return [{k: e.get(k) for k in keys} for e in log if e["step"] == step]


def main():
    out = sys.argv[1]
    php = sys.argv[2] if len(sys.argv) > 2 else "php"
    rupal = sys.argv[3] if len(sys.argv) > 3 else "rupal"
    with open(os.path.join(out, "%s-log.json" % php)) as f:
        php_log = json.load(f)
    with open(os.path.join(out, "%s-log.json" % rupal)) as f:
        rupal_log = json.load(f)
    steps = []
    for e in php_log:
        if e["step"] not in steps:
            steps.append(e["step"])
    failed = 0
    totals = {"config": [0, 0], "raw": [0, 0], "tables": [0, 0], "tempstore": [0, 0], "requests": [0, 0]}
    for step in steps:
        pf = os.path.join(out, "%s-%s.json" % (php, step))
        rf = os.path.join(out, "%s-%s.json" % (rupal, step))
        if not os.path.exists(rf):
            print("%-22s MISSING (Rupal did not run the step)" % step)
            failed += 1
            continue
        with open(pf) as f:
            p = json.load(f)
        with open(rf) as f:
            r = json.load(f)
        lines = []
        for part in ("config", "raw", "tables"):
            names = sorted(set(p[part]) | set(r[part]))
            same = [n for n in names if p[part].get(n) == r[part].get(n)]
            totals[part][0] += len(same)
            totals[part][1] += len(names)
            for n in names:
                if p[part].get(n) != r[part].get(n):
                    lines += ["  %s %s%s" % (part, n, d) for d in diff(p[part].get(n), r[part].get(n))[:20]]
        totals["tempstore"][1] += 1
        if p["tempstore"] == r["tempstore"]:
            totals["tempstore"][0] += 1
        else:
            lines.append("  tempstore: php %s rupal %s" % (p["tempstore"], r["tempstore"]))
        pr, rr = requests(php_log, step), requests(rupal_log, step)
        totals["requests"][1] += len(pr)
        for a, b in zip(pr, rr):
            if a == b:
                totals["requests"][0] += 1
            else:
                lines.append("  request: php %s\n           rupal %s" % (a, b))
        if len(pr) != len(rr):
            lines.append("  requests: php %d rupal %d" % (len(pr), len(rr)))
        print("%-22s %s" % (step, "equal" if not lines else "DIFFERENT"))
        for line in lines:
            print(line)
        failed += bool(lines)
    print("totals: " + ", ".join("%s %d/%d equal" % (k, v[0], v[1]) for k, v in totals.items()))
    print("steps: %d/%d equal" % (len(steps) - failed, len(steps)))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
