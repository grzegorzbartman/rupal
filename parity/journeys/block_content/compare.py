"""Compares two content block journey results (journey.py) step by step.

python3 -I compare.py <php.json> <rupal.json>
Prints EQUAL or the differing keys of each step; exit status 1 on a difference.
"""
import json
import sys


def flat(prefix, v, out):
    if isinstance(v, dict):
        for k in sorted(v):
            flat(prefix + "." + k, v[k], out)
    elif isinstance(v, list):
        for i, x in enumerate(v):
            flat("%s[%d]" % (prefix, i), x, out)
    else:
        out[prefix] = v
    return out


def main():
    php, rupal = (json.load(open(p)) for p in sys.argv[1:3])
    status = 0
    for a, b in zip(php, rupal):
        fa, fb = flat("", a, {}), flat("", b, {})
        diff = [k for k in sorted(set(fa) | set(fb)) if fa.get(k) != fb.get(k)]
        print("%-10s %s" % (a["step"], "EQUAL" if not diff else "DIFF"))
        for k in diff:
            print("   %s: php=%r rupal=%r" % (k, fa.get(k), fb.get(k)))
            status = 1
    if len(php) != len(rupal):
        print("step count differs")
        status = 1
    sys.exit(status)


if __name__ == "__main__":
    main()
