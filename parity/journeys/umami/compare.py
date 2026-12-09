"""Compare the step dumps of two recipe journey runs:
python3 -I compare.py <dir a> <dir b>

Both runs edit the same recipe of two copies of one database, so IDs stay
visible. Masks: the times written by the save (`changed`,
`revision_timestamp`, `timestamp` of `watchdog`) by '*'; `wid`, `hostname`,
and the scheme and host of `location`/`referer` (the PHP site and Rupal run
on different hosts).
"""
import json
import os
import re
import sys

MASK = {"changed", "revision_timestamp", "timestamp", "wid", "hostname"}
STEPS = ("0-before", "1-edit-en", "2-edit-es")


def norm(dump):
    out = {}
    for table, rows in dump.items():
        rs = []
        for r in rows:
            r = dict(r)
            for k in list(r):
                if k in MASK and r[k] not in ("NULL", "0", ""):
                    r[k] = "*"
                elif k in ("location", "referer"):
                    r[k] = re.sub(r"^https?://[^/]+", "", r[k])
            rs.append(r)
        out[table] = rs
    return out


def main():
    a, b = sys.argv[1], sys.argv[2]
    equal = total = 0
    for step in STEPS:
        da = norm(json.load(open(os.path.join(a, step + ".json"))))
        db = norm(json.load(open(os.path.join(b, step + ".json"))))
        for table in sorted(set(da) | set(db)):
            total += 1
            if da.get(table) == db.get(table):
                equal += 1
            else:
                print("DIFF %s %s" % (step, table))
                print("  a:", json.dumps(da.get(table), ensure_ascii=False)[:1500])
                print("  b:", json.dumps(db.get(table), ensure_ascii=False)[:1500])
    print("%d/%d tables equal" % (equal, total))
    sys.exit(0 if equal == total else 1)


main()
