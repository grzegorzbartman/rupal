# Views UI journey (`docs/guides/modules/views_ui.md`)

Creating views changes config: run it only on scratch sites, never on the shared
reference site.

1. Scratch site with an `article` type (the standard profile of Drupal 12 has no node type):

   ```
   su - dev -c "cd ~/rupal-ref && ddev drush site:install standard --sites-subdir=vui-scratch \
     --db-url=mysql://root:root@db/vui_scratch --db-su=root --db-su-pw=root \
     --account-name=admin --account-pass=admin -y"
   su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://vui-scratch php:eval \
     '\Drupal\node\Entity\NodeType::create([\"type\"=>\"article\",\"name\"=>\"Article\"])->save();'"
   ```

2. PHP side (web container port: `docker port ddev-rupal-ref-web 80/tcp`):
   `JOURNEY_HOST=vui-scratch python3 wizard.py http://127.0.0.1:<port> <out>/php`, then
   `drush --uri=http://vui-scratch config:get views.view.vui_articles > php.yml` and
   `drush --uri=http://vui-scratch config:delete views.view.vui_articles`.
3. Rupal side: `rupal serve` with the scratch `settings.php`, its `hash_salt` and
   `RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/vui_scratch`; the same
   `wizard.py` against it; `config:get` again; `diff php.yml rupal.yml` (only the UUID differs).
4. Import into PHP: a second scratch site (`vui-scratch2`, with `article`), copy `rupal.yml`
   as `views.view.vui_articles.yml` into a folder in the web container, then
   `drush --uri=http://vui-scratch2 config:import --partial --source=<folder> -y`,
   `config:get` (identical), `drush cr`, `GET /vui-articles` (200).
5. Variants: `WIZ='{"id":"vui_teasers",...}'` overrides form values (the goldens in
   `modules/views_ui/tests/fixtures/wizard.*.yml` were made this way).

Cleanup: drop the scratch databases and `sites/vui-scratch*` folders
(`DROP DATABASE vui_scratch; DROP DATABASE vui_scratch2;` as root in `ddev-rupal-ref-db`).

`ops.py <base> <out> <disable|enable|delete> <id>` and `ops.py <base> <out> duplicate <id> <new>`
run the list operations (the Disable/Enable link with its CSRF token, the duplicate and delete
forms); compare `config:get` after each step on both sides. Reset a view between the sides with
`config:import --partial` of its saved YAML.

## Edit page journey

`edit.py <base> <out> <step> <view> <display> [title]` with the steps `apply` (the no-JS title
form `/admin/structure/views/nojs/display/<view>/<display>/title`, button "Apply"), `save` and
`cancel` (the buttons of the edit page) and `get` (the edit page). It logs in, saves each page
to `<out>` and logs out in `finally`. Run it on a scratch site (`JOURNEY_HOST=<name>`); the
`standard` profile is enough (no `article` type needed).

1. Save the config before: `ddev mysql --raw -N -e "SELECT data FROM config WHERE
   name='views.view.content'" <db> > before.ser`.
2. PHP: `apply content page_1 "Content X"`; save the tempstore row (`SELECT value FROM
   key_value_expire WHERE collection='tempstore.shared.views' AND name='content'`, `--raw`);
   `save content page_1`; save the config row. Reset the title
   (`drush --uri=http://<name> config:set views.view.content display.default.display_options.title Content -y`;
   the row is byte-equal to `before.ser` again).
3. Rupal: the same steps; compare the tempstore rows (mask the 10-digit `updated` times and the
   value of `stringTranslation`: PHP's `TranslationManager`, Rupal's `N;`) and the config rows
   (`cmp`).
4. Cross-read: Rupal `apply`, PHP `get` (changed message and the new title), PHP `cancel`
   (0 rows); PHP `apply`, Rupal `get`, Rupal `cancel` (0 rows); the config row equals
   `before.ser`.

Cleanup: 0 rows in `tempstore.shared.views`, the config reset, the scratch database and
`sites/<name>` folder dropped.

## Dialogs, handler forms and display operations

A `standard` scratch site is enough (`--sites-subdir=<name>`, its own database). Set
`$settings['file_public_path'] = 'sites/<name>/files'` in its `settings.php` so both sides
link the same files folder, and start Rupal with that `settings.php`, its `hash_salt` and
`RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<db port>/<db>`.

