# Views plugins scratch site and journey

Scratch sites only: never the shared `db`.

1. `parity/views-plugins/scratch.sh up` (`VP_SITE`, default `vp-scratch`): `standard` with
   `rupal_parity` (fixed clock 1796200000), the data of `setup.php` (16 nodes by 4 users over
   two years, a tags hierarchy, the roles `editor` and `writer`).
2. Goldens: `modules/views/tests/fixtures/plugins_matrix.php` (command in
   `docs/guides/modules/views.md` Part 11), then
   `RUPAL_VP_MYSQL_URL=mysql://root:root@127.0.0.1:<db port>/vp_scratch cargo test -p
   rupal-module-views --test plugins_golden`.
3. The journey on Rupal's admin theme: copy the database before the journey,
   `CREATE DATABASE vp_rupal` and `mysqldump vp_scratch | mysql vp_rupal` in
   `ddev-rupal-ref-db`, then on the copy
   `RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/vp_rupal rupal --settings
   <docroot>/sites/vp-scratch/settings.php theme:enable rupal_front --default` and
   `... theme:enable rupal_admin --admin`; serve the copy with the default build
   (`rupal ... serve --listen 127.0.0.1:<port>`), PHP serves `vp_scratch`
   (`docker port ddev-rupal-ref-web 80/tcp`):

   ```
   JOURNEY_HOST=vp-scratch parity/views-plugins/journey.sh http://127.0.0.1:<web port> \
     http://127.0.0.1:<port> <out>
   ```

   It prints `== step N` and the row comparison of each step.

Cleanup: `parity/views-plugins/scratch.sh down`, `DROP DATABASE vp_rupal`.

## Revision 11

`setup.php` also adds a `text_long` body, an integer `field_rating` and a boolean
`field_featured` to articles. The goldens of Part 12 of `docs/guides/modules/views.md` run as
above (now 112 cases). The page check, on a copy of the scratch database on Rupal's themes:

```
VP_SITE=vp-scratch parity/views-plugins/pages.sh setup target-<prefix>/debug/rupal
VP_SITE=vp-scratch parity/views-plugins/pages.sh serve target-<prefix>/debug/rupal <port> &
VP_SITE=vp-scratch parity/views-plugins/pages.sh compare <port>      # values = PHP
JOURNEY_HOST=vp-scratch parity/views-plugins/journey11.sh http://127.0.0.1:<web port> \
  http://127.0.0.1:<port> <out>                                     # Views UI rows = PHP
AXE_CORE=<axe.min.js> node parity/views-plugins/pages_check.js --url http://127.0.0.1:<port> \
  --login admin:admin                                               # after journey11.sh
```

Cleanup: `pages.sh down`, then `scratch.sh down`.

## Revision 12

The Views UI options forms of the revision 11 field plugins, the preview, break lock and the
fields report, on a scratch site of its own (`VP_SITE=vp12-scratch`):

```
VP_SITE=vp12-scratch parity/views-plugins/scratch.sh up
VP_SITE=vp12-scratch parity/views-plugins/pages.sh setup target-<prefix>/debug/rupal
VP_SITE=vp12-scratch parity/views-plugins/pages.sh serve target-<prefix>/debug/rupal <port> &
JOURNEY_HOST=vp12-scratch parity/views-plugins/journey12.sh http://127.0.0.1:<web port> \
  http://127.0.0.1:<port> <out>                                     # rows = PHP
JOURNEY_HOST=vp12-scratch parity/views-plugins/journey11.sh ...     # the preview golden's views
drush --uri=http://vp12-scratch php:script parity/views-plugins/report_fields.php > fields.txt
AXE_CORE=<axe.min.js> node parity/views-plugins/pages_check12.js --url http://127.0.0.1:<port> \
  --login admin:admin --php-fields fields.txt
```

`journey.sh` takes `PHP_DB`/`RUPAL_DB` for databases other than `vp_scratch`/`vp_rupal`. The
goldens (`modules/views_ui/tests/fixtures/field_forms.php`, `options_forms.php`, `preview.php`)
are dumped with `drush php:script` on the same site (`preview.php` after the journeys).

Cleanup: `pages.sh down`, then `scratch.sh down` (both with `VP_SITE=vp12-scratch`).

## Revision 13

The remaining forms of the edit page (analyze, edit details, reorder displays, rearrange
filters with groups, extra and aggregation settings), Expose sort, grouped filters, the
relationship forms and the multiple value settings of a field, on a scratch site of its own:

```
VP_SITE=vp13-scratch parity/views-plugins/scratch.sh up
VP_SITE=vp13-scratch parity/views-plugins/pages.sh setup target-<prefix>/debug/rupal
VP_SITE=vp13-scratch parity/views-plugins/pages.sh serve target-<prefix>/debug/rupal <port> &
JOURNEY_HOST=vp13-scratch parity/views-plugins/journey13.sh http://127.0.0.1:<web port> \
  http://127.0.0.1:<port> <out>                                     # rows = PHP
# restart the Rupal server (view routes are built at boot), then:
JOURNEY_HOST=vp13-scratch python3 parity/views-plugins/journey13_pages.py \
  http://127.0.0.1:<web port> http://127.0.0.1:<port> <out>          # page values = PHP
JOURNEY_HOST=vp13-scratch parity/views-plugins/journey13_ajax.sh http://127.0.0.1:<web port> \
  http://127.0.0.1:<port> <out2>                                    # AJAX command lists
AXE_CORE=<axe.min.js> node parity/views-plugins/pages_check13.js --url http://127.0.0.1:<port> \
  --login admin:admin
```

`PAGES=1` runs `journey13_pages.py` at the end of `journey13.sh` (a rerun: the server knows the
view's route from the first run). The facts the revision added to `src/data/handler_info.rs` come
from `modules/views_ui/tests/fixtures/handler_info13.php` on the same site. Cleanup:
`pages.sh down`, then `scratch.sh down` (both with `VP_SITE=vp13-scratch`).

## REST export

`rest_export/`: a `standard` scratch site `vrest-scratch` with rest + serialization, three nodes
and the wizard views of `setup.php` (node: page + export, export only, block + export; users:
page + export; a copy with `formats: {json}` and `auth: [cookie]`).

```
parity/views-plugins/rest_export/scratch.sh up
parity/views-plugins/rest_export/scratch.sh config <dir>   # the wizard goldens of views_ui
# rupal serve (drupal-themes build) on the scratch settings, port 8297 (RUPAL_URL), then:
parity/views-plugins/rest_export/run.sh <out>   # "n/n equal" + the known gaps
parity/views-plugins/rest_export/scratch.sh down
```

## Revision 18

The field rewrite options, on a scratch site of its own (`VP_SITE=vrw-scratch`):

```
VP_SITE=vrw-scratch parity/views-plugins/scratch.sh up
# golden: the command in the header of modules/views/tests/fixtures/render_text.php
docker cp parity/views-plugins/render_text_page.php ddev-rupal-ref-web:/tmp/render_text_page.php
docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
  vendor/bin/drush --uri=http://vrw-scratch php:script /tmp/render_text_page.php   # view rupal_rt
VP_SITE=vrw-scratch parity/views-plugins/pages.sh setup target-<prefix>/debug/rupal
VP_SITE=vrw-scratch parity/views-plugins/pages.sh serve target-<prefix>/debug/rupal <port> &
python3 parity/views-plugins/render_text_page.py http://127.0.0.1:<web port> vrw-scratch \
  http://127.0.0.1:<port> [--login]                                 # n/n cells equal
```

Cleanup: `VP_SITE=vrw-scratch parity/views-plugins/pages.sh down`, then `scratch.sh down`.
