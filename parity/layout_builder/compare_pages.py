"""Compares the pages of the PHP and Rupal runs of ui_journey.py.

python3 -I parity/layout_builder/compare_pages.py <pages dir> [--show N]

Masked: attribute order (sorted, as rupal-parity), random navigation id suffixes,
`form_build_id` values and their `data-drupal-selector`, `form_token` values, CSRF tokens
in URLs (`token=`), contextual link tokens and the node's `changed` time in contextual IDs,
UUIDs (numbered in order of appearance per page: the new components are random on both
sides). The `ajaxPageState.libraries`/`theme_token` of `drupalSettings` and the CSS/JS
aggregate URLs are kept.

Prints two counts: pages equal byte for byte after the masks, and pages equal once runs
of whitespace are collapsed to one space (the comparison of rupal-parity, which collapses
whitespace in text nodes). Each page that differs after the collapse prints its first
difference.
"""
import os
import re
import sys

UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
MASKS = [
    (re.compile(r'name="form_build_id" value="[^"]*"'), 'name="form_build_id" value="X"'),
    (re.compile(r'data-drupal-selector="form-[^"]*"'), 'data-drupal-selector="form-X"'),
    (re.compile(r'name="form_token" value="[^"]*"'), 'name="form_token" value="X"'),
    (re.compile(r"token=[A-Za-z0-9_-]{43}"), "token=X"),
    # random() suffixes of the navigation ids (scroll wrapper, menu links): new on each
    # render-cache miss on both sides (rupal-parity normalize_id()).
    (re.compile(r"(navigation-link--(?:[a-z0-9-]+-)?|admin-toolbar__scroll-wrapper-)\d{1,10}\b"), r"\1N"),
    # Contextual link tokens hash the (random) component UUID and the node's `changed` time
    # (the saves of the journey run at different seconds on both sides).
    (re.compile(r'data-contextual-token="[^"]*"'), 'data-contextual-token="X"'),
    (re.compile(r"(node=\d+:changed=)\d+"), r"\1T"),
]
TAG = re.compile(r"<([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s=>/]+(?:=\"[^\"]*\")?)+)\s*(/?)>")
ATTR = re.compile(r"[^\s=>/]+(?:=\"[^\"]*\")?")
SPACE = re.compile(r"\s+")


def sort_attributes(m):
    attrs = sorted(ATTR.findall(m.group(2)))
    return "<%s %s%s>" % (m.group(1), " ".join(attrs), m.group(3))


def normalize(page):
    for pattern, repl in MASKS:
        page = pattern.sub(repl, page)
    # Attribute order, as the parity harness (rupal-parity normalize: "Sort HTML attributes";
    # the navigation menu links print `data-drupal-link-system-path` before `class`).
    page = TAG.sub(sort_attributes, page)
    names = {}

    def mask(m):
        names.setdefault(m.group(0), "U%d" % (len(names) + 1))
        return names[m.group(0)]

    return UUID.sub(mask, page)


def main():
    d = sys.argv[1]
    show = int(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[2] == "--show" else 300
    php = sorted(f for f in os.listdir(d) if f.startswith("php-"))
    exact = 0
    collapsed = 0
    whitespace_only = []
    for f in php:
        r = os.path.join(d, "rupal-" + f[4:])
        if not os.path.exists(r):
            print("missing", r)
            continue
        a = normalize(open(os.path.join(d, f)).read())
        b = normalize(open(r).read())
        if a == b:
            exact += 1
            collapsed += 1
            continue
        a = SPACE.sub(" ", a)
        b = SPACE.sub(" ", b)
        if a == b:
            collapsed += 1
            whitespace_only.append(f[4:])
            continue
        n = 0
        while n < min(len(a), len(b)) and a[n] == b[n]:
            n += 1
        print("== %s differs at %d" % (f[4:], n))
        print("  php  :", repr(a[max(0, n - 120):n + show]))
        print("  rupal:", repr(b[max(0, n - 120):n + show]))
    if whitespace_only:
        print("whitespace only:", " ".join(whitespace_only))
    print("%d/%d pages equal byte for byte" % (exact, len(php)))
    print("%d/%d pages equal with whitespace collapsed" % (collapsed, len(php)))


if __name__ == "__main__":
    main()
