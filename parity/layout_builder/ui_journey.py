"""Layout Builder UI journey, no-JS forms.

python3 -I parity/layout_builder/ui_journey.py <base url> <label> <out dir> [step ...]
Environment: JOURNEY_HOST=lb2-scratch (the scratch site).

Steps (all by default, in this order), on the article type of parity/layout_builder/setup-ui.php:
  display   Manage display (default): "Use Layout Builder" and "Allow each content item to
            have its layout customized"
  section   the defaults layout page: add a two-column section (67-33, label "Top") above the
            generated one
  block     add the "Powered by Drupal" block to the first region of the new section
  move      move that block to the second region (the move block form)
  save      "Save layout"
  override  /node/1/layout: add a one-column section at the end with the "Powered by Drupal"
            block, then "Save layout"
  revert    /node/2/layout: add a section, "Discard changes" (confirm form)

Each page is saved as <out>/<label>-<step>-<n>.html; the log of requests is printed.
"""
import html
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "journeys", "node"))
sys.path.insert(0, os.path.join(HERE, "..", "journeys", "field_ui"))
from nform_client import Client  # noqa: E402
from journey import form_values  # noqa: E402

D = "/admin/structure/types/manage/article/display/default"
L = D + "/layout"
S = "defaults/node.article.default"


class Journey:
    def __init__(self, base, label, out):
        self.c = Client(base)
        self.label = label
        self.out = out
        self.n = 0
        self.step = "start"
        self.log = []

    def save(self, page):
        self.n += 1
        with open(os.path.join(self.out, "%s-%s-%d.html" % (self.label, self.step, self.n)), "w") as f:
            f.write(page)

    def get(self, path, ok=(200,)):
        st, h, page = self.c.get(path)
        self.save(page)
        self.log.append((self.step, "GET", path, st, (h.get("Location") or h.get("location", ""))))
        if st not in ok:
            raise RuntimeError("GET %s: %s" % (path, st))
        return page

    def submit(self, path, form_id, changes, button, remove=()):
        page = self.get(path)
        fields, _buttons = form_values(page, form_id)
        data = [(k, v) for k, v in fields if k not in changes and k not in remove]
        for k, v in changes.items():
            if isinstance(v, list):
                data.extend((k, x) for x in v)
            elif v is not None:
                data.append((k, v))
        data.append(("op", button))
        st, h, body = self.c.post(path, data)
        self.save(body)
        loc = (h.get("Location") or h.get("location", ""))
        self.log.append((self.step, "POST", path, st, loc))
        if st not in (302, 303):
            errs = re.findall(r'<div[^>]*role="alert"[^>]*>(.*?)</div>', body, re.S)
            raise RuntimeError("POST %s: %s %s" % (path, st, [html.unescape(re.sub("<[^>]+>", "", e)).strip() for e in errs][:5]))
        return loc

    def follow(self, loc):
        """GET a redirect target (relative to the base)."""
        path = re.sub(r"^https?://[^/]+", "", loc)
        return self.get(path)

    # Steps -------------------------------------------------------------

    def display_form(self):
        loc = self.submit(D, "entity-view-display-edit-form",
                          {"layout[enabled]": "1", "layout[allow_custom]": "1"}, "Save")
        self.follow(loc)

    def section(self):
        self.get(L)
        self.get("/layout_builder/choose/section/%s/0" % S)
        loc = self.submit("/layout_builder/configure/section/%s/0/layout_twocol_section" % S,
                          "layout-builder-configure-section",
                          {"layout_settings[column_widths]": "67-33", "layout_settings[label]": "Top"},
                          "Add section")
        self.follow(loc)

    def block(self):
        page = self.get("/layout_builder/choose/block/%s/0/first" % S)
        if "system_powered_by_block" not in page:
            raise RuntimeError("choose block: no system_powered_by_block link")
        loc = self.submit("/layout_builder/add/block/%s/0/first/system_powered_by_block" % S,
                          "layout-builder-add-block", {"settings[label]": "Powered"}, "Add block")
        page = self.follow(loc)
        m = re.search(r'data-layout-block-uuid="([0-9a-f-]{36})"', page)
        if not m:
            raise RuntimeError("no block uuid on the layout page")
        self.uuid = m.group(1)

    def move(self):
        if not getattr(self, "uuid", None):
            page = self.get(L)
            self.uuid = re.search(r'data-layout-block-uuid="([0-9a-f-]{36})"', page).group(1)
        path = "/layout_builder/move/block/%s/0/first/%s" % (S, self.uuid)
        loc = self.submit(path, "layout-builder-block-move", {"region": "0:second"}, "Move")
        self.follow(loc)

    def save_layout(self):
        loc = self.submit(L, "entity-view-display-layout-builder-form", {}, "Save layout")
        self.follow(loc)

    def override(self):
        self.get("/node/1/layout")
        base = "overrides/node.1"
        page = self.get("/layout_builder/choose/section/%s/2" % base)
        loc = self.submit("/layout_builder/configure/section/%s/2/layout_onecol" % base,
                          "layout-builder-configure-section", {"layout_settings[label]": "Extra"},
                          "Add section")
        self.follow(loc)
        loc = self.submit("/layout_builder/add/block/%s/2/content/system_powered_by_block" % base,
                          "layout-builder-add-block", {}, "Add block")
        self.follow(loc)
        loc = self.submit("/node/1/layout", "node-article-layout-builder-form", {}, "Save layout")
        self.follow(loc)

    def revert(self):
        self.get("/node/2/layout")
        base = "overrides/node.2"
        loc = self.submit("/layout_builder/configure/section/%s/0/layout_onecol" % base,
                          "layout-builder-configure-section", {}, "Add section")
        self.follow(loc)
        loc = self.submit("/node/2/layout/discard-changes", "layout-builder-discard-changes",
                          {}, "Confirm")
        self.follow(loc)


STEPS = {
    "display": Journey.display_form,
    "section": Journey.section,
    "block": Journey.block,
    "move": Journey.move,
    "save": Journey.save_layout,
    "override": Journey.override,
    "revert": Journey.revert,
}


def main():
    base, label, out = sys.argv[1:4]
    steps = sys.argv[4:] or list(STEPS)
    os.makedirs(out, exist_ok=True)
    j = Journey(base, label, out)
    j.c.login()
    try:
        for s in steps:
            j.step = s
            STEPS[s](j)
    finally:
        j.step = "logout"
        j.c.logout()
        for row in j.log:
            print("\t".join(str(x) for x in row))


if __name__ == "__main__":
    main()
