# File upload journey

A real browser (Chromium through Playwright) on the PHP reference site and on `rupal serve`,
on the shared reference database. Run as root from this folder.

The reference site has no article form display, so the journey uses the
`user_picture` image field of `/user/1/edit` (the user form display has an `image_image`
widget; `alt_field` and `title_field` are off, so there is no alt text field).

```sh
su - dev -c "cd ~/rupal-ref && ddev drush php:eval 'echo \Drupal\Core\Site\Settings::getHashSalt();'" > salt.txt
RUPAL_HASH_SALT=$(cat salt.txt) RUPAL_UPLOAD_MAX_FILESIZE=100M RUPAL_POST_MAX_SIZE=100M \
  RUPAL_DATABASE_URL=mysql://db:db@127.0.0.1:<port>/db target/debug/rupal \
  --settings /home/dev/rupal-ref/web/sites/default/settings.php \
  serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8251 &
./run.sh <out dir> http://127.0.0.1:8251
python3 -I rows.py rupal-cache # Rupal's cache rows, never cachetags
```

| File | Does |
|---|---|
| `journey.js <base> <out> <after fid>` | part 1, JavaScript off (the browser posts the whole multipart form; no AJAX upload): upload `upl-picture.png` (120×80 PNG) and Save, open the form again (file link, size, Remove button, preview with the `thumbnail` style URL and `itok`), Remove (form rebuild), Save; part 2, JavaScript on: time zone Europe/Berlin, Save, UTC, Save (the user form is multipart because of the picture field). Each step's page, masked `<main>`, status; row dumps after the steps; logout through the confirm form in `finally`; the session cookies in `sessions.txt` |
| `rows.py` | `counts` (baseline), `files <after fid> <uid>` (file_managed with sha256 of the stored file, file_usage, user__user_picture; fids numbered FID1, ...), `users <uid>`, `cleanup <after fid> <uid>` (only `upl-` file names: rows, usage, picture rows, the file and its derivatives by exact path), `rupal-cache`, `maxfid` |
| `run.sh <out> [rupal url]` | both sides in turn with cleanup after each; admin's `users_field_data` row written back before each side and at the end (trap); the list of equal and differing dumps and `<main>` files; counts before and after |
| `fullpage.py <php.html> <rupal.html>` | masked full-page diff |
| `ajax-run.sh <out> [rupal url]` | the AJAX journey on both sides with cleanup and `ajax_compare.py` |
| `ajax.js <base> <out> <after fid>` | JavaScript ON: choose `upl-picture.png` (file.js uploads it through the hidden Upload button, `?element_parents=user_picture/widget/0&ajax_form=1&_wrapper_format=drupal_ajax`), wait for the preview, Save, open the form, Remove (AJAX), Save; request fields and headers, the response JSON, the page settings, the widget DOM after each step, row dumps (`02`, `03`, `05`, `06`), page loads during the AJAX steps |
| `ajax_compare.py <php> <rupal>` | the AJAX responses byte for byte after masking random ID suffixes (`Html::setIsAjax()`), build IDs and the fid; `ajaxPageState.libraries` checked per side against what the page sent |
| `bigpipe_ajax.py <rupal url> <out> [paths]` | BigPipe's embedded AJAX responses on a cold block render cache, PHP vs Rupal (`settings` and aggregated `add_js`) |
| `fieldui_ajax.js <base> <out> [field] [display path]` | the Field UI gear button (AJAX `::multistepAjax`) and Cancel; Rupal answers 501 until the plugin settings forms are ported. PHP leaves its form cache rows in `key_value_expire` (`form`, `form_state`, by build ID): delete them by name |
| `settings-setup.php`, `settings_journey.py php\|rupal <dump> <out> [rupal url]`, `settings_journey.py compare <out>` | widget settings and upload errors on a scratch site of `standard` (`JOURNEY_HOST`; `settings-setup.php` adds `article` with `field_image`: `max_filesize` 1 KB, alt required, title on; dump it once): each side restores the dump, then the add form, AJAX uploads over the limit and with a `.txt`, a no-JS Save with a file over the limit, Upload, Save without the alt text, Save with alt and title; compares status, error message texts, the limit text, the widget inputs and the rows (`node_field_data`, `node__field_image`, `file_managed`, `file_usage`) per step. Run of 2026-12-06: **7/7 steps equal**, no mask |
| `resolution_journey.py --base <url> --host <host> --out <json> [--php-site <dir>]` | `max_resolution`/`min_resolution` on `article`'s `field_image`; run each side, compare the JSON (whitespace of messages masked). Runs: 50x50/20x20 6/6 facts; `60x`/`x20` 3/3 parts (2026-12-07, scratch `fmo-php` vs a Rupal SQLite site) |
| `description_journey.py --base <url> --host <host> --out <json> (--mysql-db <db> \| --sqlite <file>) [--php-site <dir>]` | the `file_generic` display checkbox and description on `standard` + `media`'s `document` type with `description_field` and `display_field` on (`drush cset`, then `drush cr`): 6 steps (add form, Upload, Save, edit form, Save checked, Save with the file in one POST), inputs, messages and `media__field_media_document` rows. Run of 2026-12-07: **6/6 steps equal** |
| `default_image_journey.py --base <url> --host <host> --out <json> [--php-site <dir>]` | the default image: `settings-setup.php`, then `default-image-setup.php` (two default images, the field's wins; the `image` formatter without a style); the empty widget's preview, Save, the node page's image. Run of 2026-12-07 on the PHP scratch site `fdi-php`: 10 facts, all asserted by `crates/rupal-cli/tests/image_forms.rs` `image_field_default_image_like_php` (the script was not run against `rupal serve`) |
| `multiple-setup.php`, `multiple_journey.py --base <url> --host <host> --out <json> (--mysql-db <db> \| --sqlite <file>) [--php-site <dir>]` | image and file fields with more than one value: `article` with `field_image` (cardinality 3) and `field_files` (unlimited); 9 steps (add form, three image and two file Uploads, Remove of image delta 0, Save with the file weights swapped, edit form): upload slots, `fids` and `_weight` inputs by delta, Remove buttons, rows by delta, `file_usage`. Run of 2026-12-07 on the PHP scratch site `fmv-php` (dropped): the golden `crates/rupal-cli/tests/fixtures/file_multiple_widgets.json`, compared by `image_forms.rs` `file_and_image_widgets_with_several_values_like_php`: **9/9 steps equal** |
| `dialog.js <base> <out>`, `dialog_compare.py` | `use-ajax` modal links (node delete, block library) opened with JavaScript on: request, `openDialog` response, dialog HTML |

The fixed clock (`rupal_parity`, 1767225600) gives both sites the upload directory
`public://pictures/2026-01` and equal `created`/`changed`. The stored file name is the same on
both sides only when the previous side's file was deleted first (`FileExists::Rename` would
give `upl-picture_0.png`): `run.sh` cleans up after each side. PHP creates the `thumbnail`
derivative (`.png.avif`) when the browser loads the preview; `cleanup` deletes it.

Re-run 2026-12-06 (`drupal-themes` build): rows 5/5 dumps equal; the 7 `<main>` captures differ
only by the managed file widget markup; `urls.json` "link" is null on Rupal because
`journey.js` looks for PHP's `.file--image a` (Rupal's link has the same `href`). Since 2026-12-06
`journey.js` also reads Rupal's `span.r-file a` (checked on the saved `03-edit-with-file.html` of
both sides: the same `href`; the journey itself was not re-run).
