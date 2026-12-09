#!/usr/bin/env python3
"""The default image of an image field, one side.

    default_image_journey.py --base <url> --host <host> --out <report.json> [--php-site <sites dir>]

Needs a `standard` site whose `article` has `field_image` (`image_image` widget, preview style
`thumbnail`) with the field's `default_image` (`fallback.png`, alt "Field default", 40x30) and the
storage's (`storage.png`, alt "Storage default"), and the `image` formatter without a style on the
default view display. PHP side: a scratch site only: `settings-setup.php`, then
`default-image-setup.php`; with `--php-site` the script refuses to run unless
`<docroot>/sites/<dir>` exists. Rupal side: `crates/rupal-cli/tests/image_forms.rs`
`image_field_default_image_like_php` sets the same config and asserts the facts this records;
`--sqlite <db.sqlite>` runs the script against `rupal serve` of such a site.

Records: (1) the add form: status and the preview `<img>` of the empty widget (the path after
the files directory, the style, `width`, `height`); (2) Save of a node without an image:
status, the `node__field_image` row count; (3) the node page as admin and as anonymous: the
`<img>` of the field (file path, `alt`, `width`, `height`, `title`), whether `storage.png`
appears.
"""

import argparse
import json
import os
import re
import sys

import requests


def attrs(tag):
    return dict(re.findall(r'([\w-]+)="([^"]*)"', tag))


def hidden(html, form_id):
    start = html.find(f'value="{form_id}"')
    form = html[html.rfind("<form", 0, start):html.find("</form>", start)]
    return dict(re.findall(r'name="(form_build_id|form_token|form_id)" value="([^"]*)"', form))


def image(tag):
    a = attrs(tag)
    src = a.get("src", "")
    path = re.sub(r"^.*?/(styles/|default_images/)", r"\1", src.split("?")[0])
    return {"path": path, "alt": a.get("alt"), "width": a.get("width"),
            "height": a.get("height"), "title": a.get("title")}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--php-site")
    ap.add_argument("--docroot", default="/home/dev/rupal-ref/web")
    a = ap.parse_args()
    if a.php_site and not os.path.isdir(os.path.join(a.docroot, "sites", a.php_site)):
        sys.exit(f"refused: sites/{a.php_site} does not exist")
    s = requests.Session()
    s.trust_env = False
    s.headers["Host"] = a.host
    page = s.get(a.base + "/user/login").text
    r = s.post(a.base + "/user/login", data={**hidden(page, "user_login_form"), "name": "admin",
                                             "pass": "admin", "op": "Log in"}, allow_redirects=False)
    assert r.status_code in (302, 303), r.status_code
    report = {}
    r = s.get(a.base + "/node/add/article")
    previews = [image(t) for t in re.findall(r"<img\b[^>]*>", r.text) if "default_images/" in t]
    report["add_form"] = {"status": r.status_code, "previews": previews}
    data = {**hidden(r.text, "node_article_form"), "title[0][value]": "No picture", "op": "Save"}
    # The anonymous node page needs a published node: no `status[value]` is posted, so the
    # node is unpublished and the anonymous page answers 403 (not compared).
    if "field_category" in r.text:
        # Rupal's `standard` article has a required category.
        data["field_category"] = "news"
    r = s.post(a.base + "/node/add/article", data=data, allow_redirects=False)
    location = r.headers.get("location", "")
    report["save"] = {"status": r.status_code, "redirect": bool(re.search(r"/node/\d+$", location))}
    path = re.sub(r"^https?://[^/]+", "", location)
    anon = requests.Session()
    anon.trust_env = False
    anon.headers["Host"] = a.host
    for who, sess in (("admin", s), ("anonymous", anon)):
        r = sess.get(a.base + path)
        imgs = [image(t) for t in re.findall(r"<img\b[^>]*>", r.text) if "default_images/" in t]
        report[f"node_{who}"] = {"status": r.status_code, "images": imgs,
                                 "storage_png": "storage.png" in r.text}
    with open(a.out, "w") as f:
        json.dump(report, f, indent=1, sort_keys=True)
    print(json.dumps(report, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
