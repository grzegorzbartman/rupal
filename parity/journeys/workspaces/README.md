# Workspaces scratch site

`scratch.sh up` installs `standard` into its own database (`ws_scratch`, site folder
`sites/ws-scratch`), enables `workspaces`, `workspaces_ui` and `rupal_parity`, uninstalls `update`
and runs `setup.php`. It appends a fixed `hash_salt` (`rupal-workspaces-scratch`) and the fixed clock
of `rupal_parity` to the site's `settings.php`. The salt fixes the query negotiator token of the
`stage` workspace (`pc8rCVdx`) that `parity/scenarios-html-workspaces/020-*.yml` uses. Never run it
against the shared `db`. `scratch.sh down` drops the database and the site folder.

Rupal serves the scratch database with the same salt:

    RUPAL_HASH_SALT=rupal-workspaces-scratch RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/ws_scratch \
      target/debug/rupal --settings /home/dev/rupal-ref/web/sites/ws-scratch/settings.php \
      serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:<port>

## Page parity

    PHP_URL=http://127.0.0.1:<ddev web port> SITE_URI=http://ws-scratch RUPAL_PARITY_HOST=ws-scratch \
      RUPAL_DB=ws_scratch SCENARIOS=parity/scenarios-html-workspaces RUPAL_URL=http://127.0.0.1:<port> \
      scripts/parity-html-admin.sh /tmp/<out>

`010-workspaces-admin.yml`: 9 pages in Live (list, add, manage, edit, activate, publish,
switch-to-live, `/admin/config/workflow`, `/admin/content`). `020-workspaces-active.yml`: 8 pages
after `?workspace=stage&token=pc8rCVdx` activated `stage` in the session (the list, the manage
page, the activate page (403), publish, switch-to-live, `/admin/content`, `/node/add/article`).
Result on 2026-12-03: 17/17 pages with 0 differing lines, headers equal. The asset tag check is
equal on warm pages.

## Journey (DB rows)

PHP and Rupal run the journey one after the other on the same scratch database:

    JOURNEY_HOST=ws-scratch python3 -I parity/journeys/workspaces/journey.py http://127.0.0.1:<ddev web port> wsj-php /tmp/<out>/php
    JOURNEY_HOST=ws-scratch python3 -I parity/journeys/workspaces/journey.py http://127.0.0.1:<rupal port> wsj-rupal /tmp/<out>/rupal
    python3 -I parity/journeys/workspaces/compare.py /tmp/<out>/php wsj-php /tmp/<out>/rupal wsj-rupal

Steps, as admin: 1 node add in Live, 2 workspace add form, 3 activate form, 4 node edit in the
workspace (a pending revision that the workspace tracks), 5 the node page in the workspace and in
Live (the two titles), 6 publish form, 7 switch-to-live form and the node page in Live. After each
step the rows of `node*`, `workspace*`, `workspace_association*` and the journey's `watchdog` rows
(types `content`, `workspaces`) are written.

`compare.py` masks: node IDs and revision IDs, workspace revision IDs and `wid` by their order of
appearance; `uuid`, `changed`, `created`, `revision_timestamp`, `timestamp`, `hostname` by `*`;
`/node/<nid>` by `/node/#`; the run label (and its machine name form in the workspace ID) by `X`;
the lengths of serialized strings that contain the label. Result on 2026-12-03: 55/55 tables equal.

## Cleanup

The journey deletes its node through the delete form (in Live) and its workspace with Drush. A run
that crashed leaves a workspace `wsj_<label>`: `ddev drush --uri=http://ws-scratch entity:delete
workspace wsj_<label>`. At the end: `scratch.sh down`.

## Entity queries, path aliases, the menu tree

    parity/journeys/workspaces/query_parity.sh up       # scratch site wsq-scratch
    parity/journeys/workspaces/query_parity.sh golden   # -> crates/rupal-entity/tests/fixtures/workspaces_query/golden.json
    RUPAL_WSQ_MYSQL_URL=mysql://root:root@127.0.0.1:<db port>/wsq_scratch \
      cargo test -p rupal-entity --test workspaces_query   # also -p rupal-page --test workspaces_alias,
                                                           # -p rupal-menu --test workspaces_tree
    parity/journeys/workspaces/query_parity.sh down

`query_setup.php` adds, after `views_setup.php`, the aliases `/wsq-alpha` (node 1) and `/wsq-gamma`
(node 3) and the main menu links "WSQ Live link" and "WSQ Gamma link" in Live; in `stage` the alias
of node 1 becomes `/wsq-alpha-stage`, the new alias `/wsq-delta` (node 4), "WSQ Live link" is renamed
"WSQ Live link in stage" and the link "WSQ Stage link" is new. `query_matrix.php` writes the entity
query SQL and results of `cases.json`, the alias base query and lookups, and the main menu tree, in
Live and in `stage`. Result on 2026-12-06: 32/32 entity query SQL byte-equal and 32/32 results,
2/2 alias base queries, 16/16 lookups, 4/4 menu trees.
