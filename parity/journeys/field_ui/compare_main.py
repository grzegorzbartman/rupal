"""Compare the <main> captures of two capture.py runs: python3 -I compare_main.py <php dir> <rupal dir> [--diff]

Masks what changes per request (form build IDs, form tokens, CSRF `token=` query values,
big_pipe placeholder IDs) and prints one line per page: equal or the number of differing lines.
"""
import difflib
import os
import re
import sys


def norm(text):
    text = re.sub(r"\?token=[A-Za-z0-9_-]+", "?token=TOKEN", text)
    text = re.sub(r'data-big-pipe-placeholder-id="[^"]*"', 'data-big-pipe-placeholder-id="X"', text)
    return text


def main():
    a, b = sys.argv[1], sys.argv[2]
    show = "--diff" in sys.argv
    for name in sorted(os.listdir(a)):
        if not name.endswith(".main.html"):
            continue
        pa, pb = os.path.join(a, name), os.path.join(b, name)
        if not os.path.exists(pb):
            print("MISSING", name)
            continue
        x = norm(open(pa).read()).splitlines()
        y = norm(open(pb).read()).splitlines()
        if x == y:
            print("EQUAL  ", name)
            continue
        d = [l for l in difflib.unified_diff(x, y, "php", "rupal", lineterm="", n=1)]
        print("DIFF   ", name, len([l for l in d if l[:1] in "+-" and l[:3] not in ("+++", "---")]), "lines")
        if show:
            print("\n".join(d[:80]))


if __name__ == "__main__":
    main()
