"""Compare two outputs of content_settings_journey.py (PHP and Rupal).

python3 -I content_settings_rows.py <php.json> <rupal.json>

Per step: the status, the redirect path, the messages. Config: every
`language.content_settings.*` row field by field (the whole data, `uuid` and `_core` masked);
for `core.base_field_override.*` and `field.field.*` the fields that the step changed against
the start (the sites' own field labels and settings differ: Rupal's demo config has Rupal's
values), and the whole data of a row that the step created (`uuid` masked). Table
columns: the columns each step added. Prints n/n equal and every difference.
"""
import json
import re
import sys

MASK = ("uuid", "_core")


def flat(v, prefix=""):
    out = {}
    if isinstance(v, dict):
        if not v:
            out[prefix] = {}
        for k, x in v.items():
            if prefix == "" and k in MASK:
                continue
            out.update(flat(x, prefix + "/" + k))
    elif isinstance(v, list):
        if not v:
            out[prefix] = []
        for i, x in enumerate(v):
            out.update(flat(x, prefix + "/" + str(i)))
    else:
        out[prefix] = v
    return out


def delta(start, now):
    """name -> {path: value} of the changes (None value: removed path); 'NEW' rows whole."""
    out = {}
    for name, data in now.items():
        if name not in start:
            out[name] = ("new", flat(data))
            continue
        a, b = flat(start[name]), flat(data)
        d = {p: b.get(p) for p in set(a) | set(b) if a.get(p) != b.get(p)}
        if d:
            out[name] = ("changed", d)
    for name in start:
        if name not in now:
            out[name] = ("deleted", {})
    return out


def main():
    php = json.load(open(sys.argv[1]))
    rupal = json.load(open(sys.argv[2]))
    total = equal = 0
    lines = []

    def check(label, a, b):
        nonlocal total, equal
        total += 1
        if a == b:
            equal += 1
        else:
            lines.append("DIFF %s\n  PHP   %s\n  Rupal %s" % (label, a, b))

    php_start, rupal_start = php[0], rupal[0]
    for p, r in zip(php[1:], rupal[1:]):
        s = p["step"]
        check(s + ": status", p["status"], r["status"])
        loc = lambda x: re.sub(r"^https?://[^/]+", "", x or "")
        check(s + ": redirect", loc(p["location"]), loc(r["location"]))
        check(s + ": messages", p["messages"], r["messages"])
        # language.content_settings.*: whole rows.
        names = sorted(n for n in set(p["config"]) | set(r["config"])
                       if n.startswith("language.content_settings."))
        for n in names:
            check(s + ": " + n, flat(p["config"].get(n, {})), flat(r["config"].get(n, {})))
        # Field configs: the step's changes.
        dp = delta(php_start["config"], p["config"])
        dr = delta(rupal_start["config"], r["config"])
        for n in sorted(set(dp) | set(dr)):
            if n.startswith("language.content_settings."):
                continue
            a, b = dp.get(n), dr.get(n)
            for path in sorted(set((a or ("", {}))[1]) | set((b or ("", {}))[1])):
                check("%s: %s %s" % (s, n, path), (a[0], a[1].get(path)) if a else None,
                      (b[0], b[1].get(path)) if b else None)
        # Columns added to the entity tables.
        for t in sorted(p["columns"]):
            added_p = [c for c in p["columns"][t] if c not in php_start["columns"].get(t, [])]
            added_r = [c for c in r["columns"].get(t, []) if c not in rupal_start["columns"].get(t, [])]
            check("%s: columns added to %s" % (s, t), added_p, added_r)
    print("\n".join(lines))
    print("%d/%d equal" % (equal, total))
    sys.exit(0 if equal == total else 1)


if __name__ == "__main__":
    main()
