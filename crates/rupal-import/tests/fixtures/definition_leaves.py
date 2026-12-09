#!/usr/bin/env python3
"""An independent check of the converted installed definitions.

`rupal import:verify` proves each `entity.definitions.installed` row by Rupal's own reader
(`definitions::decode()` of both forms equal). This script does not use Rupal's code: it
parses the PHP `serialize()` bytes of the original row itself and checks that every scalar
leaf (string, integer, float, boolean; property names and array keys aside) is in the JSON
row of the imported database, as a multiset. Not kept by design: the
`FieldItemDataDefinition::$fieldDefinition` back reference (skipped here) and the item data
type `field_item:<field type>`, which the reader checks equal to the field type and derives
(added to the JSON side here).

    definition_leaves.py <original database> <imported database>   (MySQL kinds of import_sites.sh)

Exit code 1 when a leaf of a PHP row is not in its JSON row.
"""
import collections, json, subprocess, sys

def mysql(q):
    return subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-e", q],
                          capture_output=True, text=True, check=True).stdout

def rows(d):
    out = {}
    for line in mysql(f"SELECT name, HEX(value) FROM {d}.key_value WHERE collection = 'entity.definitions.installed'").splitlines():
        n, h = line.split("\t")
        out[n] = bytes.fromhex(h)
    return out

class P:
    def __init__(s, b): s.b, s.i = b, 0
    def until(s, c):
        j = s.b.index(c, s.i); v = s.b[s.i:j]; s.i = j + 1; return v
    def val(s, leaves):
        t = s.b[s.i:s.i + 1]; s.i += 2
        if t == b"N": return
        if t == b"b": leaves.append(("bool", s.until(b";") == b"1")); return
        if t == b"i": leaves.append(("num", int(s.until(b";")))); return
        if t == b"d": leaves.append(("num", float(s.until(b";")))); return
        if t in (b"r", b"R"): s.until(b";"); return
        if t == b"s":
            n = int(s.until(b":")); s.i += 1; v = s.b[s.i:s.i + n]; s.i += n + 2
            leaves.append(("str", v.decode())); return
        if t == b"a":
            n = int(s.until(b":")); s.i += 1
            for _ in range(n):
                s.key(); s.val(leaves)
            s.i += 1; return
        if t == b"O":
            ln = int(s.until(b":")); s.i += ln + 3
            n = int(s.until(b":")); s.i += 1
            for _ in range(n):
                k = s.key()
                # The back reference of an item definition to its field (drops it).
                if k.endswith("fieldDefinition"):
                    s.val([])
                else:
                    s.val(leaves)
            s.i += 1; return
        raise ValueError(f"{t} at {s.i}")
    def key(s):
        t = s.b[s.i:s.i + 1]; s.i += 2
        if t == b"i": return s.until(b";").decode()
        n = int(s.until(b":")); s.i += 1; v = s.b[s.i:s.i + n]; s.i += n + 2
        return v.decode("utf-8", "replace")

def json_leaves(j, out):
    if isinstance(j, dict):
        if j.get("kind") == "base" and "field_type" in j:
            out.append(("str", "field_item:" + j["field_type"]))
        for v in j.values(): json_leaves(v, out)
    elif isinstance(j, list):
        for v in j: json_leaves(v, out)
    elif isinstance(j, bool): out.append(("bool", j))
    elif isinstance(j, (int, float)): out.append(("num", j))
    elif isinstance(j, str): out.append(("str", j))

a, b = rows(sys.argv[1]), rows(sys.argv[2])
bad = total = 0
for name in sorted(a):
    la = []
    P(a[name]).val(la)
    j = json.loads(b[name]); j.pop("rupal_installed_definition", None)
    lb = []
    json_leaves(j, lb)
    ca, cb = collections.Counter(la), collections.Counter(lb)
    missing = ca - cb
    total += sum(ca.values())
    if missing:
        bad += 1
        print(f"{name}: {sum(missing.values())} PHP leaves not in the JSON: {list(missing.items())[:8]}")
print(f"installed definitions: {len(a)} rows, {total} PHP scalar leaves; rows with a leaf missing from the JSON: {bad}")
sys.exit(1 if bad or set(a) != set(b) else 0)
