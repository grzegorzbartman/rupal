# Config import, logo and favicon uploads, CKEditor 5 settings

The same form posts (`requests`, no JS; the batch pages are followed through their
`<meta http-equiv="Refresh">`) on a PHP scratch site and on a copy of its database served by
Rupal; afterwards the config rows, `config_snapshot`, the module rows of `key_value`, the
`config_importer` lock, `file_managed` and the uploaded public files are compared. Scratch sites
only, never `db`.

1. As user `dev` in `~/rupal-ref`:
   `ddev drush site:install standard --sites-subdir=cfg-php --db-url=mysql://root:root@db/cfg_php --db-su=root --db-su-pw=root --account-pass=admin`,
   `ddev drush --uri=http://cfg-php theme:install stark`, then copy `cfg_php` to the snapshot
   `cfg_base` with `mariadb-dump` inside the web container.
2. `RUPAL_BIN=<rupal binary> [OUT=<dir>] bash run.sh [steps]`: once per `OUT`, the language
   module's config of a PHP clone (`drush pm:install language` and `config:export` on `cfg-php`,
   the `language.*.yml` files into `$OUT/lang`); then `reset.sh` (both databases from
   `cfg_base`, the public files and sync directories emptied, the temporary files of both sides
   removed, `cfg_rust` with the Rupal themes and `rupal serve` on 8153 from the site folder
   `sites/cfg-rust`, a copy of the PHP settings.php with its own `file_public_path`), the
   journey on both sides, the diff of the messages and `compare.php cfg_base cfg_php cfg_rust`.

Steps (`journey.py`): `step_single` (9 single imports: new, changed simple config, changed entity,
unchanged, invalid YAML, missing ID, UUID mismatch, dependency errors, custom ID),
`step_full_other_site` (an archive with another site UUID), `step_full_dependency_error`,
`step_full_language` (an archive that installs `language`, renames, adds and changes config;
"Import all"), `step_snapshot_warning`, `step_logo_favicon` (global and stark uploads, a wrong
extension), `step_ckeditor5` (basic_html saved unchanged and renamed with a filter setting,
full_html saved unchanged).

Result (2026-12-04): messages equal on 30 pages; 141/141 compared objects equal (17 config
objects, 119 `config_snapshot` rows, 4 tables, the public files).

Clean up: drop `cfg_php`, `cfg_base`, `cfg_rust`, the folders `web/sites/cfg-php` and
`web/sites/cfg-rust` (and `web/sites/sites.php` if drush created it), `/tmp/cfgimp*` in
the web container and on the host; stop `rupal serve` (`rust-serve.pid`).

## Field storage changes, field and menu deletes

`RUPAL_BIN=<rupal binary> bash cim_fields_menus.sh [keep]` (default build is enough: the
command line only): a PHP scratch site `cim-php` (database `pm_cim_php`, standard) with a string
field on users and a menu `rimp` with two links; per step the same snapshot is copied to
`pm_cim_php` (imported with `drush config:import`) and `pm_cim_rust` (imported with `rupal
config:import`), each sync directory being PHP's `config:export` after the same change made with
the entity API. `cim_compare.py` compares the deltas (`pm_delta.py`), the row counts, the
`entity.storage_schema.sql` rows and the error lines. Steps: A storage change on empty tables,
B schema change with data (PHP's error), C field, storage and menu deletes, D (Rupal only) a
delete with data is refused. Without `keep` the databases, `web/sites/cim-php`, its `sites.php`
line and `~/rupal-ref/cimp-work` are removed.

Result (2026-12-06): A, B, C equal; D
refused with nothing written.
