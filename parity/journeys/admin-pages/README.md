# Admin pages: the forms on PHP and on Rupal

The same form posts (`requests`, no JS) on a PHP scratch site and on a copy of its database served
by Rupal; afterwards the config rows (and `user__roles`, `path_alias`, `path_alias_revision`) are
compared. Scratch sites only, never `db`.

1. `ddev drush site:install standard --sites-subdir=r17-php --db-url=mysql://root:root@db/r17_php --db-su=root --db-su-pw=root --account-pass=admin`
   (as user `dev` in `~/rupal-ref`), then copy `r17_php` to `r17_base` (the snapshot) with
   `mariadb-dump` inside the web container.
2. PHP side: `python3 journey.py http://127.0.0.1:<web port> r17-php` (the port of
   `docker port ddev-rupal-ref-web 80/tcp`; the second argument is the `Host` of the scratch site).
3. Rupal side: `RUPAL_BIN=<rupal binary> bash reset-rust.sh` (a fresh `r17_rust` copy of the
   snapshot, the Rupal themes enabled with `theme:enable`, `rupal serve` on 8132), then
   `python3 journey.py http://127.0.0.1:8132`.
4. `php compare.php r17_base r17_php r17_rust`: every config object that changed on either side,
   without `uuid` (image effects keyed by order; the theme switch of the Rupal copy left out).

Steps: permissions (all, role and module forms), roles (add, rename, weights, add + delete),
performance and "Clear all caches", date formats, URL aliases (with two validation errors), image
styles and effects, global theme settings, text format weights.

Result (2026-12-04): 37 posts on each side with the same messages and redirects;
13/13 changed config objects and tables equal. Clean up afterwards: drop the databases `r17_php`,
`r17_base`, `r17_rust` and the folder `web/sites/r17-php` (and `web/sites/sites.php` if drush
created it).

## the forms behind the lists

Scratch site `adm2-php` (`--sites-subdir=adm2-php`, database `adm2_php`), then
`drush pm:install comment responsive_image` (Drupal 12's standard profile has neither) and the
snapshot `adm2_base`. `reset-rust.sh` takes `SITE`, `BASE`, `DB` and `PORT`
(`SITE=adm2-php BASE=adm2_base DB=adm2_rust PORT=8141`).

1. Steps `step_text_format_forms step_comment_types step_responsive_image_styles
   step_display_modes` on both sides, then `php compare.php adm2_base adm2_php adm2_rust`:
   16/16 changed config objects equal; the messages of every post equal.
2. `export_check.py <php url> adm2-php <rupal url>`: the single export of 6 items and the full
   archive (123/123 entries equal, the Rupal theme switch left out).
3. Second snapshot `adm2_base2`: `drush pm:install language content_translation rest
   serialization` and a script that adds two content types, the content translation settings of
   one and of users, and `rest.resource.dblog`. `step_permissions_ct_rest`: the permission names of
   the full and the module page (count and SHA-1 printed by both sides) and a role save: 1/1 equal.
4. Third snapshot `adm2_base3`: `drush theme:install stark`. `step_theme_settings_stark`:
   `stark.settings` 1/1 equal.

Not compared: saving a format with CKEditor 5 (Rupal answers 501; without JS, PHP answers 500 when
"None" is chosen for the editor of full_html: the subform values reach
`Ckeditor5Hooks::editorPresave()` as strings). Clean up: drop `adm2_php`, `adm2_base`,
`adm2_base2`, `adm2_base3`, `adm2_rust` and `web/sites/adm2-php`.
