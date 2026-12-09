# Content moderation scratch site

`scratch.sh up` installs `standard` into its own database (`wf_scratch`, site folder
`sites/wf-scratch`), enables `workflows`, `content_moderation` and `rupal_parity`, uninstalls
`update` and applies the `editorial` workflow to a new `article` type (`setup.php`). Never run it
against the shared `db`.

Page parity (Rupal serving the scratch database on a free port):

    PHP_URL=http://127.0.0.1:<ddev web port> SITE_URI=http://wf-scratch RUPAL_PARITY_HOST=wf-scratch \
      RUPAL_DB=wf_scratch SCENARIOS=parity/scenarios-html-workflows RUPAL_URL=http://127.0.0.1:<port> \
      scripts/parity-html-admin.sh /tmp/<out>

Journey of the moderation runtime (`journey.py`, as admin; PHP and Rupal one after the other on
the same scratch database):

    JOURNEY_HOST=<site> python3 -I parity/journeys/content_moderation/journey.py http://127.0.0.1:<ddev web port> cmj-php /tmp/<out>/php
    JOURNEY_HOST=<site> python3 -I parity/journeys/content_moderation/journey.py http://127.0.0.1:<rupal port> cmj-rupal /tmp/<out>/rupal
    python3 -I parity/journeys/content_moderation/compare.py /tmp/<out>/php cmj-php /tmp/<out>/rupal cmj-rupal

Steps: 1 draft (node add form), 2 publish (edit form), 3 new draft (edit form: a pending revision,
redirect to the latest version page), 4 publish from the latest version page
(`EntityModerationForm`), 5 archive (edit form), then delete through the delete form. After each
step the rows of `node`, `node_revision`, `node_field_data`, `node_field_revision`, the four
`content_moderation_state*` tables and the journey's `watchdog` rows (type `content`) are
written; `compare.py` masks IDs (order of appearance per column family), UUIDs, times, host
names and the run label. Result on 2026-12-03: 45/45 tables equal, 0 moderation state rows left
after the delete on both sides. `JOURNEY_KEEP=1` stops after step 3 and keeps the node (for page
checks of the latest version page); delete it afterwards.

Cleanup: `scratch.sh down` drops the database, the site folder and the copied `setup.php`.

## Workflow forms

`workflow_config.py` submits the workflow admin forms on PHP and then on Rupal (same scratch
database; the `workflows.workflow.editorial` row is put back and the cache bins emptied after
each side) and compares the config rows after each step and the redirects:

    JOURNEY_HOST=<site> python3 -I parity/journeys/content_moderation/workflow_config.py http://127.0.0.1:<ddev web port> http://127.0.0.1:<rupal port> /tmp/<out>

Result (2026-12-03): 8/8 steps equal (add/edit state, add/edit/delete transition, delete
state, add/delete workflow; the UUID of the new workflow masked).

## Moderated terms, content blocks and media

`CM_SITE=cmf-scratch CM_ENTITIES=1 scratch.sh up` also installs `media` and runs
`setup_entities.php` (a `tags` vocabulary with `text_textarea` for the description, the
`editorial` workflow over `tags`, `basic` and `image`). `entity_forms.py` runs, per type, add as
Draft (the image uploaded with the no-JS Upload button), publish, a new draft (the redirect to the
latest version route), "Apply" Published on the latest version page, archive; then deletes:

    JOURNEY_HOST=cmf-scratch python3 -I entity_forms.py run http://127.0.0.1:<ddev web port> cmf-php /tmp/<out>/php
    # mysqldump the scratch database here to re-run the Rupal side alone
    rupal --settings <site>/settings.php theme:enable rupal_front --default   # and rupal_admin --admin
    JOURNEY_HOST=cmf-scratch python3 -I entity_forms.py run http://127.0.0.1:<rupal port> cmf-rupal /tmp/<out>/rupal
    python3 -I entity_forms.py compare /tmp/<out>/php cmf-php /tmp/<out>/rupal cmf-rupal

The Rupal side runs on the default build after the theme switch. Masks: entity,
revision, moderation state and file IDs by order of appearance per column family, the entity ID
in watchdog links, UUIDs, times, host names, the run label. Result: see
`docs/guides/modules/content_moderation.md`. `scratch.sh down` with the same `CM_SITE` drops it.
