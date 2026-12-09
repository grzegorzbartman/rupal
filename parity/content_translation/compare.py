"""Compares two journey.py dumps (PHP, Rupal) step by step.

Masked: UUIDs, times (`changed`, `created`, `revision_timestamp`,
`content_translation_created`, `content_translation_changed`,
`revision_created`, `timestamp`), the watchdog row ID and the client IP
(`hostname`: the PHP container sees the Docker gateway, Rupal 127.0.0.1).
Everything else must be equal. Exit code 1 on a difference.

Usage: python3 -I parity/content_translation/compare.py <php.json> <rupal.json>
"""
import json
import sys

MASKED = {
    "uuid", "changed", "created", "revision_timestamp", "revision_created", "timestamp", "hostname",
    "content_translation_created", "content_translation_changed",
}


def masked(rows, table):
    out = []
    for r in rows:
        m = {}
        for k, v in r.items():
            if k in MASKED or (table == "watchdog" and k == "wid"):
                v = "<masked>"
            m[k] = v
        out.append(m)
    return out


def main():
    php = json.load(open(sys.argv[1]))
    rupal = json.load(open(sys.argv[2]))
    failed = 0
    for (name, a), (name2, b) in zip(php["steps"], rupal["steps"]):
        assert name == name2
        for table in a:
            ra, rb = masked(a[table], table), masked(b.get(table, []), table)
            equal = sum(1 for x, y in zip(ra, rb) if x == y)
            total = max(len(ra), len(rb))
            status = "equal" if ra == rb else "DIFF"
            print("%-9s %-22s %d/%d rows equal %s" % (name, table, equal, total, status))
            if ra != rb:
                failed += 1
                for i in range(total):
                    x = ra[i] if i < len(ra) else None
                    y = rb[i] if i < len(rb) else None
                    if x != y:
                        print("   php:   %s" % json.dumps(x, ensure_ascii=False))
                        print("   rupal: %s" % json.dumps(y, ensure_ascii=False))
    if len(php["steps"]) != len(rupal["steps"]):
        print("steps: php %d, rupal %d" % (len(php["steps"]), len(rupal["steps"])))
        failed += 1
    for x, y in zip(php["log"], rupal["log"]):
        same = x == y
        print("%-40s %s" % (x["path"], "equal" if same else "DIFF"))
        if not same:
            failed += 1
            print("   php:   %s" % json.dumps(x, ensure_ascii=False))
            print("   rupal: %s" % json.dumps(y, ensure_ascii=False))
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
