"""The row values of the page check:
PHP's pages (the scratch site on its themes) and Rupal's (the copy on
Rupal's themes) of the views `rupal_v11` and `rupal_v11_users`. The markup
differs; the values compared are the text and the links of
each field of each row, the grid cells and their widths, the summary links
and counts, the feed items, the number of user rows.

  python3 pages_compare.py <php base URL> <php host> <rupal base URL>
"""
import re
import sys
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from html import unescape
from html.parser import HTMLParser

VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}


class Node:
    def __init__(self, tag, attrs, parent):
        self.tag, self.attrs, self.parent, self.children = tag, dict(attrs), parent, []

    def classes(self):
        return (self.attrs.get("class") or "").split()

    def text(self, skip=lambda n: False):
        out = []
        for c in self.children:
            if isinstance(c, str):
                out.append(c)
            elif not skip(c):
                out.append(c.text(skip))
        return "".join(out)

    def walk(self):
        for c in self.children:
            if isinstance(c, Node):
                yield c
                yield from c.walk()


class Tree(HTMLParser):
    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.root = Node("root", [], None)
        self.cur = self.root
        self.feed(html)

    def handle_starttag(self, tag, attrs):
        n = Node(tag, attrs, self.cur)
        self.cur.children.append(n)
        if tag not in VOID:
            self.cur = n

    def handle_endtag(self, tag):
        n = self.cur
        while n is not None and n.tag != tag:
            n = n.parent
        if n is not None and n.parent is not None:
            self.cur = n.parent

    def handle_data(self, data):
        self.cur.children.append(data)


def norm(s):
    return " ".join(unescape(s).split())


def fetch(base, path, host=None):
    req = urllib.request.Request(base + path, headers={"Host": host} if host else {})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    with opener.open(req) as r:
        return r.read().decode("utf-8")


def hrefs(node):
    return [urllib.parse.urlsplit(a.attrs.get("href", ""))._replace(scheme="", netloc="").geturl()
            for a in node.walk() if a.tag == "a"]


def field_rows(html, row_class, field_prefix, skip):
    out = []
    for row in Tree(html).root.walk():
        if row_class not in row.classes():
            continue
        cells = {}
        for f in row.walk():
            for c in f.classes():
                if c.startswith(field_prefix):
                    cells[c[len(field_prefix):]] = (norm(f.text(skip)), hrefs(f))
        out.append(cells)
    return out


def php_fields(html):
    return field_rows(html, "views-row", "views-field-", lambda n: "views-label" in n.classes())


def rupal_fields(html):
    return field_rows(html, "r-view__row", "r-view__field--", lambda n: "r-view__label" in n.classes())


def grid_cells(html, cell_class):
    out = []
    for n in Tree(html).root.walk():
        if cell_class in n.classes():
            out.append((norm(n.text()), n.attrs.get("style", "")))
    return out


def summary(html, prefix):
    tree = Tree(html)
    out = []
    for a in tree.root.walk():
        if a.tag == "a" and a.attrs.get("href", "").startswith(prefix):
            # The count follows the link: "(N)".
            siblings = a.parent.children
            after = siblings[siblings.index(a) + 1:]
            text = "".join(c if isinstance(c, str) else c.text() for c in after)
            m = re.search(r"\((\d+)\)", text)
            out.append((norm(a.text()), a.attrs["href"], m.group(1) if m else None))
    return out


def feed(xml):
    root = ET.fromstring(xml)
    out = []
    for item in root.iter("item"):
        row = {}
        for child in item:
            tag = child.tag.replace("{http://purl.org/dc/elements/1.1/}", "dc:")
            text = (child.text or "").strip()
            if tag in ("link", "guid"):
                text = urllib.parse.urlsplit(text).path
            row[tag] = text
            if child.attrib:
                row[tag + "@"] = dict(child.attrib)
        out.append(row)
    return out


def main():
    php, host, rupal = sys.argv[1:4]
    total = equal = 0

    def check(name, a, b):
        nonlocal total, equal
        total += 1
        if a == b:
            equal += 1
            print(f"  equal  {name}")
        else:
            print(f"  DIFF   {name}\n    php:   {a}\n    rupal: {b}")

    p = php_fields(fetch(php, "/v11/fields", host))
    r = rupal_fields(fetch(rupal, "/v11/fields"))
    check("fields: rows", len(p), len(r))
    cells = 0
    for i, (pr, rr) in enumerate(zip(p, r)):
        for k in sorted(set(pr) | set(rr)):
            a, b = pr.get(k), rr.get(k)
            # PHP prints the destination of the page, Rupal the same path.
            check(f"fields: row {i} {k}", a, b)
            cells += 1
    check("grid: cells", grid_cells(fetch(php, "/v11/grid", host), "views-col"),
          grid_cells(fetch(rupal, "/v11/grid"), "r-grid-table__cell"))
    for path in ("/v11/archive", "/v11/types"):
        check(f"summary {path}", summary(fetch(php, path, host), path + "/"),
              summary(fetch(rupal, path), path + "/"))
    pf, rf = feed(fetch(php, "/v11/rss.xml", host)), feed(fetch(rupal, "/v11/rss.xml"))
    check("feed: items", len(pf), len(rf))
    for i, (a, b) in enumerate(zip(pf, rf)):
        check(f"feed: item {i}", a, b)
    pu = len(re.findall(r'class="views-row"', fetch(php, "/v11/users", host)))
    ru = len(re.findall(r'class="r-view__row"', fetch(rupal, "/v11/users")))
    check("users: rows", pu, ru)
    print(f"{equal}/{total} equal ({cells} field cells)")
    sys.exit(0 if equal == total else 1)


main()
