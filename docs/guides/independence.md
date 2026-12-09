# Independence from Drupal files (phase 13)

 Rupal must install,
serve and run every command without a Drupal checkout. This guide is the inventory of task 13.1
(state of 2026-12-03): every place where
non-test code reads a Drupal file, what the read is for, which phase-13 task removes it, and how
much Drupal content each kind stands for.

Two measures:

1. **Code sites** (static): the guard test `crates/rupal/tests/no_drupal_files.rs` counts the
   lines of non-test code that match a pattern of a Drupal file kind, per file and kind. The
   committed counts are in [`independence-allowlist.txt`](independence-allowlist.txt). The total
   is the number that phase 13 drives to 0.
2. **Files opened at runtime** (dynamic): `strace -f -e trace=openat,open,stat,newfstatat,statx,
   access,readlink` on `rupal site:install minimal` into SQLite and on `rupal serve` with a
   scripted session (section 3).

## 1. The guard

- Test: `cargo test -p rupal --test no_drupal_files` (part of `cargo test --workspace`, so of
  `scripts/check.sh` and the CI job `rust`).
- Scanned: `crates/*/`, `modules/*/` and `themes/*/` except `tests/`, `benches/`, `examples/` and `target*`.
  `.rs` files are lexed: comments are removed, string literals are kept, and every item under
  `#[cfg(test)]` is removed (`mod tests { .. }`, `use ..;`). Scripts (`.py`, `.php`, `.sh`, `.js`)
  outside `tests/` count as `generator` lines. Files with Drupal file names inside a crate count
  as `copied` (one per file).
