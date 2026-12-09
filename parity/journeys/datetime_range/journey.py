"""datetime_range over HTTP on PHP and Rupal.

JOURNEY_HOST=<host> python3 -I -B journey.py <base url> <label> <db> <out dir>

The same steps on a PHP scratch site and on a Rupal site (README): the content type `dr`
through its add form, three `daterange` fields through the Field UI forms (date only, date and
time, all day), the formatters (`daterange_default`, `daterange_custom` with settings through the
cog, `daterange_plain`), a node add with the end before the start (the error), a node add, its
page, an edit, the page again. After each step `<out>/<label>-<step>.json`: the config rows of
the `dr` fields and displays (unserialized, without `uuid`; serialized with the UUID masked),
`SHOW CREATE TABLE` of the dedicated tables, their rows (`entity_id` and `revision_id` as the
node's position), and the texts of the formatters on the node page.

The `dt-*` steps add the `datetime` widgets: the admin's time
zone set to Europe/Berlin (SQL, the user's entity cache row deleted), five fields (`datetime`
date and datetime with `datetime_default`, `datetime` datetime and date with
`datetime_datelist`, a `daterange` with `daterange_datelist`), the widgets on Manage form
display with the cog of `dt_list` (DMY, 12 hour time, 5 minutes), the node add form's controls
and select options, the validation errors, a node add and an edit with their rows.
"""
import html
import json
import os
import re
import sys
import importlib.util

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location(
    "fui_bundles", os.path.join(HERE, "..", "field-ui-bundles", "journey.py"))
_fub = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_fub)
Journey, sql, unser = _fub.Journey, _fub.sql, _fub.unser
_php_messages = _fub.messages


def messages(page):
    """Status messages: PHP's themes, else Rupal's `r-message__text`."""
    m = _php_messages(page)
    if m:
        return m
    m = re.findall(r'class="r-message__text">(.*?)</p>', page, re.S)
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip() for x in m]


# Journey.post() reads the messages of the next page through the module function.
_fub.messages = messages

BASE = "/admin/structure/types/manage/dr"
FIELDS = [("dr_date", "DR Date", "date"), ("dr_time", "DR Time", "datetime"),
          ("dr_allday", "DR Allday", "allday")]
# The `datetime` widget fields: name, label, field type, `datetime_type`, widget.
DT_FIELDS = [("dt_date", "DT Date", "datetime", "date", "datetime_default"),
             ("dt_time", "DT Time", "datetime", "datetime", "datetime_default"),
             ("dt_list", "DT List", "datetime", "datetime", "datetime_datelist"),
             ("dt_listdate", "DT Listdate", "datetime", "date", "datetime_datelist"),
             ("dr_list", "DR List", "daterange", "datetime", "daterange_datelist")]
DT_PREFIXES = ("field_dt_", "field_dr_list")


def dump(db, nids):
    config, raw = {}, {}
    for name, data in sql(db, "SELECT name, HEX(data) FROM config WHERE collection = '' AND ("
                              "name LIKE 'field.%.field\\_dr\\_%' OR "
                              "name LIKE 'field.%.field\\_dt\\_%' OR "
                              "name LIKE 'core.entity\\_%\\_display.node.dr.%')"):
        config[name] = unser(data)
        raw[name] = re.sub(r's:4:"uuid";s:36:"[0-9a-f-]{36}";', 's:4:"uuid";s:36:"UUID";',
                           bytes.fromhex(data).decode("utf-8", "replace"))
    tables = {}
    pos = {str(n): "N%d" % i for i, n in enumerate(nids)}
    for (t,) in sql(db, "SHOW TABLES LIKE '%\\_\\_field\\_dr\\_%'"):
        tables[t] = sql(db, "SHOW CREATE TABLE `%s`" % t)[0][1]
        f = t.split("__", 1)[1]
        rows = sql(db, "SELECT bundle, deleted, entity_id, revision_id, langcode, delta, %s_value, "
                       "%s_end_value FROM `%s` ORDER BY entity_id, delta" % (f, f, t))
        tables["rows:" + t] = [[r[0], r[1], pos.get(r[2], r[2]), "R", r[4], r[5], r[6], r[7]]
                               for r in rows]
    for (t,) in sql(db, "SHOW TABLES LIKE '%\\_\\_field\\_dt\\_%'"):
        tables[t] = sql(db, "SHOW CREATE TABLE `%s`" % t)[0][1]
        f = t.split("__", 1)[1]
        rows = sql(db, "SELECT bundle, deleted, entity_id, revision_id, langcode, delta, %s_value "
                       "FROM `%s` ORDER BY entity_id, delta" % (f, t))
        tables["rows:" + t] = [[r[0], r[1], pos.get(r[2], r[2]), "R", r[4], r[5], r[6]]
                               for r in rows]
    return {"config": config, "raw": raw, "tables": tables}


