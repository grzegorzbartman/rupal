"""The page checks of journey13.sh, after the journey:

  journey13_pages.py <php base> <rupal base> <out dir>

1. the tag autocomplete JSON (`views_ui.autocomplete`) for a few inputs: byte-equal;
2. the saved view's page `/vp-journey13` with the grouped filter and the exposed sort
   (no input, each group item, each sort order): the row values (the text of the table
   cells) equal, and the exposed form's sort elements (`sort_by`, `sort_order` options)
   equal. PHP's page is Claro/Olivero HTML and Rupal's its own: only values are
   compared. Logs in as admin (JOURNEY_HOST: the scratch site), logs out in `finally`.
"""
import html
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "journeys", "node"))
from nform_client import Client  # noqa: E402

php_base, rupal_base, out = sys.argv[1:4]

AUTOCOMPLETE = ["jour", "DEF", "", "zzz", "a"]
PAGES = [
    "/vp-journey13",
    "/vp-journey13?th=1",
    "/vp-journey13?th=2",
    "/vp-journey13?th=3",
    "/vp-journey13?th=All",
    "/vp-journey13?sort_by=created&sort_order=ASC",
    "/vp-journey13?sort_by=created&sort_order=DESC&th=2",
]


def cells(page):
    """The text of the table body cells, row by row."""
    m = re.search(r"<table\b.*?</table>", page, re.S)
    if not m:
        return None
    body = re.search(r"<tbody\b.*?</tbody>", m.group(0), re.S)
    rows = []
    for tr in re.findall(r"<tr\b.*?</tr>", body.group(0) if body else "", re.S):
        row = []
        for td in re.findall(r"<td\b[^>]*>(.*?)</td>", tr, re.S):
            text = html.unescape(re.sub(r"<[^>]+>", " ", td))
            row.append(" ".join(text.split()))
        rows.append(row)
    return rows


def select_options(page, name):
    m = re.search(r'<select\b[^>]*name="%s"[^>]*>(.*?)</select>' % re.escape(name), page, re.S)
    if not m:
        return None
    return [
        (v, " ".join(html.unescape(re.sub(r"<[^>]+>", "", t)).split()))
        for v, t in re.findall(r'<option\b[^>]*value="([^"]*)"[^>]*>(.*?)</option>', m.group(1), re.S)
    ]


def collect(base):
    c = Client(base)
    c.login()
    try:
        res = {"autocomplete": {}, "pages": {}}
        for q in AUTOCOMPLETE:
            st, h, body = c.get("/admin/views/ajax/autocomplete/tag?q=" + q)
            res["autocomplete"][q] = [st, body]
        for p in PAGES:
            st, h, page = c.get(p)
            res["pages"][p] = {
                "status": st,
                "rows": cells(page),
                "sort_by": select_options(page, "sort_by"),
                "sort_order": select_options(page, "sort_order"),
                "th": select_options(page, "th"),
            }
        return res
    finally:
        c.logout()


php = collect(php_base)
rupal = collect(rupal_base)
with open(os.path.join(out, "pages.json"), "w") as f:
    json.dump({"php": php, "rupal": rupal}, f, indent=1)
bad = 0
n = 0
for q in AUTOCOMPLETE:
    n += 1
    if php["autocomplete"][q] != rupal["autocomplete"][q]:
        bad += 1
        print("autocomplete %r differs:\n  php   %r\n  rupal %r" % (q, php["autocomplete"][q], rupal["autocomplete"][q]))
for p in PAGES:
    for k in ("status", "rows", "sort_by", "sort_order", "th"):
        n += 1
        if php["pages"][p][k] != rupal["pages"][p][k]:
            bad += 1
            print("%s %s differs:\n  php   %r\n  rupal %r" % (p, k, php["pages"][p][k], rupal["pages"][p][k]))
print("journey13 pages: %d/%d equal" % (n - bad, n))
sys.exit(1 if bad else 0)