- Fails when a file or kind is new, or a count is higher than the allowlist ("New reads of Drupal
  files", with the matching lines). Fails too when a count is lower (a ratchet), and prints the
  command that rewrites the list:

  ```
  RUPAL_INDEPENDENCE_UPDATE=1 cargo test -p rupal --test no_drupal_files
  ```

  Optional `RUPAL_INDEPENDENCE_REPORT=<file>` (with the update variable) writes every matching
  line, for a review.
- `own <name>` lines in the allowlist mark an embedded file that is not derived from Drupal
  (today only `timezones.txt`, the PHP/IANA time zone list); its `include_str!` does not count.
- Proof (2026-12-03): a planted `std::fs::read(root.join("core/modules/dblog/dblog.libraries.yml"))`
  in `modules/dblog/src/lib.rs` failed with `[core-path]: 1 (allowed 0)` and `[libraries]: 1
  (allowed 0)`; a second `.info.yml` line in `modules/block/src/help.rs` failed with `[info]: 2
  (allowed 1)`, while the same paths in a comment and in a `#[cfg(test)]` module were not
  counted; removing the `translations://` line of `modules/locale/src/status.rs` failed with
  "Fewer reads ... `[po]: 0 (allowlist 1)`". With the tree unchanged the test passes. Unit tests
  of the scanner: `scanner_skips_comments_and_test_items`, `allowlist_round_trip`.

Kinds and patterns:

| Kind | Pattern (on code lines) | Means |
|---|---|---|
| `docroot` | `docroot`, `drupal_root`, `core_dir`, `RUPAL_DRUPAL_ROOT`, `tmp/drupal` | The Drupal root passed around or joined. Most lines are plumbing; each one goes when the parameter goes. |
| `core-path` | `core/(modules\|themes\|profiles\|misc\|assets\|lib\|config\|help_topics\|includes\|recipes\|scripts)` | A path below `core/` (file read, directory scan, URL of a core asset, recorded template path). |
| `core-library` | `"core/<name>"` that is not one of the directories above | An attached core asset library (`core/drupal.dialog.ajax`): the asset resolver reads `core/core.libraries.yml` and serves core's JS/CSS. |
| `twig` | `.twig` | Twig template names and discovery. |
| `libraries`, `routing`, `info`, `services`, `permissions`, `breakpoints`, `ckeditor5`, `icons` | `.<kind>.yml` | Drupal YAML definition files. |
| `links` | `links.(menu\|task\|action\|contextual)` | Menu links, local tasks and actions. |
| `sdc` | `.component.yml` | Single-directory component definitions. |
| `config-dir` | `config/(schema\|install\|optional)`, `join("config")`, `.schema.yml` | Config schema and default config of extensions. |
| `php-source` | `.post_update.php`, `.api.php`, `ends_with(".php"\|".module"\|".install")`, `}.install"`, `}.module"`, `Drupal.php"` | PHP source read as data. |
| `po` | `translations://`, `.po"` | Interface translation files of the docroot. |
| `embed` | `include_str!`, `include_bytes!` | Files compiled into the binary that are copies of or data derived from Drupal (0; `own` files do not count). |
| `generator` | `tmp/drupal`, `RUPAL_DRUPAL_ROOT`, `docroot`, `core/...` in scripts | Scripts that generate Rupal data from the Drupal source. |
| `copied` | Drupal file names (`*.html.twig`, `*.info.yml`, `*.routing.yml`, `*.schema.yml`, `*.pcss.css`, ...) | Drupal files inside a crate. |

Limits: the guard sees names, not data flow. A read through a variable with another name (for
example `root.join(path)` in `rupal-theme/src/manager.rs`, which loads a template whose path came
from the registry) is not counted on its own line; it is reached through the docroot plumbing
that the caller counts, and it shows in the runtime trace. Known false positive: the PHP message
"Update function {function} not found in file {module}.install" (`rupal-update/src/updatedb.rs`,
`php-source`).

## 2. Totals (code sites)

| Kind | Matching lines | Files | Crates |
|---|---:|---:|---:|
| `docroot` | 420 | 72 | 28 |
| `core-path` | 73 | 26 | 18 |
| `core-library` | 60 | 34 | 20 |
| `embed` | 38 | 15 | 10 |
| `copied` | 26 | 26 | 2 |
| `config-dir` | 23 | 7 | 5 |
| `info` | 22 | 17 | 13 |
| `routing` | 21 | 1 | 1 |
| `twig` | 13 | 7 | 5 |
| `php-source` | 6 | 4 | 4 |
| `sdc` | 4 | 2 | 2 |
| `generator` | 4 | 2 | 2 |
| `permissions` | 4 | 4 | 4 |
| `links` | 3 | 2 | 1 |
| `libraries`, `services`, `icons`, `ckeditor5`, `po`, `breakpoints` | 1 each (6) | 1 each | 1 each |
| **total** | **723** | **153** | **42** |

Crate × kind (matching lines; `root` = docroot, `lib` = core-library, `emb` = embed, `copy` =
copied, `cfg` = config-dir, `rout` = routing, `php` = php-source, `gen` = generator, `perm` =
permissions, `libs` = libraries, `svc` = services, `ck5` = ckeditor5, `bp` = breakpoints):

| Crate | root | core/ | lib | emb | copy | cfg | info | rout | twig | php | sdc | gen | perm | links | libs | svc | icon | ck5 | po | bp | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `crates/rupal-http` | 49 | 2 |  | 20 | 20 |  | 2 | 21 |  |  |  | 2 |  |  |  |  |  |  |  |  | 116 |
| `crates/rupal-cli` | 109 | 2 |  |  |  | 1 | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  | 113 |
| `crates/rupal-page` | 48 | 8 | 9 |  |  |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  | 67 |
| `modules/system` | 46 | 5 | 3 |  |  |  | 6 |  |  | 1 |  |  | 1 |  |  |  |  |  |  |  | 62 |
| `crates/rupal-installer` | 19 | 5 |  | 1 |  | 13 | 2 |  |  | 2 |  |  |  |  |  | 1 |  |  |  |  | 43 |
| `crates/rupal-asset` | 23 |  | 5 |  |  |  | 1 |  |  |  | 2 |  |  |  | 1 |  |  |  |  |  | 32 |
| `crates/rupal-recipe` | 20 | 4 |  |  |  | 3 |  |  |  |  |  |  | 1 |  |  |  |  |  |  |  | 28 |
| `crates/rupal-theme` |  | 15 | 2 |  |  |  |  |  | 8 |  | 2 |  |  |  |  |  | 1 |  |  |  | 28 |
| `modules/update` | 17 | 4 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 21 |
| `crates/rupal-form` |  |  | 16 | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 17 |
| `crates/rupal-config` | 11 |  |  |  |  | 4 | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  | 16 |
| `modules/help` | 9 | 2 |  |  |  |  | 1 |  | 2 |  |  |  | 1 |  |  |  |  |  |  |  | 15 |
| `modules/views_ui` | 4 |  | 5 | 6 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 15 |
| `modules/layout_discovery` |  | 14 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 14 |
| `modules/locale` | 9 | 1 | 1 |  |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  | 1 |  | 14 |
| `modules/ckeditor5` | 7 | 1 | 1 |  |  |  | 1 |  |  |  |  |  |  |  |  |  |  | 1 |  |  | 11 |
| `modules/views` | 6 |  | 3 |  |  |  | 1 |  |  |  |  |  | 1 |  |  |  |  |  |  |  | 11 |
| `crates/rupal-update` | 6 | 1 |  |  |  |  | 1 |  |  | 1 |  |  |  |  |  |  |  |  |  |  | 9 |
| `modules/block` | 4 |  | 2 | 1 |  |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  | 9 |
| `modules/link` |  |  |  | 1 | 6 |  |  |  | 1 |  |  |  |  |  |  |  |  |  |  |  | 8 |
| `modules/responsive_image` | 7 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 1 | 8 |
| `modules/navigation` | 5 |  | 1 |  |  |  |  |  | 1 |  |  |  |  |  |  |  |  |  |  |  | 7 |
| `crates/rupal-import` | 2 | 2 |  |  |  |  |  |  |  | 2 |  |  |  |  |  |  |  |  |  |  | 6 |
| `modules/file` | 4 |  |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 6 |
| `crates/rupal-cron` | 5 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 5 |
| `modules/image` | 2 |  |  | 3 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 5 |
| `crates/rupal-menu` |  |  |  | 1 |  |  |  |  |  |  |  |  |  | 3 |  |  |  |  |  |  | 4 |
| `modules/media_library` | 1 |  | 1 | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 4 |
| `crates/rupal-entity-form` | 1 |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `modules/config_translation` | 2 |  | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `modules/field_ui` |  | 1 | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `modules/layout_builder` |  | 3 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `modules/migrate` |  | 2 |  |  |  |  | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `modules/user` | 1 |  | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 3 |
| `crates/rupal-component` |  |  |  |  |  |  |  |  |  |  |  | 2 |  |  |  |  |  |  |  |  | 2 |
| `crates/rupal-file` | 2 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 2 |
| `crates/rupal-twig` |  | 1 |  |  |  |  |  |  | 1 |  |  |  |  |  |  |  |  |  |  |  | 2 |
| `modules/dblog`, `modules/taxonomy`, `modules/workflows`, `modules/workspaces_ui` |  |  | 1 each |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 1 each |
| `modules/media` | 1 |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  |  | 1 |

Not in the table (0 lines outside tests): the other 51 of the 93 workspace crates, `rupal-parity` included. The
Drupal paths in `crates/rupal-entity/src/moderation.rs`, `crates/rupal-installer/src/
module_installer.rs`, `modules/config_translation/src/lib.rs` and `modules/help/src/lib.rs` that a
plain grep finds are inside `#[cfg(test)]` modules (oracle tests, section 6).

## 3. Files opened at runtime

Setup (2026-12-03): a copy of `tmp/drupal` (12.0.0-rc1, without `.git`) as the docroot,
`target-ind/debug/rupal`, SQLite, `settings.toml` with absolute public/private/temporary paths
outside the docroot. No file under the docroot was opened for writing (0 `O_WRONLY`/`O_CREAT`
opens under the docroot in both traces).

1. `rupal site:install minimal --db-url sqlite://… --drupal-root <copy>`: 14 modules, stark,
   68 config objects, 41 menu links.
2. `rupal serve --docroot <copy> --debug-login` with empty cache bins, then a scripted session:
   10 anonymous URLs (front page, login, password, register, `rss.xml`, druplicon, favicon,
   `robots.txt`, a 404), the debug login, 29 admin URLs (`/admin`, config, structure, modules,
   uninstall, block layout, content types, site information, account settings, formats,
   performance, regional, dblog, status, updates, help, user edit, cron, block add) and the 35
   CSS/JS/image URLs that these pages reference, then logout. Status codes: 59 × 200, 2 × 403, 5 ×
   404, 10 × 501 (unported routes or `minimal` has no views).
3. `rupal serve` boot only (empty cache bins, one `robots.txt` request).

"Opened" = `openat` that returned a file descriptor (a read); "probed" = `stat`/`access` or a
failed open only (existence checks and directory walks). Directory listings counted apart.

| Kind | Install: opened | Install: probed | Serve session: opened | Serve session: probed | Boot only: opened | Union opened (install + session) |
|---|---:|---:|---:|---:|---:|---:|
| PHP source (`*.php`, `*.module`, `*.install`) | 18 | 4886 | 502 | 4392 | 0 | 510 |
| `*.info.yml` | 73 | 7 | 73 | 7 | 1 | 73 |
| `config/install` | 70 | 287 | 0 | 357 | 0 | 70 |
| JS | 0 | 339 | 58 | 281 | 0 | 58 |
| Twig `*.html.twig` | 0 | 573 | 40 | 533 | 0 | 40 |
| CSS | 0 | 529 | 27 | 502 | 0 | 27 |
| `config/schema` | 20 | 0 | 20 | 62 | 0 | 20 |
| `*.links.*.yml` | 18 | 97 | 11 | 97 | 11 | 18 |
| `*.routing.yml` | 7 | 37 | 7 | 37 | 7 | 7 |
| `*.permissions.yml` | 0 | 31 | 6 | 31 | 0 | 6 |
| `*.libraries.yml` | 0 | 41 | 6 | 35 | 0 | 6 |
| `config/optional` | 4 | 74 | 0 | 78 | 0 | 4 |
| images and icons | 0 | 432 | 3 | 430 | 0 | 3 |
| `robots.txt` | 0 | 2 | 1 | 2 | 1 | 1 |
| SDC (`*.component.yml`, `*.twig`), `*.services.yml`, `*.icons.yml`, `*.breakpoints.yml`, `*.ckeditor5.yml`, fonts, other YAML | 0 | 234 | 0 | 234 | 0 | 0 |
| **files** | **210** | | **754** | | **20** | **843** |
| directory listings | 1748 | | 1784 | | 3 | |

What the opens are (by code reading):

- PHP source: at install `rupal-installer/src/modules.rs` reads the `*.install` (8) and
  `*.post_update.php` (10) files of the installed modules for the `hook_update_N()` schema
  versions and the post-update names. On `/admin/modules` `modules/system/src/modules_page.rs`
  (`module_php_files()`, `removed_help_classes()`) reads every `*.php`/`*.module` file of every
  installed module (502 files in the session) to find `#[RemoveHook('help', ...)]`.
- `*.info.yml`: extension discovery (`rupal-installer` `ExtensionList::scan`, `rupal-page`
  `extension_path`, `modules/system` modules page, `rupal-update`, `rupal-http` routes/menu).
- `config/install`, `config/optional`: the installer's default config.
- `config/schema`: `rupal-config` `SchemaRegistry` (install; config forms and Views UI save at
  runtime).
- Twig: `rupal-theme` registry discovery probes all 573 templates; the session rendered 40.
- JS/CSS: `rupal-asset` reads the files of the attached libraries for aggregate hashes and
  aggregates; `rupal-http` `static_files` serves `core/` assets from the docroot.
- `*.links.*.yml`, `*.routing.yml`: `rupal-menu` and `rupal-http` at boot and at install.
- `*.permissions.yml`: the modules page and the permission lists (`modules/system`,
  `modules/views`, `modules/help`).

The probes: every directory walk `stat`s each entry (the 4392 probed PHP files are the walk of
`module_php_files()`; the 573 probed templates are the registry discovery).

The trace covers the `minimal` profile only. Code paths of `standard` and `demo_umami` (Claro,
Olivero, Umami, CKEditor 5 and its translations, responsive image breakpoints, SDC, icons, help
topics, locale `.po`) were not run here; their code sites are in section 2 and 4.

## 4. By crate: what is read, why, which task removes it

Tasks. Size = what Drupal 12.0.0-rc1 `core/` holds for that kind (all of core, without
`tests/`; section 5), i.e. the upper bound of what Rupal must declare or rewrite.

| Crate | What is read (kinds) | Used for | Removed by | Size to replace |
|---|---|---|---|---|
| `rupal-cli` | `--docroot`/`--drupal-root` arguments of 20 commands (default `tmp/drupal`, env `RUPAL_DRUPAL_ROOT`); `unsupported_modules()` checks `core/modules`, `core/profiles` info files; `config:inspect` checks `core/config/schema` | Passes the root to every subsystem | 13.2 + 13.3 (remove the arguments last), 13.14 | 109 lines of plumbing; no own data |
| `rupal-http` | 20 embedded `routes/{attribute,dynamic}/*.routing.yml` (generated from PHP's router by `routes/generate.py`); `*.routing.yml` of enabled modules from the docroot; `extension_dir()`; `static_files` serves `core/` files and `robots.txt`; `menu.rs` reads theme `*.info.yml`; boots `PageSite` with the docroot | Route table, static files, theme regions | 13.2 (routes), 13.10 (static files), 13.12/13.14 (site root: a document root without `index.php` is a Rupal site root) | 37 routing files / 1 985 lines in core + 20 generated files (160 KB) |
| `rupal-page` | `site.rs` `extension_path()` (probes `*.info.yml` in `core/{modules,themes,profiles}`), theme info, template discovery, SDC discovery, `asset_hooks.rs` (CKEditor 5 translation files in `core/assets/vendor/ckeditor5/translations`, `locale.translation.js`), `config_form.rs` (`core/` schema), 9 core library names | Page assembly, themes, assets, config forms | 13.2 (extension info), 13.3 (schema), 13.5/13.7 (themes), 13.6 (libraries), 13.9 (CKEditor) | see kinds |
| `modules/system` | `modules_page.rs` (all `*.info.yml`, `*.permissions.yml`, PHP source for `#[RemoveHook]`), `uninstall_page.rs`, `help.rs`/`blocks.rs` (theme info), `lib.rs` (`/core/misc/favicon.ico`, theme favicon), cron `.htaccess` of file dirs, `settings_forms.rs` (stream wrappers relative to the docroot) | Extension list, permissions, help, favicon | 13.2 (info, permissions, hook metadata), 13.10 (favicon), site root rename | 75 info + 31 permissions files; 502 PHP files read per modules page |
| `rupal-installer` | `ExtensionList::scan` (`core/{modules,themes,profiles}` info), `config/install`, `config/optional`, `core/config/install`/`optional`, `*.install` and `*.post_update.php`, `*.services.yml` (module installer: cache bins of an uninstalled module), `core/modules/media/images/icons` (media install copies the type icons to `public://`), embedded `hook_schema.json` (PHP `hook_schema()` dump) | `site:install`, `pm:install`/`uninstall` | 13.3 (default config, schema), 13.2 (info, services), update registrations already typed | 357 install + 78 optional config files / 22 438 lines; 36 `.install` + 42 `.post_update.php`; `hook_schema.json` |
| `rupal-asset` | `*.libraries.yml` (`parser.rs`), theme info (`theme.rs`), SDC (`components.rs`), CSS/JS files for aggregation (`aggregate.rs`, `css_optimizer.rs` incl. `@import`), `core/drupalSettings` | Asset libraries, aggregates | 13.10 (own libraries, aggregation), 13.5/13.6 (own CSS/JS) | 41 libraries files / 2 644 lines; 361 CSS / 28 191 lines; 210 JS / 37 201 lines; 175 vendor files |
| `rupal-recipe` | `core/modules` scan for plugin providers (`entity.rs`: `core/lib/Drupal/Core/{Block,Condition,Entity}/Plugin`), `*.permissions.yml`, extension `config/install`/`optional` (`storage.rs`), recipe paths relative to the root | Recipes and config actions | 13.2 (plugin providers, permissions), 13.3 (config) | see kinds; core recipes (`core/recipes`) are input |
| `rupal-theme` | Template discovery and loading (`registry.rs`, `manager.rs`), SDC (`component.rs`), icon packs (`icon.rs`, `*.icons.yml`), recorded template paths `core/modules/views/templates` (`hook_theme/recorded.rs`), `core/themes/default_admin/templates/navigation` | Theme registry, Twig loading | 13.4 (engine), 13.5 (base theme templates), 13.2 (theme hooks) | 487 templates / 19 289 lines; 13 SDC; 1 icon pack |
| `modules/update` | `projects.rs` (info files of installed extensions for project data, `core/modules` check), `report.rs` (`core/misc/icons/*.svg`), `manager.rs` (theme paths) | Available updates report | 13.2 (extension info), 13.10 (icons) | 3 icons |
| `rupal-form` | 16 core library names (`core/drupal.ajax`, `.tabledrag`, `.states`, `.autocomplete`, `.machine-name`, `.vertical-tabs`, ...), embedded `element_info.json` (PHP `ElementInfoManager` dump) | Form element libraries and defaults | 13.6 (client side), 13.2 (element info as Rust) | 1 JSON file |
| `rupal-config` | `schema/registry.rs` and `schema/site.rs`: `core/config/schema` and `config/schema` of extensions, info files | Config schema, typed config, validation | 13.3 | 82 schema files / 8 851 lines |
| `modules/help` | Help topics (`core/help_topics`, `help_topics/*.html.twig`), module info, `*.permissions.yml` | `/admin/help` | 13.11 (own help text), 13.2 | 86 topics / 2 154 lines |
| `modules/views_ui` | 6 embedded YAML files generated from PHP (`plugin_info`, `handler_info`, `plugin_defaults`, `options_forms`, `handler_options`, `views_data_labels`; 9 445 lines), schema registry from the docroot on save, 5 core library names | Views UI forms and save | 13.2/13.3 (plugin metadata and schema in Rust), 13.6 | 6 files / 9 445 lines |
| `modules/layout_discovery`, `modules/layout_builder` | Layout template paths `core/modules/layout_*/layouts/*` | Layout plugins and theme hooks | 13.5 | 9 layouts |
| `modules/locale` | `config.rs` (`core/config/{install,optional}` and extension config for translatable config), `translations://` (`status.rs`) | Locale config and translation status | 13.3, 13.11 | see config |
| `modules/ckeditor5` | `*.ckeditor5.yml`, module info, `core/ckeditor5.translations.*` | Editor plugin definitions | 13.9 | 1 file / 861 lines + the CKEditor 5 vendor build |
| `modules/views` | Module info and `*.permissions.yml` (`permissions.rs`), table libraries | Permission stand-in, table style | 13.2, 13.6 | see kinds |
| `rupal-update` | `updatedb.rs` (`core/{modules,themes,profiles}` scan, info files), `context.rs` root | `updatedb:status`, `updatedb` | 13.2 (extension info), 13.3 | see kinds |
| `modules/block` | Theme info (regions) in `admin.rs`, `help.rs`; embedded `block_definitions.json` (PHP block plugin dump) | Block layout | 13.2, 13.7 | 1 JSON file |
| `modules/link` | Copied Drupal files: `link.info.yml`, `link.libraries.yml`, `link.services.yml`, `config/schema/link.schema.yml`, `css/link.icon.theme{,.pcss}.css`, `templates/link-formatter-link-separate.html.twig` (embedded) | Link field (the porting example of phase 0) | 13.2, 13.3, 13.5 | 7 files |
| `modules/responsive_image` | `*.breakpoints.yml` of modules and installed themes | Breakpoints | 13.2 | 3 files / 61 lines |
| `modules/navigation` | Docroot for the logo file check, the top bar template include `@default_admin/navigation/breadcrumb.html.twig` | Navigation | 13.7, site root rename | 1 template |
| `rupal-import` | `core/lib/Drupal.php` of the PHP site (version check), `--copy-files` source | Import of a PHP site | 13.12 done: the PHP site is the input of the import, not a Rupal dependency (kept as input); after the import the site is served on Rupal's themes from its own files only (section 9, "13.12") | 1 file |
| `modules/file`, `modules/image`, `modules/media`, `modules/media_library`, `rupal-entity-form`, `modules/user`, `rupal-file`, `rupal-cron`, `modules/system` cron | The docroot as the app root of `public://` (relative public path), `.htaccess` of file directories, derivatives, downloads, upload widgets; embedded widget HTML (`modules/file/data`, `modules/image/data`, `modules/media_library/data`: 8 files from PHP renderings) | Site files | Site root rename (13.14: a site directory replaces the docroot); widget HTML: 13.5 | 8 HTML files |
| `rupal-menu` | `*.links.{menu,task,action}.yml` of enabled extensions (`links.rs`, `tasks.rs`), embedded `data/derived.json` (derivatives of unported derivers from PHP) | Menu links, local tasks, actions | 13.2 | 91 files / 1 217 lines; 1 JSON |
| `rupal-twig` | `active_theme_path` returns `core/themes/stark`; `.twig` name handling | Twig layer | 13.4 (retired with the Twig layer) | — |
| `rupal-component` | Generator `data/generate-transliteration-data.php` reads `core/lib/Drupal/Component/Transliteration/data`; its output `src/transliteration_data.rs` (510 KB) is Drupal-derived data | Transliteration | 13.11 or a separate data decision (the tables come from Drupal; replace with a licensed table such as Unicode CLDR/unidecode data) | 1 generated file |
| `modules/migrate` | `site.rs` scans `core/modules`, `core/profiles` info of the source site | Migrate (source site) | 13.12 (input, like the import) | — |
| `modules/config_translation`, `modules/dblog`, `modules/field_ui`, `modules/taxonomy`, `modules/workflows`, `modules/workspaces_ui`, `modules/user`, `rupal-entity-form`, `modules/media_library` | Core library names (`core/drupal.dialog.ajax`, `core/drupal.tablesort`, ...); `field_ui` `core/misc/icons/787878/cog.svg`; `config_translation` schema registry from `core/` | Dialogs, tables, icons, schema | 13.6, 13.10, 13.3 | — |

## 5. Size of the Drupal content behind each kind

Drupal 12.0.0-rc1 `core/` (all modules, themes and profiles; without `tests/`, `node_modules/`,
`fixtures/`). Rupal ports 61 of 66 modules (plan appendix A), so the numbers are an upper bound.

| Kind | Files | Lines | Phase-13 task |
|---|---:|---:|---|
| Templates `*.html.twig` | 487 | 19 289 | 13.4, 13.5, 13.7, 13.8 |
| Help topics (Twig) | 86 | 2 154 | 13.11 |
| SDC templates + definitions | 13 + 13 | 199 + 573 | 13.5 |
| CSS (without `*.pcss.css`, without vendor) | 361 | 28 191 | 13.5, 13.7, 13.8 |
| JS (without vendor) | 210 | 37 201 | 13.6 |
| Vendor JS/CSS (`core/assets/vendor`: jQuery, jQuery UI, CKEditor 5, ...) | 175 | 22 911 | 13.6, 13.9 |
| Images and icons | 425 | — | 13.5, 13.10 |
| Fonts | 13 | — | 13.5 |
| `config/install` | 357 | 11 590 | 13.3 |
| `config/optional` | 78 | 10 848 | 13.3 |
| `config/schema` | 82 | 8 851 | 13.3 |
| `*.links.*.yml` | 91 | 1 217 | 13.2 |
| `*.info.yml` | 75 | 853 | 13.2 |
| `*.services.yml` | 67 | 4 401 | 13.2 |
| `*.libraries.yml` | 41 | 2 644 | 13.10 (with 13.5/13.6) |
| `*.routing.yml` | 37 | 1 985 | 13.2 |
| `*.permissions.yml` | 31 | 331 | 13.2 |
| `*.install` / `*.post_update.php` (read as data) | 36 / 42 | 1 753 / 1 144 | 13.3 (update registrations exist) |
| `*.breakpoints.yml` | 3 | 61 | 13.2 |
| `*.icons.yml` | 1 | 36 | 13.2/13.5 |
| `*.ckeditor5.yml` | 1 | 861 | 13.9 |
| Interface strings (`.po`) | not in core (downloaded) | — | 13.11 |

## 6. Drupal-derived data inside the crates (not read from the docroot)

State of 13.1. None of these files is embedded or copied any more (section 9,
"Copied, embedded and generated data"). These were compiled into the binary or kept in the source tree. They need no docroot, but they
are Drupal files or PHP output, so they matter for the standalone repository.

| Where | What | Size | Task |
|---|---|---|---|
| `crates/rupal-http/routes/{attribute,dynamic}/*.routing.yml` (20, embedded) | Routes generated from PHP's router (`routes/generate.py`) | 160 KB | 13.2 |
| `modules/views_ui/src/*.yml`, `handler_options/*.yml` (6, embedded) | PHP Views plugin metadata, defaults, options forms | 9 445 lines | 13.2/13.3 |
| `crates/rupal-installer/src/hook_schema.json` | PHP `hook_schema()` dump | 1 file | 13.3 |
| `crates/rupal-form/src/element_info.json` | PHP element info dump | 1 file | 13.2 |
| `modules/block/src/block_definitions.json` | PHP block plugin definitions | 1 file | 13.2 |
| `crates/rupal-menu/data/derived.json` (+ `derived.py`) | Local task/action derivatives | 26 KB | 13.2 |
| `modules/{file,image,media_library}/data/*.html` (8) | Widget HTML from PHP renderings | 8 files | 13.5 |
| `modules/link/` (7 files) | Copies of Drupal's link module files | 7 files | 13.2/13.3/13.5 |
| `crates/rupal-component/src/transliteration_data.rs` | Drupal transliteration tables (generated) | 510 KB | separate data decision |
| `crates/rupal-theme/src/hook_theme/recorded.rs` | Recorded PHP theme registry inputs | 659 lines | 13.2/13.5 |
| `crates/rupal-component/src/html_entities.rs` | PHP's HTML entity table (PHP, not Drupal) | 261 lines | keep (PHP data, not Drupal) |
| `crates/rupal-form/data/timezones.txt` | PHP/IANA time zone list | 1 file | keep (`own`) |

## 7. Tests and fixtures

Not runtime, but the standalone repository (13.13, 13.14) needs `cargo test` without Drupal.

Oracle tests that read the Drupal source (`RUPAL_DRUPAL_ROOT`, default `tmp/drupal`) and skip
silently when it is missing (they print "skipped" and pass), so a run without Drupal is green but
proves less. State of 13.1; since 13.13 they ask `rupal_test_support` and skip visibly
(section 10):

| Test | Reads |
|---|---|
| `crates/rupal-asset/tests/aggregate.rs` | core libraries, CSS/JS |
| `crates/rupal-cli/tests/{site_install,update_parity,update_registry,security_review}.rs` | the docroot for `site:install`, updates |
| `crates/rupal-config/tests/{entity_parity,schema_parity}.rs` | `config/schema`, `config/install` |
| `crates/rupal-installer/tests/parity.rs` | the docroot of an install |
| `crates/rupal-menu/tests/views_links.rs` | `demo_umami` |
| `crates/rupal-theme/tests/sdc_fixtures.rs` | SDC of core themes |
| `crates/rupal-twig/tests/compile_core.rs` | all core templates |
| `crates/rupal-yaml/tests/fixtures.rs` | all core YAML |
| `crates/rupal-http/tests/live.rs` | docroot + reference site |
| `modules/editor/tests/attachments.rs`, `modules/responsive_image/tests/umami_parity.rs`, `modules/system/tests/menu_block_html.rs`, `modules/views/tests/pager_html.rs`, `modules/views_ui/tests/wizard_golden.rs` | templates, breakpoints, libraries of the docroot |
| `#[cfg(test)]` modules in `crates/rupal-entity/src/moderation.rs`, `crates/rupal-installer/src/module_installer.rs`, `modules/config_translation/src/lib.rs`, `modules/help/src/lib.rs` | `core/profiles/standard/config/optional`, info files, schema |

Oracle tests that need the PHP reference site or its database (`ddev`, `mysql://db:db@…`,
`RUPAL_REF_*`; skip without it): `rupal-database/tests/{live,emulated_prepares,
emulated_prepares_pgsql}.rs`, `rupal-entity/tests/live_*.rs` (4), `rupal-form/tests/user_forms.rs`,
`rupal-keyvalue/tests/parity.rs`, `rupal-session/tests/live.rs`, `rupal-http/tests/live.rs`,
`modules/node/tests/live_access_rebuild.rs`, `modules/user/tests/{live_login,password_reset_mail}.rs`,
`modules/announcements_feed/tests/cron.rs`, and the shell journeys under `tests/fixtures/*.sh`
(`rupal-installer` `pm_*.sh`, `boot_check.sh`, `rupal-recipe` `recipe_parity.sh`, `rupal-update`
`parity.sh`, `modules/migrate` `migrate_parity.sh`, `pm_migrate.sh`). All other test files are
self-contained (their goldens are committed).

Drupal-derived files in `tests/` (copies of Drupal files; PHP generator scripts are oracle tools
that produced the committed goldens):

| Crate | test files | Drupal-named files | of which Twig | CSS/JS | PHP generators |
|---|---:|---:|---:|---:|---:|
| `crates/rupal-asset` | 160 | 141 (`*.libraries.yml`, info) | 0 | 4 | 3 |
| `crates/rupal-theme` | 92 | 76 | 76 | 0 | 3 |
| `crates/rupal-menu` | 55 | 48 (`*.links.*.yml`, routing) | 0 | 0 | 2 |
| `crates/rupal-form` | 38 | 28 | 28 | 0 | 1 |
| `crates/rupal-twig` | 1 071 (Twig 3.31.1 conformance suite: Twig's own, not Drupal) | 25 | 25 | 0 | 5 |
| `crates/rupal-routing` | 37 | 24 (`*.routing.yml`) | 0 | 0 | 2 |
| `crates/rupal-entity` | 50 | 1 | 0 | 0 | 12 |
| `modules/link` | 10 | 1 | 1 | 0 | 2 |
| 26 other crates | — | 0 | 0 | 0 | 1–7 each (PHP scripts that dump goldens) |

The copied templates (130 Twig files) and YAML definitions (≈ 240 files) go with the Twig layer
(13.4) and the YAML parsers (13.2); the PHP generators stay as oracle tools or move
out of the standalone repository (13.13).

## 8. Notes found during the inventory

- A site installed by `rupal site:install minimal` on SQLite answered 500 on 15 admin pages:
  `page setup: database: ... no such table: cache_default` (then `cache_bootstrap`). Cause:
  `modules/update/src/manager.rs` `reset_extension_lists()` runs `DELETE FROM {cache_default}`
  directly; PHP creates cache bins on first write, and a fresh SQLite site has none. For the trace
  the scratch database got the missing cache tables by hand. Not fixed here (no behavior change in
  13.1).
- `rupal serve` under `strace -f`: killing `strace` leaves the traced `rupal` running and holding
  the port; the next run then fails to bind and a session silently talks to the old, untraced
  server.

## 9. Progress

Sections 2–8 are the inventory of 13.1 (a snapshot). The allowlist is the current count.

### 13.3 Config schema, default config, update facts (2026-12-03)

- Config schema: Rust declarations (`rupal_config::config_schema!`) in `src/config_schema.rs` of
  35 module crates and in `crates/rupal-config/src/schema/declared/` (core and 9 extensions
  without a crate): 81 files, 621 types (PHP: 82 files, 623 types; `package_manager` is out of
  scope). `SchemaRegistry::load()`/`load_installed()` are removed.
- Default config: `default_config/<extension>.yml` of 26 module crates, the `standard` crate and
  `crates/rupal-config/default_config/` (core, `minimal`, `text`, `path`, `syslog`,
  `default_admin`): 212 objects. Not shipped: `demo_umami` (222 objects; Rupal cannot install it)
  and `package_manager`. Allowlist entry `own default_config/`.
- Update facts: the installer reads `rupal_update::Registry`, not `*.install` /
  `*.post_update.php`; registrations of all 67 core extensions in scope.
- Users moved off the docroot: the installer (`site:install`, `pm:install|uninstall`), recipes'
  config storage, `locale`'s default config storage (`rupal locale:import` lost `--drupal-root`),
  config forms, Views UI save, config translation, `updatedb`, `config:inspect`.
- Drafting tools (run once, not in the build): `scripts/draft-from-drupal/`.

Guard (code sites), before → after: `config-dir` 23 → 1 (the recipe's own `config/` folder,
recipe input), `php-source` 6 → 4 (left: `rupal-import` reads the PHP site, the modules page's
`#[RemoveHook]` scan (13.2), the false positive in `updatedb.rs`), `docroot` 420 → 384,
`core-path` 73 → 71, `copied` 26 → 25 (`modules/link/config/schema/link.schema.yml` removed);
total 723 → 660.

Runtime: `site:install minimal|standard` with a docroot copy that has no `config/install`,
`config/optional`, `config/schema`, `*.install` or `*.post_update.php` installs and exports
config equal to `drush cex`. Still read from the docroot at install: the
`*.info.yml` files (`ExtensionList`, 13.2), the routing and links files of the menu rebuild
(13.2), theme regions for validation (`SiteServices`, 13.2), the media type icons (13.10).

The `no such table: cache_default` note of section 8 is fixed (a missing bin is empty in
`modules/update/src/manager.rs`, `modules/system/src/config_forms.rs`; 13.3 added the same check
to `modules/system/src/site_forms.rs` for `cache_container`).

### 13.2 Definitions in Rust (2026-12-03)

the definitions of the 75 core extensions are
Rust declarations in `crates/rupal-extension` (`src/defs/<name>.rs`); contrib and test modules
register theirs (`rupal_extension::register!`: `rupal_parity`; not `rupal_migrate_test`). No reader
opens `*.info.yml`, `*.routing.yml`, `*.permissions.yml`, `*.links.*.yml`, `*.breakpoints.yml`,
`*.ckeditor5.yml`, `*.icons.yml`, `*.component.yml` or `*.services.yml` any more; `/admin/modules`
reads no PHP file (`HelpHook`, `RemovedHook`).

Guard counts (matching lines of the allowlist): after 13.1, after 13.3 (`main`), after 13.2:

| Kind | 13.1 | 13.3 | 13.2 | Change of 13.2 |
|---|---:|---:|---:|---|
| `routing` | 21 | 21 | 0 | route table from declarations |
| `info` | 22 | 22 | 2 | left: `modules/migrate/src/site.rs` (the source site is input), `Extension::pathname()` (a data value) |
| `links` | 3 | 3 | 0 | |
| `permissions` | 4 | 4 | 0 | |
| `services` | 1 | 1 | 0 | cache bins declared |
| `breakpoints`, `ckeditor5`, `icons` | 1 each | 1 each | 0 | |
| `sdc` | 4 | 4 | 0 | component metadata declared; templates and assets still from the docroot (13.4/13.5) |
| `php-source` | 6 | 4 | 3 | the modules page's `#[RemoveHook]`/`#[Hook('help')]` scan |
| `copied` | 26 | 25 | 5 | the 20 generated route files are gone |
| `embed` | 38 | 38 | 18 | the 20 `include_str!` of the route files |
| `generator` | 4 | 4 | 2 | `routes/generate.py` is gone |
| `core-path` | 73 | 71 | 53 | |
| `docroot` | 420 | 384 | 281 | the docroot is no longer passed to the route table, menu, extension lists, breakpoints, CKEditor 5 plugins |
| `core-library` | 60 | 60 | 97 | +37: the `libraries`, `libraries-extend` and `libraries-override` entries of the theme info of `default_admin`, `starterkit_theme` and `umami` (`"core/normalize"`, ...) are now Rust data; they go with the libraries (13.10) |
| `config-dir`, `twig`, `libraries`, `po` | 38 | 16 | 16 | not 13.2 |
| **total** | **723** | **660** | **477** | |

Proofs:

- Oracle (opt-in, `RUPAL_DRUPAL_ROOT=tmp/drupal cargo test -p rupal-extension --test oracle`):
  extensions 75/75 (names, kinds, paths), info 75/75, routes 218/218, route aliases 4/4, route
  callbacks and permission callbacks 75/75 extensions, permissions 103/103, menu links 80/80, local
  tasks 110/110, local actions 27/27, contextual links 19/19, breakpoints 11/11, CKEditor 5 plugins
  49/49, icon packs 1/1, components 13/13 (without `$schema`), cache bins 75/75 extensions,
  definition counts per file 600/600.
- Attribute and entity routes against PHP's router dumps (always): attribute 65/65, dynamic
  127/127; 7 workspace routes are in no committed dump. Before the generated YAML was
  deleted, 199/199 attribute and dynamic routes were equal to it.
- No docroot: `crates/rupal-http/tests/declared_definitions.rs` builds the extension list, the
  route table of the standard modules (321 routes), local tasks, local actions and the
  `menu_tree` rows without a path argument.
- Old Rupal (`main` before the merge, reading the docroot) vs new Rupal on two copies of the
  reference database (`def_copy2`, `def_copy`, standard + `rupal_parity`): 267 URLs (every
  route path of PHP's router dump with sample parameters, plus `/`, `/node/1`, `/admin/modules`,
  ...) anonymous and as admin: status, `X-Rupal-Not-Implemented` and `Location` 534/534 equal;
  normalized bodies (tokens, form build IDs, random ID suffixes, host masked) 534/534 equal.
- The golden tests of rupal-menu (`tests/golden.rs`, now on the declarations instead of the copied
  `links-yml/`), the installer's install order (`tests/parity.rs`) and the asset, theme and page
  tests pass unchanged.

`rupal-config/src/schema/site.rs` (`SiteServices`: `extension_available()`, `theme_regions()` of
the config validation) reads the declarations too (after the merge of 13.3).

Standalone run after 13.2 (2026-12-03, `scripts/standalone-check.sh --in-place --no-tests
--strict`, every step in `scripts/without-drupal.sh`): `site:install minimal` and `standard` into
SQLite PASS; `rupal theme:enable rupal_admin --default --admin` (new step of the script,
`STANDALONE_THEME`; without a docroot only a Rupal theme renders pages, `page::boot_theme()`)
PASS; `rupal serve` without `--docroot` PASS (332 routes, the boot check accepts the 11 core
modules without a crate). Standard: login page, form login, 11 admin pages, content type add,
node add form, node save, node view, logout: 18/18 PASS (after the merge of `main` 4766f3f, with
its `confirm_form` template; before it the logout failed). Minimal: every page answers 501
"page: block plugin system_menu_block:content" since that merge (the `rupal_admin` sidebar of
1ed22c3 places a menu block of the `content` menu, which `minimal` does not have; before the
merge minimal was 9/14 with `/admin/content` 403 and the views pages `/admin/people`,
`/admin/reports/dblog` 501). Total 27 passed, 12 failed (7 passed, 30 failed at 13.14 part 1).

Not done in 13.2: the plugin providers of `rupal-recipe/src/entity.rs` (walks
`core/modules/*/src/Plugin` PHP files), `crates/rupal-menu/data/derived.json`,
`modules/block/src/block_definitions.json`, `crates/rupal-form/src/element_info.json` and the
views_ui plugin metadata (PHP dumps, not YAML definition files), theme hooks
(`rupal-theme/src/hook_theme/recorded.rs`).
### 13.4/13.5 Rupal themes, first part (2026-12-03)

A site whose `system.theme` names a Rupal theme (`rupal_base`, `rupal_admin`; `rupal
theme:enable`) renders every theme hook with Rupal's own Jinja2 templates and loads only the
theme's own CSS and JS ([templates.md](templates.md)). Trace of the screenshot journey of
`scripts/screenshots-rupal.js` (2026-12-03, `standard` on SQLite, 14 pages and their mobile
variants, `docs/screenshots/rupal/README.md`): after boot `rupal serve` opened 0 Twig templates,
0 CSS, 0 JS, 0 PHP files, 0 images and (with 13.3 merged) 0 config schema files of the docroot;
still opened: 73 `*.info.yml`, 19 `*.permissions.yml`, 1 `*.ckeditor5.yml` (13.2). The browser
requested 0 files below `/core/`. Theme crates live in `themes/`, which the guard scans; their
embedded files are Rupal's own (`own ../files/` in the allowlist). The Twig path (and its
docroot reads) stays for sites on `default_admin`/Olivero until 13.7 moves the remaining pages.

### Copied, embedded and generated data (2026-12-03)

no crate compiles or ships a file that was
copied from Drupal or dumped from PHP. The per-file decisions (delete, oracle tier, Rust
declaration) and the proof (9/9 `Val` declarations serialize byte-equal to the values the old
readers decoded) are in the record. `Val` moved to `rupal_php_compat::val`.

Guard (non-test code sites), before → after:

| Kind | Before | After | Change |
|---|---:|---:|---|
| `copied` | 5 | 0 | `modules/link`: info, libraries, services, CSS deleted; the template moved to `tests/fixtures/templates/` |
| `embed` | 18 | 0 | element info, `hook_schema()`, derivative tasks, Views UI data (6): `Val` declarations; block definitions: a typed table; the 7 PHP-rendered widget templates (file, image, media library): Rupal's own markup |
| `generator` | 2 | 0 | the transliteration drafting script moved to `scripts/draft-from-drupal/` |
| `twig` | 13 | 12 | the link template's `include_str!` |
| `core-library` | 97 | 98 | `modules/views_ui/src/data/options_forms.rs`: a `core/...` library of a form template, invisible while it was YAML |
| **total** | **476** | **451** | |

Left: `transliteration_data.rs` (Drupal's tables, GPL-2.0-or-later; data
compatibility), `hook_theme/recorded.rs` (drafted once), the theme info of
`default_admin`, `starterkit_theme`, `umami`, `stark` in `rupal-extension` (the legacy Twig
path; their `core-library` lines leave with 13.10).

Test fixtures that are copies of Drupal files or Drupal-derived data (state):

| Fixture | Files | Size | Content, license | Read by | Tier, plan |
|---|---:|---:|---|---|---|
| `crates/rupal-asset/tests/fixtures/web/` | 144 | 99 KB | a docroot subset: `*.libraries.yml`, `*.info.yml`, CSS, JS of core (GPL-2.0-or-later) | `tests/fixtures.rs` | not oracle; retire with the asset libraries (13.10) |
| `crates/rupal-theme/tests/fixtures/drupal/` | 76 | 101 KB | core Twig templates (GPL-2.0-or-later) | `render_fixtures.rs`, `registry_fixtures.rs`, `rupal_suggestion_list.rs`, `bridge_threads.rs` | not oracle; retire with the Twig path (13.7) |
| `crates/rupal-form/tests/fixtures/drupal/` | 28 | 29 KB | core Twig templates (GPL-2.0-or-later) | `render_html.rs` | not oracle; 13.7 |
| `crates/rupal-twig/tests/fixtures/templates/`, `semantics/` | 25 | — | core Twig templates (GPL-2.0-or-later) and PHP's renders | `fixtures_parity.rs` | not oracle; retire with the Twig translator |
| `crates/rupal-twig/tests/conformance/` | 983 | — | Twig 3.31.1's own test suite (BSD-3-Clause, not Drupal) | `twig_conformance.rs` | not oracle; retire with the Twig translator |
| `crates/rupal-routing/tests/fixtures/routing-yml/` | 24 | 42 KB | core `*.routing.yml` (GPL-2.0-or-later) | `tests/fixtures.rs` (the `*.routing.yml` parser) | not oracle; retire with the parser (Rupal reads no routing YAML) |
| `modules/link/tests/fixtures/templates/` | 2 | 1 KB | the link module's template and default_admin's override (GPL-2.0-or-later) | `fixtures_parity.rs` | not oracle; 13.7 |
| `crates/rupal-yaml/tests/fixtures/core{,-tests}-yml.json.gz` | 2 | 800 KB | PHP's decoded values of every core YAML file (Drupal-derived) | `fixtures.rs` `core_yml_files`, `core_test_yml_files` (oracle: Drupal source) | **oracle only: excluded**; the tests skip without them (`rupal_test_support::oracle_fixture()`) |
| `crates/rupal-theme/tests/fixtures/sdc/sdc{,-umami}.json` | 2 | 148 KB | PHP's renders of core and umami SDC components (Drupal-derived markup) | `sdc_fixtures.rs` (4 tests, oracle: Drupal source) | **oracle only: excluded**, same helper |
| `crates/rupal-yaml/tests/fixtures/cex-{mysql,postgres}/` | 2 dirs | 347 KB | `drush cex` of the reference sites: Drupal's default config as exported data | `fixtures.rs` `config_export_*` | not oracle; config data format (like `default_config/`) |
| PHP generator scripts `tests/fixtures/*.php`, `*.sh` (≈ 60 in 35 crates) | — | — | Rupal's scripts that dump PHP's output into goldens (run against the reference site) | nobody at test time | oracle tools |
| JSON/HTML goldens of PHP's output (`tests/fixtures/*.json`, `*.html`) | many | — | PHP's results (values, rendered HTML) | the parity tests | not oracle; facts the tests prove; the HTML goldens leave with the Twig path |

Standalone fix found by the proof: `SiteServices::file_exists()` answers "not checked"
without a Drupal `core/` folder, so `rupal config:inspect` on a standalone site no longer
reports `image.settings:preview_image` as missing (`crates/rupal-cli/tests/rupal_defaults.rs`
passed in `check.sh` only because the spawned binary inherited `RUPAL_DRUPAL_ROOT`).

`rupal_test_support::oracle_fixture(path)` returns the fixture or records an
`oracle skip [drupal-source]` line; it is called after the oracle input
(`drupal_core()`, `drupal_root_with()`), so `RUPAL_ORACLE` decides first. Proof: with the four
excluded files moved away, `cargo test -p rupal-yaml --test fixtures` and `cargo test -p
rupal-theme --test sdc_fixtures` passed with 6 skip lines; with them in place the oracle runs
compared all entries.

## 10. The oracle tier and the standalone check (13.13, 13.14)

### Oracle tests (13.13)

An *oracle test* compares Rupal with the Drupal 12.0.0-rc1 source or the PHP reference
environment. Every other test must pass without any Drupal file.

- Helper: the test-only crate `crates/rupal-test-support` (a `[dev-dependencies]` entry only):
  `drupal_root()`, `drupal_core()`, `drupal_root_with("core/profiles/demo_umami")` for the Drupal
  source; `reference_docroot()` and `env("RUPAL_TEST_MYSQL_URL")` for the reference environment
  (its docroot, databases and scratch databases). Each returns `Some(input)` or records a skip
  and returns `None`; the test then returns.
- A skip is visible: one line on the terminal (written past libtest's output capture, which hides
  `eprintln!` of a passing test) `oracle skip [drupal-source] <binary> <test>: <reason>`,
  and one line in `$RUPAL_ORACLE_SKIP_LOG`.
- `drupal_root()`: `RUPAL_DRUPAL_ROOT` (it must hold `core/lib/Drupal.php`, else the test panics),
  else the first `tmp/drupal` in the folders above the workspace (a worktree under
  `.claude/worktrees/` finds the main checkout's).
- `RUPAL_ORACLE`: unset/`auto` (use what is found), `require` (a missing Drupal source fails the
  test; reference inputs still skip, each is opt-in by its variable), `off` (skip every oracle
  test).
- Guards in `crates/rupal/tests/no_drupal_files.rs`: `oracle_inputs_come_from_test_support` fails
  when test code (`tests/`, `#[cfg(test)]` items) names `RUPAL_DRUPAL_ROOT`, `tmp/drupal`,
  `RUPAL_TEST_DOCROOT` or `/home/dev/rupal-ref` itself (proof: a planted
  `std::env::var("RUPAL_DRUPAL_ROOT")` in a new `crates/rupal-yaml/tests/` file failed with its
  line; the same name in a comment did not count); `test_support_is_only_a_dev_dependency`.
  The crate itself is not scanned by the code-site guard (it is never linked into Rupal).
- `scripts/check.sh`: exports the `tmp/drupal` it finds (repository or a folder above) as
  `RUPAL_DRUPAL_ROOT`, sets `RUPAL_ORACLE=require` and prints `oracle tests skipped: N (by
  kind)`. The CI job `rust` (manual) sets `RUPAL_ORACLE=require` after cloning the source.
  Proof: `RUPAL_ORACLE=require scripts/without-drupal.sh cargo test -p rupal-cli --test
  update_registry` failed with "RUPAL_ORACLE=require: no Drupal 12.0.0-rc1 source".
- `scripts/check.sh --standalone`: fmt and clippy as usual, then `cargo fetch --locked` and the
  tests inside `scripts/without-drupal.sh`.
- `scripts/without-drupal.sh <command>`: a private mount and network namespace (`unshare`): an
  empty read-only tmpfs over every `tmp/drupal` above the repository (and the current folder)
  and over `/home/dev/rupal-ref*/web`, loopback network only, every `RUPAL_*` variable unset,
  `RUPAL_ORACLE=off`, `CARGO_NET_OFFLINE=true`. Other processes are not affected.

Oracle tests (2026-12-03, workspace at this commit): **92** tests, 28 need
the Drupal source, 64 the reference environment.

| Oracle | Test binary (tests) |
|---|---|
| Drupal source (28) | `rupal-config` `schema_parity` (5; `core_default_config_types_match_php` runs its Rupal half without the source), `rupal-theme` `sdc_fixtures` (4), `rupal-asset` `aggregate` (2), `rupal-yaml` `fixtures` (2), `modules/editor` `attachments` (2), `modules/views` `pager_html` (2), `rupal-entity` unit tests in `moderation.rs` (2), `rupal-installer` unit tests in `module_installer.rs` (2), one each: `rupal-twig` `compile_core`, `rupal-installer` `parity`, `rupal-cli` `update_registry`, `rupal-menu` `views_links`, `modules/responsive_image` `umami_parity`, `modules/system` `menu_block_html`, `modules/help` unit test |
| Reference environment (64) | `rupal-database` `live`, `emulated_prepares`, `emulated_prepares_pgsql`, `concurrent_transactions`; `rupal-entity` `live_*` (6 files); `rupal-keyvalue` `parity`, `tempstore`; `rupal-session` `live`; `rupal-config` `cached_storage`, `live_export`; `rupal-cache` `database`; `rupal-form` `user_forms`; `rupal-http` `live`; `rupal-installer` `parity` (2 DB tests); `rupal-cli` `site_install`, `update_parity`, `security_review` (2); `modules/views` `query_golden` (4); `modules/node` `live_access_rebuild`; `modules/user` `live_login`, `password_reset_mail` |

Results (2026-12-03, after the merge of `main` with the UI slice 8620b75; `CARGO_TARGET_DIR=target-sa`, debug info off):

| Run | Passed | Failed | Ignored | Oracle tests skipped |
|---|---:|---:|---:|---:|
| `scripts/check.sh` (source found, `RUPAL_ORACLE=require`, no reference variables) | 882 | 0 | 16 | 64 (reference) |
| Tests in `scripts/without-drupal.sh` (= `check.sh --standalone`) | 882 | 0 | 16 | 92 (28 drupal-source, 64 reference) |

No non-oracle test needed the Drupal source: none had to be fixed or moved. ("Passed" counts an
oracle test that returned early; the skip count says how many did. The 16 ignored tests are
benchmarks and fixture generators, `#[ignore]` with a reason.)

### Standalone check (13.14)

`scripts/standalone-check.sh [--in-place] [--no-tests] [--strict] [--keep]`: copies the tracked
files (with uncommitted changes, without `tmp/` and `target*/`) to a fresh directory (or
`--in-place`), `cargo fetch --locked` (the only network use), the tests in
`without-drupal.sh`, an offline build of `rupal`, then for `minimal` and `standard`:
`site:install` into SQLite in an empty site directory, `rupal serve` without `--docroot`, and the
HTTP steps of `scripts/standalone-smoke.py` (login page, form login, 11 admin pages, for
`standard` a content type through its form, node add/save/view, logout through the confirm
form), each without Drupal files. A FAIL row names the Drupal file kinds (section 1) that its
error names. When the install fails, the site is installed with the Drupal source outside the
namespace ("fallback", not with `--strict`) so that the serve steps still run. Manual workflow:
`.github/workflows/standalone.yml` (`workflow_dispatch` only; it runs `--in-place --strict`).
Docker: the release image (`docker/Dockerfile`) has 0 Drupal files, and `release-image-smoke.sh`
installs `minimal` and `standard` in the container and runs the same `standalone-smoke.py` steps
against it (2026-12-04: 51/51 PASS, `docs/guides/release.md`); the standalone check does not build
an image (the namespaces give the same isolation without a
second workspace build in a container).

Step table (2026-12-03, `--in-place`, this commit; expected to fail until 13.2 and later land):

| Step | Result | Missing Drupal file kind |
|---|---|---|
| source | PASS (in place; the copy of the tracked files holds 3 858 files, 0 Drupal roots) | — |
| fetch | PASS | — |
| test | PASS: 882 passed, 0 failed, 16 ignored, 92 oracle tests skipped | — |
| build | PASS (offline) | — |
| install minimal | FAIL: `Error: tmp/drupal/core/modules: No such file or directory` (`ExtensionList::scan`) | `info` (extension discovery; 13.2) |
| install standard | FAIL: same error | `info` (13.2) |
| serve minimal (fallback site) | FAIL at boot: "enabled modules that Rupal does not have: dynamic_page_cache, field, page_cache, path_alias, sqlite, text, minimal (not compiled in and not core modules of the docroot)" (`rupal_cli::unsupported_modules()`, S-02) | `info`, `docroot` (13.2) |
| serve standard (fallback site) | FAIL at boot: same check (breakpoint, config, datetime, dynamic_page_cache, field, options, page_cache, path, path_alias, sqlite, text) | `info`, `docroot` (13.2) |
| HTTP steps (both profiles) | not reached | — |

Control (the same binary and `standalone-smoke.py` WITH the Drupal source: `site:install
standard --drupal-root tmp/drupal`, `rupal serve --docroot tmp/drupal`): 18/18 steps pass (login
page, login, 11 admin pages, content type add, node add form, node save, node view, logout).
`/admin/appearance`, `/admin/reports/status` and `/node/add` answer 501 (not ported), so the
smoke does not use them. Drupal 12's `standard` profile installs no content type (they come from
recipes), so the smoke adds `page` through `/admin/structure/types/add`.

Not done: the full `standalone-check.sh` in copy mode (a second workspace build, ~5 GB, did not
fit the disk of the shared host on 2026-12-03; the copy step itself was run: 3 858 files, 0
Drupal roots); the Playwright journeys (they come with the Rupal templates, 13.7).

**Install defaults for the first standalone run.** `rupal
site:install` installs the Rupal themes (`rupal_front` default, `rupal_admin` admin, their
blocks, `system.theme`) instead of `default_admin`/`stark`, and `standard` ships the content
types `article` and `page` (and the `tags` vocabulary) as Rupal's own default config
(`standard.yml`, key `rupal`): `standalone-check.sh` has no `theme:enable` step any more
(`STANDALONE_THEME` is gone), `scripts/rupal-ui/site.sh` neither (and no recipe:
`scripts/rupal-ui/recipe` is gone). `standalone-smoke.py` no longer adds a content type: it saves
an article through `/node/add/article` (select and checkboxes), opens `/node/add/page`, and checks
the theme of `/user/login` and `/node/<nid>` (`rupal_base`), `/admin` and `/node/add/article`
(`rupal_admin`): stylesheets below `/rupal/themes/<theme>/`, 0 assets below `/core/`. The theme
blocks are placed only when their menu exists, and a placed menu block of a missing menu renders
nothing, so `minimal` no longer answers 501 on every page.

Standalone run after 13.2 and this change (2026-12-03, `scripts/standalone-check.sh --in-place
--no-tests --strict` inside `scripts/without-drupal.sh`): source, fetch, build PASS;
`site:install minimal` (80 config objects) and `standard` (151) PASS; `rupal serve` without
`--docroot` PASS for both. Standard: 23/23 smoke steps PASS. Minimal: 11/14 (`/admin/content`
403, `/admin/people` 501 `entity.user.collection`, `/admin/reports/dblog` 501 `dblog.overview`:
pages of the `views` module, which `minimal` does not install; the same 3 fail with
`--drupal-defaults` and with the Drupal source). Total 41 passed, 3 failed. The admin pages hold
6 to 8 `big_pipe_interface_preview` placeholders without a Rupal template (the smoke reads the
HTML before `bigpipe.js` runs; revision 1).

**Minimal without views (2026-12-04).** PHP Drupal 12.0.0-rc1 on a `minimal` site (no views)
answers 200 on all three pages: `/admin/content` is node's `NodeListBuilder` (node's
`RouteSubscriber` turns `system.admin_content` into `_entity_list: node`), `/admin/people` is
`UserListBuilder`, `/admin/reports/dblog` is `DbLogController::overview()` with
`DblogFilterForm`. Rupal ports the three (`modules/node/src/list.rs`,
`modules/user/src/list.rs`, `modules/dblog/src/overview.rs`, the shared `TableSort` in
`rupal_page::tablesort`); `standalone-smoke.py` checks each list on `minimal` and the views
(exposed form) on `standard`. `scripts/standalone-check.sh --in-place --no-tests --strict`:
minimal 22/22 and standard 31/31 steps PASS (with the source, fetch, build and install steps: 58
passed, 0 failed). Data parity against PHP on a minimal scratch site (seeded content, users
with roles, blocked users, 136 log rows; Rupal on a copy of the PHP database with Rupal's
themes): 17/17 pages and form steps with equal table headers, sort links, rows, cell texts,
links, pager links and filter selects. axe (WCAG 2.1 A/AA) 0 violations on the three pages and
a sorted people page, desktop, mobile and dark; 0 requests below `/core/`.

### 13.12 Imported sites (2026-12-04)

`rupal import:php-site` maps the PHP site's themes to Rupal's (`system.theme` →
`rupal_front`/`rupal_admin`, the PHP blocks into Rupal's regions, a custom logo; the PHP themes'
config is kept). The imported site then runs from its database, its `settings.php` and the
`--copy-files` copy of its files: `rupal serve --docroot <copy>` (a document root without
`index.php` is a Rupal site root; the PHP site's code is not needed). Proof
(`import_sites.sh standalone`, `docs/guides/import.md` round 7): the imported `standard`,
`minimal` and `demo_umami` copies served inside `scripts/without-drupal.sh` (no `tmp/drupal`,
no reference docroot, loopback only; MySQL through a Unix socket bridge), crawled with
Playwright: 0 requests below `/core/`, missing templates and axe results per page in the
guide. The importer itself still reads `core/lib/Drupal.php` of the PHP site (the version
check) and copies its files: input of the import, not a runtime read of Rupal.

### 13.6 Client side

The client side of Rupal themes (htmx and Rupal's plain JS) reads no Drupal file: no
`core/misc/*.js`, no `drupal.ajax`/`drupal.dialog`/`tabledrag` libraries, no `drupalSettings`.
Trace of `scripts/screenshots-rupal.js` (36 pages, the client journeys of pages 15–36 and the
mobile variants; `rupal serve` under `strace -f -e trace=openat,open`, embedded theme files):
after boot 0 Twig templates, 0 CSS, 0 JS, 0 PHP files, 0 images, 0 `*.libraries.yml`,
0 `*.routing.yml` and 0 config schema files of the docroot were opened. Still opened (13.2):
687 `*.info.yml`, 468 `*.permissions.yml`, 1 `ckeditor5.ckeditor5.yml` and the extension
directories (the saves of the menu, block, taxonomy, field and views forms rebuild the
extension list three times). The browser requested 0 files below `/core/`.

### 13.7 Admin pages on `rupal_admin`

Crawl of `scripts/screenshots-rupal-admin.js` on a fresh `scripts/rupal-ui/site.sh` site (as admin):
the 85 GET requests of `parity/scenarios-html-admin-full`, the dblog event page that
`scripts/parity-html-admin.sh` adds, and every admin link of `/admin`, `/admin/structure`,
`/admin/config`, `/admin/reports`, `/admin/people`, `/admin/appearance` (`menu:` sources). A page is
*complete* when it answers 200 with no `<!-- rupal: no template for X -->` marker, 0 axe-core
violations (WCAG 2.x A/AA), 0 JS errors, 0 requests below `/core/`, no BigPipe placeholder left and
no horizontal scrolling at 1280 and 390 px. "Before" is the crawl at the start of this task (main
ae89402), "after" the crawl of this revision. Pages complete before and after are left out (the
full table, the screenshots and the journey: `docs/screenshots/rupal/admin/README.md`).

| URL | Source | Before | After |
|---|---|---|---|
| `/admin/structure/types/manage/article/form-display` | 010-full-page | marker: `field_ui_table` | complete |
| `/admin/structure/block/library/rupal_front` | 010-full-page | 403 | complete |
| `/admin/modules` | 010-full-page | marker: `system_modules_details` | complete |
| `/admin/modules/uninstall` | 010-full-page | marker: `system_modules_uninstall` | complete |
| `/admin/structure/views` | 010-full-page | marker: `views_ui_views_listing_table` | complete |
| `/admin/help` | 020-dblog-help | marker: `help_section` | complete |
| `/admin/reports/access-denied` | 020-dblog-help | 501 `dblog.access_denied` | complete |
| `/admin/reports/access-denied?order=Message&sort=asc` | 020-dblog-help | 501 `dblog.access_denied` | complete |
| `/admin/reports/page-not-found` | 020-dblog-help | 501 `dblog.page_not_found` | complete |
| `/admin/structure/views/nojs/display/content/page_1/title` | 050-views-ui-edit | not crawled | complete |
| `/admin/structure/views/nojs/display/files/page_2/title` | 050-views-ui-edit | not crawled | complete |
| `/admin/announcements_feed` | 080-announcements | marker: `announcements_feed_admin` | complete |
| `/admin/reports/dblog/event/1` | 020-dblog-help | not crawled | complete |
| `/node/add` | menu:/admin | 501 `node.add_page` | complete |
| `/admin/structure/comment` | menu:/admin | 501 `entity.comment_type.collection` | 501 `entity.comment_type.collection` |
| `/admin/structure/display-modes/form` | menu:/admin | 501 `entity.entity_form_mode.collection` | 501 `entity.entity_form_mode.collection` |
| `/admin/structure/display-modes/view` | menu:/admin | 501 `entity.entity_view_mode.collection` | 501 `entity.entity_view_mode.collection` |
| `/admin/appearance` | menu:/admin | 501 `system.themes_page` | 501 `system.themes_page` |
| `/admin/config/content/formats` | menu:/admin | 501 `filter.admin_overview` | 501 `filter.admin_overview` |
| `/admin/config/user-interface/navigation-block` | menu:/admin | 501 `layout_builder.navigation.view` | 501 `layout_builder.navigation.view` |
| `/admin/config/development/performance` | menu:/admin | 501 `system.performance_settings` | 501 `system.performance_settings` |
| `/admin/config/development/configuration` | menu:/admin | 501 `config.sync` | 501 `config.sync` |
| `/admin/config/media/image-styles` | menu:/admin | 501 `entity.image_style.collection` | 501 `entity.image_style.collection` |
| `/admin/config/media/responsive-image-style` | menu:/admin | 501 `entity.responsive_image_style.collection` | 501 `entity.responsive_image_style.collection` |
| `/admin/config/search/path` | menu:/admin | 501 `entity.path_alias.collection` | 501 `entity.path_alias.collection` |
| `/admin/config/regional/date-time` | menu:/admin | 501 `entity.date_format.collection` | 501 `entity.date_format.collection` |
| `/admin/reports/updates` | menu:/admin | marker: `update_report` | complete |
| `/admin/reports/fields` | menu:/admin | 501 `entity.field_storage_config.collection` | 501 `entity.field_storage_config.collection` |
| `/admin/reports/views-plugins` | menu:/admin | 501 `views_ui.reports_plugins` | 501 `views_ui.reports_plugins` |
| `/admin/index` | menu:/admin | 501 `system.admin_index` | 501 `system.admin_index` |
| `/admin/people/permissions` | menu:/admin/people | 501 `user.admin_permissions` | 501 `user.admin_permissions` |
| `/admin/people/roles` | menu:/admin/people | 501 `entity.user_role.collection` | 501 `entity.user_role.collection` |

Before: 113 pages; 403 1, 501 21, complete 84, markers 7; pages of the scenario list 73/83 complete.
After: 116 pages; 501 17, complete 99; pages of the scenario list 86/86 complete.

Journey (11 steps, each checks its effect, then axe, JS errors, `/core/` requests and missing
templates, all 0): the "Add content" list and its Article link, Extend filter and module details, Uninstall filter, views list filter, the
"Add" display menu and the display actions dropbutton of the views edit page, the block library
filter of `rupal_front`, the term form's "Revision information" tab, the tabledrag of Manage form
display with Rupal's settings icon, the top "page not found" errors sorted by Message.

The 17 pages that still answer 501 are admin menu links outside the scenario list whose server
routes are not ported (no template work is missing on them).

#### 13.7 continued: the 17 admin menu links

The same crawl on a fresh `scripts/rupal-ui/site.sh` site. "Before" is main f7fc86a, "after" this
revision. Each of the 17 links of the table above answers 200 and is complete; the Appearance page
links one more page (`/admin/appearance/settings`, the "Settings" tab, `system.theme_settings`),
which is ported too.

| URL | Route | Before | After |
|---|---|---|---|
| `/admin/appearance` | `system.themes_page` | 501 | complete |
| `/admin/appearance/settings` | `system.theme_settings` | not crawled (501) | complete |
| `/admin/people/permissions` | `user.admin_permissions` | 501 | complete |
| `/admin/people/roles` | `entity.user_role.collection` | 501 | complete |
| `/admin/config/development/performance` | `system.performance_settings` | 501 | complete |
| `/admin/config/content/formats` | `filter.admin_overview` | 501 | complete |
| `/admin/config/media/image-styles` | `entity.image_style.collection` | 501 | complete |
| `/admin/config/regional/date-time` | `entity.date_format.collection` | 501 | complete |
| `/admin/config/search/path` | `entity.path_alias.collection` | 501 | complete |
| `/admin/structure/comment` | `entity.comment_type.collection` | 501 | complete |
| `/admin/structure/display-modes/form` | `entity.entity_form_mode.collection` | 501 | complete |
| `/admin/structure/display-modes/view` | `entity.entity_view_mode.collection` | 501 | complete |
| `/admin/reports/fields` | `entity.field_storage_config.collection` | 501 | complete |
| `/admin/reports/views-plugins` | `views_ui.reports_plugins` | 501 | complete |
| `/admin/config/media/responsive-image-style` | `entity.responsive_image_style.collection` | 501 | complete |
| `/admin/config/development/configuration` | `config.sync` | 501 | complete |
| `/admin/index` | `system.admin_index` | 501 | complete |
| `/admin/config/user-interface/navigation-block` | `layout_builder.navigation.view` | 501 | complete |

Before: 116 pages; 501 17, complete 99. After: 117 pages; complete 117 (0 answer 501).
Journey: 16 steps (5 new: the Appearance theme cards, the permissions filter, the roles tabledrag,
the effects of an image style, the URL alias filter), axe 0, 0 JS errors, 0 `/core/` requests, 0
missing templates.

The forms behind these lists that are ported and the ones that still answer 501
(edit and delete forms of display modes, comment types, responsive image styles; text format save,
enable and disable; the per-theme settings; the configuration import from the page; the Layout
Builder UI of the navigation)

#### 13.7 continued: the forms behind the lists

The same crawl (`scripts/screenshots-rupal-admin.js --no-shots`) on a fresh
`scripts/rupal-ui/site.sh` site, with the 19 form pages of revision 8 added to its page list
(source `d88r8`: text format add/edit/disable, comment type add/edit/delete, responsive image
style add, the display mode type choice, add, edit and delete, the configuration export pages,
the settings of `rupal_front` and `rupal_admin`): 136 pages, 136 complete (0 answer 501, axe 0,
0 JS errors, 0 `/core/` requests, 0 missing templates, 0 BigPipe placeholders left); the 16
journey steps unchanged with axe 0. Before the fix the first run of this crawl had 4
edit pages with a placeholder left (and so did the edit pages of revision 7 that the crawl does
not list). Screenshots were not regenerated.

#### 13.7 continued: configuration import, uploads, CKEditor 5 settings

The same crawl (`scripts/screenshots-rupal-admin.js --no-shots`) on a fresh
`scripts/rupal-ui/site.sh` site with the 3 pages of revision 9 added (source `d88r9`: the
single and the archive import, the full_html format with its CKEditor 5 settings): 141 pages,
141 complete (0 answer 501, axe 0, 0 JS errors, 0 `/core/` requests, 0 missing templates, 0
BigPipe placeholders left); the 16 journey steps unchanged with axe 0. The guard total went from
422 to 423: one `docroot` read in `modules/system/src/config_import.rs` (`app_root()`, the root
of the relative `config_sync_directory` and of the site's files for the uploads; site data, not
Drupal files). Screenshots were not regenerated.

### 13.10 Rupal's asset libraries and the legacy boundary (2026-12-04)

a page in a Rupal theme loads Rupal's own
libraries (`rupal_template::libraries`: `<theme>/global` plus a theme crate's `LIBRARIES`), the
attached Drupal library names resolve through `rupal_template::library_map::MAP` (to Rupal
libraries or to nothing), and with `system.performance` preprocessing the page links one CSS and
one JS aggregate (`/rupal/assets/<css|js>/<hash>.<ext>?include=...`, built in memory, cached for
a year, outdated hashes redirect). `/favicon.ico`, `/robots.txt` and the image style sample image
are Rupal's own when the site has none. Server code names core libraries only through the
constants of `library_map::core`. Everything that resolves Drupal's libraries is behind
`rupal_page::legacy_theme` (`LegacyAssets`, `None` for a Rupal theme) and the crate
`rupal-asset`.

Guard (non-test code sites), before → after:

| Kind | Before | After | Change |
|---|---:|---:|---|
| `core-library` | 98 | 70 | 49 literals in 30 server-code files → 21 constants of `library_map.rs` |
| `docroot` | 280 | 279 | `PageSite` no longer keeps the docroot for a library discovery of a Rupal theme |
| `core-path` | 53 | 53 | (moved: `asset_hooks.rs` into `legacy_theme/`) |
| **total** | **451** | **422** | |

New rule `rupal_theme_path_reads_no_drupal_files`: the Rupal-theme path files
(`crates/rupal-template/src/`, `themes/`, `crates/rupal-page/src/rupal_assets.rs`,
`crates/rupal-http/src/rupal_assets.rs`) have 0 lines of every kind (`core-library` 0 except the
21 keys of the library map, `core-path` 0, `docroot` 0), no `rupal_asset`/`legacy_theme`/
`rupal_twig` reference, and their crates do not depend on `rupal-asset`, `rupal-twig` or
`rupal-extension` (`rupal_theme_path_rule_finds_planted_reads` plants each kind).

Classification of the `core-library`, `core-path` and `docroot` lines left (a: only the legacy
Drupal-theme path; b: server or Rupal-theme path, with the task that removes it; n: names or
inputs, not reads; c: dead, none found):

| Class | Group | `core-library` | `core-path` | `docroot` | What |
|---|---|---:|---:|---:|---|
| a | `rupal-asset` | 5 |  | 23 | Drupal's library system: `*.libraries.yml`, SDC libraries, aggregates of `system.css_asset`/`js_asset`, CSS `@import` |
| a | Drupal theme declarations (`rupal-extension`) | 37 |  |  | `default_admin`, `starterkit_theme`, `umami`: `libraries-override`/`-extend` |
| a | `rupal_page::legacy_theme` | 5 | 3 | 23 | the asset side of Drupal themes (the boundary) |
| a | Twig path (`rupal-theme`, `rupal-twig`) | 1 | 16 |  | SDC libraries, recorded Twig template paths, `active_theme_path` |
| a | CKEditor 5 | 1 |  | 1 | the editor's translation library; Rupal themes render a plain textarea (13.9) |
| a | layouts (`layout_discovery`, `layout_builder`) |  | 17 |  | Twig template paths of the layouts; Rupal themes have no layout templates yet |
| a | default favicon (`modules/system`) |  | 1 |  | `/core/misc/favicon.ico` of Drupal themes; a Rupal page drops `/core/` head links |
| a | update icons (`modules/update`) |  | 3 |  | status icons that only Drupal templates print |
| a | Field UI cog |  | 1 |  | replaced by Rupal's icon (`rupal_theme::client`) |
| b | library map | 21 |  |  | the Drupal names server code attaches, each mapped |
| b | CLI root arguments (`rupal-cli`) |  |  | 94 | `--docroot`/`--drupal-root` (site root; legacy sites): 13.14 site root rename |
| b | install/recipe/update root |  |  | 44 | `rupal-installer`, `rupal-recipe`, `rupal-update`, `rupal-cron`, `rupal-config`: site or extension root |
| b | module root plumbing |  |  | 40 | `modules/update` (info file ctimes), `system` (modules/uninstall pages), `navigation` (logo), `views_ui` (schema on save) |
| b | HTTP document root (`rupal-http`) |  |  | 24 | static files, `.htaccess`, cron, the site root of `rupal serve` |
| b | page site root (`rupal-page`) |  |  | 12 | site root of public files; template/SDC discovery of Drupal themes |
| b | public files root |  |  | 12 | `modules/file`, `image`, `media`, `media_library`, `user`, `rupal-entity-form`, `rupal-file`: the site root of `public://` |
| b | help topics (`modules/help`) |  | 1 | 4 | read from the docroot on `/admin/help` (13.11) |
| b | recipe plugin providers |  | 4 |  | plugin provider scan of `core/modules` (13.2 left) |
| b | media icons (`rupal-installer`) |  | 1 |  | `media` install copies the type icons from the docroot (not done) |
| n | import/migrate input |  | 4 | 2 | the PHP site is the input |
| n | names |  | 2 |  | a path prefix of declared extension paths (`update`); a help text |
| | **total** | **70** | **53** | **279** | a: 49 / 41 / 47; b: 21 / 6 / 230; n: 0 / 6 / 2 |

Trace (2026-12-04, `standard` on SQLite from `scripts/rupal-ui/site.sh`, `rupal serve` without
`--docroot` under `strace -f -e trace=openat,open,stat,newfstatat,statx,access,readlink`, during
`scripts/screenshots-rupal-admin.js` (116 pages and the 11-step journey): 2 919 file syscalls;
0 successful opens or stats of a Drupal path. 404 failed probes of relative Drupal paths (no
such file; the server's working directory is the site directory): 268 `*.info.yml` (67 files,
4 times: the extension and project lookups of `modules/update`, info file ctimes of the
available updates data, and the modules pages, 13.2 left), 86 directories
`core/profiles/standard/{modules,themes}/<name>` (the profile directory search of the same
lookups), 42 `help_topics` directories (`/admin/help`, 13.11), 8 navigation SDC `*.twig`
(`ComponentRegistry::discover` at the boot of both page sites, Twig path). The browser requested 0 files below
`/core/` on all pages (screenshots-rupal 38 pages, screenshots-rupal-front 12 pages,
screenshots-rupal-admin 116 pages + 11 journey steps).
### 13.11 Interface strings (2026-12-04)

- Help topics: a page in a Rupal theme lists and shows Rupal's own topics (34 Rust declarations
  in `modules/help/src/topics/defs.rs`, 19 top-level). Drupal's `help_topics` are read only on
  the legacy path, by `modules/help/src/legacy.rs` (docroot 4, core-path 2, twig 2: the 8 lines
  that `controller.rs`, `hooks.rs` and `topics.rs` had). `modules/help/src/topics/` is part of the
  Rupal-theme path rule (`rupal_theme_path_reads_no_drupal_files`): 0 lines. Guard total
  unchanged (422 lines; the help lines moved behind the boundary).
- New allowlist entry `own rupal.pot`: Rupal's string catalog, built into `rupal` for
  `rupal locale:extract`; generated from Rupal's code, not Drupal data.
- Trace (2026-12-04, `standard` on SQLite from `scripts/rupal-ui/site.sh`, `rupal serve` without
  `--docroot` under `strace -f -e trace=openat,open,stat,newfstatat,statx,access,readlink`; as
  admin `/admin/help`, `/admin/help/help`, `/admin/help/node`, `/admin/help/topic/core.getting_started`,
  `/admin/help/topic/node.content`): 0 `help_topics` probes (13.10's trace: 42 for `/admin/help`);
  the 8 failed probes of Drupal paths are the navigation SDC `*.twig` of the boot (Twig path).
- Product wording on Rupal's themes and the string catalog. A crawl of 900 admin pages of the
  scratch site as admin finds "Drupal" only in true statements (Drupal core 12.0.0-rc1
  compatibility and its update status, the drupal.org announcements feed, "Migrate Drupal",
  Drupal password compatibility, the descriptions of the uninstalled Drupal themes on
  Appearance) and in the `X-Rupal-Not-Implemented` text of 501 pages (PHP class names).
- `hook_help()` texts through `t()` (2026-12-04): all 19 implementations in 17 module crates call
  `rupal_page::help::t()` (or `t()`) with PHP's source strings (16 changed); the catalog grew from 2 540 to 2 630 strings;
  9 new `WORDING` entries replace the drupal.org documentation sentences and the Drupal-named system
  texts. Live check (`standard` scratch site of `scripts/rupal-ui/site.sh`, as admin): 35 pages with
  help texts (8 module overviews, 27 admin pages), 34 × 200 and the known 501 of
  `/node/1/revisions`; no help text links to drupal.org (the only drupal.org matches are the
  permission name "View drupal.org announcements" and an uninstalled theme's description on
  Appearance).

### 13.15 The default build without Drupal code (2026-12-04)

the legacy Drupal-theme path is behind the
cargo feature `drupal-themes`; the default build (`cargo build -p rupal-cli`, the release `dist`
profile, the container image) has no code that reads Drupal files. Guard: the allowlist keeps
counting all code (feature included); `default_build_reads_no_drupal_files` scans the default
build (without `#[cfg(feature = "drupal-themes")]` items, gated modules and files, and
`rupal-asset`, which only the feature links) and must find 0 reads.

Guard (non-test code sites), before → after:

| Kind | Allowlist before (all code) | Allowlist after (all code) | Default build after |
|---|---:|---:|---:|
| `docroot` | 279 | 74 | 0 |
| `core-library` | 70 | 70 | 21 names (library map keys) |
| `core-path` | 53 | 14 | 0 |
| `twig` | 12 | 11 | 0 |
| `php-source` | 3 | 3 | 1 name (PHP's message text) |
| `info` | 2 | 1 | 1 name (`Extension::pathname()`, `system.*.files` data) |
| `po` | 1 | 1 | 1 name (the site's `translations://` URI in `locale_file`) |
| `libraries` | 1 | 1 | 0 |
| `config-dir` | 1 | 1 | 1 name (a recipe's own `config/` folder) |
| **total** | **422** | **176** | **0 reads, 25 names** |

"Before" is main at the start of this task (42696cf); main 1bfc002 (merged here) had 423, one
more `docroot` line: the configuration import's site root (`config_import::app_root()`), which
now reads `ctx.site_root`. The names are listed with their reasons in `DEFAULT_BUILD_NAMES` of the guard (a stale entry
fails) plus the library map keys of `RUPAL_THEME_PATH_NAME_TABLES`. The allowlist's own
`docroot` count fell mostly because the site root plumbing is called `site_root` now (it never
read a Drupal file); where the legacy code reads Drupal files it still says `docroot`, and the
Twig loader's reads (`root.join(path)` in `rupal-theme/src/manager.rs`, invisible before) are now
counted (8 lines).

Final classification (the table, after this task):

| Class | Group | Lines (all code) | Default build | Where it went |
|---|---|---:|---:|---|
| a | `rupal-asset` | 29 | 0 (not linked) | optional dependency of `rupal-page`/`rupal-http` |
| a | Drupal theme declarations (`rupal-extension`) | 37 | 0 | `libraries*` entries `#[cfg(feature)]` |
| a | `rupal_page::legacy_theme` | 32 | 0 | `#[cfg(feature)] pub mod legacy_theme` |
| a | Twig path (`rupal-theme`, `rupal-twig`) | 19 | 0 | `with_drupal_templates()`, `discover_templates()`, SDC `discover()`, icon files |
| a | CKEditor 5, help topics, favicon, update icons, navigation breadcrumb, Field UI cog, the HTTP boot message of a Drupal theme | 17 | 0 | gated; Field UI uses Rupal's icon |
| a | CLI aliases (`--docroot`, `--drupal-root`, their env) | 13 | 0 | `#[cfg_attr(feature, arg(alias ..))]` |
| a | import code version (`core/lib/Drupal.php`) | 4 | 0 | gated; the default build checks the system schema |
| b | CLI, install, recipe, update, cron, config, HTTP, page and file site roots | 0 | 0 | `site_root`/`--site-root`; `site:install`, `updatedb` without a root |
| b | profile directory probes (86 per uninstall page) | 0 | 0 | declared paths |
| b | update info file `ctime` probes (268 per crawl) | 0 | 0 | the `rupal` binary's ctime |
| b | recipe plugin provider scan | 0 | 0 | `PLUGIN_PROVIDERS` table |
| b | media type icons | 0 | 0 | Rupal's own PNGs |
| b | SDC `*.twig` probes at boot (8) | 0 | 0 | no SDC discovery for a Rupal theme |
| b | layout and views template paths | 0 | 0 | the provider's declared path |
| n | names | 25 | 25 | `DEFAULT_BUILD_NAMES`, the library map |

Runtime proof (2026-12-04, default build, `standard` on SQLite from `scripts/rupal-ui/site.sh`,
`rupal serve` without `--site-root` under `strace -f -e
trace=openat,open,stat,newfstatat,statx,access,readlink,lstat,execve`, during
`screenshots-rupal.js` (38 pages, journey), `screenshots-rupal-front.js` (12 pages, light, mobile,
dark) and `screenshots-rupal-admin.js` (119 pages, 16 journey steps, all complete)): 41 431 file
syscalls, **0 Drupal paths, 0 relative probes** (13.10's trace: 404 failed relative probes of
`*.info.yml`, profile folders, `help_topics` and SDC `*.twig`). `site:install standard` and
`pm:install media` under the same strace: 0 Drupal paths; `media` copies Rupal's 4 icons. A site
installed with `--drupal-defaults` (theme `stark`): `rupal serve` prints at boot "the theme stark
is not a Rupal theme: this build of Rupal renders only Rupal's themes ... `rupal theme:enable
rupal_front --default` ..." and HTML routes answer 501; after the two `theme:enable` commands
`/user/login` answers 200.

Checks (2026-12-04, this branch after merging main 8174a30, `CARGO_TARGET_DIR` with warm
dependencies, debug info off):

| Run | Passed | Failed | Ignored | Oracle skips | Wall time |
|---|---:|---:|---:|---:|---:|
| `scripts/check.sh`, default pass | 978 | 0 | 18 | | |
| `scripts/check.sh`, feature pass (`--features drupal-themes`) | 1004 | 0 | 18 | | |
| `scripts/check.sh` (both passes, `RUPAL_CHECK_TRIM=1`) | | | | 64 (reference) | 12 m 12 s |
| `scripts/check.sh --standalone` (default build only) | 978 | 0 | 18 | 80 (16 drupal-source, 64 reference) | 4 m 4 s |
| `scripts/standalone-check.sh --in-place --no-tests --strict` | 49 steps | 3 | | | |

Binary size (`dist` profile, stripped): default 147 904 616 bytes, `--features drupal-themes`
149 005 288 bytes (−1.1 MB, −0.7 % without the legacy path); `strings` of the default binary
finds no `libraries.yml`, `html.twig`, `core/misc`, `core/assets/vendor`, `core/lib/Drupal.php`,
`libraries-override`, `RUPAL_DRUPAL_ROOT` or `RUPAL_DOCROOT`.

The feature pass adds the 26 tests of the legacy path (Twig render and registry fixtures, the
Twig conformance suite, asset fixtures and aggregates, the docroot static file rules, the YAML
oracle of the Drupal theme declarations; 12 of the 28 Drupal-source oracle tests run only there).
The second pass costs about as much again as the first (two dependency graphs of the workspace
crates above `rupal-page`); the 3 `standalone-check` failures are the known `minimal` pages of the
`views` module (`/admin/content` 403, `/admin/people` and `/admin/reports/dblog` 501), standard
28/28 PASS, all installs and serves PASS, 0 `/core/` assets, 0 missing templates.

## 11. Phase 13 exit: the pages in scope (2026-12-05)

The exit criterion "Every page in scope renders from Rupal's templates and passes its Playwright
journey and axe check", made measurable on the default build inside
`scripts/without-drupal.sh`:

```
AXE_CORE=<axe.min.js> scripts/without-drupal.sh \
  scripts/rupal-ui/route-crawl.sh target/debug/rupal <work dir> <port> standard minimal demo_umami
```

**Pages in scope** come from Rupal's own route table, not from the PHP site:
`rupal core:route --format json` (new, `crates/rupal-cli/src/route.rs`; the table `rupal serve`
builds: declared routes, route subscribers, views routes from config). A route is a page when it
answers GET and is none of (each excluded route is listed with its reason in
`routes-<profile>.md`):

- *machine*: JSON:API/REST, `_format` other than html, autocomplete and AJAX endpoints, asset
  aggregates, file downloads and image derivatives, feeds (`rss.xml`, term feeds), the archive
  download, `/session/token`, the CKEditor 5 endpoints, the special routes (`<front>`, ...),
  `system.4xx` routes (seen through real 403/404 pages), `update.php`;
- *side effect*: `_csrf_token` links (enable/disable, toggles, theme install/default), logout,
  cron, one-time login and cancel hashes, the update status fetch, BigPipe's no-JS cookie;
- *parameter*: a path variable that cannot be filled from the site (tempstore keys such as
  `node_preview` and `field_name` of the add-field steps, Layout Builder section storages, entity
  types the profile does not install). Every other variable gets the first entity or config
  object of the site (preferred IDs: `article`, `tags`, `main`, `basic_html`, the `content` view
  ...); the crawl first creates an article, a term, a comment, a content block and a menu link
  through the forms when the site has none.

**Checks per page**, as admin (logged in through the form) in Chromium: status,
`X-Rupal-Not-Implemented`, `<!-- rupal: no template for X -->` markers, BigPipe placeholders
left after `networkidle`, requests below `/core/`, JS errors, axe-core 4.10 WCAG 2.x A/AA on the
whole page at 1280x800 **and** 390x844, horizontal overflow at both widths. As anonymous: the
status of every page; the pages that answer 200, the first 403 and the first 404 get the same
checks. A page passes with 200 (or a redirect) and 0 of each; an admin 403/404 is counted apart
("status"; in this run Drupal's own access rules: nothing to re-use or reset, a locked menu, no
bulk selection, the current revision, Layout Builder not enabled on the display, an empty admin
block page).

### Results

| Site | Routes | In scope | Admin pass | Admin status 403/404 | Admin 501 | Admin fail | Anonymous pass | Anonymous 501 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `standard`, first run | 357 | 254 | 225 | (in fail) | 6 | 22 | 246 | 7 |
| `standard`, this branch | 357 | 268 (253 URLs) | 245 | 17 | 6 | **0** | 263 | 5 |
| `minimal`, this branch | 144 | 91 (90 URLs) | 84 | 7 | 0 | **0** | 91 | 0 |
| `demo_umami` (before the last two CSS fixes) | 436 | 340 | 207 | 24 | 54 | 55 | 330 | 10 |
| `standard`, 501 ports (2026-12-05) | 357 | 268 (253 URLs) | 247 | 21 | **0** | 0 | 268 | **0** |
| `demo_umami`, 501 ports | 436 | 340 | 222 | 47 | 24 | 47 | 340 | **0** |
| `standard`, demo 501 ports round 2 (2026-12-05) | 357 | 268 (253 URLs) | 247 | 21 | **0** | 0 | 268 | **0** |
| `demo_umami`, demo 501 ports round 2 (2026-12-05) | 436 | 340 | 238 | 47 | **8** | 47 | 340 | **0** |
| `standard`, demo crawl fixes merged | 357 | 268 | 247 | 21 | 0 | 0 | 268 | 0 |
| `minimal`, demo crawl fixes merged | 144 | 91 | 84 | 7 | 0 | 0 | 91 | 0 |
| `demo_umami`, demo crawl fixes merged | 516 | 359 | 268 | 47 | 43 | **1** | 359 | **0** |
| `demo_umami`, round 4: config entity mappers and language forms (2026-12-05) | 516 | 359 | 306 | 47 | **5** | 1 | 359 | **0** |
| `demo_umami`, before the locale import/export and media type form ports | 516 | 359 | 284 | 47 | 27 | 1 | 359 | 0 |
| `demo_umami`, locale import/export and media type form (2026-12-05) | 516 | 359 | 288 | 47 | **23** | 1 | 359 | 0 |
| `demo_umami`, both round 4 branches merged | 516 | 359 | 310 | 47 | **1** | 1 | 359 | 0 |
| `standard`, round 4 merged | 357 | 268 | 247 | 21 | 0 | 0 | 268 | 0 |
| `minimal`, round 4 merged | 144 | 91 | 84 | 7 | 0 | 0 | 91 | 0 |
| `demo_umami`, content language settings (2026-12-05) | 516 | 359 | 311 | 47 | **0** | 1 | 359 | 0 |

Compared with the earlier sets: `screenshots-rupal-admin.js` has 141 pages (134 distinct paths;
109 of them are also route-crawl URLs; the other 25 are second parameter values of the same
routes: more views, help pages, text formats); the route crawl of `standard` has 238 distinct URLs
without the node pages and 268 routes with them.

Fixed on this branch (each found by the crawl): the breadcrumb of a parent
`/admin/content/block/{id}` (`EntityController::editTitle` of block_content, media, comment:
`MenuError::NotImplemented` left the BigPipe placeholder); anonymous 501 → 403 on
`/admin/structure/menu/item/{id}/edit` (MenuLinkContentAccessControlHandler checks
`administer menu` first), on `/block/add/{type}` (the 403 page's breadcrumb asked block_content
create-any access, now neutral without any `create * block content` permission) and on
`/admin/content/comment/delete` (`EntityDeleteMultipleAccessCheck`: an empty selection is neutral
for every entity type); at 390 px: `scrollable-region-focusable` on 3 pages
(`.r-table-wrapper` gets `tabindex="0"` while it scrolls), the Views wizard (fieldset
`min-width: 0`), the filter rearrange tables (in `.r-table-wrapper`), the Views UI bar contrast,
long values in `item` elements and item lists (file system paths, config dependency names).

The 501 ports (2026-12-05): the 403/404 page's breadcrumb computes the
access of parents with their own parameters (the Layout Builder confirm forms answer 403 like
Drupal, `/x/translations/add` 404; 22 demo and 4 standard URLs), `config.diff`,
`comment.node_redirect`, the media, media library and locale settings forms,
the session and selected language negotiation forms, the media type access
(anonymous 403), `media.filter.preview` access (403 without its CSRF header), the block add
page with several block types (its `entity_add_list` template is still missing).
Every ported page passes axe at both widths. The 24 admin 501s left on `demo_umami` (23 URLs):
block_content edit (`link_default` widget), `config_translation.mapper_list`, the workflow type
form, the media Field UI pages (3), media type add/edit/delete (3), media revisions (2), the text
format form with `media_embed` (2), language URL/browser/detection overview/add/content settings
(5), locale import/export (2), the translation overviews of block_content, media and terms (3;
their access is ported). The rows below are the state before these ports.

Round 2 of the demo 501 ports (2026-12-05; each page compared with a
PHP `demo_umami` scratch site, controls and submits): the translations overviews of
block_content, media and terms, the media Field UI pages, media revisions and the
media type delete form, the media embed filter settings of the text format forms,
the URL and browser language detection forms, the workflow
entity types form, the link widget of the content block form (the `view` access of the block's "Translate" tab also ends the placeholder left on the other
block pages). Admin 501 rows 24 → 8 (23 → 8 URLs), standard unchanged (0 501, 0 failures). The 8
left: `config_translation.mapper_list` (its rows link to the config entity mappers, not ported), language add (`LanguageAddForm`: locale's translation import batch), the detection
overview (`NegotiationConfigureForm` and its theme hook), content language settings, locale
import and export (a file upload with a batch; a `.po` download from a form submit, which
rupal-form cannot answer yet), the media type add and edit forms (`MediaTypeForm`: source plugin
AJAX, source field creation, field map). `/admin/config/content/formats/manage/basic_html` now
answers 200 but keeps the local tasks placeholder of config_translation's deriver.
The demo crawl fixes (2026-12-05; crawled on the merged binary
inside `scripts/without-drupal.sh`, 1280 and 390 px):

- **Tabs (the 47 placeholder pages): 0 left.** `ConfigTranslationLocalTasks` derives the
  "Translate <type>" tab of every config entity and field mapper of `configTranslationInfo()`
  (`rupal_menu::config_translation::CONFIG_ENTITY_MAPPERS`: 17 config entity types with an
  `edit-form` link template, 6 field mappers with field_ui), like PHP ("Translate content type"
  on the node type pages, "Translate content fields" on a field's edit form, none on the
  vocabulary pages whose tabs hang on `overview_form`). config_translation adds their routes
  (`entity.<type>.config_translation_overview`, add/edit/delete); the pages answer 501. This
  adds 80 routes to `demo_umami` (436 → 516) and **19 admin 501s** (the overview of each mapper
  with an entity on the demo; the taxonomy term fields overview has no field to fill). The term,
  media and content block edit pages show their tabs again on Rupal's admin theme: the navigation
  rule that hides the local tasks block (the top bar shows them) no longer applies to Rupal's
  themes, which print no top bar.
- **A failing placeholder fails loudly:** `rupal_page::big_pipe` logs `rupal: BigPipe placeholder
  failed: ...` and leaves `<!-- rupal: placeholder failed: <error> -->` in its place;
  `route-crawl.js` counts it (`placeholder-failed`) besides the placeholders left.
- **Templates:** `entity-add-list` (`/media/add`), `locale-translation-last-check` and
  `locale-translation-update-info` (a native `<details>`) in `rupal_base`: 0 missing.
- **axe:** `list` (the pager's ellipsis item had `role="presentation"`), `image-alt` (the demo's
  media had no thumbnail: the default content importer now does `Media::preSave()`'s
  `updateThumbnail()` for image media, with the image's alt; 30 images), `target-size` at 390 px
  on the vocabulary overview (a wrapped term link ran under the tabledrag handle): 0 left.
- **Overflow at 390 px, re-measured:** `/admin/config/media/file-system` 0,
  `/admin/structure/taxonomy/manage/tags/delete` 0 (the earlier CSS fixes),
  `/media/1/edit` 364 → 0 (the image widget's alt/title column shrinks).
- Left on `demo_umami`: 43 admin 501s (the 24 above plus the 19 config entity translation
  overviews), 1 fail (`/file/1/delete`, Drupal's own 500), 18 admin 404s from main's port
  (`/x/translations/{add,edit,delete}` without their language parameters, like Drupal).

Round 4 of the demo 501 ports (2026-12-05; crawled inside
`scripts/without-drupal.sh` on the default build, 1280 and 390 px): admin 501 rows 27 → 5 (the
27 of round 3: 8 + the 19 config entity translation overviews; not re-crawled on the round 3
binary). Ported: the 19 overviews of the config entity and field mappers with their add, edit and
delete forms and `config_translation.mapper_list`, the detection and selection
form `language.negotiation` and `language.add` with locale's translation update batch. All 22 pages pass (no missing template, placeholder, `/core/` request, JS error, axe
violation or overflow). The add/edit/delete routes of the mappers and
`config_translation.entity_list` stay out of scope (`{langcode}`, `{mapper_id}` cannot be
filled); their forms are compared with PHP. The 5 left: content language
settings (`ContentLanguageSettingsForm` with content_translation's field settings), locale import
and export, the media type add and edit forms; `/file/1/delete` is Drupal's own 500.
The locale import/export and media type form ports (2026-12-05;
crawled inside `scripts/without-drupal.sh` on the default build): `locale.translate_import`,
`locale.translate_export`, `entity.media_type.add_form` and `entity.media_type.edit_form` answer
200 and pass (axe at 1280 and 390 px, no template missing, no placeholder left): admin 501s 27 → 23
(the 23: `config_translation.mapper_list`, language add, detection overview, content language
settings, and the 19 config entity translation overviews), admin passes 284 → 288. Browser
journey on Rupal's themes: `scripts/rupal-ui/locale-media-journey.js` (the source select's
htmx swap, add and edit of a media type, a `.po` upload through the batch pages, the export
download: 5/5). Writes compared with PHP's `demo_umami`: `parity/journeys/locale-media`.

The content language settings port (2026-12-05;
crawled inside `scripts/without-drupal.sh` on the default build, 1280 and 390 px): `language.content_settings_page` answers 200 and passes (no missing template, placeholder, `/core/`
request, JS error, axe violation or overflow): **admin 501s on `demo_umami`: 1 → 0**, admin passes 311,
47 admin 403/404 (Drupal's own access rules, as before), 1 fail (`/file/1/delete`, Drupal's own 500).
Browser journey: `scripts/rupal-ui/content-language-journey.js` (9/9; it found that states.js could not
hide a checkbox item).

### Open (by kind)

- `standard`: 0 pages with a missing template, a placeholder left, a `/core/` request, a JS error,
  an axe violation (1280 or 390 px) or overflow, as admin and as anonymous. 6 admin 501s:
  `config.diff` (the sync diff page), `comment.node_redirect` (`/comment/{node}/reply`),
  `layout_builder.defaults.node.disable` and `.discard_changes`,
  `layout_builder.overrides.node.discard_changes` and `.revert` (Layout Builder is not enabled on
  the display: Drupal answers 403 for these; Rupal's `_layout_builder_access` of them is not
  ported). As anonymous the same routes except `config.diff` answer 501 (5): the 403 page's
  breadcrumb asks `_layout_builder_access` of the parent.
- `minimal`: 0 failures, 0 501s.
- `demo_umami` (config_translation, content_moderation, language, locale, media, workflows):
  47 pages leave the local tasks (or breadcrumb) placeholder: config_translation's
  `ConfigTranslationLocalTasks` deriver has no config entity mappers, so the tabs
  block of every config entity edit page fails; 54 admin 501s: language negotiation and add,
  content language settings, locale settings/import/export, config translation of config entities
  (`config_translation.mapper_list`, content translation overviews of block_content, media,
  taxonomy_term), media type forms and media settings, media revisions, the media Field UI pages,
  `filter.format_add`/`entity.filter_format.edit_form` (a format with the media embed filter),
  `content_moderation.workflow_type_edit_form`, `block_content.add_page`/`canonical`, Layout
  Builder overrides discard/revert, `media.filter.preview`, `media_library.settings`; missing
  templates `entity_add_list` (`/media/add`), `locale_translation_last_check` and
  `locale_translation_update_info` (`/admin/reports/translations`); axe `list` on
  `/admin/config/regional/translate`, `image-alt` on `/admin/content/media`; `/file/1/delete`
  500 (Drupal's own 500).
- Also seen: Rupal's `standard` route table has the Field UI routes of `media`
  (`entity.media.field_ui_fields`, form and view display, entity permissions) although media is
  not installed (Drupal derives them only for installed entity types); they are excluded here
  because no media type exists.

### Journeys (Playwright, Rupal's themes)

| Page group (routes in scope on `standard`) | Journey |
|---|---|
| Field UI (54) | `screenshots-rupal.js` 25–28, `screenshots-rupal-admin.js` form display tabledrag, `parity/journeys/field-ui-bundles/ui-check.js`, `list-check.js` |
| System (41): settings forms, appearance, extend, status report | `config-forms-journey.js` (17 settings forms submitted, new), `screenshots-rupal.js` 11–12, 37–38, admin journey (extend, uninstall, appearance, path aliases) |
| User (26) | `screenshots-rupal.js` 01–04, 10, 35–36, admin journey (permissions, roles), `revisions-cancel-check.js` (cancel, entity permissions) |
| Views UI (22), Views (9) | `screenshots-rupal.js` 29–32, admin journey (list filter, add display, actions), `parity/views-plugins/pages_check*.js` |
| Taxonomy (14) | `screenshots-rupal.js` 20–21, admin journey (term vertical tabs), `revisions-cancel-check.js` |
| Node (9), filter (5) | `screenshots-rupal.js`, `screenshots-rupal-front.js`, `ajax-rebuild-check.js`, `editor-journey.js`, `image-upload-journey.js` |
| Block (7), menu (11) | `screenshots-rupal.js` 15–19; the crawl's content setup adds a menu link through the form |
| dblog (5), path (2), navigation (2), update (2) | admin journey (dblog sort, path filter); `config-forms-journey.js` (navigation, update settings) |
| Block content (10), comment admin (8) | partly: the crawl creates a content block and a comment through the forms; `ui-check.js` (block type fields). No journey: block type add/edit, comment types, `/admin/content/comment` |
| Image styles (8) | `image-styles-journey.js` (2026-12-06: add style, add/edit/delete effect, flush, delete with replacement; 14 steps) |
| Display modes (field_ui) | `display-modes-journey.js` (2026-12-06: view mode for `article` with its display, Manage display of the new mode, rename, delete; a user form mode; 15 steps) |
| Config sync (6) | `config-sync-journey.js` (2026-12-06: single export, single import with confirm, full export download, archive upload, diff, "Import all" through the batch; 13 steps) |
| Help (3) | `help-journey.js` (2026-12-06: index, module page, topic, related topic, help block; 5 steps) |
| Layout Builder (3) | `layout-builder-journey.js` written, **blocked**: "Use Layout Builder" answers 501, and the defaults layout page answers 501 without a sample entity (see below) |
| Responsive images (5), announcements (1), block content types, comment admin, menus | crawl only (axe at both widths); no journey |
| `demo_umami` front end | `screenshots-rupal-demo.js` (`demo-check.sh`) |
| `demo_umami` admin: workflows (6), language (10), media (17), locale (5) | `workflows-journey.js` (17 steps), `language-journey.js` (9), `media-journey.js` (10), `locale-media-journey.js` (5), `content-language-journey.js` (9) (2026-12-06) |

**Verdict: not met.** The render and axe half holds on `minimal` (84 + 7 pages, 0 failures) and on
`standard` (245 + 17 pages, 0 failures) except 6 Layout Builder/config diff/comment redirect
routes that answer 501; `demo_umami` does not (54 admin 501s, 47 pages without their tabs block,
missing templates `entity_add_list` and two locale status hooks, 2 axe rules). The journey half:
the groups of the last two rows have no Playwright journey.

The crawl runs: `standard`/`minimal` on the final binary of this branch (`crawl5`, 2026-12-05);
`demo_umami` on the binary before the last two CSS fixes (`.r-form-item--item`/`.r-item-list li`
wrapping), so its 4 overflow pages are not re-measured. Update (demo crawl fixes): all
three profiles re-crawled; the 4 overflow pages measure 0, and the demo's tabs, templates and axe
items above are fixed; the verdict stays "not met" for the 43 demo 501s and the journeys.

### The journeys runner (2026-12-06)

```
AXE_CORE=<axe.min.js> scripts/without-drupal.sh \
  scripts/rupal-ui/journeys.sh target/debug/rupal <work dir> <port> [journey ...]
```

`scripts/rupal-ui/journeys.sh` installs fresh SQLite sites (`standard` with `site.sh`,
`demo_umami` with `demo-site.sh`, each with a config sync directory), serves them and runs every
journey of its lists; each journey is a user task through the UI (open, fill, submit, then the
message, the page and the rows or config read with `rupal sql:query`/`config:get`). The new
journeys share `scripts/rupal-ui/journey-lib.js`: every page a step lands on is checked for
status, `X-Rupal-Not-Implemented`, missing-template and failed-placeholder markers, BigPipe
placeholders left, JS errors, `/core/` requests, axe-core 4.10 WCAG 2.x A/AA at 1280x800 and
390x844, and horizontal overflow at both widths.

Run on the default build inside `scripts/without-drupal.sh` (binary of this branch):

| Site | Journey | Steps | axe violations |
|---|---|---:|---:|
| `standard` | `image-styles-journey.js` | 14/14 | 0 |
| `standard` | `display-modes-journey.js` | 15/15 | 0 |
| `standard` | `config-sync-journey.js` | 13/13 | 0 |
| `standard` | `help-journey.js` | 5/5 | 0 |
| `standard` | `config-forms-journey.js` (existing) | 17/17 | 0 |
| `demo_umami` | `workflows-journey.js` | 17/17 | 0 |
| `demo_umami` | `language-journey.js` | 9/9 | 0 |
| `demo_umami` | `media-journey.js` | 10/10 | 0 |
| `demo_umami` | `locale-media-journey.js` (existing; no axe) | 5/5 | not run |
| `demo_umami` | `content-language-journey.js` (existing; no axe) | 9/9 | not run |
| | **journeys: 10/10 passed** | 114/114 | 0 (each audited page at both widths) |

Not run by default: `layout-builder-journey.js` (blocked, below; `journeys.sh ... layout-builder`
runs it: 2/4 steps, it stops at the layout page's 501).

**Coverage** (`scripts/rupal-ui/journey-coverage.js`: the pages of `route-crawl.js --list`,
grouped by the module of the route; a page counts when a journey script on Rupal's themes names
its path, literally or through a path constant of the script; a page reached only by a click
does not count; measured on the runner's sites, before = the same tool without the 8 new
scripts):

| Module | `standard` pages | before | after | `demo_umami` pages | before | after |
|---|---:|---:|---:|---:|---:|---:|
| field_ui (display modes) | 54 | 11 | 17 | 57 | 11 | 17 |
| image | 8 | 1 | 7 | 8 | 1 | 7 |
| config | 6 | 4 | 5 | 6 | 4 | 5 |
| help | 3 | 1 | 3 | 3 | 1 | 3 |
| layout_builder (blocked journey) | 3 | 0 | 2 | 6 | 0 | 2 |
| workflows | | | | 6 | 0 | 6 |
| content_moderation | | | | 6 | 0 | 1 |
| language | | | | 10 | 1 | 6 |
| media | | | | 17 | 4 | 9 |
| views (media list) | 8 | 3 | 3 | 57 | 7 | 8 |
| other modules (unchanged) | 157 | 66 | 66 | 176 | 77 | 77 |
| **total** | **239** | **86** | **103** | **352** | **106** | **141** |
| modules with a journey | 24 | 21 | 22 | 30 | 23 | 26 |

Page groups of the task list: before 0 of 8 had a journey (image styles, display modes, config
sync, help, Layout Builder, workflows, language admin, media items); after 7 of 8 pass,
Layout Builder is blocked. Modules still without any journey: `announcements_feed`, the
`standard` profile page (`standard`), `config_translation` (its mapper list), `file`
(`/file/{file}/delete`, Drupal's 500), `media_library` (settings); thin coverage: views_ui
(4/22), block_content (1/7 and 1/10), menu_ui (1/6), comment admin (3/8), responsive images (2/5).

Found and fixed by the journeys:

- the Manage display page of any view mode other than `default` left the help block's BigPipe
  placeholder failed: node's `hook_help()` for `entity.entity_view_display.node.view_mode` was
  not ported (`modules/node/src/help.rs`, the mode's label from `core.entity_view_mode.node.*`);
- a form without a redirect on a language-prefixed page (`/en/...`) redirected to `/en/en/...`
  (404): `current_redirect()` in `crates/rupal-form/src/builder.rs` (unit test).

Found, not fixed (bigger than a template/JS/CSS fix):

- Layout Builder cannot be turned on through the UI: "Use Layout Builder" on Manage display
  answers 501 (`LayoutBuilderEntityViewDisplay::preSave()`, the generated section and the
  `layout_builder__layout` field are not ported), and the defaults layout page answers 501 on a
  Rupal-only site (`layout builder sample entity generation`: the sample entity exists only when
  PHP wrote it into the tempstore). The journey turns Layout Builder on through the single config
  import and stops at the layout page.
- The language delete form's submit answers 501 (`language_delete_form submit`:
  `ConfigurableLanguage::preDelete()`/`postDelete()`, locale's cleanup); the language journey
  stops at the delete form.
- The workflow entity types dialog saves through the no-JS submit: Drupal's AJAX
  callback (close the dialog, update the list) is not ported, so the dialog's Save loads the
  form page.
