"""Field default values over HTTP.

JOURNEY_HOST=<host> python3 -I -B defaults.py <base url> <label> <db> <out dir>

The steps of `crates/rupal-cli/tests/field_default_values.rs` on a site with `datetime_range`
(PHP scratch site, README): six `article` fields (string, list_string, boolean, datetime date,
datetime, daterange), two invalid relative dates (the messages), the six defaults, then the
node add form's controls of the fields. Writes `<out>/<label>-defaults.json`: the
`default_value` of each `field.field.node.article.field_dv_*` row (decoded, and the serialized
`default_value` part of the row), the messages and the node add controls (the date and time
values of "now" masked to `<now>`/`<now+1d>` by the date of the request).
"""
import datetime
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

BUNDLE = "/admin/structure/types/manage/article"
ROWS = "field_storage[subform][settings][allowed_values][table][0][item][%s]"
FIELDS = [
    ("dv_text", "DV Text", "plain_text", "string", {}),
    ("dv_list", "DV List", "selection_list", "list_string", {ROWS % "label": "Alpha", ROWS % "key": "a"}),
    ("dv_bool", "DV Bool", "boolean", "boolean", {}),
    ("dv_now", "DV Now", "date_time", "datetime", {"field_storage[subform][settings][datetime_type]": "date"}),
    ("dv_rel", "DV Rel", "date_time", "datetime", {"field_storage[subform][settings][datetime_type]": "datetime"}),
    ("dv_range", "DV Range", "date_time", "daterange", {"field_storage[subform][settings][datetime_type]": "datetime"}),
]
BAD = [
    ("dv_rel", {"default_value_input[default_date_type]": "relative",
                "default_value_input[default_date]": "not a date"}),
    ("dv_range", {"default_value_input[default_date_type]": "now",
                  "default_value_input[default_end_date_type]": "relative",
                  "default_value_input[default_end_date]": ""}),
]
SETS = [
    ("dv_text", {"default_value_input[field_dv_text][0][value]": "Hello"}),
    ("dv_list", {"default_value_input[field_dv_list]": "a"}),
    ("dv_bool", {"default_value_input[field_dv_bool][value]": "1"}),
    ("dv_now", {"default_value_input[default_date_type]": "now"}),
    ("dv_rel", {"default_value_input[default_date_type]": "relative",
                "default_value_input[default_date]": "+1 day"}),
    ("dv_range", {"default_value_input[default_date_type]": "now",
                  "default_value_input[default_end_date_type]": "relative",
                  "default_value_input[default_end_date]": "+1 day"}),
]


def errors(page):
    text = " ".join(re.sub(r"<[^>]+>", " ", page).split())
    return sorted(set(re.findall(r"The relative [a-z ]*date value entered is invalid\.", text)))


def main():
    base, label, db, out = sys.argv[1:5]
    # Never the shared site: a Host without a `sites/<host>` folder
    # falls back to `sites/default`, so the scratch database must exist and
    # its site must be the one that answers.
    host = os.environ.get("JOURNEY_HOST", "")
    if db == "db" or not host or not os.path.isdir("/home/dev/rupal-ref/web/sites/" + host):
        sys.exit("refusing: JOURNEY_HOST needs its own sites/<host> folder and database")
    sql(db, "SELECT 1 FROM config LIMIT 1")
    os.makedirs(out, exist_ok=True)
    j = Journey(base, label, db, out)
    j.c.login()
    res = {"messages": [], "config": {}, "raw": {}, "node_add": {}}
    try:
        for name, lab, group, ty, storage in FIELDS:
            j.step = "add-" + name
            # A single-type group (boolean) has no type radios: `<group>/false`.
            single = group == ty
            values = {"label": lab, "field_name": name}
            if not single:
                values["field_options_wrapper"] = ty
            loc, page = j.submit(BUNDLE + "/fields/add-field/%s/%s?entity_type=node"
                                 % (group, "false" if single else "true"),
                                 "field-ui-field-storage-add-form", values, "Continue")
            j.post(loc, j.fill(page, "field-config-edit-form", storage) + [("op", "Save")])
        edit = lambda n: BUNDLE + "/fields/node.article.field_" + n
        for name, values in BAD:
            j.step = "bad-" + name
            _, _, page = j.get(edit(name))
            data = j.fill(page, "field-config-edit-form", dict({"set_default_value": "1"}, **values))
            _, body = j.post(edit(name), data + [("op", "Save settings")], expect_redirect=False)
            res["messages"].append(errors(body))
        for name, values in SETS:
            j.step = "set-" + name
            j.submit(edit(name), "field-config-edit-form", dict({"set_default_value": "1"}, **values),
                     "Save settings")
        now = datetime.datetime.now(datetime.timezone.utc)
        j.step = "node-add"
        _, _, page = j.get("/node/add/article")
        fields, _ = _fub.form_values(page, "node-article-form")
        day = lambda d: (now + datetime.timedelta(days=d)).strftime("%Y-%m-%d")
        for k, v in fields:
            if k.startswith("field_dv_"):
                v = {day(0): "<today>", day(1): "<today+1d>"}.get(v, v)
                if k.endswith("[time]") and v:
                    v = "<time>"
                res["node_add"][k] = v
        for name, *_ in FIELDS:
            cfg = "field.field.node.article.field_" + name
            row = sql(db, "SELECT data FROM config WHERE collection = '' AND name = '%s'" % cfg)
            raw = row[0][0] if row else ""
            m = re.search(r's:13:"default_value";(a:\d+:\{.*?\})s:22:"default_value_callback"', raw, re.S)
            res["raw"][cfg] = m.group(1) if m else None
            res["config"][cfg] = unser(raw).get("default_value") if raw else None
    finally:
        print("logout", j.c.logout())
    with open(os.path.join(out, "%s-defaults.json" % label), "w") as fh:
        json.dump(res, fh, indent=1, sort_keys=True, default=str)
    print(json.dumps(res, indent=1, sort_keys=True, default=str))


if __name__ == "__main__":
    main()
