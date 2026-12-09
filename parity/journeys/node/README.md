# Node journey (Phase 5 exit criterion: node create, edit, delete)

Scripts used (`docs/guides/form.md`, "Entity forms"). They write to the
shared reference database: read the cleanup steps first. Run them as root from this folder
with `python3 -I` (they import `nform_client.py` from their own folder).

| Script | Does |
|---|---|
| `capture.py <base> <out> [paths]` | logs in as admin through the login form, saves each page and its `<main>` (masked `form_build_id`, `form_token`, `changed`), logs out through the confirm form |
| `journey.py <base> <label> <out> [--no-delete] [--from-edit] [--delete-only] [--full]` | creates an article through `/node/add/article` (title, published, revision log, URL alias; with `--full` also body and the tags `PHP, Rust`), edits it (new revision, log, tags `Drupal (3), php`), deletes it through the delete form; writes `<out>/<label>-nid.txt` |
| `rows.py <nid> <out.json> [label]` | the node's rows (node, revisions, field data, body, tags, `taxonomy_index`, `node_access`, `path_alias*`) and the terms named `nform-tag-*<label>` |
| `compare.py <php.json> <rupal.json>` | compares two dumps modulo IDs, UUIDs, timestamps and the label |
| `form-display.php create|delete` | the temporary `core.entity_form_display.node.article.default` (body `text_textarea`, tags, promote, sticky; no image widget) for the `--full` journey (copy it to `~/rupal-ref`, `drush php:script form-display.php create`) |

On a sites-subdir scratch site: `JOURNEY_HOST=<site>` for the HTTP client and
`JOURNEY_DRUSH_URI=http://<site>` for `rows.py` and the nid lookup of `journey.py`; `rows.py`
skips the body/tags tables when the scratch article has no such fields.

Order: PHP journey with `--no-delete`, `rows.py`; Rupal journey (`rupal serve` with
`RUPAL_HASH_SALT`, docs/guides/modules/node.md) with `--no-delete`, `rows.py`;
`compare.py`; then `--delete-only` on both and `rows.py` again (all counts 0).

Cleanup (the reference site is shared): delete the form display (`form-display.php delete`),
Rupal's cache rows (`DELETE FROM cache_<bin> WHERE serialized = 2`), PHP's
`watchdog` rows of type `content` for the journey titles, the `cachetags` rows of the new node
and alias IDs (`node:<nid>`, `node:<nid>:revisions`, `path_alias:<id>:revisions`,
`path_alias_list`, `config:entity_form_display_list`,
`config:core.entity_form_display.node.article.default`), and the `entity_autocomplete`
key/value row that PHP writes for the tags widget. Compare the table counts with a baseline
taken before the run.

`--full` on a scratch site (2026-12-07): Drupal 12's `standard` profile has no content types,
so the scratch site gets an `article` type with `body` and `field_tags` (`auto_create`) and the
form display of `form-display.php` first (see `docs/guides/modules/node.md`); three seed terms
make tid 6 `Drupal`, and `JOURNEY_EDIT_TAGS="Drupal (6), php"` names it for the edit. PHP first,
then the dump restored and Rupal: **18/18 tables after create + edit, 18/18 after delete, terms
5/5 (tid, vocabulary, name, status)**; `php` matched the existing `PHP` term on both sides.

Re-run 2026-12-06 (`drupal-themes` build): 18/18 tables after create + edit, 18/18 after
delete (without `--full`).
