#!/usr/bin/env python3
"""Compares two outputs of delete_journey.py (PHP, Rupal): per step the
status, the redirect, the messages and each row set. Nothing is masked: both
sides start from the same database dump. Prints "n/n equal" and the
differences.

Usage: compare_delete.py <php.json> <rupal.json>
"""

import json
import sys

php = json.load(open(sys.argv[1]))
rust = json.load(open(sys.argv[2]))
total = equal = 0
for a, b in zip(php, rust):
    parts = [("status", a["status"], b["status"]),
             ("location", a["location"], b["location"]),
             ("messages", a["messages"], b["messages"])]
    parts += [(k, a["rows"][k], b["rows"].get(k)) for k in a["rows"]]
    for name, x, y in parts:
        total += 1
        if x == y:
            equal += 1
        else:
            print("DIFF %s %s" % (a["step"], name))
            if isinstance(x, list) and isinstance(y, list):
                for row in x:
                    if row not in y:
                        print("  php only:  ", str(row)[:600])
                for row in y:
                    if row not in x:
                        print("  rupal only:", str(row)[:600])
            else:
                print("  php:  ", x)
                print("  rupal:", y)
print("%d/%d equal (%d steps)" % (equal, total, len(php)))
sys.exit(0 if equal == total and len(php) == len(rust) else 1)
