"""Compares two runs of journey.py: `compare.py <php out> <rupal out>`.

Masks nothing but the batch IDs (journey.py) and the host; prints one line
per step (`equal` or the differing keys) and the count.
"""
import json
import os
import sys

a_dir, b_dir = sys.argv[1], sys.argv[2]
names = sorted(set(os.listdir(a_dir)) | set(os.listdir(b_dir)))
equal = 0


def diff(a, b, path=""):
    if type(a) is not type(b):
        return [path]
    if isinstance(a, dict):
        out = []
        for k in sorted(set(a) | set(b)):
            out += diff(a.get(k), b.get(k), path + "/" + k)
        return out
    if isinstance(a, list):
        if len(a) != len(b):
            return [path + " (len %d vs %d)" % (len(a), len(b))]
        out = []
        for i, (x, y) in enumerate(zip(a, b)):
            out += diff(x, y, path + "[%d]" % i)
        return out
    return [] if a == b else [path]


for name in names:
    pa, pb = os.path.join(a_dir, name), os.path.join(b_dir, name)
    if not (os.path.exists(pa) and os.path.exists(pb)):
        print("%-40s missing on one side" % name)
        continue
    a, b = json.load(open(pa)), json.load(open(pb))
    d = diff(a, b)
    if d:
        print("%-40s DIFF %s" % (name, ", ".join(d[:8])))
    else:
        equal += 1
        print("%-40s equal" % name)
print("%d/%d steps equal" % (equal, len(names)))
