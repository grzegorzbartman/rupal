"""Compare the AJAX responses of journey.js.

Usage: python3 -I compare.py <out dir> [step ...]

Steps default to `open insert update` (journey.js); upload.js writes
`open upload save insert update` (revision 4: the add form). The side
names in file names and typed values (`upload-php.png`, `Alt rupal`) and
the IDs of the saved media item and of the uploaded file are masked too.

For `open` (openMediaLibrary: the modal dialog) and `insert` (Insert
selected), the commands of <out>/php-*.json and <out>/rupal-*.json are
compared one by one, the dialog HTML line by line. Masked: random
`Html::getUniqueId()` suffixes (`--` + 11 characters) and the selectors
made from them, build IDs, form tokens, the view DOM ID, the compressed
`ajaxPageState.libraries` (compared as a set of names after
decompression). Prints `n/n equal` per response; exit code 1 on a difference.
"""

import base64
import difflib
import json
import os
import re
import sys
import zlib

out = sys.argv[1]


def norm(text):
    # Build IDs first: a random build ID can contain `--` and 11 more
    # characters, which the random ID suffix mask below would cut.
    text = re.sub(r'(?<=")form-[A-Za-z0-9_-]{43}(?=")', "FORM_BUILD_ID", text)
    text = re.sub(r"(upload-|Alt |ML upload )(php|rupal)", r"\1SIDE", text)
    text = re.sub(r"(itok=)[A-Za-z0-9_-]{8}", r"\1ITOK", text)
    text = re.sub(r'(\[fids\]" value=")\d+', r"\1FID", text)
    if MEDIA_ID:
        text = re.sub(
            rf'(select-form-|select_form\[|value="|value=|^\s*"){MEDIA_ID}(?![0-9])',
            r"\1MID", text, flags=re.M)
    # The lower-cased selector of an ID with a random suffix:
    # `edit-upload-upload-zkzuhm2iass` for `edit-upload-upload--zKzUHm2iASs`.
    for rand in set(re.findall(r"--([A-Za-z0-9_-]{11})(?=--|[^A-Za-z0-9_-])", text)):
        # Html::getId(): lower case, `_` to `-`, repeated `-` collapsed.
        low = re.sub(r"-+", "-", rand.lower().replace("_", "-")).strip("-")
        # Not the ID itself (`--t8wc65r267c"`: an all lower-case suffix).
        text = re.sub(rf'(?<=[a-z0-9])-{re.escape(low)}"', '-r"', text)
    text = re.sub(r"--[A-Za-z0-9_-]{11}(?=--|[^A-Za-z0-9_-])", "--R", text)
    # The aggregate URLs: `include`/`exclude` as sorted library names.
    text = re.sub(
        r"(include|exclude)=([A-Za-z0-9_-]+)",
        lambda m: f"{m.group(1)}=" + "+".join(libraries(m.group(2))),
        text,
    )
    for a, b in [
        (r'data-drupal-selector="form-[a-z0-9-]+"', 'data-drupal-selector="FORM_BUILD_ID"'),
        (r'(data-drupal-selector="[a-z0-9-]+?)-[a-z0-9-]{9,11}(" type="hidden" name="form_(?:token|id)")', r"\1-r\2"),
        (r'(?<=")form-[A-Za-z0-9_-]{43}(?=")', "FORM_BUILD_ID"),
        (r'(name="form_token" value=")[A-Za-z0-9_-]{43}', r"\1TOKEN"),
        (r"js-view-dom-id-[0-9a-f]{64}", "js-view-dom-id-X"),
        (r"views_dom_id:[0-9a-f]{64}", "views_dom_id:X"),
        (r'"view_dom_id": ?"[0-9a-f]{64}"', '"view_dom_id": "X"'),
    ]:
        text = re.sub(a, b, text)
    return text


def saved_media_id(side):
    """The ID of the media item that upload.js saved (`updateMediaLibrarySelection`)."""
    try:
        for c in json.load(open(os.path.join(out, f"{side}-save.json"), encoding="utf-8")):
            if c.get("command") == "updateMediaLibrarySelection":
                return str(c["mediaIds"][0])
    except (OSError, ValueError, KeyError, IndexError):
        pass
    return None


MEDIA_ID = None


def libraries(value):
    raw = base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))
    return sorted(zlib.decompress(raw).decode().split(","))


def command(c):
    c = dict(c)
    if c.get("command") == "settings":
        settings = c["settings"]
        page_state = settings.get("ajaxPageState", {})
        if "libraries" in page_state:
            page_state["libraries"] = libraries(page_state["libraries"])
        # The `ajax` settings keyed by element IDs with random suffixes:
        # compared as a list in their order (sorting the masked keys would
        # depend on the random suffixes).
        if isinstance(settings.get("ajax"), dict):
            settings["ajax"] = [[k, v] for k, v in settings["ajax"].items()]
    data = c.pop("data", None)
    if not isinstance(data, str):
        data = json.dumps(data, sort_keys=True, indent=1)
    return norm(json.dumps(c, sort_keys=True, indent=1)), norm(data)


failed = False
for name in sys.argv[2:] or ["open", "insert", "update"]:
    sides = {}
    for side in ["php", "rupal"]:
        path = os.path.join(out, f"{side}-{name}.json")
        try:
            sides[side] = json.load(open(path, encoding="utf-8"))
        except (OSError, ValueError) as e:
            sides[side] = None
            print(f"{name}: {side}: {e}")
    if not sides["php"] or not sides["rupal"]:
        failed = True
        continue
    php, rupal = sides["php"], sides["rupal"]
    equal = 0
    for i in range(max(len(php), len(rupal))):
        MEDIA_ID = saved_media_id("php")
        a = command(php[i]) if i < len(php) else ("(none)", None)
        MEDIA_ID = saved_media_id("rupal")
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
                print("\n".join(diff[:80]))
    print(f"{name}: {equal}/{max(len(php), len(rupal))} commands equal")
sys.exit(1 if failed else 0)
