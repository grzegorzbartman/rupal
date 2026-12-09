"""Compare two journey results (journey.py of block or menu): python3 -I compare.py <php.json> <rupal.json>"""
import json
import sys

a = json.load(open(sys.argv[1]))
b = json.load(open(sys.argv[2]))
diffs = 0
for k in a:
    if k != "steps" and a[k] != b.get(k):
        print("==", k, a[k], b.get(k))
        diffs += 1
for (name, x), (name2, y) in zip(a["steps"], b["steps"]):
    for key in sorted(set(x) | set(y)):
        if x.get(key) != y.get(key):
            diffs += 1
            print("== step", name, key)
            print("   php:  ", json.dumps(x.get(key), sort_keys=True))
            print("   rupal:", json.dumps(y.get(key), sort_keys=True))
        else:
            print("equal", name, key)
if len(a["steps"]) != len(b["steps"]):
    diffs += 1
    print("step count", len(a["steps"]), len(b["steps"]))
print("differences:", diffs)
