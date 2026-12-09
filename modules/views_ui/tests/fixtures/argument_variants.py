"""The argument options forms as
differences from the `node_nid` form (the dump of options_forms.php, through
options_forms.py): for each argument plugin of revision 10, the list of
[op, path, value] (`-` a key only in node_nid's, `+` a key only in the
plugin's, `~` a changed value). tests/argument_variants.rs checks that the
forms Rupal derives from node_nid's (handler_options::argument) differ in
exactly these places.

  python3 options_forms.py options_forms.json options_forms.yml
  python3 argument_variants.py options_forms.yml argument_variants.json
"""
import json
import sys

import yaml

PLUGINS = [
    "date", "date_fulldate", "date_year_month", "date_year", "date_month", "date_day",
    "date_week", "node_type", "string", "entity_target_id".
    "taxonomy_index_tid", "many_to_one",
]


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
    forms = yaml.safe_load(open(src))["handlers"]["argument"]
    out = {p: diff(forms["node_nid"], forms[p]) for p in PLUGINS}
    with open(dst, "w") as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
        f.write("\n")


main()
