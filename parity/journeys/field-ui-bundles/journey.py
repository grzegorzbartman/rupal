"""Field UI of the user, block_content and taxonomy_term bundles.

JOURNEY_HOST=fui-scratch python3 -I -B journey.py <base url> <label> <db> <out dir> [step ...]

PHP serves the scratch database `fui_scratch` (`scratch.sh up`), Rupal a copy `fui_rupal` made
before the PHP run (`scratch.sh copy`). Both start with the vocabulary and block type
`fu_second` (README). The steps go through the forms as admin; after each step the rows are
dumped (`<out>/<label>-<step>.json`): the config rows of fields and displays (unserialized,
without `uuid`), the `SHOW CREATE TABLE` of the dedicated tables, the field_ui tempstore names;
the log keeps every request's status, redirect and the status messages of the next page.
"""
import html
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "field_ui"))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
import importlib.util  # noqa: E402

# field_ui/journey.py by path (a bare `import journey` can pick node/journey.py, which runs).
_spec = importlib.util.spec_from_file_location("fui_journey", os.path.join(HERE, "..", "field_ui", "journey.py"))
_fui = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_fui)
form_values = _fui.form_values
import phpser  # noqa: E402

TYPES = {
    # prefix: (entity type, base path, bundle, second bundle base path or None)
    "u": ("user", "/admin/config/people/accounts", "user", None),
    "b": ("block_content", "/admin/structure/block-content/manage/basic", "basic",
          "/admin/structure/block-content/manage/fu_second"),
    "t": ("taxonomy_term", "/admin/structure/taxonomy/manage/fu_tags/overview", "fu_tags",
          "/admin/structure/taxonomy/manage/fu_second/overview"),
    "n": ("node", "/admin/structure/types/manage/fu_page", "fu_page",
          "/admin/structure/types/manage/fu_second"),
}


def sql(db, query):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-B", db, "-e", query],
        capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def unser(hexdata):
    v = phpser.unserialize(bytes.fromhex(hexdata))
    if isinstance(v, dict):
        v.pop("uuid", None)
    return v


