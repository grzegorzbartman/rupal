"""Content translation metadata journey.

The `content_translation_*` columns that entity saves write on a site
installed with `demo_umami`: PHP's (a scratch site of
`drush site:install demo_umami`) and Rupal's (`rupal site:install demo_umami`
on SQLite, no `entity.definitions.installed` rows). The steps go
through the forms, like a browser:

  1. node add (/node/add/article),
  2. node edit (new revision),
  3. Spanish translation add (/es/node/N/translations/add/en/es),
  4. English edit with "Flag other translations as outdated",
  5. term add (/admin/structure/taxonomy/manage/tags/add),
  6. term edit,
  7. media edit (the first image media item, no change).

After each step it dumps, for the node, the term and the media item of the
journey, the rows of the data and revision data tables: langcode,
default_langcode and every `content_translation_*` column. Masks: entity and
revision ids become their order in the dump; `content_translation_created`
becomes "<time>" when set; the demo's own rows are not dumped (PHP's and
Rupal's demo content differ).

Usage (as root, from the repository root; python3 -I):
  parity/content_translation/metadata_journey.py <base url> <out.json> mysql:<db>
  parity/content_translation/metadata_journey.py <base url> <out.json> sqlite:<file>
Environment: JOURNEY_HOST (the Host header of a sites-subdir scratch site),
CT_DB_CONTAINER (default ddev-rupal-ref-db).
Compare the two outputs with `diff` (equal JSON = parity).
"""
import json
import os
import re
import sqlite3
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../journeys/node"))
sys.path.insert(0, HERE)
from nform_client import Client  # noqa: E402
from journey import form_fields  # noqa: E402

CONTAINER = os.environ.get("CT_DB_CONTAINER", "ddev-rupal-ref-db")

# (entity type, data table, revision data table, id column, revision column)
TABLES = {
    "node": ("node_field_data", "node_field_revision", "nid", "vid"),
    "taxonomy_term": ("taxonomy_term_field_data", "taxonomy_term_field_revision", "tid", "revision_id"),
    "media": ("media_field_data", "media_field_revision", "mid", "vid"),
}


class Db:
    def __init__(self, spec):
        self.kind, self.name = spec.split(":", 1)

    def rows(self, query):
        if self.kind == "sqlite":
            con = sqlite3.connect(self.name)
            con.row_factory = sqlite3.Row
            try:
                return [
                    {k: (None if r[k] is None else str(r[k])) for k in r.keys()}
                    for r in con.execute(query).fetchall()
                ]
            finally:
                con.close()
        out = subprocess.run(
            ["docker", "exec", CONTAINER, "mysql", "-uroot", "-proot", "--batch", self.name, "-e", query],
            capture_output=True, check=True, text=True,
        ).stdout
        lines = [line for line in out.split("\n") if line != ""]
        if not lines:
            return []
        head = lines[0].split("\t")
        return [
            {k: (None if v == "NULL" else v) for k, v in zip(head, line.split("\t"))}
            for line in lines[1:]
        ]

    def columns(self, table):
        if self.kind == "sqlite":
            return [r["name"] for r in self.rows("SELECT name FROM pragma_table_info('%s') ORDER BY cid" % table)]
        return [
            r["COLUMN_NAME"]
            for r in self.rows(
                "SELECT COLUMN_NAME FROM information_schema.columns WHERE table_schema = '%s' "
                "AND table_name = '%s' ORDER BY ORDINAL_POSITION" % (self.name, table)
            )
        ]

    def one(self, query):
        rows = self.rows(query)
        return next(iter(rows[0].values())) if rows else None


def dump(db, ids):
    out = {}
    for entity_type, eid in ids.items():
        data, revision, id_col, rev_col = TABLES[entity_type]
        for table in (data, revision):
            meta = [c for c in db.columns(table) if c.startswith("content_translation_")]
            cols = [id_col, rev_col, "langcode", "default_langcode"] + meta
            order = "%s, langcode" % rev_col
            rows = db.rows("SELECT %s FROM %s WHERE %s = %s ORDER BY %s" % (
                ", ".join(cols), table, id_col, eid, order))
            revs = sorted({int(r[rev_col]) for r in rows})
            for r in rows:
                r[id_col] = "<%s>" % entity_type
                r[rev_col] = "<rev %d>" % revs.index(int(r[rev_col]))
                if r.get("content_translation_created") is not None:
                    r["content_translation_created"] = "<time>"
            out[table] = rows
    return out


def submit(client, path, form_id, changes, op):
    st, h, page = client.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s" % (path, st))
    fields = form_fields(page, form_id)
    names = [f[0] for f in fields]
    for k, v in changes.items():
        if v is None:
            fields = [f for f in fields if f[0] != k]
        elif k in names:
            for f in fields:
                if f[0] == k:
                    f[1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, _ = client.post(path, [tuple(f) for f in fields])
    location = next((v for k, v in h.items() if k.lower() == "location"), "")
    if st not in (302, 303):
        raise RuntimeError("POST %s: %s" % (path, st))
    return re.sub(r"^https?://[^/]+", "", location)


def main():
    base, out, spec = sys.argv[1], sys.argv[2], sys.argv[3]
    db = Db(spec)
    client = Client(base)
    client.login()
    steps = []
    ids = {}
    try:
        submit(client, "/node/add/article", "node-article-form", {
            "title[0][value]": "Content translation metadata",
            "body[0][value]": "<p>English text.</p>",
        }, "Save")
        ids["node"] = db.one("SELECT MAX(nid) FROM node_field_data")
        steps.append(("node add", dump(db, ids)))
        nid = ids["node"]
        submit(client, "/node/%s/edit" % nid, "node-article-edit-form", {
            "title[0][value]": "Content translation metadata edited",
        }, "Save")
        steps.append(("node edit", dump(db, ids)))
        submit(client, "/es/node/%s/translations/add/en/es" % nid, "node-article-form", {
            "title[0][value]": "Metadatos de traducción",
            "body[0][value]": "<p>Texto español.</p>",
        }, "Save (this translation)")
        steps.append(("translation add", dump(db, ids)))
        submit(client, "/node/%s/edit" % nid, "node-article-edit-form", {
            "body[0][value]": "<p>Changed English text.</p>",
            "content_translation[retranslate]": "1",
        }, "Save (this translation)")
        steps.append(("retranslate", dump(db, ids)))
        submit(client, "/admin/structure/taxonomy/manage/tags/add", "taxonomy-term-tags-form", {
            "name[0][value]": "Content translation metadata",
        }, "Save")
        ids["taxonomy_term"] = db.one("SELECT MAX(tid) FROM taxonomy_term_field_data")
        steps.append(("term add", dump(db, ids)))
        submit(client, "/taxonomy/term/%s/edit" % ids["taxonomy_term"], "taxonomy-term-tags-form", {
            "name[0][value]": "Content translation metadata edited",
        }, "Save")
        steps.append(("term edit", dump(db, ids)))
        ids["media"] = db.one("SELECT MIN(mid) FROM media_field_data WHERE bundle = 'image'")
        submit(client, "/media/%s/edit" % ids["media"], "media-image-edit-form", {}, "Save")
        steps.append(("media edit", dump(db, ids)))
    finally:
        client.logout()
        with open(out, "w") as f:
            json.dump({"steps": steps}, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
