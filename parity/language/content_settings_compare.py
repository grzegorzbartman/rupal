"""Compare the form controls of two pages (outputs of content_settings_controls.py).

python3 -I content_settings_compare.py <php.json> <rupal.json>

Prints the controls that differ (name, kind, value, checked, disabled, the options and selected
options of a select) and the successful controls that differ; exits 1 on a difference.
"""
import json
import sys


def key(c):
    return (c.get("name"), c.get("kind"))


def view(c):
    out = {k: c.get(k) for k in ("value", "checked", "disabled", "options", "selected")
           if k in c}
    if c.get("kind") == "submit":
        out.pop("checked", None)
    return out


def main():
    php = json.load(open(sys.argv[1]))
    rupal = json.load(open(sys.argv[2]))
    a = [(key(c), view(c)) for c in php["controls"]]
    b = [(key(c), view(c)) for c in rupal["controls"]]
    da = dict(a)
    db = dict(b)
    diffs = 0
    for k, v in a:
        if k not in db:
            print("only PHP:", k, v)
            diffs += 1
        elif db[k] != v:
            print("differs:", k, "PHP", v, "Rupal", db[k])
            diffs += 1
    for k, v in b:
        if k not in da:
            print("only Rupal:", k, v)
            diffs += 1
    order = [k for k, _ in a] == [k for k, _ in b]
    sa = [tuple(x) for x in php["successful"]]
    sb = [tuple(x) for x in rupal["successful"]]
    equal_successful = sum(1 for x in sa if x in sb)
    print("controls: PHP %d, Rupal %d, equal %d; same order: %s" % (
        len(a), len(b), sum(1 for k, v in a if db.get(k) == v), order))
    print("successful controls: PHP %d, Rupal %d, equal %d/%d; same order: %s" % (
        len(sa), len(sb), equal_successful, len(sa), sa == sb))
    for x in sa:
        if x not in sb:
            print("successful only PHP:", x)
    for x in sb:
        if x not in sa:
            print("successful only Rupal:", x)
    sys.exit(1 if diffs or sa != sb else 0)


if __name__ == "__main__":
    main()