def dump(db):
    config = {}
    raw = {}
    for name, data in sql(db, "SELECT name, HEX(data) FROM config WHERE collection = '' AND ("
                              "name LIKE 'field.%' OR name LIKE 'core.entity\\_%' OR "
                              "name LIKE 'core.base\\_field\\_override.%')"):
        config[name] = unser(data)
        # The serialized row with the UUID masked: key order and types count.
        raw[name] = re.sub(r's:4:"uuid";s:36:"[0-9a-f-]{36}";', 's:4:"uuid";s:36:"UUID";',
                           bytes.fromhex(data).decode("utf-8", "replace"))
    tables = {}
    for (t,) in sql(db, "SHOW TABLES LIKE '%\\_\\_field\\_fu%'"):
        tables[t] = sql(db, "SHOW CREATE TABLE `%s`" % t)[0][1]
    # The stored list keys of the content of the `x-l3` steps.
    for (t,) in sql(db, "SHOW TABLES LIKE 'node\\_\\_field\\_fux\\_l3'"):
        tables["rows:" + t] = sql(db, "SELECT entity_id, delta, field_fux_l3_value FROM `%s` "
                                      "ORDER BY entity_id, delta" % t)
    temp = sorted(r[0] for r in sql(db, "SELECT name FROM key_value_expire WHERE collection = "
                                        "'tempstore.private.field_ui'")) if sql(
        db, "SHOW TABLES LIKE 'key_value_expire'") else []
    return {"config": config, "raw": raw, "tables": tables, "tempstore": temp}


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S)
    if not m:
        # Rupal's themes: role="status|alert" message items.
        m = re.findall(r'<div[^>]*class="[^"]*messages__item[^"]*"[^>]*>(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip() for x in m]


def errors(page):
    m = re.findall(r'<div[^>]*role="alert"[^>]*>(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip() for x in m][:5]


def local(loc):
    return re.sub(r"^https?://[^/]+", "", loc or "")


class Journey:
    def __init__(self, base, label, db, out):
        self.c = Client(base)
        self.label, self.db, self.out = label, db, out
        self.step = "start"
        self.n = 0
        self.log = []

    def save(self, page):
        self.n += 1
        with open(os.path.join(self.out, "%s-%s-%d.html" % (self.label, self.step, self.n)), "w") as f:
            f.write(page)

    def get(self, path, ok=(200,)):
        st, h, page = self.c.get(path)
        self.save(page)
        self.log.append({"step": self.step, "m": "GET", "path": re.sub(r"token=[^&]+", "token=T", path),
                         "status": st, "location": local(h.get("Location") or h.get("location"))})
        if st not in ok:
            raise RuntimeError("GET %s: %s" % (path, st))
        return st, h, page

    def post(self, path, data, expect_redirect=True):
        st, h, body = self.c.post(path, data)
        self.save(body)
        loc = local(h.get("Location") or h.get("location"))
        entry = {"step": self.step, "m": "POST", "path": path, "status": st, "location": loc}
        self.log.append(entry)
        if st in (302, 303):
            _, _, nxt = self.c.get(loc)
            self.save(nxt)
            entry["messages"] = messages(nxt)
            return loc, nxt
        entry["errors"] = errors(body)
        if expect_redirect:
            raise RuntimeError("POST %s: %s %s" % (path, st, entry["errors"]))
        return None, body

    def fill(self, page, form_id, changes, remove=()):
        fields, _ = form_values(page, form_id)
        data = [(k, v) for k, v in fields if k not in changes and k not in remove]
        for k, v in changes.items():
            if isinstance(v, list):
                data.extend((k, x) for x in v)
            elif v is not None:
                data.append((k, v))
        return data

    def submit(self, path, form_id, changes, button, remove=()):
        _, _, page = self.get(path)
        data = self.fill(page, form_id, changes, remove) + [("op", button)]
        return self.post(path, data)

    # Steps -------------------------------------------------------------

    def add_field(self, base, group, name, label, field_type, entity_type):
        loc, page = self.submit(base + "/fields/add-field/%s/true?entity_type=%s" % (group, entity_type),
                                "field-ui-field-storage-add-form",
                                {"label": label, "field_name": name, "field_options_wrapper": field_type},
                                "Continue")
        data = self.fill(page, "field-config-edit-form", {}) + [("op", "Save")]
        self.post(loc, data)

    def multistep(self, path, form_id, field, settings):
        """Plugin settings: the cog (image button), Update, then Save."""
        _, _, page = self.get(path)
        data = self.fill(page, form_id, {}) + [("%s_settings_edit.x" % field, "5"),
                                               ("%s_settings_edit.y" % field, "5")]
        _, page = self.post(path, data, expect_redirect=False)
        changes = {"fields[%s][settings_edit_form][settings][%s]" % (field, k): v for k, v in settings.items()}
        data = self.fill(page, form_id, changes) + [("%s_plugin_settings_update" % field, "Update")]
        _, page = self.post(path, data, expect_redirect=False)
        data = self.fill(page, form_id, {}) + [("op", "Save")]
        self.post(path, data)

    def toggle(self, base, mode, operation):
        _, _, page = self.get(base + "/display")
        hrefs = [html.unescape(h) for h in re.findall(r'href="([^"]*/display/%s/%s\?token=[^"]*)"' % (mode, operation), page)]
        if not hrefs:
            raise RuntimeError("no %s link of %s on %s/display" % (operation, mode, base))
        st, h, _ = self.get(local(hrefs[0]), ok=(302, 303))
        _, _, nxt = self.c.get(local(h.get("Location") or h.get("location")))
        self.log[-1]["messages"] = messages(nxt)

    def run_type(self, p, steps):
        et, base, bundle, second = TYPES[p]
        f = "field_fu%s" % p
        todo = [
            ("text", lambda: self.add_field(base, "plain_text", "fu%s_text" % p, "FU Text", "string", et)),
            ("int", lambda: self.add_field(base, "number", "fu%s_int" % p, "FU Int", "integer", et)),
            ("edit-int", lambda: self.submit(base + "/fields/%s.%s.%s_int" % (et, bundle, f), "field-config-edit-form", {
                "label": "FU Int edited", "description": "Help <em>text</em>", "required": "1",
                "field_storage[subform][cardinality]": "number",
                "field_storage[subform][cardinality_number]": "3",
                "settings[min]": "1", "settings[max]": "10", "settings[prefix]": "$",
            }, "Save settings")),
            ("edit-text", lambda: self.submit(base + "/fields/%s.%s.%s_text" % (et, bundle, f), "field-config-edit-form", {
                "field_storage[subform][cardinality]": "-1",
                "field_storage[subform][settings][max_length]": "128",
            }, "Save settings")),
            ("form", lambda: self.form_weights(base, f)),
            ("widget", lambda: self.multistep(base + "/form-display", "entity-form-display-edit-form", f + "_text",
                                              {"size": "40", "placeholder": "Type here"})),
            ("display", lambda: self.submit(base + "/display/default", "entity-view-display-edit-form", {
                "fields[%s_int][type]" % f: "number_unformatted",
                "fields[%s_int][label]" % f: "inline",
                "fields[%s_text][label]" % f: "hidden",
            }, "Save")),
            ("formatter", lambda: self.multistep(base + "/display/default", "entity-view-display-edit-form", f + "_text",
                                                 {"link_to_entity": "1"})),
            ("mode-on", lambda: self.toggle(base, "full", "enable")),
            ("mode-edit", lambda: self.submit(base + "/display/full", "entity-view-display-edit-form", {
                "fields[%s_int][region]" % f: "hidden",
            }, "Save")),
            ("mode-off", lambda: self.toggle(base, "full", "disable")),
        ]
        if p == "u":
            todo.append(("form-modes", lambda: self.submit(base + "/form-display", "entity-form-display-edit-form", {
                "display_modes_custom[register]": "register",
            }, "Save")))
            todo.append(("form-modes-edit", lambda: self.submit(base + "/form-display/register",
                                                                "entity-form-display-edit-form", {
                "fields[%s_int][region]" % f: "hidden",
            }, "Save")))
        if second:
            todo.append(("reuse", lambda: self.reuse(second, f + "_text")))
            todo.append(("del-reused", lambda: self.submit(
                second + "/fields/%s.fu_second.%s_text/delete" % (et, f), "field-config-delete-form", {}, "Delete")))
        todo.append(("del-text", lambda: self.submit(
            base + "/fields/%s.%s.%s_text/delete" % (et, bundle, f), "field-config-delete-form", {}, "Delete")))
        todo.append(("del-int", lambda: self.submit(
            base + "/fields/%s.%s.%s_int/delete" % (et, bundle, f), "field-config-delete-form", {}, "Delete")))
        for name, fn in todo:
            step = "%s-%s" % (p, name)
            if steps and step not in steps:
                continue
            self.step = step
            fn()
            d = dump(self.db)
            with open(os.path.join(self.out, "%s-%s.json" % (self.label, step)), "w") as fh:
                json.dump(d, fh, indent=1, sort_keys=True, default=str)
            print(step, "ok", len(d["config"]), "config", len(d["tables"]), "tables", flush=True)

    # Plugins and field settings ------

    def add_new(self, base, group, name, label, field_type, entity_type="node"):
        """The add form: label, machine name, type; returns the field edit URL and page."""
        return self.submit(base + "/fields/add-field/%s/true?entity_type=%s" % (group, entity_type),
                           "field-ui-field-storage-add-form",
                           {"label": label, "field_name": name, "field_options_wrapper": field_type},
                           "Continue")

    def post_form(self, path, page, form_id, changes, button, remove=(), expect_redirect=True):
        data = self.fill(page, form_id, changes, remove) + [button]
        return self.post(path, data, expect_redirect=expect_redirect)

    def summaries(self, path):
        """The settings summary of every row of a display page (machine name -> lines)."""
        _, _, page = self.get(path)
        out = {}
        for row in re.findall(r"<tr[^>]*>(.*?)</tr>", page, re.S):
            name = re.search(r'name="fields\[([a-z0-9_]+)\]\[weight\]"', row)
            summary = re.search(r'<div class="field-plugin-summary">(.*?)</div>', row, re.S)
            if name:
                lines = [] if not summary else [
                    re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip()
                    for x in summary.group(1).split("<br />")]
                # A summary with the current date or time: the digits.
                out[name.group(1)] = [re.sub(r"\d", "#", x) for x in lines]
        self.log.append({"step": self.step, "m": "SUMMARY", "path": path, "status": 200,
                         "location": "", "messages": [json.dumps(out, sort_keys=True)]})

    def run_plugins(self, steps):
        """Field types, field settings, widgets and formatters on the content type `fu_page`."""
        base = "/admin/structure/types/manage/fu_page"
        f = "field_fux_"
        fid = lambda n: "%s/fields/node.fu_page.%s%s" % (base, f, n)
        rows = "field_storage[subform][settings][allowed_values][table][%d][item][%s]"

        def list_field():
            loc, page = self.add_new(base, "selection_list", "fux_list", "FU List", "list_string")
            _, page = self.post_form(loc, page, "field-config-edit-form", {
                rows % (0, "label"): "Alpha", rows % (0, "key"): "a",
            }, ("add_more_allowed_values", "Add another item"), expect_redirect=False)
            self.post_form(loc, page, "field-config-edit-form", {
                rows % (0, "label"): "Alpha", rows % (0, "key"): "a",
                rows % (1, "label"): "Beta", rows % (1, "key"): "b",
            }, ("op", "Save"))

        def list_int():
            loc, page = self.add_new(base, "selection_list", "fux_lint", "FU List int", "list_integer")
            # Invalid key: the error, then a valid list.
            _, page = self.post_form(loc, page, "field-config-edit-form", {
                rows % (0, "label"): "One", rows % (0, "key"): "x",
            }, ("op", "Save"), expect_redirect=False)
            self.post_form(loc, page, "field-config-edit-form", {
                rows % (0, "label"): "One", rows % (0, "key"): "1",
            }, ("op", "Save"))

        def list_edit():
            _, _, page = self.get(fid("list"))
            _, page = self.post_form(fid("list"), page, "field-config-edit-form", {},
                                     ("remove_row_button__0", "Remove"), expect_redirect=False)
            self.post_form(fid("list"), page, "field-config-edit-form", {
                rows % (0, "label"): "Beta 2",
            }, ("op", "Save settings"))

        def ref_term():
            loc, page = self.add_new(base, "reference", "fux_tags", "FU Tags",
                                     "field_ui:entity_reference:taxonomy_term")
            self.post_form(loc, page, "field-config-edit-form", {
                "settings[handler_settings][target_bundles][fu_tags]": "fu_tags",
                "settings[handler_settings][auto_create]": "1",
            }, ("op", "Save"))

        def ref_node():
            loc, page = self.add_new(base, "reference", "fux_ref", "FU Ref",
                                     "field_ui:entity_reference:node")
            _, page = self.post_form(loc, page, "field-config-edit-form", {
                "settings[handler_settings][target_bundles][fu_page]": "fu_page",
            }, ("op", "Update form"), expect_redirect=False)
            self.post_form(loc, page, "field-config-edit-form", {
                "settings[handler_settings][target_bundles][fu_page]": "fu_page",
                "settings[handler_settings][sort][field]": "title",
                "settings[handler_settings][sort][direction]": "DESC",
            }, ("op", "Save"))

        def ref_user():
            loc, page = self.add_new(base, "reference", "fux_user", "FU User",
                                     "field_ui:entity_reference:user")
            self.post_form(loc, page, "field-config-edit-form", {}, ("op", "Save"),
                           remove=("settings[handler_settings][include_anonymous]",))

        def ref_edit():
            self.submit(fid("tags"), "field-config-edit-form", {
                "settings[handler_settings][target_bundles][fu_second]": "fu_second",
                "field_storage[subform][cardinality]": "-1",
            }, "Save settings")

        weights = "field_storage[subform][settings][allowed_values][table][%d][weight]"

        def list_values(name, label, field_type, values, remove_row, cardinality=None):
            """Several values with "Add another item", one row removed, reordered by weight."""
            def run():
                loc, page = self.add_new(base, "selection_list", name, label, field_type)
                typed = {}
                for d, (key, lab, _) in enumerate(values):
                    typed[rows % (d, "label")] = lab
                    typed[rows % (d, "key")] = key
                    if d + 1 < len(values):
                        _, page = self.post_form(loc, page, "field-config-edit-form", dict(typed),
                                                 ("add_more_allowed_values", "Add another item"),
                                                 expect_redirect=False)
                _, page = self.post_form(loc, page, "field-config-edit-form", dict(typed),
                                         ("remove_row_button__%d" % remove_row, "Remove"),
                                         expect_redirect=False)
                kept = [v for i, v in enumerate(values) if i != remove_row]
                changes = {}
                for d, (_, _, w) in enumerate(kept):
                    changes[weights % d] = str(w)
                if cardinality:
                    changes["field_storage[subform][cardinality]"] = cardinality
                self.post_form(loc, page, "field-config-edit-form", changes, ("op", "Save"))
            return run

        self.nid = None

        def l3_node():
            _, _, page = self.get("/node/add/fu_page")
            loc, _ = self.post_form("/node/add/fu_page", page, "node-fu-page-form", {
                "title[0][value]": "FU list node", "field_fux_l3": "c",
            }, ("op", "Save"))
            self.nid = re.search(r"/node/(\d+)", loc).group(1)

        def l3_clear():
            # The value in use ("c", second after the reorder): its key and
            # Remove are disabled (not posted). PHP keeps the key's default
            # value, so an empty label makes the label "c".
            _, _, page = self.get(fid("l3"))
            self.post_form(fid("l3"), page, "field-config-edit-form", {rows % (1, "label"): ""},
                           ("op", "Save settings"))

        def l3_forbid():
            # A request that presses the disabled Remove of the value in use:
            # the storage save is refused (options' update_forbid hook).
            _, _, page = self.get(fid("l3"))
            _, page = self.post_form(fid("l3"), page, "field-config-edit-form", {},
                                     ("remove_row_button__1", "Remove"), expect_redirect=False)
            self.post_form(fid("l3"), page, "field-config-edit-form", {}, ("op", "Save settings"))

        def l3_node_delete():
            self.submit("/node/%s/delete" % self.nid, "node-fu-page-delete-form", {}, "Delete")

        def simple(name, group, label, field_type, changes, remove=()):
            def run():
                loc, page = self.add_new(base, group, name, label, field_type)
                self.post_form(loc, page, "field-config-edit-form", changes, ("op", "Save"), remove)
            return run

        todo = [
            ("list", list_field),
            ("lint", list_int),
            ("list-edit", list_edit),
            ("l3", list_values("fux_l3", "FU L3", "list_string",
                               [("a", "Alpha", 2), ("b", "Beta", 0), ("c", "Gamma", 1), ("d", "Delta", 3)], 3)),
            ("lint3", list_values("fux_lint3", "FU Lint3", "list_integer",
                                  [("10", "Ten", 1), ("20", "Twenty", 0), ("30", "Thirty", 2), ("5", "Five", -1)],
                                  1, "-1")),
            ("l3-node", l3_node),
            ("l3-clear", l3_clear),
            ("l3-forbid", l3_forbid),
            ("l3-node-del", l3_node_delete),
            ("tags", ref_term),
            ("ref", ref_node),
            ("user", ref_user),
            ("tags-edit", ref_edit),
            ("bool", simple("fux_bool", "general", "FU Bool", "boolean", {
                "settings[on_label]": "Yes please", "settings[off_label]": "No thanks"})),
            ("dec", simple("fux_dec", "number", "FU Dec", "decimal", {
                "field_storage[subform][settings][precision]": "12",
                "field_storage[subform][settings][scale]": "3", "settings[min]": "0.5"})),
            ("date", simple("fux_date", "date_time", "FU Date", "datetime", {
                "field_storage[subform][settings][datetime_type]": "date"})),
            ("link", simple("fux_link", "general", "FU Link", "link", {
                "settings[link_type]": "16", "settings[title]": "2"})),
            ("email", simple("fux_email", "general", "FU Email", "email", {})),
            ("ts", simple("fux_ts", "date_time", "FU Ts", "timestamp", {})),
            ("file", simple("fux_file", "file_upload", "FU File", "file", {
                "settings[file_extensions]": "TXT, pdf", "settings[file_directory]": "/docs/",
                "settings[max_filesize]": "2 MB", "settings[description_field]": "1",
                "field_storage[subform][settings][display_field]": "1"})),
            ("image", simple("fux_image", "file_upload", "FU Image", "image", {
                "settings[min_resolution][x]": "10", "settings[min_resolution][y]": "20",
                "settings[title_field]": "1"}, remove=("settings[alt_field_required]",))),
            ("widgets", lambda: self.submit(base + "/form-display", "entity-form-display-edit-form", {
                "fields[%sdate][type]" % f: "datetime_datelist",
                "fields[%slist][type]" % f: "options_buttons",
                "fields[%stags][type]" % f: "entity_reference_autocomplete_tags",
            }, "Save")),
        ]
        widget_settings = [
            ("date", {"date_order": "DMY"}),
            ("link", {"placeholder_url": "https://example.com", "placeholder_title": "Title"}),
            ("email", {"size": "30", "placeholder": "you@example.com"}),
            ("tags", {"match_operator": "STARTS_WITH", "match_limit": "0"}),
            ("bool", {"display_label": None}),
            ("file", {"progress_indicator": "bar"}),
            ("image", {"preview_image_style": "medium"}),
        ]
        for n, settings in widget_settings:
            todo.append(("w-" + n, (lambda n=n, s=settings: self.multistep(
                base + "/form-display", "entity-form-display-edit-form", f + n, s))))
        todo.append(("w-summary", lambda: self.summaries(base + "/form-display")))
        todo.append(("formatters", lambda: self.submit(base + "/display/default", "entity-view-display-edit-form", {
            "fields[%sdate][type]" % f: "datetime_custom",
            "fields[%sdec][type]" % f: "number_decimal",
            "fields[%slink][type]" % f: "link_separate",
            "fields[%sref][type]" % f: "entity_reference_entity_view",
            "fields[%sts][type]" % f: "timestamp_ago",
            "fields[%simage][type]" % f: "image_url",
            "fields[%sfile][type]" % f: "file_table",
            "fields[%slist][type]" % f: "list_key",
            "fields[%suser][type]" % f: "author",
            "fields[%semail][type]" % f: "email_mailto",
        }, "Save")))
        formatter_settings = [
            ("date", {"date_format": "Y-m-d", "timezone_override": "Europe/Berlin"}),
            ("dec", {"thousand_separator": " ", "decimal_separator": ",", "scale": "3",
                     "prefix_suffix": None}),
            ("bool", {"format": "custom", "format_custom_true": "Ja", "format_custom_false": "Nein"}),
            ("link", {"trim_length": "40", "rel": "nofollow", "target": "_blank"}),
            ("ref", {"view_mode": "teaser"}),
            ("ts", {"future_format": "in @interval", "past_format": "@interval before", "granularity": "3"}),
            ("image", {"image_style": "thumbnail"}),
            ("file", {"use_description_as_link_text": None}),
            ("tags", {"link": None}),
        ]
        for n, settings in formatter_settings:
            todo.append(("f-" + n, (lambda n=n, s=settings: self.multistep(
                base + "/display/default", "entity-view-display-edit-form", f + n, s))))
        todo.append(("f-ts-default", lambda: self.submit(base + "/display/default", "entity-view-display-edit-form", {
            "fields[%sts][type]" % f: "timestamp"}, "Save")))
        todo.append(("f-ts-settings", lambda: self.multistep(
            base + "/display/default", "entity-view-display-edit-form", f + "ts", {
                "time_diff][enabled": "1", "time_diff][granularity": "1", "time_diff][refresh": "15",
                "date_format": "custom", "custom_date_format": "Y", "timezone": "Europe/Berlin",
                "tooltip][date_format": ""})))
        todo.append(("f-summary", lambda: self.summaries(base + "/display/default")))
        for n in ("l3", "lint3", "list", "lint", "tags", "ref", "user", "bool", "dec", "date", "link", "email", "ts",
                  "file", "image"):
            todo.append(("del-" + n, (lambda n=n: self.submit(fid(n) + "/delete", "field-config-delete-form",
                                                              {}, "Delete"))))
        # The `responsive_image` formatter:
        # only on a site with the responsive_image module, so only when the
        # steps are named.
        todo.append(("ri", simple("fux_rimg", "file_upload", "FU RImg", "image", {})))
        todo.append(("ri-type", lambda: self.submit(base + "/display/default", "entity-view-display-edit-form", {
            "fields[%srimg][type]" % f: "responsive_image"}, "Save")))
        todo.append(("ri-settings", lambda: self.multistep(
            base + "/display/default", "entity-view-display-edit-form", f + "rimg", {
                "responsive_image_style": "wide", "image_link": "content",
                "image_loading][attribute": "eager"})))
        todo.append(("ri-summary", lambda: self.summaries(base + "/display/default")))
        todo.append(("ri-del", lambda: self.submit(fid("rimg") + "/delete", "field-config-delete-form",
                                                   {}, "Delete")))
        for name, fn in todo:
            step = "x-%s" % name
            if steps and step not in steps:
                continue
            if name.startswith("ri") and step not in steps:
                continue
            self.step = step
            fn()
            d = dump(self.db)
            with open(os.path.join(self.out, "%s-%s.json" % (self.label, step)), "w") as fh:
                json.dump(d, fh, indent=1, sort_keys=True, default=str)
            print(step, "ok", len(d["config"]), "config", len(d["tables"]), "tables", flush=True)

    def form_weights(self, base, f):
        _, _, page = self.get(base + "/form-display")
        fields, _ = form_values(page, "entity-form-display-edit-form")
        w = dict(fields)
        a = w.get("fields[%s_text][weight]" % f, "0")
        b = w.get("fields[%s_int][weight]" % f, "0")
        self.submit(base + "/form-display", "entity-form-display-edit-form", {
            "fields[%s_text][weight]" % f: b,
            "fields[%s_int][weight]" % f: a,
        }, "Save")

    def reuse(self, second, field):
        _, _, page = self.get(second + "/fields/reuse")
        data = self.fill(page, "field-ui-field-storage-reuse-form", {}) + [(field, "Re-use")]
        self.post(second + "/fields/reuse", data)


def main():
    base, label, db, out = sys.argv[1:5]
    steps = sys.argv[5:]
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "%s-baseline.json" % label), "w") as fh:
        json.dump(dump(db), fh, indent=1, sort_keys=True, default=str)
    j = Journey(base, label, db, out)
    j.c.login()
    try:
        for p in ("u", "b", "t", "n"):
            j.run_type(p, steps)
        j.run_plugins(steps)
    finally:
        print("logout", j.c.logout())
        with open(os.path.join(out, "%s-log.json" % label), "w") as fh:
            json.dump(j.log, fh, indent=1)


if __name__ == "__main__":
    main()
