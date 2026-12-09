"""Layout Builder journey: edit node 1 (an article with a layout
override that holds an inline block) through the node edit form, with a new revision.

PHP's InlineBlockEntityOperations::handlePreSave() saves a new revision of the inline
block and writes its new `block_revision_id` into the section; the layout rows of the new
node revision must be byte-equal on both sides.

Usage (as root, from the repository root, scratch site only):
  JOURNEY_HOST=lb-scratch python3 -I parity/layout_builder/journey_edit.py <base url>
Run parity/layout_builder/rows.sh before and after; restore the database between the PHP
and the Rupal run (parity/layout_builder/run-journey.sh does all of it).
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "journeys", "node"))
import nform_client  # noqa: E402


def main():
    base = sys.argv[1]
    c = nform_client.Client(base)
    c.login()
    st, h, page = c.get("/node/1/edit")
    if st != 200:
        raise SystemExit("GET /node/1/edit: %s" % st)
    f = c.form_fields(page, "node-article-edit-form")
    f.update({
        "title[0][value]": "Layout override edited",
        "revision": "1",
        "revision_log[0][value]": "lb journey",
        "status[value]": "1",
        "op": "Save",
    })
    st, h, page = c.post("/node/1/edit", f)
    print("POST /node/1/edit:", st, h.get("Location", h.get("location", "")))
    if st not in (302, 303):
        raise SystemExit("save failed")
    c.logout()


if __name__ == "__main__":
    main()
