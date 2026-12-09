# Field UI journey of the user, block_content, taxonomy_term and node bundles

Guide: `docs/guides/modules/field_ui.md`. Scratch sites only
(never the shared `db`). Run as root.

| Script | Does |
|---|---|
| `scratch.sh up` | `drush site:install standard` into `fui_scratch` (`Host: fui-scratch`), `rupal_parity`, `update` uninstalled, the journey's bundles (vocabularies `fu_tags`, `fu_second`; block type `fu_second`; content types `fu_page`, `fu_second`: Drupal 12's standard has none), then the snapshot `fui_base` |
| `scratch.sh reset` / `copy` | `fui_base` to `fui_scratch` (PHP starts again) / to `fui_rupal` (the Rupal copy) |
| `scratch.sh down` | drops the three databases and the site folder |
| `serve.sh <rupal> <port>` | `rupal serve` (the `drupal-themes` build) on `fui_rupal` with the site's `settings.php` and hash salt |
| `journey.py <base> <label> <db> <out> [step ...]` | logs in as admin and runs the steps per bundle (prefix `u`, `b`, `t`, `n`): add a plain text and an integer field, edit field and storage settings (`max_length` changes the table), swap the form display weights, widget settings (cog, Update, Save), view display, formatter settings, enable/edit/disable the `full` view mode, user's `register` form mode (custom display settings), re-use the text field on `fu_second`, delete. After each step `<out>/<label>-<step>.json`: config rows of fields and displays (decoded without `uuid`, and serialized with the UUID masked), `SHOW CREATE TABLE` of the dedicated tables, the field_ui tempstore names; `<label>-log.json`: every request with status, redirect, status messages of the next page and form errors |
| `journey.py` steps `x-*` | on `fu_page`: list fields (`list_string` with "Add another item", `list_integer` with an invalid key first, "Remove" of a row), references to terms (target bundles, auto-create; later a second vocabulary and unlimited cardinality), nodes ("Update form", sort by title) and users (anonymous excluded), boolean labels, decimal precision/scale and minimum, date-only datetime, link type and title, email, timestamp, file (extensions, directory, size, description, display field) and image (minimum resolution, title field) fields; the widget types and the settings of seven widgets, the formatter types and the settings of ten formatters; the settings summary of every row of both display pages (`x-w-summary`, `x-f-summary`, digits masked: they hold the current date); delete |
| `plugins.php` + `plugins.py <dump> <fixture>` | PHP's applicable widget/formatter options, default settings, `settingsForm()` and `settingsSummary()` of every plugin of every Field UI field type (with settings variants), and the site facts they read; `plugins.py` writes `modules/field_ui/tests/fixtures/plugins.json` (time zone lists as a marker) for `tests/plugins_golden.rs`. Copy to `~/rupal-ref/rupal-spikes/`, `ddev drush --uri=http://<site> php:script ...` |
| `list-check.js --url <site> --rupal <bin> --site <dir>` | the owner's list check on Rupal's themes: list_string and list_integer fields with several allowed values ("Add another item", weights, "Remove"), the stored values, `options_select`/`options_buttons` with cardinality 1 and unlimited, `list_default`/`list_key`, the `node__field_*` keys, the preselected edit form, a value in use (disabled, label cleared, refused removal); axe per page |
| `plugins_more.php` | the same facts for the `responsive_image` formatter (and the `text_textarea_with_summary` widget when the contributed `text_with_summary` module is installed) on a scratch site with `responsive_image`; `plugins.py` writes `modules/field_ui/tests/fixtures/plugins_more.json` |
| `journey.py ... x-ri x-ri-type x-ri-settings x-ri-summary x-ri-del` | revision 4, only when named (the site needs `responsive_image`): an image field, the `responsive_image` formatter, its cog (style `wide`, link, `eager`), the summaries, delete. 2026-12-06 on `fui-tws` (`standard` + `responsive_image` + `fu_page`, one dump for both sides): 5/5 steps, config 103/103 decoded and serialized, tables 8/8, tempstore 5/5, requests 13/13 |
| `fieldforms.php` | PHP's `FieldConfigEditForm` storage, field settings and default value elements of every Field UI field type (saves a field per type on `fu_page` and deletes it); a reading aid, no test reads it |
| `compare.py <out>` | per step PHP vs Rupal: config (decoded and serialized bytes), DDL, tempstore, requests; exits 1 on a difference |
| `run.sh php <out>` / `run.sh rupal <out> <rupal> <port>` | reset + PHP journey / copy + serve + Rupal journey + compare |
| `ui-check.js --url <rupal site> [--out <dir>]` | the same forms on Rupal's themes in Chromium with JavaScript (htmx), on a site of `scripts/rupal-ui/site.sh`: status, axe-core (WCAG 2.x A/AA) inside `<main>`, JS errors, `/core/` requests; `AXE_CORE=<axe.min.js>` |

Order: `scratch.sh up`; `run.sh php <out>`; `run.sh rupal <out> target-<prefix>/debug/rupal
<free port>`; `scratch.sh down`.

Other scratch site names: `FUI_SITE=<site> FUI_BASE=<db> FUI_COPY=<db>` for every script
(`run.sh` derives the database names from them).

## Result with the list steps (2026-12-04, after the merge of main)

`x-*` steps only (`journey.py ... x-...`): 58/58 equal; config 2262/2262 decoded and serialized,
DDL and node rows 1200/1200, tempstore 58/58, requests 178/178. `list-check.js`: 21/21 pass.

## Result with the `x-*` steps (2026-12-04)

`compare.py` on `fui2-scratch`: 110/110 steps equal; config 4333/4333 decoded and 4333/4333
serialized rows equal, DDL 1106/1106 byte-equal, tempstore names 110/110, requests 299/299
(including the settings summaries of both display pages, digits masked). `ui-check.js`: 83/83
pages ok (200, axe 0, JS errors 0, `/core/` requests 0).

## Result (2026-12-04)

`compare.py`: 60/60 steps equal; config 1659/1659 decoded and 1659/1659 serialized rows equal,
DDL 182/182 byte-equal, tempstore names 60/60, requests 148/148. Not compared: `key_value`
rows of a new storage, cache tags, `watchdog`.

`ui-check.js` on a fresh `scripts/rupal-ui/site.sh` site: 58/58 pages ok (200, axe 0, JS errors
0, `/core/` requests 0) for user, block type `basic` and vocabulary `tags`.
