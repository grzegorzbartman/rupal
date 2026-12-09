"""Prints PHP values of a JSON dump as Rupal `Val` constants, for additions to the drafted declarations of src/data/:

  python3 -I val_source.py <dump.json> <dotted path> <CONST_NAME> [...]

Each (path, name) pair becomes `const NAME: Val = ...;`. Used for the option
defaults and definitions of the field plugins (field_forms.php's `defaults.<plugin>`, `definitions.<plugin>`).
"""
import json
import re
import sys


def lit(s):
    # Rust's escape of a control character is \u{..}, JSON's \u00..
    return re.sub(r"\\u([0-9a-f]{4})", lambda m: "\\u{%x}" % int(m.group(1), 16),
                  json.dumps(s, ensure_ascii=False))


def val(v, indent=0):
    pad = "    " * (indent + 1)
    end = "    " * indent
    if v is None:
        return "Null"
    if isinstance(v, bool):
        return "Bool(true)" if v else "Bool(false)"
    if isinstance(v, int):
        return "Int(%d)" % v
    if isinstance(v, float):
        return "Float(%r)" % v
    if isinstance(v, str):
        return "Str(%s)" % lit(v)
    if isinstance(v, dict) and set(v) == {"$markup"}:
        return "Str(%s)" % lit(v["$markup"])
    if isinstance(v, list):
        if not v:
            return "List(&[])"
        return "List(&[\n" + "".join(pad + val(x, indent + 1) + ",\n" for x in v) + end + "])"
    if isinstance(v, dict):
        if not v:
            return "Map(&[])"
        return "Map(&[\n" + "".join(
            pad + "(" + lit(str(k)) + ", " + val(x, indent + 1) + "),\n" for k, x in v.items()
        ) + end + "])"
    raise SystemExit("unsupported %r" % (v,))


def main():
    dump = json.load(open(sys.argv[1]))
    args = sys.argv[2:]
    for path, name in zip(args[::2], args[1::2]):
        v = dump
        for k in path.split("."):
            v = v[k]
        print("const %s: Val = %s;\n" % (name, val(v)))


main()
