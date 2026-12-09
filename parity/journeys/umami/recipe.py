"""Recipe edit journey on a demo_umami scratch site.

JOURNEY_HOST=<site> python3 -I recipe.py <base url> <out dir> <database>

PHP serves the scratch site's database and Rupal its imported copy
(`crates/rupal-import/tests/fixtures/import_sites.sh`, IMP_PREFIX=um: PHP on
`um_umami`, Rupal on `um_umami_copy`); both start from the same rows. Steps, as
admin, on recipe RECIPE_NID (default 3, not a page of the umami admin scenarios):
  1-edit-en  the English edit form: the number widgets (preparation and cooking
             time, servings), the difficulty select (options_select), the
             recipe categories (options_buttons as checkboxes: one unchecked, one
             checked), the first ingredient (string_textfield of an unlimited
             field, the multiple value table), the title, "Change to" Published
  2-edit-es  the Spanish edit form (a moderated bundle: the untranslatable
             fields are hidden), the title
After each step the rows of the node tables, of each recipe field table and of
the moderation state revisions, with the journey's `watchdog` rows of type
`content`, are written to <out>/<step>.json; each response to <out>/<step>.html.
`compare.py` compares two runs. The scratch databases are dropped afterwards
(`import_sites.sh drop`): the journey does not restore the recipe.
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import fields_of  # noqa: E402

FIELDS = (
    "field_cooking_time", "field_difficulty", "field_ingredients", "field_media_image",
    "field_number_of_servings", "field_preparation_time", "field_recipe_category",
    "field_recipe_instruction", "field_summary", "field_tags",
)


def q(db, sql):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-B", db, "-e", sql],
        capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def rows(db, nid, wid):
    result = {}
    tables = [
        ("node", "nid = %s" % nid, "nid"),
        ("node_revision", "nid = %s" % nid, "vid"),
        ("node_field_data", "nid = %s" % nid, "langcode"),
        ("node_field_revision", "nid = %s" % nid, "vid, langcode"),
    ]
    for f in FIELDS:
        tables.append(("node__" + f, "entity_id = %s" % nid, "langcode, delta"))
        tables.append(("node_revision__" + f, "entity_id = %s" % nid, "revision_id, langcode, delta"))
    tables.append(("content_moderation_state_field_revision",
                   "content_entity_type_id = 'node' AND content_entity_id = %s" % nid, "revision_id, langcode"))
    tables.append(("watchdog", "wid > %s AND type = 'content'" % wid, "wid"))
    for t, cond, order in tables:
        c = [r[0] for r in q(db, "SHOW COLUMNS FROM %s" % t)]
        result[t] = [dict(zip(c, r)) for r in q(db, "SELECT * FROM %s WHERE %s ORDER BY %s" % (t, cond, order))]
    return result


def submit(c, path, form_id, overrides, drop, op, out, step):
    st, h, page = c.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s %s" % (path, st, h.get("X-Rupal-Not-Implemented", "")))
    open(os.path.join(out, step + "-form.html"), "w").write(page)
    fields = [f for f in fields_of(page, form_id) if not any(f[0].startswith(d) for d in drop)]
    names = [f[0] for f in fields]
    for k, v in overrides.items():
        if k in names:
            fields[names.index(k)][1] = v
        else:
            fields.append([k, v])
    # The label of the save button (`Save (this translation)` on a
    # translated node): the `edit-submit` input of the form.
    for tag in re.findall(r"<input[^>]*>", page):
        if 'data-drupal-selector="edit-submit"' in tag:
            op = re.search(r'value="([^"]*)"', tag).group(1)
    fields.append(["op", op])
    st, h, body = c.post(path, [tuple(f) for f in fields])
    loc = h.get("Location") or h.get("location") or ""
    print(step, path, "POST", st, loc)
    if st not in (302, 303):
        open(os.path.join(out, step + "-error.html"), "w").write(body)
        raise RuntimeError("submit failed: %s %s" % (st, h.get("X-Rupal-Not-Implemented", "")))
    st, h, page = c.get(re.sub(r"^https?://[^/]+", "", loc))
    open(os.path.join(out, step + ".html"), "w").write(page)
    return loc


def main():
    base, out, db = sys.argv[1], sys.argv[2], sys.argv[3]
    nid = os.environ.get("RECIPE_NID", "3")
    os.makedirs(out, exist_ok=True)
    wid = q(db, "SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0]
    c = Client(base)
    c.login()
    try:
        json.dump(rows(db, nid, wid), open(os.path.join(out, "0-before.json"), "w"), indent=1)
        submit(c, "/node/%s/edit" % nid, "node-recipe-edit-form", {
            "title[0][value]": "Recipe journey",
            "field_preparation_time[0][value]": "15",
            "field_cooking_time[0][value]": "25",
            "field_number_of_servings[0][value]": "6",
            "field_difficulty": "hard",
            "field_recipe_category[30]": "30",
            "field_ingredients[0][value]": "2 eggs",
            "moderation_state[0][state]": "published",
        }, ["field_recipe_category["], "Save", out, "1-edit-en")
        json.dump(rows(db, nid, wid), open(os.path.join(out, "1-edit-en.json"), "w"), indent=1)
        submit(c, "/es/node/%s/edit" % nid, "node-recipe-edit-form", {
            "title[0][value]": "Receta del viaje",
            "moderation_state[0][state]": "published",
        }, [], "Save", out, "2-edit-es")
        json.dump(rows(db, nid, wid), open(os.path.join(out, "2-edit-es.json"), "w"), indent=1)
    finally:
        c.logout()


main()