def field_texts(page):
    """The formatter output of each `dr` field: `<time>` (datetime, text) pairs and the text."""
    out = {}
    for name, label, _ in FIELDS:
        cls = "field_%s" % name
        # Olivero: field--name-field-dr-date; Rupal: r-field--field-dr-date.
        m = re.search(r'class="[^"]*(?:field--name-|r-field--)%s[\s"]' % cls.replace("_", "-"), page)
        if not m:
            out[name] = None
            continue
        start = page.rfind("<", 0, m.start())
        nxt = re.search(r'class="[^"]*(?:field--name-field-|r-field r-field--)', page[m.end():])
        # The next field, else the end of the node (`</article>`).
        end = (page.rfind("<", 0, m.end() + nxt.start()) if nxt
               else page.find("</article>", m.end()))
        chunk = page[start:end]
        times = re.findall(r'<time[^>]*\sdatetime="([^"]*)"[^>]*>(.*?)</time>', chunk, re.S)
        text = re.sub(r"<[^>]+>", " ", chunk)
        text = " ".join(html.unescape(text).split())
        # The field label is not formatter output.
        text = text.replace(label, "", 1).strip()
        out[name] = {"times": [[a, " ".join(html.unescape(b).split())] for a, b in times],
                     "text": text}
    return out


def error_list(page):
    """The messages of a page, one per item: PHP's `messages__item`/`messages__content`,
    Rupal's `r-message__list` items and `r-message__text`."""
    out = []
    for block in re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S):
        items = re.findall(r'<li class="messages__item">(.*?)</li>', block, re.S)
        out.extend(items or [block])
    for block in re.findall(r'<ul class="r-message__list">(.*?)</ul>', page, re.S):
        out.extend(re.findall(r"<li>(.*?)</li>", block, re.S))
    out.extend(re.findall(r'class="r-message__text">(.*?)</p>', page, re.S))
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip() for x in out]


def dt_controls(page, form_id):
    """The successful controls of the `dt` fields and the options of their selects."""
    fields, _ = _fub.form_values(page, form_id)
    controls = [[k, v] for k, v in fields if k.startswith(DT_PREFIXES)]
    options = {}
    for name, body in re.findall(r'(?s)<select\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</select>', page):
        name = html.unescape(name)
        if name.startswith(DT_PREFIXES):
            options[name] = [[html.unescape(v), " ".join(html.unescape(re.sub(r"<[^>]+>", "", t)).split())]
                             for v, t in re.findall(r'(?s)<option\b[^>]*\svalue="([^"]*)"[^>]*>(.*?)</option>', body)]
    return {"controls": controls, "options": options}


