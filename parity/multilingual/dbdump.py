"""Whole-database dump and compare for the two-language journeys
(parity/multilingual/README.md).

  python3 -I dbdump.py dump <database> <out.json>
  python3 -I dbdump.py compare <base.json> <php.json> <rupal.json>

`dump` writes every row of every table except the cache bins, `sessions`
and `semaphore`, sorted, as text (binary columns as written by the mysql
client). `compare` prints one line per table: rows equal between PHP and
Rupal, and whether the journey changed the table (against the base dump).
Masked: UUIDs (anywhere, also inside serialized config), the `watchdog` row
ID, `hostname` (PHP sees the Docker gateway, Rupal 127.0.0.1) and
`timestamp` (PHP's logger takes the real REQUEST_TIME, not the fixed clock of
rupal_parity), the state `system.javascript_parsed` (PHP's LocaleJs parses
the page's JS files; JS translations are not ported), the `_info_file_ctime`
values inside the update module's rows (PHP: the info file's ctime; Rupal:
the binary's), the
`key_value_expire` rows of the `form` and `form_state` collections (random
form build IDs) and the `expire` column. `cachetags` and the `locales_*`
tables are reported apart ("info"): PHP's LocaleLookup writes sources on
page views and cache tag counters depend on render cache misses.
Exit code 1 when a compared table differs.
"""
import json
import re
import subprocess
import sys

CONTAINER = "ddev-rupal-ref-db"
SKIP = re.compile(r"^(cache_.*|sessions|semaphore)$")
INFO = {"cachetags", "locales_source", "locales_location", "locales_target"}
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
CTIME = re.compile(r'(s:16:\\?"_info_file_ctime\\?";i:)-?\d+;')


def sql(db, query):
    out = subprocess.run(
        ["docker", "exec", CONTAINER, "mysql", "-uroot", "-proot", "--batch", "-N", db, "-e", query],
        capture_output=True, check=True,
    ).stdout.decode("utf-8", "replace")
    return [line.split("\t") for line in out.split("\n") if line != ""]


def dump(db, out):
    tables = [r[0] for r in sql(db, "SHOW TABLES")]
    data = {}
    for t in tables:
        if SKIP.match(t):
            continue
        cols = [r[0] for r in sql(db, "SHOW COLUMNS FROM `%s`" % t)]
        rows = sql(db, "SELECT * FROM `%s`" % t)
        data[t] = {"cols": cols, "rows": sorted(rows)}
    with open(out, "w") as f:
        json.dump(data, f, ensure_ascii=False)


def normalize(table, cols, rows):
    out = []
    for r in rows:
        d = dict(zip(cols, r))
        if table == "watchdog":
            d["wid"] = "*"
            d["hostname"] = "*"
            d["timestamp"] = "*"
        if table == "key_value" and d.get("name") == "system.javascript_parsed":
            continue
        d = {k: CTIME.sub(r"\1*;", v) for k, v in d.items()}
        if table == "key_value_expire":
            if d.get("collection") in ("form", "form_state"):
                continue
            d["expire"] = "*"
        out.append(json.dumps({k: UUID.sub("<uuid>", v) for k, v in d.items()}, ensure_ascii=False, sort_keys=True))
    return sorted(out)


def compare(base_f, php_f, rupal_f):
    base, php, rupal = (json.load(open(f)) for f in (base_f, php_f, rupal_f))
    names = sorted(set(php) | set(rupal))
    equal = total = changed = 0
    failed = False
    for t in names:
        a, b = php.get(t), rupal.get(t)
        if a is None or b is None:
            print("%-42s MISSING on %s" % (t, "php" if a is None else "rupal"))
            failed = failed or t not in INFO
            total += 1
            continue
        ra = normalize(t, a["cols"], a["rows"])
        rb = normalize(t, b["cols"], b["rows"])
        rbase = normalize(t, base[t]["cols"], base[t]["rows"]) if t in base else []
        touched = ra != rbase or rb != rbase
        kind = "info" if t in INFO else "table"
        if kind == "table":
            total += 1
            changed += touched
        if ra == rb:
            equal += kind == "table"
            if touched:
                print("%-42s equal (%d rows, changed by the journey)%s" % (t, len(ra), " [info]" if kind == "info" else ""))
            continue
        sa, sb = set(ra), set(rb)
        only_a, only_b = sorted(sa - sb), sorted(sb - sa)
        print("%-42s DIFF%s php %d rows, rupal %d rows; only php %d, only rupal %d" % (
            t, " [info]" if kind == "info" else "", len(ra), len(rb), len(only_a), len(only_b)))
        for x in only_a[:6]:
            print("   php:   %s" % x[:600])
        for x in only_b[:6]:
            print("   rupal: %s" % x[:600])
        failed = failed or kind == "table"
    print("tables equal: %d/%d (changed by the journey: %d)" % (equal, total, changed))
    return 1 if failed else 0


if __name__ == "__main__":
    if sys.argv[1] == "dump":
        dump(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "compare":
        sys.exit(compare(sys.argv[2], sys.argv[3], sys.argv[4]))
    else:
        sys.exit("usage: dbdump.py dump <db> <out.json> | compare <base> <php> <rupal>")
