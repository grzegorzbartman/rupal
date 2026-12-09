"""Turns the sentinel dump of options_forms.php into form templates
(the YAML from which modules/views_ui/src/data/options_forms.rs was drafted; the template language: modules/views_ui/src/form_tpl.rs).

  python3 options_forms.py <options_forms.json> <options_forms.yml>

Each "sent" form becomes a template: a string "@@opt.<path>@@" becomes
{$v: opt.<path>} (inside a longer string: {$concat: [...]}); the form paths
that change with a boolean option become {$v: opt.<path>} or {$not: ...},
an element that is only there for one value of the boolean gets `$if`.
The template resolved with the option defaults must give the "base" form
again; the script stops on the first difference.
"""
import json
import re
import sys

import yaml

SENT = re.compile(r"@@opt\.([^@]+)@@")


def tpl_string(s):
    parts = SENT.split(s)
    if len(parts) == 1:
        return s
    if len(parts) == 3 and parts[0] == "" and parts[2] == "":
        return {"$v": "opt." + parts[1]}
    out = []
    for i, p in enumerate(parts):
        if i % 2:
            out.append({"$v": "opt." + p})
        elif p:
            out.append(p)
    return {"$concat": out}


def convert(v):
    if isinstance(v, dict):
        out = {}
        for k, c in v.items():
            if SENT.search(str(k)):
                raise SystemExit("sentinel in a key: %r" % k)
            out[k] = convert(c)
        return out
    if isinstance(v, list):
        return [convert(c) for c in v]
    if isinstance(v, str):
        return tpl_string(v)
    return v


def get(tree, path):
    for k in path:
        if isinstance(tree, dict):
            tree = tree.get(str(k), tree.get(k)) if (str(k) in tree or k in tree) else None
        elif isinstance(tree, list) and isinstance(k, int) and k < len(tree):
            tree = tree[k]
        else:
            return None
    return tree


def setp(tree, path, value):
    for k in path[:-1]:
        tree = tree[str(k)] if isinstance(tree, dict) and str(k) in tree else tree[k]
    k = path[-1]
    if isinstance(tree, dict):
        tree[str(k) if str(k) in tree else k] = value
    else:
        tree[k] = value


def apply_bools(tpl, base, entry):
    defaults = entry["defaults"]
    for opt, paths in (entry["bools"] or {}).items():
        default = get(defaults, opt.split("."))
        for path in paths:
            here = get(base, path)
            if here is None:
                # Only there when the boolean is flipped: not in the template
                # (the flipped form is not dumped).
                raise SystemExit("element only with %s flipped: %r" % (opt, path))
            if isinstance(here, str) and here == ("1" if default else ""):
                # (string) $this->options[...]
                setp(tpl, path, {"$str": "opt." + opt})
            elif isinstance(here, bool) or here in (0, 1):
                if bool(here) == bool(default):
                    setp(tpl, path, {"$v": "opt." + opt})
                else:
                    setp(tpl, path, {"$not": "opt." + opt})
            elif isinstance(here, dict):
                # Only there for the default value.
                cond = ("!" if not default else "") + "opt." + opt
                node = get(tpl, path)
                node["$if"] = cond
            else:
                raise SystemExit("unhandled boolean %s at %r: %r" % (opt, path, here))


def lookup(v, path):
    for p in path.split("."):
        if isinstance(v, dict) and p in v:
            v = v[p]
        elif isinstance(v, list) and p.isdigit() and int(p) < len(v):
            v = v[int(p)]
        else:
            return None
    return v


def truthy(v):
    return v not in (None, False, 0, "", "0", [], {})


def resolve(t, opt):
    if isinstance(t, dict):
        if "$v" in t:
            return lookup({"opt": opt}, t["$v"])
        if "$t" in t:
            out = {"$t": t["$t"]}
            if "$args" in t:
                out["$args"] = resolve(t["$args"], opt)
            return out
        if "$m" in t:
            return t
        if "$str" in t:
            v = lookup({"opt": opt}, t["$str"])
            return "1" if v is True else "" if v in (None, False) else str(v)
        if "$not" in t:
            return not truthy(lookup({"opt": opt}, t["$not"]))
        if "$concat" in t:
            return "".join("" if r is None else str(r) for r in (resolve(p, opt) for p in t["$concat"]))
        if "$if" in t:
            c = t["$if"]
            neg = c.startswith("!")
            val = truthy(lookup({"opt": opt}, c.lstrip("!")))
            if val == neg:
                return None
        out = {}
        for k, c in t.items():
            if k == "$if":
                continue
            r = resolve(c, opt)
            if r is not None or c is None:
                out[k] = r
        return out
    if isinstance(t, list):
        return [resolve(c, opt) for c in t]
    return t


def first_diff(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        for k in list(a) + [k for k in b if k not in a]:
            d = first_diff(a.get(k), b.get(k), path + "/" + str(k))
            if d:
                return d
        return None
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            d = first_diff(x, y, path + "/" + str(i))
            if d:
                return d
        return None
    return None if a == b or (a in (None, "") and b in (None, "")) else "%s: %r != %r" % (path, a, b)


def entry_template(name, entry):
    tpl = convert(entry["sent"])
    apply_bools(tpl, entry["base"], entry)
    d = first_diff(entry["base"], resolve(tpl, entry["defaults"]))
    if d:
        raise SystemExit("%s: the template with the defaults differs: %s" % (name, d))
    return {"defaults": entry["defaults"], "form": tpl}


def main():
    src, dst = sys.argv[1:3]
    with open(src) as f:
        dump = json.load(f)
    out = {"handlers": {}, "plugins": {}}
    for group in ("handlers", "plugins"):
        for kind, entries in dump[group].items():
            out[group][kind] = {}
            for name, entry in entries.items():
                out[group][kind][name] = entry_template("%s %s" % (kind, name), entry)
    with open(dst, "w") as f:
        f.write(
            "# Generated by tests/fixtures/options_forms.php + options_forms.py from PHP Drupal "
            "12.0.0-rc1 (standard profile + the article type). Do not edit.\n"
        )
        yaml.safe_dump(out, f, sort_keys=False, width=1000, allow_unicode=True)


main()
