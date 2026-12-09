#!/usr/bin/env python3
"""`entity_reference_entity_view` of a node target, one side.

    node_target_check.py --base <url> --host <host> --host-node <nid> --target-node <nid>
        --out <report.json> [--php-site <sites dir>]

Needs a site whose host node shows a node reference `field_related` (label "Related", above)
with `entity_reference_entity_view` in the `teaser` view mode (PHP: `node_target_setup.php` on
a scratch site; with `--php-site` the script refuses to run unless
`<docroot>/sites/<dir>` exists; Rupal: `crates/rupal-cli/tests/image_forms.rs`
`entity_reference_entity_view_of_a_node_target` builds the same and asserts these facts).

Records, as admin, from the host node's page: status; the text of the `field_related` field
(tags removed); whether the target is rendered in the teaser view mode (a `teaser` class or
data attribute on the rendered node); whether the target's title links to the target node.
The markup around them is not compared.
"""

import argparse
import json
import os
import re
import sys

import requests


def hidden(html, form_id):
    start = html.find(f'value="{form_id}"')
    form = html[html.rfind("<form", 0, start):html.find("</form>", start)]
    return dict(re.findall(r'name="(form_build_id|form_token|form_id)" value="([^"]*)"', form))


def field_html(html):
    m = re.search(r'<div[^>]*(?:field--name-field-related|r-field--field-related)[^>]*>', html)
    if not m:
        return ""
    # Up to the host's links or the end of the main content.
    rest = html[m.start():]
    end = min([i for i in (rest.find("</main>"), rest.find("node__links"), len(rest)) if i > 0])
    return rest[:end]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--host-node", required=True)
    ap.add_argument("--target-node", required=True)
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
    r = s.get(f"{a.base}/node/{a.host_node}")
    f = field_html(r.text)
    words = re.sub(r"\s+", " ", re.sub(r"(?s)<[^>]+>", " ", f)).strip()
    report = {
        "status": r.status_code,
        "label": "Related" in words,
        "target_title": "Target page" in words,
        "teaser": bool(re.search(r"teaser", f)),
        "title_links_to_target": bool(re.search(rf'href="[^"]*/node/{a.target_node}"', f)),
        "host_title_in_field": "Host page" in words,
    }
    with open(a.out, "w") as fh:
        json.dump(report, fh, indent=1, sort_keys=True)
    print(json.dumps(report, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
