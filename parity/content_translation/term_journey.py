"""Translation forms of terms, content blocks and media.

Runs, through the forms like a browser, on a `demo_umami` site:

  taxonomy_term (JOURNEY_ENTITIES contains "term"):
    1. term add (/admin/structure/taxonomy/manage/tags/add, English),
    2. Spanish translation add (/es/taxonomy/term/N/translations/add/en/es),
    3. Spanish edit (/es/taxonomy/term/N/edit),
    4. Spanish delete (/es/taxonomy/term/N/delete);
  block_content ("block"):
    1. block add (/block/add/basic),
    2. translation add (/es/admin/content/block/N/translations/add/en/es),
    3. edit (/es/admin/content/block/N),
    4. delete (/es/admin/content/block/N/delete);
  media ("media", the first image media item, which the demo translates):
    1. Spanish delete (/es/media/1/delete),
    2. translation add (/es/media/1/edit/translations/add/en/es),
    3. edit (/es/media/1/edit; the media routes hang off /media/1/edit while
       `standalone_url` is off).

After each step it dumps the entity's rows of the base, data, revision and
revision data tables (every column), its `path_alias` rows and the new
`watchdog` rows; each POST's status, redirect and the messages of the page it
redirects to. Compare two outputs with compare.py (masks: UUIDs, times, the
watchdog ID, the client IP).

Usage (as root, from the repository root; python3 -I):
  parity/content_translation/term_journey.py <base url> <out.json>
Environment: JOURNEY_HOST (the Host header of the scratch site), CT_DB (the
MySQL database), CT_DB_CONTAINER (default ddev-rupal-ref-db), JOURNEY_ENTITIES
(default "term,block,media").

Setup (never on rupal-ref): `drush site:install demo_umami
--sites-subdir=ctt-scratch --db-url=mysql://root:root@db/ctt_scratch ...`, append
`$settings['file_public_path'] = 'sites/ctt-scratch/files';` and a
`$settings['deployment_identifier']` to its settings.php, dump the database and
load the dump into a second database (`ctt_rust`). PHP: the web container port
with CT_DB=ctt_scratch; Rupal: the `drupal-themes` build serving the scratch
settings.php with RUPAL_DATABASE_URL=.../ctt_rust and CT_DB=ctt_rust; both with
JOURNEY_HOST=ctt-scratch. Before a second PHP run restore the dump and change the
deployment identifier. Drop both databases and the site folder at the end.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../journeys/node"))
sys.path.insert(0, HERE)
from nform_client import Client  # noqa: E402
import journey  # noqa: E402
from journey import form_fields, sql  # noqa: E402
import html  # noqa: E402
import re  # noqa: E402

# The messages of Claro (`messages__content`) and Umami (`messages__item`).
MESSAGES = re.compile(r'<(?:div|li|span) class="messages__(?:content|item)"[^>]*>(.*?)</(?:div|li|span)>', re.S)


def submit(client, path, form_id, changes, op, log):
    """journey.submit() with the messages of both themes."""
    st, h, page = client.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s" % (path, st))
    fields = form_fields(page, form_id)
    names = [f[0] for f in fields]
    for k, v in changes.items():
        if k in names:
            for f in fields:
                if f[0] == k:
                    f[1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, _ = client.post(path, [tuple(f) for f in fields])
    location = re.sub(r"^https?://[^/]+", "", next((v for k, v in h.items() if k.lower() == "location"), ""))
    messages = []
    if location:
        _, _, page2 = client.get(location)
        messages = [
            re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", m))).strip()
            for m in MESSAGES.findall(page2)
        ]
    log.append({"path": path, "status": st, "location": location, "messages": messages})
    if st not in (302, 303):
        raise RuntimeError("POST %s: %s" % (path, st))

TABLES = {
    "taxonomy_term": [
        ("taxonomy_term_data", "tid", "tid"),
        ("taxonomy_term_field_data", "tid", "tid, langcode"),
        ("taxonomy_term_revision", "tid", "revision_id"),
        ("taxonomy_term_field_revision", "tid", "revision_id, langcode"),
        ("taxonomy_term__parent", "entity_id", "langcode, delta"),
    ],
    "block_content": [
        ("block_content", "id", "id"),
        ("block_content_field_data", "id", "id, langcode"),
        ("block_content_revision", "id", "revision_id"),
        ("block_content_field_revision", "id", "revision_id, langcode"),
        ("block_content__field_body", "entity_id", "langcode, delta"),
    ],
    "media": [
        ("media", "mid", "mid"),
        ("media_field_data", "mid", "mid, langcode"),
        ("media_revision", "mid", "vid"),
        ("media_field_revision", "mid", "vid, langcode"),
    ],
}
# The log channels of the forms (not cron, user or update: PHP's automated
# cron runs on the first request after a restore).
CHANNELS = ["taxonomy", "block_content", "media", "content", "content_translation"]
PATHS = {
    "taxonomy_term": "/taxonomy/term/%s",
    "block_content": "/admin/content/block/%s",
    "media": "/media/%s",
}


def dump(entity_type, eid, watchdog_from):
    out = {}
    for table, col, order in TABLES[entity_type]:
        out[table] = sql("SELECT * FROM %s WHERE %s = %s ORDER BY %s" % (table, col, eid, order))
    out["path_alias"] = sql(
        "SELECT * FROM path_alias WHERE path = '%s' ORDER BY id" % (PATHS[entity_type] % eid)
    )
    out["watchdog"] = sql(
        "SELECT * FROM watchdog WHERE wid > %d AND type IN (%s) ORDER BY wid"
        % (watchdog_from, ", ".join("'%s'" % t for t in CHANNELS))
    )
    return out


def main():
    base, out = sys.argv[1], sys.argv[2]
    journey.DB = os.environ.get("CT_DB", journey.DB)
    which = os.environ.get("JOURNEY_ENTITIES", "term,block,media").split(",")
    watchdog_from = int(sql("SELECT COALESCE(MAX(wid), 0) AS m FROM watchdog")[0]["m"])
    client = Client(base)
    client.login()
    steps = []
    log = []
    try:
        if "term" in which:
            submit(client, "/admin/structure/taxonomy/manage/tags/add", "taxonomy-term-tags-form", {
                "name[0][value]": "Translation journey",
                "description[0][value]": "English description.",
            }, "Save", log)
            tid = sql("SELECT MAX(tid) AS m FROM taxonomy_term_data")[0]["m"]
            steps.append(("term add", dump("taxonomy_term", tid, watchdog_from)))
            submit(client, "/es/taxonomy/term/%s/translations/add/en/es" % tid, "taxonomy-term-tags-form", {
                "name[0][value]": "Viaje de traducción",
                "description[0][value]": "Descripción española.",
                "path[0][alias]": "/viaje-traduccion",
            }, "Save", log)
            steps.append(("term translation add", dump("taxonomy_term", tid, watchdog_from)))
            submit(client, "/es/taxonomy/term/%s/edit" % tid, "taxonomy-term-tags-form", {
                "name[0][value]": "Viaje de traducción editado",
            }, "Save", log)
            steps.append(("term translation edit", dump("taxonomy_term", tid, watchdog_from)))
            submit(client, "/es/taxonomy/term/%s/delete" % tid, "taxonomy-term-tags-delete-form", {},
                   "Delete Spanish translation", log)
            steps.append(("term translation delete", dump("taxonomy_term", tid, watchdog_from)))
        if "block" in which:
            submit(client, "/block/add/basic", "block-content-basic-form", {
                "info[0][value]": "Translation journey block",
                "field_body[0][value]": "<p>English block.</p>",
            }, "Save", log)
            bid = sql("SELECT MAX(id) AS m FROM block_content")[0]["m"]
            steps.append(("block add", dump("block_content", bid, watchdog_from)))
            submit(client, "/es/admin/content/block/%s/translations/add/en/es" % bid, "block-content-basic-add-form", {
                "info[0][value]": "Bloque del viaje",
                "field_body[0][value]": "<p>Bloque español.</p>",
            }, "Save", log)
            steps.append(("block translation add", dump("block_content", bid, watchdog_from)))
            submit(client, "/es/admin/content/block/%s" % bid, "block-content-basic-edit-form", {
                "info[0][value]": "Bloque del viaje editado",
            }, "Save", log)
            steps.append(("block translation edit", dump("block_content", bid, watchdog_from)))
            submit(client, "/es/admin/content/block/%s/delete" % bid, "block-content-basic-delete-form", {},
                   "Delete Spanish translation", log)
            steps.append(("block translation delete", dump("block_content", bid, watchdog_from)))
        if "media" in which:
            mid = "1"
            submit(client, "/es/media/%s/delete" % mid, "media-image-delete-form", {},
                   "Delete Spanish translation", log)
            steps.append(("media translation delete", dump("media", mid, watchdog_from)))
            submit(client, "/es/media/%s/edit/translations/add/en/es" % mid, "media-image-add-form", {
                "name[0][value]": "Quiche del viaje",
            }, "Save", log)
            steps.append(("media translation add", dump("media", mid, watchdog_from)))
            submit(client, "/es/media/%s/edit" % mid, "media-image-edit-form", {
                "name[0][value]": "Quiche del viaje editado",
            }, "Save", log)
            steps.append(("media translation edit", dump("media", mid, watchdog_from)))
    finally:
        client.logout()
        with open(out, "w") as f:
            json.dump({"steps": steps, "log": log}, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
