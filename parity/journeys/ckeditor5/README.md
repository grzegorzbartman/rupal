# CKEditor 5 settings and the editor's image upload

The same no-JS form posts of the text format form and the same upload requests on a PHP scratch
site and on a copy of its database served by Rupal; after each step `dump.php` writes the config
rows of `editor.editor.basic_html`, `editor.editor.full_html`, `filter.format.basic_html`,
`filter.format.full_html` (without `uuid`), `file_managed`, `file_usage`, `node__body` (the site
folder and the file UUIDs normalized) and the revision count. Scratch sites only, never `db`.

1. As user `dev` in `~/rupal-ref`:
   `ddev drush site:install standard -y --sites-subdir=ck5-php --db-url=mysql://root:root@db/ck5_php --db-su=root --db-su-pw=root --account-pass=admin --site-name=ck5`;
   Drupal 12's `standard` has no content type: copy `article.php` into the site's files folder
   and run `ddev drush --uri=http://ck5-php php:script <path in the web container>` (an
   `article` type with a `text_long` body), remove the copy, `drush cr`; then copy `ck5_php` to
   the snapshot `ck5_base` with `mariadb-dump` inside the web container.
2. `RUPAL_BIN=<rupal binary> [OUT=<dir>] bash run.sh [steps]`: `reset.sh` (both databases from
   `ck5_base`, the uploaded `inline-images` of both sites removed, `ck5_rust` with the Rupal
   themes and `rupal serve` on 8156 from the site folder `sites/ck5-rust`, a copy of the PHP
   settings.php with its own `file_public_path`), the journey on both sides, the diff of
   the messages and of every dump.

Steps (`journey.py`): `step_unchanged`, `step_add_code_block`, `step_code_block_languages`,
`step_headings`, `step_list_reversed`, `step_source_add`, `step_source_redundant` (PHP's error),
`step_source_self_xss` (two errors), `step_invalid_item`, `step_empty_toolbar`,
`step_image_settings`, `step_remove_blockquote`, `step_image_off`, `step_image_on`,
`step_full_html`, `step_full_html_source`, `step_image_upload` (two PNG uploads and a refused
text file through `ckeditor5.upload_image` with the token of the node form, an article with the
image, saved again as a new revision, saved without the image and without a new revision; the
rendered `<img>`).

Result (2026-12-04): 23/23 output lines equal (16 form steps, 3 uploads, 3 node saves, the
rendered image); 20/20 dumps equal.

Clean up: drop `ck5_php`, `ck5_base`, `ck5_rust`, the folders `web/sites/ck5-php` and
`web/sites/ck5-rust` (and `web/sites/sites.php` if drush created it); stop `rupal serve`
(`rust-serve.pid`).