class RangeJourney(Journey):
    def __init__(self, *a):
        super().__init__(*a)
        self.nids = []
        self.texts = {}

    def add_range(self, name, label, kind):
        loc, page = self.submit(BASE + "/fields/add-field/date_time/true?entity_type=node",
                                "field-ui-field-storage-add-form",
                                {"label": label, "field_name": name,
                                 "field_options_wrapper": "daterange"}, "Continue")
        data = self.fill(page, "field-config-edit-form", {
            "field_storage[subform][settings][datetime_type]": kind}) + [("op", "Save")]
        self.post(loc, data)

    def node_values(self, values):
        out = {}
        for f, sd, st, ed, et in values:
            out["field_%s[0][value][date]" % f] = sd
            out["field_%s[0][end_value][date]" % f] = ed
            if st:
                out["field_%s[0][value][time]" % f] = st
                out["field_%s[0][end_value][time]" % f] = et
        return out

    def node_page(self, key):
        _, _, page = self.get("/node/%s" % self.nids[-1])
        self.texts[key] = field_texts(page)

    def steps(self):
        return [
            ("type", lambda: self.submit("/admin/structure/types/add", "node-type-add-form",
                                         {"name": "DR", "type": "dr"}, "Save and manage fields")),
            ("fields", lambda: [self.add_range(*f) for f in FIELDS]),
            ("display", lambda: self.submit(BASE + "/display/default", "entity-view-display-edit-form", {
                "fields[field_dr_allday][type]": "daterange_plain",
                "fields[field_dr_time][type]": "daterange_custom"}, "Save")),
            ("cog", lambda: self.multistep(BASE + "/display/default", "entity-view-display-edit-form",
                                           "field_dr_time", {"date_format": "d.m.Y H:i",
                                                             "separator": "to"})),
            ("cog-default", lambda: self.multistep(BASE + "/display/default",
                                                   "entity-view-display-edit-form", "field_dr_date",
                                                   {"from_to": "both", "format_type": "long"})),
            ("bad", self.bad),
            ("add", self.add),
            ("edit", self.edit),
            ("dt-fields", self.dt_fields),
            ("dt-widgets", self.dt_widgets),
            ("dt-form", self.dt_form),
            ("dt-bad", self.dt_bad),
            ("dt-add", self.dt_add),
            ("dt-edit", self.dt_edit),
        ]

    # The datetime widgets ---------------------------------

    def dt_fields(self):
        # The admin's time zone: the widgets convert between it and UTC.
        sql(self.db, "UPDATE users_field_data SET timezone = 'Europe/Berlin' WHERE uid = 1")
        sql(self.db, "DELETE FROM cache_entity WHERE cid = 'values:user:1'")
        for name, label, ty, kind, _ in DT_FIELDS:
            loc, page = self.submit(BASE + "/fields/add-field/date_time/true?entity_type=node",
                                    "field-ui-field-storage-add-form",
                                    {"label": label, "field_name": name,
                                     "field_options_wrapper": ty}, "Continue")
            data = self.fill(page, "field-config-edit-form", {
                "field_storage[subform][settings][datetime_type]": kind}) + [("op", "Save")]
            self.post(loc, data)

    def dt_widgets(self):
        self.submit(BASE + "/form-display", "entity-form-display-edit-form",
                    {"fields[field_%s][type]" % n: w for n, _, _, _, w in DT_FIELDS}, "Save")
        self.multistep(BASE + "/form-display", "entity-form-display-edit-form", "field_dt_list",
                       {"date_order": "DMY", "time_type": "12", "increment": "5"})

    def dt_form(self):
        _, _, page = self.get("/node/add/dr")
        self.texts["dt-form"] = dt_controls(page, "node-dr-form")

    def dt_post(self, changes):
        _, _, page = self.get("/node/add/dr")
        data = self.fill(page, "node-dr-form", dict({"title[0][value]": "Dates"}, **changes))
        return self.post("/node/add/dr", data + [("op", "Save")], expect_redirect=False)

    DT_BAD = [
        {"field_dt_date[0][value][date]": "2026-02-30"},
        {"field_dt_date[0][value][date]": "1800-01-01"},
        {"field_dt_time[0][value][date]": "2026-01-15"},
        {"field_dt_listdate[0][value][year]": "2026", "field_dt_listdate[0][value][month]": "2"},
        {"field_dt_listdate[0][value][year]": "2026", "field_dt_listdate[0][value][month]": "2",
         "field_dt_listdate[0][value][day]": "30"},
        {"field_dt_list[0][value][year]": "2026"},
    ]

    def dt_bad(self):
        out = []
        for changes in self.DT_BAD:
            _, body = self.dt_post(changes)
            out.append(error_list(body))
        self.texts["dt-bad"] = out

    DT_GOOD = {
        "field_dt_date[0][value][date]": "2026-01-15",
        "field_dt_time[0][value][date]": "2026-02-01",
        "field_dt_time[0][value][time]": "10:30:00",
        "field_dt_list[0][value][day]": "5",
        "field_dt_list[0][value][month]": "3",
        "field_dt_list[0][value][year]": "2026",
        "field_dt_list[0][value][hour]": "2",
        "field_dt_list[0][value][minute]": "35",
        "field_dt_list[0][value][ampm]": "pm",
        "field_dt_listdate[0][value][year]": "2026",
        "field_dt_listdate[0][value][month]": "4",
        "field_dt_listdate[0][value][day]": "7",
        "field_dr_list[0][value][year]": "2026",
        "field_dr_list[0][value][month]": "6",
        "field_dr_list[0][value][day]": "1",
        "field_dr_list[0][value][hour]": "10",
        "field_dr_list[0][value][minute]": "0",
        "field_dr_list[0][end_value][year]": "2026",
        "field_dr_list[0][end_value][month]": "6",
        "field_dr_list[0][end_value][day]": "1",
        "field_dr_list[0][end_value][hour]": "11",
        "field_dr_list[0][end_value][minute]": "15",
    }

    def dt_add(self):
        loc, _ = self.submit("/node/add/dr", "node-dr-form",
                             dict({"title[0][value]": "Dates"}, **self.DT_GOOD), "Save")
        self.nids.append(int(re.search(r"/node/(\d+)", loc).group(1)))

    def dt_edit(self):
        nid = self.nids[-1]
        _, _, page = self.get("/node/%s/edit" % nid)
        self.texts["dt-edit-form"] = dt_controls(page, "node-dr-edit-form")
        self.submit("/node/%s/edit" % nid, "node-dr-edit-form", {
            "field_dt_date[0][value][date]": "",
            "field_dt_time[0][value][time]": "23:15:00",
            "field_dt_list[0][value][ampm]": "am",
            "field_dt_list[0][value][hour]": "12"}, "Save")

    def bad(self):
        _, body = self.submit_noredirect("/node/add/dr", "node-dr-form", dict(
            {"title[0][value]": "Bad range"},
            **self.node_values([("dr_date", "2026-01-20", "", "2026-01-15", "")])))
        text = " ".join(html.unescape(re.sub(r"<[^>]+>", " ", body)).split())
        self.texts["bad"] = re.findall(
            r"The [^.]{1,60}? end date cannot be before the start date", text)

    def submit_noredirect(self, path, form_id, changes):
        _, _, page = self.get(path)
        data = self.fill(page, form_id, changes) + [("op", "Save")]
        return self.post(path, data, expect_redirect=False)

    def add(self):
        loc, _ = self.submit("/node/add/dr", "node-dr-form", dict(
            {"title[0][value]": "Range"},
            **self.node_values([
                ("dr_date", "2026-01-15", "", "2026-01-20", ""),
                ("dr_time", "2026-02-01", "10:30:00", "2026-02-01", "12:00:00"),
                ("dr_allday", "2026-03-05", "", "2026-03-06", "")])), "Save")
        self.nids.append(int(re.search(r"/node/(\d+)", loc).group(1)))
        self.node_page("add")

    def edit(self):
        nid = self.nids[-1]
        _, _, page = self.get("/node/%s/edit" % nid)
        fields, _ = _fub.form_values(page, "node-dr-edit-form")
        self.texts["edit-form"] = sorted([k, v] for k, v in fields if k.startswith("field_dr_"))
        self.submit("/node/%s/edit" % nid, "node-dr-edit-form", self.node_values([
            ("dr_date", "2026-04-01", "", "2026-04-01", ""),
            ("dr_allday", "2026-05-01", "", "2026-05-03", "")]), "Save")
        self.node_page("edit")


def main():
    base, label, db, out = sys.argv[1:5]
    os.makedirs(out, exist_ok=True)
    j = RangeJourney(base, label, db, out)
    j.c.login()
    try:
        for step, fn in j.steps():
            j.step = step
            fn()
            d = dump(db, j.nids)
            d["texts"] = j.texts
            with open(os.path.join(out, "%s-%s.json" % (label, step)), "w") as fh:
                json.dump(d, fh, indent=1, sort_keys=True, default=str)
            print(step, "ok", len(d["config"]), "config", len(d["tables"]), "tables", flush=True)
    finally:
        print("logout", j.c.logout())
        with open(os.path.join(out, "%s-log.json" % label), "w") as fh:
            json.dump(j.log, fh, indent=1)


if __name__ == "__main__":
    main()
