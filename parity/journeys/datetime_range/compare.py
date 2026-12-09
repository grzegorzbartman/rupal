"""Compares the PHP and Rupal outputs of journey.py step by step.

python3 -I -B compare.py <out dir>

Per step: the config rows of the `dr` fields and displays (decoded, and serialized with the UUID
masked), the DDL of the dedicated tables, their rows, the formatter texts; then the requests of
both logs (method, path, status, redirect path, messages). Masks: UUIDs; node IDs as their
position; `revision_id` (journey.py); form tokens in request paths. Exits 1 on a difference.
"""
import json
import os
import re
import sys

STEPS = ["type", "fields", "display", "cog", "cog-default", "bad", "add", "edit",
         "dt-fields", "dt-widgets", "dt-form", "dt-bad", "dt-add", "dt-edit"]


def load(out, label, step):
    with open(os.path.join(out, "%s-%s.json" % (label, step))) as fh:
        return json.load(fh)


def main():
    out = sys.argv[1]
    counts = {"config": [0, 0], "raw": [0, 0], "tables": [0, 0], "texts": [0, 0]}
    bad = []
    for step in STEPS:
        php, rust = load(out, "php", step), load(out, "rupal", step)
        for part in ("config", "raw", "tables"):
            keys = sorted(set(php[part]) | set(rust[part]))
            for k in keys:
                counts[part][1] += 1
                if php[part].get(k) == rust[part].get(k):
                    counts[part][0] += 1
                else:
                    bad.append((step, part, k, php[part].get(k), rust[part].get(k)))
        counts["texts"][1] += 1
        if php["texts"] == rust["texts"]:
            counts["texts"][0] += 1
        else:
            bad.append((step, "texts", "", php["texts"], rust["texts"]))
    req = [0, 0]
    logs = []
    for label in ("php", "rupal"):
        with open(os.path.join(out, "%s-log.json" % label)) as fh:
            logs.append([(e["step"], e["m"], re.sub(r"\?token=.*", "", e["path"]), e["status"],
                          re.sub(r"\?token=.*", "", e.get("location") or ""),
                          e.get("messages", [])) for e in json.load(fh)])
    for a, b in zip(*logs):
        req[1] += 1
        if a == b:
            req[0] += 1
        else:
            bad.append((a[0], "request", a[2], a, b))
    if len(logs[0]) != len(logs[1]):
        bad.append(("log", "length", "", len(logs[0]), len(logs[1])))
    for part, (eq, total) in counts.items():
        print("%s: %d/%d equal" % (part, eq, total))
    print("requests: %d/%d equal" % tuple(req))
    for b in bad:
        print("DIFF", b[0], b[1], b[2])
        print("  php:  ", json.dumps(b[3], sort_keys=True)[:1500])
        print("  rupal:", json.dumps(b[4], sort_keys=True)[:1500])
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
