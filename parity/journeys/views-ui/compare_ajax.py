"""Compare the AJAX responses of ajax.py.

Usage: python3 -I compare_ajax.py <php dir> <rupal dir>

The NN-*.json files of both folders are compared in order, command by command; the
`data` HTML line by line. Masked (the rules of parity/journeys/media-library/compare.py): random `Html::getUniqueId()` suffixes (`--` + 11 characters) and the selectors
made from them, build IDs, form tokens, the compressed `ajaxPageState.libraries`
(compared as a set of library names). Prints `n/n equal` per response; exit code 1 on a
difference.
"""

import base64
import difflib
import json
import os
import re
import sys
import zlib

php_dir, rupal_dir = sys.argv[1:3]


def libraries(value):
    raw = base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))
    return sorted(zlib.decompress(raw).decode().split(","))


def norm(text):
    rands = set(re.findall(r"--([A-Za-z0-9_-]{11})(?=--|[^A-Za-z0-9_-])", text))
    text = re.sub(r"--[A-Za-z0-9_-]{11}(?=--|[^A-Za-z0-9_-])", "--R", text)
    for rand in rands:
        low = re.sub(r"-+", "-", rand.lower().replace("_", "-")).strip("-")
        text = text.replace(f'-{low}"', '-r"')
    for a, b in [
        (r'data-drupal-selector="form-[a-z0-9-]+"', 'data-drupal-selector="FORM_BUILD_ID"'),
        (r'(data-drupal-selector="[a-z0-9-]+?)-[a-z0-9-]{9,11}(" type="hidden" name="form_(?:token|id)")', r"\1-r\2"),
        (r'(?<=")form-[A-Za-z0-9_-]{43}(?=")', "FORM_BUILD_ID"),
        (r'(name="form_token" value=")[A-Za-z0-9_-]{43}', r"\1TOKEN"),
    ]:
        text = re.sub(a, b, text)
    return text


def command(c):
    c = dict(c)
    if c.get("command") == "settings":
        page_state = c["settings"].get("ajaxPageState", {})
        if "libraries" in page_state:
            page_state["libraries"] = libraries(page_state["libraries"])
        page_state.pop("theme_token", None)
    data = c.pop("data", None)
    if not isinstance(data, str):
        data = json.dumps(data, sort_keys=True, indent=1)
    return norm(json.dumps(c, sort_keys=True, indent=1)), norm(data)


failed = False
names = sorted(f for f in os.listdir(php_dir) if f.endswith(".json"))
for name in names:
    try:
        php = json.load(open(os.path.join(php_dir, name), encoding="utf-8"))
        rupal = json.load(open(os.path.join(rupal_dir, name), encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"{name}: {e}")
        failed = True
        continue
    equal = 0
    for i in range(max(len(php), len(rupal))):
        a = command(php[i]) if i < len(php) else ("(none)", None)
        b = command(rupal[i]) if i < len(rupal) else ("(none)", None)
        if a == b:
            equal += 1
            continue
        failed = True
        print(f"{name} command {i}:")
        for x, y in [(a[0], b[0]), (a[1], b[1])]:
            if x != y:
                diff = list(difflib.unified_diff(
                    (x or "").splitlines(), (y or "").splitlines(), "php", "rupal", lineterm="", n=1))
                print("\n".join(diff[:60]))
    print(f"{name}: {equal}/{max(len(php), len(rupal))} commands equal")
sys.exit(1 if failed else 0)
