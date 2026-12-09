#!/usr/bin/env python3
"""The DDL of the tables with `content_translation_*` columns.

  ct_ddl.py dump <database> [table ...]   JSON {table: SHOW CREATE TABLE} of every table of
                                          the scratch database with a content_translation_
                                          column, plus the named tables
  ct_ddl.py compare <golden.json> <actual.json>
                                          "n/n tables equal"; exit 1 on a difference

DDL in a session with sql_mode = ''; AUTO_INCREMENT=<n> masked (content rows).
"""
import json
import re
import subprocess
import sys


def mysql(db, sql):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-B", db, "-e", sql],
        check=True, capture_output=True, text=True).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def unescape(s):
    return s.replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")


def dump(db, extra):
    tables = {r[0] for r in mysql(db, "SELECT DISTINCT table_name FROM information_schema.columns "
                                      f"WHERE table_schema = '{db}' AND column_name LIKE 'content\\_translation\\_%'")}
    tables |= set(extra)
    out = {}
    for t in sorted(tables):
        rows = mysql(db, f"SET SESSION sql_mode = ''; SHOW CREATE TABLE `{t}`")
        out[t] = re.sub(r" AUTO_INCREMENT=\d+", "", unescape(rows[0][1])) if rows else None
    print(json.dumps(out, indent=1, sort_keys=True))


def compare(golden, actual):
    with open(golden) as f:
        g = json.load(f)
    with open(actual) as f:
        a = json.load(f)
    names = sorted(set(g) | set(a))
    equal = 0
    for t in names:
        if g.get(t) == a.get(t):
            equal += 1
            continue
        print(f"DIFF {t}")
        gl = (g.get(t) or "<missing>").splitlines()
        al = (a.get(t) or "<missing>").splitlines()
        for line in gl:
            if line not in al:
                print(f"  php:   {line}")
        for line in al:
            if line not in gl:
                print(f"  rupal: {line}")
    print(f"{equal}/{len(names)} tables equal")
    return equal == len(names)


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    if sys.argv[1] == "dump":
        dump(sys.argv[2], sys.argv[3:])
    elif sys.argv[1] == "compare":
        sys.exit(0 if compare(sys.argv[2], sys.argv[3]) else 1)
    else:
        sys.exit(__doc__)
