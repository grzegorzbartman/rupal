"""The fixture of tests/field_forms_golden.rs
from the dump of field_forms.php:

  python3 -I field_forms.py <field_forms dump.json> field_forms.json

The `standard` field plugin's form (FieldPluginBase::buildOptionsForm()
alone) is kept whole; every other case is the list of its differences from
it (and the order of its top-level keys, `keys`) ([op, path, value]: `-` a key only in the standard form, `+` a key only
in the case's, `~` a changed value, the same diff as
argument_variants.py). A callable [class, method] is "::method"; the time
zone options of the `date` plugin are "$timezones" (the list once, under
`timezones`).
"""
import json
import re
import sys

CLASS = re.compile(r"^[A-Za-z_\\]+$")


def plain(v):
    if isinstance(v, list):
        if len(v) == 2 and all(isinstance(x, str) for x in v) and "\\" in v[0] and CLASS.match(v[0]):
            return "::" + v[1]
        return [plain(x) for x in v]
    if isinstance(v, dict):
        return {k: plain(x) for k, x in v.items()}
    return v


def diff(x, y, path=""):
    out = []
    if isinstance(x, dict) and isinstance(y, dict):
        for k in list(x) + [k for k in y if k not in x]:
            p = path + "/" + str(k)
            if k not in x:
                out.append(["+", p, y[k]])
            elif k not in y:
                out.append(["-", p, None])
            else:
                out += diff(x[k], y[k], p)
        return out
    if isinstance(x, list) and isinstance(y, list) and len(x) == len(y):
        for i, (a, b) in enumerate(zip(x, y)):
            out += diff(a, b, path + "/" + str(i))
        return out
    return [] if x == y else [["~", path, y]]


def main():
    src, dst = sys.argv[1:3]
    dump = json.load(open(src))
    timezones = None
    cases = {}
    for name, case in dump["cases"].items():
        form = plain(case["form"])
        tz = form.get("timezone")
        if isinstance(tz, dict) and "#options" in tz:
            if timezones is not None and timezones != tz["#options"]:
                raise SystemExit("two time zone lists")
            timezones = tz["#options"]
            tz["#options"] = "$timezones"
        case["form"] = form
        cases[name] = case
    standard = cases["standard"]["form"]
    out = {
        "facts": {k: dump[k] for k in ("view", "rewrite_elements", "request_time", "timezone", "date_formats")},
        "timezones": timezones,
        "standard": standard,
        "cases": {
            name: {
                "plugin": c["plugin"],
                "item": c["item"],
                "definition": c["definition"],
                "diff": diff(standard, c["form"]),
                "keys": list(c["form"]),
            }
            for name, c in cases.items()
            if name != "standard"
        },
    }
    with open(dst, "w") as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
        f.write("\n")


main()
