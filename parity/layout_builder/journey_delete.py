"""Layout Builder journey: delete node 1 (an article with a
layout override holding an inline block) through the node delete form.

layout_builder's hook_entity_delete() (InlineBlockUsage::removeByLayoutEntity()) keeps
the inline block's usage row without its layout entity; the layout rows go with the node.

Usage: JOURNEY_HOST=lb-scratch python3 -I parity/layout_builder/journey_delete.py <base url>
(parity/layout_builder/run-journey.sh delete runs it on both sides).
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "journeys", "node"))
import nform_client  # noqa: E402


def main():
    c = nform_client.Client(sys.argv[1])
    c.login()
    st, h, page = c.get("/node/1/delete")
    if st != 200:
        raise SystemExit("GET /node/1/delete: %s" % st)
    f = c.form_fields(page, "node-article-delete-form")
    f["op"] = "Delete"
    st, h, page = c.post("/node/1/delete", f)
    print("POST /node/1/delete:", st, h.get("Location", h.get("location", "")))
    if st not in (302, 303):
        raise SystemExit("delete failed")
    c.logout()


if __name__ == "__main__":
    main()