- `ajax.py <base> <out> <step> <path> ...` (see its docstring): `open`, `submit` and `chain`
  run the dialogs like `Drupal.ajax` (`/ajax/` paths, `_wrapper_format=drupal_ajax`, the edit
  page's `ajax_page_state`); `nojs` posts a no-JS form page and prints the redirect; `edit`
  posts the edit form ("Add Block", "Duplicate Page", "Save", ...). The script GETs the edit
  page twice first: PHP's first page after a cold render cache can carry a BigPipe
  placeholder and `big_pipe/big_pipe` in `ajaxPageState`.
- `compare_ajax.py <php dir> <rupal dir>`: the JSON responses command by command
  (`n/n commands equal`).
- `rows.py dump|cmp|clear|restore`: the tempstore and config rows, raw bytes (masked in
  `cmp`: `updated`, `stringTranslation`); `restore` writes a dumped config row back and
  deletes its `cache_config` row.

Run one step on PHP, `rows.py dump` and `clear`, then the same step on Rupal, dump, clear and
compare. `frontpage.sh <php base> <rupal base> <out> [db]` runs the whole frontpage journey
that way (`JOURNEY_HOST=<name>`) and restores `views.view.promoted_content` after each side;
it exits 0 when every step is equal.

Cleanup: 0 rows in `tempstore.shared.views`, the scratch database and `sites/<name>` dropped.

## Display sections and a new display

Same scratch site setup as revision 5. `display_journey.sh <php base> <rupal base> <out>
[db]` (`JOURNEY_HOST=<name>`) builds `page_2` of `content` on each side: "Add Page", path
`admin/content/journey` (no JS), title overridden (AJAX), the field "Content: ID" for
`page_2` (no JS: an AJAX "Add and configure" of a field opens the stacked handler form,
501), pager `mini` with 2 items for `page_2` (AJAX chain), Save. It compares the rows after
each step and the AJAX responses, restores PHP's config after PHP's run and keeps Rupal's
saved view, so both sides can serve the new page. Then:

1. `drush --uri=http://<name> cr` (PHP builds the new route), restart Rupal (view routes are
   built at boot).
2. `SCENARIOS=parity/scenarios-html-views-ui-journey SITE_URI=http://<name>
   RUPAL_PARITY_HOST=<name> RUPAL_DB=<db> PHP_URL=... RUPAL_URL=... scripts/parity-html-admin.sh <out>`.
   The asset check right after `drush cr` sees PHP cold (4 more script tags): run
   `scripts/parity-assets.py --login` on the same pages once more.
3. `display_journey.sh restore <out> [db]` writes `views.view.content` of before the journey
   back; `drush cr`.

## A view built only through the UI

Same scratch site setup as revision 5, with an `article` type and a few articles (the page
needs rows). `build_journey.sh <php base> <rupal base> <out> [db]` (`JOURNEY_HOST=<name>`)
builds the new view `vu4_journey` on each side: the wizard (all content, a page at
`/vu4-journey` with the table style), the title field rewritten (`Title: {{ title }}`), the
AJAX "Add and configure" chains of the field `nid` (label `ID`, rewritten `#{{ nid }}`), of
the title filter ("Expose filter", operator `contains`, identifier `t`), of the `nid`
contextual filter and of a `text_custom` header, the table's title column sortable, Save. It
compares the tempstore row after each step and the config row after Save (`MASK_UUID=1`
masks the view's UUID) and the AJAX responses. PHP's view is dropped after PHP's run;
Rupal's saved view stays. Then:

1. `drush --uri=http://<name> cr`, restart Rupal.
2. `SCENARIOS=parity/scenarios-html-views-ui-build SITE_URI=http://<name>
   RUPAL_PARITY_HOST=<name> RUPAL_DB=<db> PHP_URL=... RUPAL_URL=... scripts/parity-html-admin.sh <out>`;
   run `scripts/parity-assets.py --login` on the same pages once more for warm tags.
3. `build_journey.sh drop [db]` deletes the view (config, cache_config and tempstore rows).

Single handler cases (open, Expose/Hide, Apply, error re-renders) run the same way: one
`ajax.py` step on each side with `rows.py dump` and `clear` in between, then `rows.py cmp`
and `compare_ajax.py` (the cases of revision 7 are listed in `docs/guides/modules/views_ui.md`).
