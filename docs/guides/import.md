# Import of a PHP Drupal 12 site (`rupal import:php-site`)

Crate: `rupal-import`. Command: `rupal import:php-site` (rupal-cli).
(the contract)
(entity definitions, temp store,
files). (milestone M5, "A PHP site imports without data loss").

## Use

```sh
# 1. Stop the PHP site (no PHP process may write during the import). Copy the database:
mysqldump --single-transaction db | mysql db_rupal
# 2. The report only (reads, never writes):
RUPAL_DATABASE_URL=mysql://user:pass@host:3306/db_rupal RUPAL_HASH_SALT='<salt of the PHP site>' \
  rupal --settings web/sites/default/settings.php import:php-site --dry-run --report report.md
# 3. The import, on the copy; --copy-files copies the files into the new Drupal root:
rupal --settings web/sites/default/settings.php import:php-site --yes --report import.json \
  --copy-files /srv/rupal/web
# 3b. Check for data loss against the original (section "Zero data loss"), before serving:
rupal --settings web/sites/default/settings.php import:verify --original mysql://user:pass@host:3306/db \
  --files /srv/rupal/web --report verify.md
# 4. Serve it on Rupal's themes, without the PHP site's code: the document
#    root is the --copy-files destination (the site's files only).
rupal --settings web/sites/default/settings.php serve --site-root /srv/rupal/web
```

- `--settings` reads `settings.php` (database, `hash_salt`, file paths). The reader does not run
  PHP: statements with `if`, `require`, functions or constants are listed in the report. When
  `settings.php` includes another file (DDEV's `settings.ddev.php`, a `settings.local.php`), give
  the effective values with `RUPAL_DATABASE_URL` and `RUPAL_HASH_SALT`. The hash salt must be the
  PHP site's: CSRF tokens, `itok` image style tokens and aggregate file names are HMACs with it.
- `--report <file>`: `.json` gives JSON (all counts and problems), any other name Markdown.
- `--site-root <dir>`: the PHP site's root, the folder of `sites/` (default: from the path
  `<root>/sites/<dir>/settings.php`). It gives the files directories. Only the build with the
  `drupal-themes` feature (alias `--docroot`) also reads the code version from
  `core/lib/Drupal.php`; the default build checks the system schema of the database.
- `--yes` is required without `--dry-run`. `--keep-php-format` skips every conversion (`state`,
  the installed entity definitions and storage schema, temp store items, queue items) and the
  theme step, and keeps `router`: the database then stays usable by PHP Drupal (proved in
  round 6); it is served only with the PHP site's code as `--docroot`.
- The theme step (default import): the PHP default theme becomes `rupal_front`, the PHP
  admin theme `rupal_admin`; their blocks are mapped into Rupal's regions (section "Themes" of
  the report, round 7). The PHP themes' config stays.
- `--copy-files <dest>` (with `--yes`): copies `<root>/<file_public_path>` to
  `<dest>/<file_public_path>` and a relative private path the same way (an absolute private path
  stays where it is), skips `php/` (PHP's compiled Twig) and symbolic links, checks each copy by
  SHA-256 and that every `file_managed` URI resolves to a copied file. URIs do not change.
  `<dest>` is the site root Rupal serves (`rupal serve --site-root <dest>`). On Rupal's
  themes it needs nothing else: a document root without `index.php` is a Rupal site root.
With `--keep-php-format` (PHP themes) it also needs the PHP site's code.
- Exit code 1 when the report has an error (not Drupal 12, no hash salt); the import then
  changes nothing.

## What the report checks

| Check | Source | Problem when |
|---|---|---|
| Drupal version | `core/lib/Drupal.php` `VERSION` and `system.schema` of `system` | schema not 12000..12999 or code not `12.*`: error. Code not `12.0.0-rc1`: warning |
| Modules | `core.extension` vs the module crates linked into the binary (`Kernel::boot_available`, the count of `rupal status`) | enabled modules without a crate: warning (data kept, routes answer 501) |
| Settings | `settings.php` reader | no `hash_salt`: error; skipped statements: info, includes: warning |
| Tables | every table, rows counted | a table outside the rules: info |
| `key_value`, `key_value_expire`, `queue` | every row: format (JSON, PHP, other), PHP classes, readable by Rupal (`rupal_keyvalue::decode_stored`, or the collection's registered `rupal_keyvalue::PhpFormatReader`: Views UI items), lossless JSON form | a row Rupal should read but cannot (objects): warning, with the key |
| Rebuild (after an import) | `HttpSite` booted on the imported database: route table, theme registries and page assembly, local tasks and actions, and `MenuLinkManager::rebuild()` in a transaction that is rolled back | a step that fails, or a menu rebuild that would change rows: warning (with the link IDs) |
| Not converted | `Report::not_converted()`, the section "Not converted" of the Markdown report: every table and collection whose PHP rows stay (by rule, by key, not convertible), what is deleted, unknown data, definition differences, modules without a crate | - (a list, not a problem) |
| Files | `file_managed.uri` under the public and private directories | a missing file: warning. No `file_public_path` in a `sites/<dir>/settings.php`: warning (PHP uses `sites/<dir>/files`, Rupal needs the setting) |
| Entity definitions | every `entity.definitions.installed` row read with the 6-class allowlist, every `entity.storage_schema.sql` row; compared with Rupal's entity types, base fields, field storages, shared-table field schema, dedicated tables and entity schema data | a difference: warning (Rupal uses its own definitions); an installed type or field Rupal does not define: info |
| Temp store | every `tempstore.*` item: converts to Rupal's JSON item, or holds PHP objects | an item with objects: warning (deleted by the import, with owner and expiry) |
| Themes | `system.theme`, `core.extension`, every `block.block.*`, the default theme's `<theme>.settings:logo`: the planned mapping to `rupal_front`/`rupal_admin` (section "Themes": every PHP and Rupal block with its action, region and plugin) | a PHP region without an equivalent: info (its blocks go to `content`) |

## Zero data loss (the phase 10 exit criterion)

**Definition.** An import has zero data loss when every row of every table of the PHP site's
database (the original, before the import) is in exactly one of these classes after
`rupal import:php-site`:

| Class | Meaning | Proof per row |
|---|---|---|
| (a) equal | The same row in the imported database, every column byte-equal | byte comparison of the whole row |
| (b) converted | Changed by a documented lossless rule (`docs/guides/data-formats.md` "Rust format") | Rupal's reader gives the same value for the PHP bytes and the new bytes: `state`, `entity.storage_schema.sql`, `queue.data`: `unserialize(php) == decode_stored_php(json)` and `decode_stored()` equal; `entity.definitions.installed`: `definitions::decode()` equal (typed values; keeps every property but the `FieldItemDataDefinition::$fieldDefinition` back reference and PHP property visibility); temp store items: each of `owner`, `data`, `updated` of the `stdClass` equal to the JSON item's; the theme step's `config` rows: `system.theme`, `system.theme.global` equal to the PHP value kept in `state` `rupal_import.php_themes`, `core.extension` keeps every key and entry and only gains `rupal_base`, `rupal_front`, `rupal_admin`. The other columns of the row (`expire`, `created`, the queue name) must stay equal |
| (c) emptied | Deleted on purpose by a rule of `rules.rs` | the table or collection rule: `cache_*` bins, `cachetags`, `router`, `semaphore`, `batch`; `sessions` rows that are not Rupal JSON (users log in again); `key_value` `hook_data`; `key_value_expire` `form`/`form_state` PHP rows; temp store items whose data holds PHP objects (edit sessions Rupal cannot resume) |
| loss | anything else: a missing row, a changed column, a conversion that does not read back equal, a deleted row whose rule keeps it | - |

Rows of the imported database that the original does not have are counted as *added* (the
theme step's `block.block.rupal_*` config, `state` `rupal_import.php_themes`); they are not a
loss. Files: every regular file of the source public directory and of a relative private
directory has a copy below the `--copy-files` destination with the same SHA-256 (not copied by
rule: PHP's compiled Twig `php/` and symbolic links, counted), and every `file_managed` URI of
the imported database resolves to a file there.

**Checker.** `rupal import:verify --original <url of the original> [--files <dest>
--site-root <PHP root>] [--report <file .json|.md>]` (`rupal_import::verify`): the imported
database is the site's (`--settings`, `RUPAL_DATABASE_URL`); it reads every table of both
databases with `SELECT *` (MySQL, PostgreSQL, SQLite), matches keyed tables by key
(`key_value`, `key_value_expire`: collection and name; `queue`: `item_id`; `config`:
collection and name; `sessions`: `sid`) and the other tables as multisets of whole rows, and
classifies each original row. Exit code 1 on any loss. `import_sites.sh verify <kind>` runs it
right after `import` (a served copy is a live site).
Tests: `crates/rupal-import/src/verify.rs` (a value that reads back different, a float that
became an int, a changed kept collection, a temp store item deleted without objects, a theme
step row without its original: all losses) and `tests/sqlite_import.rs`
`verify_finds_no_loss_after_apply_and_finds_a_loss`.

### Round 8 (2026-12-04): minimal and standard with content, MySQL 8.0

Scratch sites `imz-std` (standard + `import_setup.php`, `import_setup_private.php`,
`import_setup_front.php`: article type with body, tags and image, 3 nodes, a term, the
`editor` user, a public image and private files, a comment, main and footer menu links, a
content block, a custom logo, the path alias `/first-article`, 4 temp store items, 2 queue
items) and `imz-minimal` (minimal + `import_setup_minimal.php`). `IMP_PREFIX=imz
import_sites.sh copy|import|verify|data|cex|standalone <kind>`.

| Site | Original rows (tables) | (a) equal | (b) converted | (c) emptied | lost | added | Files (SHA-256) | `file_managed` URIs |
|---|---:|---:|---:|---:|---:|---:|---|---|
| std | 1470 (69) | 488 | 192 | 790 | **0** | 28 | 9/9 | 5/5 |
| minimal | 563 (36) | 215 | 75 | 273 | **0** | 25 | 3/3 | 0/0 (no managed files) |

- (b) std / minimal: 150 / 51 `state`, `entity.storage_schema.sql` and queue values (PHP ->
  JSON, same PHP value), 37 / 21 installed definitions (typed JSON, read back equal), 2 / 1
  temp store items, 3 / 2 theme step `config` rows (`core.extension`; `system.theme`, std also
  `system.theme.global` with the logo).
- (c) std / minimal: 342 / 93 cache rows, 443 / 176 rows of `cachetags`, `router` and
  `semaphore`, 4 / 4 `hook_data`, 1 / 0 Field UI temp store edit session (`FieldStorageConfig`).
- Added: 27 / 24 `block.block.rupal_*` and the `state` key `rupal_import.php_themes`.
- The checker sees a loss: on a copy of std with a changed node title, a deleted
  `system.schema` row, a storage schema row replaced by other JSON and a deleted `watchdog` row
  it reported exactly those 4 losses (exit 1); a copied image with one more byte gave "8/9
  files, 1 differs". The copy was then imported again for the runs above.
- Cross-check with the SQL-level `import_sites.sh data` (independent of rupal-database's row
  decoding): kept tables 48/48 (187 rows) and 15/15 (75 rows) `CHECKSUM TABLE`-equal; `key_value`
  outside the converted collections 153/153 and 64/64 byte-equal; `config` 141/141 and 69/69
  rows byte-equal besides the theme step's rows; queue items the same.
- Config export (`import_sites.sh cex`): `drush config:export` of the PHP site vs `rupal
  config:export` of the imported copy: std 141/144 files byte-equal, minimal 70/72; the
  differing files are only the theme step's (`core.extension.yml`, `system.theme.yml`, std also
  `system.theme.global.yml`), the added files only `block.block.rupal_*` (27 / 24).
- Usable (`import_sites.sh standalone`, Rupal's themes, no Drupal files): std 34/34 pages (nodes,
  the alias `/first-article`, the term, RSS, the logo, public and private files, admin pages,
  node, comment and user edit forms), minimal 14/14; the logins `admin`/`admin` and
  `editor`/`editor` with the passwords PHP hashed succeed on both sites (2/2 each).

Not run in this round: demo_umami, SQLite and PostgreSQL (separate task), axe.

### Round 9 (2026-12-04): demo_umami (MySQL), standard on SQLite and on PostgreSQL

Scratch sites `imw-umami` (`demo_umami`, MySQL 8.0, en/es; `install umami` now also creates
the user `editor` with the role `editor` and the password `editor`, hashed by PHP, because the
demo's users have random passwords), `imw-sqlite` and `imw-pg` (standard + the three
`import_setup*.php` scripts, like `imz-std`; `imw-pg` on the `rupal-ref-postgres` project,
PostgreSQL 18). `IMP_PREFIX=imw import_sites.sh install|copy|import|verify|data|cex|standalone
<kind>`, `defleaves umami`.

| Site | Original rows (tables) | (a) equal | (b) converted | (c) emptied | lost | added | Files (SHA-256) | `file_managed` URIs |
|---|---:|---:|---:|---:|---:|---:|---|---|
| umami (MySQL) | 6115 (109) | 5082 | 233 | 800 | **0** | 33 | 28/28 | 42/42 |
| sqlite | 1470 (69) | 488 | 192 | 790 | **0** | 28 | 9/9 | 5/5 |
| pg | 1469 (69) | 487 | 192 | 790 | **0** | 28 | 9/9 | 5/5 |

- (b) umami: 188 `state` and `entity.storage_schema.sql` values (PHP -> JSON, the same PHP
  value), 43 installed definitions (typed JSON, read back equal), 2 theme step `config` rows
  (`core.extension`, `system.theme`; umami has no custom logo). sqlite / pg: like std in round 8
  (150, 37, 2 temp store items, 3 theme step rows).
- (c) umami: 612 `router`, 170 cache rows, 13 `cachetags`, 1 `cache_container`, 4 `hook_data`
  (no sessions, temp store or queue items). sqlite / pg: 443 `router`, 280 cache rows, 61
  `cachetags`, 1 container, 4 `hook_data`, 1 Field UI edit session.
- Added: umami 32 `block.block.rupal_*` and the `state` key `rupal_import.php_themes`; sqlite /
  pg 27 and the key. pg has one `watchdog` row less than sqlite in its original (the install
  logged one message less), not an import difference.
- **The installed definitions of umami** (43 rows; the dry-run report lists 7 that differ from
  Rupal's definitions, `ContentTranslationSynchronizedFields` constraints on 5 entity types and
  the empty `indexes` of 2 taxonomy term schema rows, and 24 that Rupal does not define, the
  `content_translation_*` base fields of 4 entity types and their 12 storage schema rows): all 43
  `entity.definitions.installed` rows are class (b) by Rupal's reader, and all 183
  `entity.storage_schema.sql` rows by `unserialize(php) == decode_stored_php(json)`; Rupal uses
  its own definitions but keeps the site's. Without Rupal's reader,
  `definition_leaves.py` (`import_sites.sh defleaves umami`) parses the PHP bytes itself: 5134
  scalar leaves of the 43 PHP rows, 0 missing from the JSON rows (the item data type
  `field_item:<type>` of the 150 base fields is derived from the field type, which the reader
  checks; the `$fieldDefinition` back reference is not kept).
- The checker sees a loss on umami and PostgreSQL: a copy of `imw_umami_copy` with one changed
  label in `node.field_storage_definitions` (a `content_translation_source` field Rupal does not
  define) and one changed storage schema row of `content_translation_uid` gave exactly those
  2 losses, plus 2 `users_field_data` rows (uid 1 and 10: the logins of the standalone crawl had
  changed `access`/`login`). On `imw_pg_copy` one changed node title gave that loss and the
  2 logged-in users. A served copy is a live site: verify right after `import`.
- PostgreSQL first failed: `SELECT *` of `cache_*` (`created numeric(14,3)`) answered "cannot
  decode PostgreSQL type NUMERIC" (fixed in rupal-database: `numeric` reads as its text).
- Cross-check `import_sites.sh data` (SQL level): umami kept tables 90/90 (4405 rows), `key_value`
  outside the converted collections 345/345, `config` 326/326 byte-equal besides the theme step's
  rows, `core.extension` entries 51/51; sqlite and pg 48/48 tables (187 / 186 rows), `key_value`
  153/153, `config` 141/141, `core.extension` 41/41, queue items the same. (The pg branch of
  `data` gained its `config` queries and an empty-collection fix in this round.)
- Config export: umami 327/329 files byte-equal (`core.extension.yml`, `system.theme.yml` differ by
  the theme step; added 32 `block.block.rupal_*`; the `language/es` collection is included);
  sqlite and pg 141/144 (the theme step's 3 files; 27 blocks added).
- Usable (`import_sites.sh standalone`, Rupal's themes inside `scripts/without-drupal.sh`, axe
  A/AA): umami 28/28 pages (en/es front end, recipes, articles, admin pages, the editorial
  workflow, node edit), logins `admin` and `editor` with PHP's hashes 2/2; sqlite 34/34 and pg
  34/34 (the std list), logins 2/2 each; axe 0 violations on every `axe` page. The `standalone`
  step now also runs PostgreSQL kinds (a socket bridge to port 5432).
- Import report notes, not losses: the menu tree check of sqlite and pg says a rebuild would
  update 1 row: `navigation.content.node_type.article` has weight 1, stored by the drush process
  that ran the setup scripts (PHP's `static $weight` of
  `NavigationContentLinks::addCreateEntityLinks()` counts the discoveries of one PHP process, so
  the stored weight depends on the process that rebuilt last; Rupal's rebuild in the check is a
  first discovery, weight 0; `rupal_menu::links::next_create_links_weight`). The row is kept.

With round 8 this proves the phase 10 exit criterion: minimal, standard with content and
demo_umami import with zero data loss (and standard also on SQLite and PostgreSQL).

## Inventory (the rules as built, 2026-12-02)

Programmatic: the dry-run report on a copy of the reference site (`db` → `imp_copy`, standard
profile with content: 65 tables, 26 collections) and on the standard scratch database `std_php`
(56 tables, 27 collections). Rules: `crates/rupal-import/src/rules.rs`.

### Tables

| Class | Tables (reference site) | Action | Why |
|---|---|---|---|
| shared (42) | 33 content entity tables (`node*`, `taxonomy_term*`, `users*`, `user__*`, `block_content*`, `menu_link_content*`, `path_alias*`, `file_managed`; found from `entity.storage_schema.sql`), `config`, `watchdog` (PHP `variables`), `menu_tree` (PHP format, TranslatableMarkup allowlist), `flood`, `node_access`, `taxonomy_index`, `users_data`, `file_usage`, `inline_block_usage` | keep | Same schema and values; Rupal reads and writes the same format |
| unread (2) | `config_export`, `config_import` | keep | PHP-derived; Rupal does not read them |
| rebuilt (16) | 14 `cache_*` bins (with `cache_container`: PHP's compiled container), `cachetags` | empty | PHP rows are misses for Rupal; Rupal rows break PHP; tags emptied with the bins |
| rebuilt (1) | `router` | empty (one-way); kept with `--keep-php-format` | PHP's dumped routes; Rupal builds its route table in memory. Emptied like a site Rupal installed; PHP rebuilds it on `drush cr`, which needs PHP-format `state` |
| dropped (2) | `sessions` (PHP rows only), `semaphore` (`batch` when present) | delete PHP rows / empty | PHP session data is never a Rupal session: users log in again |
| per collection (2) | `key_value`, `key_value_expire`, `queue` | see below | |
| unknown (1) | `rupal_test_dbtx_cachetags` (a test leftover) | keep | Listed for a person to check (contrib tables land here) |

### `key_value` / `key_value_expire` collections

| Collection | Rows (ref / std) | Class | Action | Notes |
|---|---:|---|---|---|
| `state` | 13 / 14 | converted | convert to JSON | Rupal owns `state`. Each value is converted only when JSON gives back the same PHP value and Rupal reads the same value before and after: 13/13. the boot keys that Rupal writes in PHP format (`rules::PHP_FORMAT_STATE_KEYS`: `install_time`, `install_task`, `system.cron_key`, `asset.css_js_query_string`, `system.profile.files`, `system.maintenance_mode`, `node.node_access_needs_rebuild`; `system.cron_last`, `update.last_check`, `update.last_email_notification`) stay PHP (`rules::key_rule`) |
| `system.schema`, `post_update` | 39+1 / 39+1 | shared | keep | Rupal reads and writes PHP format |
| `config.entity.key_store.*` (18 / 16 collections) | 93 / 84 | shared | keep | PHP arrays; the installer writes PHP format |
| `entity_autocomplete` | 3 / 1 | shared | keep | PHP arrays by HMAC key; Rupal reads and writes them in PHP format |
| `entity.definitions.installed` | 34 / 34 | converted | convert definitions | PHP objects of 6 classes (`ContentEntityType`, `ConfigEntityType`, `BaseFieldDefinition`, `FieldItemDataDefinition`, `FieldStorageConfig`, `TranslatableMarkup`), read with that allowlist into typed values (`rupal_import::definitions`) and stored as their JSON; `decode()` reads both formats |
| `entity.storage_schema.sql` | 120 / 117 | converted | convert to JSON | PHP arrays; JSON where lossless |
| `entity.definitions.bundle_field_map` | 3 / 3 | shared | keep | PHP arrays; Rupal's module installer reads and writes them |
| `hook_data` | 4 / 4 | rebuilt | empty | PHP container hook data, written when PHP compiles its container (emptied with `cache_container`); Rupal has typed hooks |
| `media` (`oembed_providers`), `announcements_feed` (`key_value` and `key_value_expire`) | 0 / 0 | shared | keep | PHP format |
| `form`, `form_state` (expire) | 0 / 0 | dropped | delete PHP rows | PHP form cache (objects), at most 6 hours |
| `tempstore.shared.views` (expire) | 0 / 1 | shared | keep | Views UI's `ViewUI` items: Rupal reads and writes them in PHP format (`rupal_module_views_ui` registers its `PhpFormatReader`) |
| other `tempstore.*` (expire) | 0 / 4 | converted | convert temp store | `stdClass` items: array data becomes Rupal's `{"owner","data","updated"}` item; items with objects (`FieldStorageConfig` of `tempstore.private.field_ui`, `ViewUI` of `tempstore.shared.views`) are PHP edit sessions Rupal cannot resume: deleted and listed (Rupal's temp stores answer an error for a value they cannot decode). `expire` is kept: an item expires when it would have on PHP (one week after `updated`); items of anonymous owners are unreachable once the PHP sessions are gone and just expire |
| `update`, `update_available_releases` (expire), `update_fetch_task`, queue `update_fetch_tasks` | 0 / 3+1 | shared | keep | PHP format on both sides (after round 6); `state` `system.cron_last`, `update.last_check`, `update.last_email_notification` are kept by key |
| `queue` items | 0 / 0 | converted | convert to JSON | `queue.data` is Rust format: converted where lossless (`item_id`, `expire`, `created` kept); items with objects stay PHP and are listed |

## Proof on the reference site (2026-12-02, MySQL 8.0)

`crates/rupal-import/tests/fixtures/import_check.sh` (scratch databases `imp_orig`, `imp_copy`,
`imp_boot`, site `sites/imp-boot`):

| Step | Result |
|---|---|
| `copy`, `import` | dry-run: 0 errors, 2 warnings (24 enabled modules without a crate; the DDEV `settings.ddev.php` include), 4 notes. Import: 16 tables emptied (1305 rows), 204 PHP sessions deleted (2 Rupal sessions kept), 13/13 `state` values converted |
| `data` (no data loss) | 47/47 kept tables `CHECKSUM TABLE`-equal to the pristine copy; 297/297 `key_value` rows outside `state` byte-equal; `state`: same 13 names, each value lossless (checked by the importer) |
| Parity: `rupal serve` on `imp_copy` vs PHP on `db` | `scripts/parity-html.sh` (`RUPAL_DB=imp_copy`): 16 anonymous pages, no differences, cache headers and asset tags/bodies equal. `scripts/parity-html-admin.sh`: 11 admin pages, 0 differing lines; the admin logs in on Rupal with the imported PHP password hash |
| PHP on the imported database | as imported: `drush status` boots, but every page answers 500 (`state` is JSON: `system.profile.files` reads as FALSE, "The profile standard does not exist"). With `--keep-php-format`: `drush cr` and `/`, `/node/1`, `/user/login` answer like the original (403, 200, 200) |

The scripts' `RUPAL_DB` variable makes them delete Rupal's cache rows in the copy instead of the
PHP site's database. Rupal and PHP then use separate databases, so other agents' changes to `db`
between the copy and the capture show up as differences (one run saw a user created meanwhile):
copy, import and capture in one go.

## Round 2 (2026-12-02): definitions, temp store, files, PostgreSQL, SQLite, demo_umami

Script: `crates/rupal-import/tests/fixtures/import_sites.sh` (`install`, `copy`, `import`, `data`,
`parity`, `drop` for the kinds `std`, `pg`, `sqlite`, `umami`; `OUT=<dir>` for the reports).

Scratch sites (never the shared `db`): `imp2-std` (standard, MySQL), `imp2-pg` (standard, the
`rupal-ref-postgres` project, PostgreSQL 18), `imp2-sqlite` (standard, SQLite), `imp2-umami`
(`demo_umami`, MySQL). `crates/rupal-import/tests/fixtures/import_setup.php` gives the standard
sites content (article type with body, tags, image; 3 nodes, a term, a user, a public image, a
private file) and 4 temp store items. Each database was copied (`mysqldump`, `pg_dump`, SQLite
online backup) to `<name>_orig` and `<name>_copy`; the import ran on the copy.

| Site | Definitions read / compared / differences | Temp store | Files (`--copy-files`) | No data loss |
|---|---|---|---|---|
| `imp2-std` (MySQL) | 34/34 rows, 117 schema rows / 27 types, 110 storages, 117 schema rows / 2 | 2 converted, 2 deleted | 6 files, 6 checksums equal, 3/3 URIs (2 public, 1 private) | 36/36 kept tables `CHECKSUM TABLE`-equal; 130/130 `key_value` rows byte-equal |
| `imp2-pg` (PostgreSQL) | 34/34, 120 / 27, 113, 120 / 2 | 2 converted, 2 deleted | 6 files, 2/2 URIs | 44/44 kept tables row-digest equal (`md5(string_agg(row::text))`); 139 `key_value` rows equal |
| `imp2-sqlite` | 34/34, 120 / 27, 113, 120 / 2 | 2 converted, 2 deleted | 6 files, 2/2 URIs | 44/44 kept tables row-digest equal; 139 `key_value` rows byte-equal |
| `imp2-umami` (MySQL) | 43/43, 183 / 32, 127, 134 / 8 (+22 not in Rupal) | none | 28 files (1.8 MB), 42/42 URIs | 92/92 kept tables (5343 rows) `CHECKSUM TABLE`-equal; 349/349 `key_value` rows byte-equal |

- The 2 differences of every standard site: `taxonomy_term_field_data.indexes = []` in the stored
  field schema of `description` and `vid`; rupal-entity drops the empty key (same DDL).
- Umami: `ContentTranslationSynchronizedFields` on 4 entity types (content_translation not
  ported); `field_media_image` of node and block_content (Rupal has no `media` entity type, so it
  computes a `varchar_ascii` target ID where the site has `int`); 22 items not in Rupal (`media`,
  `content_moderation_state`, `content_translation_*` base fields, ...).
- Parity of the imported copies (`import_sites.sh parity`, `rupal serve` on the copy with the
  copied files as docroot vs PHP on the scratch site, anonymous, first and second request):
  `imp2-pg` and `imp2-sqlite`: 7 of 9 pages equal (`/node/1`, `/node/2` with the image field,
  `/node/3` unpublished 403, `/taxonomy/term/1`, `/user/login`, `/user/password`, a 404; HTML and
  cache headers). Differ: `/` (the standard front page `/admin/welcome` is a themed 403 on PHP,
  Rupal answers a plain 403) and `/system/files/imp/secret.txt` (PHP 403 for anonymous, Rupal 404:
  private file downloads are not served). `imp2-umami`: 0 of 8 equal. `rupal serve` first refused
  the site (S-02: `demo_umami_content` is a module of the demo_umami profile, not of
  `core/modules`); with profile modules accepted as core code it serves, but `/` is a 403, the 5
  recipe/article aliases are 404 (the multilingual path alias/language negotiation of umami is
  not served), `/node/1` is 501 (`_entity_access`) and `/user/login` 501 (controller). The import
  itself lost no data (rows above).
- PostgreSQL sessions step: `DELETE ... WHERE [session] NOT LIKE '{%'` on the `bytea`
  column works through the inlined parameters: 2 PHP sessions deleted, a Rupal
  JSON session kept. Do not cast the column to text: PostgreSQL's `bytea::text` is the escaped
  form.

## Round 3 (2026-12-03): front page, private files, demo_umami

- The Rupal docroot needs the PHP root's files of the same Drupal version (`index.php` at
  least): without it `/` is a directory without an index file and the web server rules answer
  nginx's plain 403. `import_sites.sh import` links every top-level entry of
  the PHP root except `sites`; its readiness probe asks for a static file.
- `--copy-files` keeps modification times (`Last-Modified` of file responses).
- `crates/rupal-import/tests/fixtures/import_setup_private.php` attaches private files to a
  published and an unpublished node; `tests/fixtures/scenarios-std/` holds the 15 anonymous
  requests of a standard scratch site. Result on `imp2-sqlite`: 15/15 equal (HTML and cache
  headers), private downloads byte-equal.
- demo_umami: the theme `umami` is found (`core/profiles/demo_umami/themes/umami`), but 0/8
  pages are equal: media rendering (every page prints the footer promo's media image), SDC
  components in Twig and the `UmamiHooks` port are missing.

## Round 4 (2026-12-03): the non-theme blockers of demo_umami

- `import_sites.sh` takes `IMP_PREFIX=<name>` (site `<name>-<kind>`, databases
  `<name>_<kind>{,_orig,_copy}`) so that agents do not share `imp2-umami`; its `parity` step runs
  the binary itself in the background and checks it.
  `crates/rupal-import/tests/fixtures/scenarios-umami/` has the 8 pages, `/node/1` and a
  Spanish alias.
- Ported for umami: path aliases (inbound, outbound, destination, `RequestPath`),
  content_moderation's view access, `entity_bundle:*` conditions, menu block derivatives, lazy
  failure of unported local task derivers, views `text` area and `grid_responsive` style,
  content blocks with referenced media, `format_date`, `list_default`, `media_embed` without
  media. Every page now passes routing, access and visibility; the first blockers are the
  `responsive_image` formatter (node and view pages) and the views block display (`/user/login`),
  then the `link` formatter, node page tabs (content_translation/content_moderation derivers)
  and the umami theme.

## Round 5 (2026-12-03): demo_umami pages answer 200

- Ported: views block displays (`views_block:*`, deferred block builds, attachments, term rows,
  `entity_target_id`/`break_phrase`, `taxonomy_tid` default argument), the `link` formatter in
  pages (the page path validator), the umami theme hooks (`crates/rupal-page/src/umami.rs`,
  `PagePreload` for `related_recipes`), node hreflang links, `image.style_public` on the site's
  public files path (derivatives of `sites/<name>/files` were 404).
- Result (`IMP_PREFIX=umb2`, `scenarios-umami`): 10/10 answer 200; HTML and cache headers of
  the 1st and 2nd request equal on 8/10. `/es` and `/es/recipes/pastel-victoria` differ only
  where content entities render in the default translation (Phase 8.3: entity storage loads the
  default translation). Playwright screenshots: equal page heights on the 8 pages; pixel
  differences only inside image derivatives (AVIF encoder).
- Screenshot recipe: run Chromium with `--host-resolver-rules=MAP <site> 127.0.0.1:<port>` and
  load `http://<site>/...` on each side (PHP web port, `rupal serve` port); empty the copy's
  cache tables (not `cachetags`) before each run, the page cache keeps 404s.

## Round 6.2, 10.4, 10.6 on four sites

Principle: after an import the database has the formats of a site that Rupal installed
(`docs/guides/data-formats.md`): the import converts only the "Rust format" rows, keeps the
"PHP format" ones and empties what Rupal does not write (`router`, `cache_container`,
`hook_data`). Then it boots Rupal on the database and reports the rebuild.

Sites (`import_sites.sh`, `IMP_PREFIX=imp2`): `imp2-std` (standard, MySQL), `imp2-minimal`
(minimal, MySQL, `import_setup_minimal.php`: a page type, an editor, 2 pages, a temp store item,
2 queue items), `imp2-sqlite` (standard, SQLite), `imp2-umami` (demo_umami, MySQL,
multilingual en/es). The standard sites run `import_setup.php` (now with 2 queue items: array
data and an object).

### Converted rows

| Table / collection | Rule | std | minimal | sqlite | umami |
|---|---|---:|---:|---:|---:|
| `key_value` `entity.definitions.installed` | converted, convert definitions | 34 | 21 | 34 | 43 |
| `key_value` `entity.storage_schema.sql` | converted, convert to JSON | 121 | 47 | 121 | 183 |
| `key_value` `state` | converted, convert to JSON (boot keys kept) | 9 (+5 kept) | 4 (+5 kept) | 9 (+5 kept) | 10 (+5 kept) |
| `key_value_expire` `tempstore.private.*`, `tempstore.shared.*` (not `views`) | converted, convert temp store | 2 (+1 deleted: Field UI `FieldStorageConfig`) | 1 | 2 (+1 deleted) | 0 |
| `key_value_expire` `tempstore.shared.views` | shared, keep | 1 kept PHP, read by Rupal | - | 1 kept | - |
| `queue` | converted, convert to JSON | 1 (+1 object kept PHP) | 1 (+1 kept) | 1 (+1 kept) | 0 |
| every other `key_value*` collection | shared/unread/unknown, keep | 138 rows byte-equal | 64 | 138 | 348 |

Every conversion is lossless and changes no value that Rupal reads (checked per row by the
importer); a second run converts nothing.

### Emptied and rebuilt

| What | Action | std | minimal | sqlite | umami |
|---|---|---:|---:|---:|---:|
| 14 `cache_*` bins incl. `cache_container`, `cachetags`, `router`, `semaphore` (17 tables) | emptied | 707 rows | 340 | 434 | 623 |
| `key_value` `hook_data` | emptied | 4 | 4 | 4 | 4 |
| `sessions` (PHP rows), `form`/`form_state` | deleted | 0 | - | 0 | 0 |
| Route table (Rupal: in memory, from YAML + `RoutesAlter`) | rebuilt at boot | 328 routes | 142 | 328 | 430 |
| Theme registries, page assembly (default + admin theme) | rebuilt at boot | ok | ok | ok | ok |
| Local tasks and actions | rebuilt at boot | ok | ok | ok | ok |
| `menu_tree`: `MenuLinkManager::rebuild()` in a rolled-back transaction | checked, rows kept | 0 changes | 0 | 0 | 2 rows would be removed |
| Render, page and dynamic page caches | rebuilt on demand by the first requests | | | | |

On umami the check names `views_view:views.featured_articles.page_1` and
`views_view:views.recipes.page_1`: the `ViewsMenuLink` deriver is not ported, so a Rupal menu
rebuild (a `rupal pm:install`) would delete the two main menu links. The import keeps
PHP's rows, so the imported site shows them.

### Not converted

The Markdown report has a section "Not converted" (`Report::not_converted()`): std 30 lines,
minimal 20, umami 36. Each line is a table or collection with its rule and count: the
`config.entity.key_store.*`, `system.schema`, `post_update`, `bundle_field_map` and
`entity_autocomplete` rows kept in PHP format by rule (all read by Rupal), the 5 `state` boot
keys kept by key, `tempstore.shared.views`, the queue item with a `stdClass` (not convertible),
the deleted Field UI edit session and `hook_data`, the collections outside the rules
(`update`, `update_available_releases`, umami's `locale.project` and
`locale.translation_status`: kept, readable), the installed definitions that differ from Rupal's
(std 2, minimal 1, umami 7 + 24 not in Rupal) and the modules without a crate.

### No data loss (`import_sites.sh data`)

| Site | Kept tables equal | `key_value` outside the converted collections | `state` boot keys | Queue |
|---|---|---|---|---|
| std | 44/44 (325 rows, `CHECKSUM TABLE`) | 138/138 byte-equal | 5/5 byte-equal | same 2 items (name, id, expire, created); 1 JSON after |
| minimal | 16/16 (157 rows) | 64/64 | 5/5 | same 2 items; 1 JSON |
| sqlite | 44/44 (313 rows, row digests) | 138/138 | 5/5 | same 2 items; 1 JSON |
| umami | 92/92 (5043 rows) | 348/348 | 5/5 | no items |

### Parity: PHP on the original vs `rupal serve` on the imported copy

| Site, scenarios | Equal (HTML + cache headers, 1st and 2nd request) | Differences |
|---|---|---|
| std, `scenarios-std` (anonymous) | 15/15 | - |
| std, `scenarios-std-admin` (admin, new: node edit forms, content, types, fields, people, views list, Views UI edit of `content` resuming the imported PHP edit session) | 9/9 | - |
| sqlite, `scenarios-std` | 15/15 | - |
| sqlite, `scenarios-std-admin` | 9/9 | - |
| minimal, `scenarios-minimal` (anonymous, new) | 4/8 full; HTML 7/8 | `/node/1`: stark prints the node title as `<h1><span>title</span></h1>` (core's `field--node--title.html.twig`), Rupal without the `<span>`. Headers of `/user/login`, `/user/register`, `/user/2`: PHP `x-drupal-dynamic-cache: HIT` (the entry of `/` and of the first 403 sub-request is reused), Rupal `MISS`: Rupal adds `url.path` to every dynamic page cache entry on purpose (`rupal-http` `dynamic_store`), so a second path of the same route misses. Neither is import-related |
| umami, `scenarios-umami` (anonymous) | 10/10 | - |
| umami, `scenarios-umami-admin` | 2/10 (`/admin/structure`, `/admin/config`) | not import-related: `/node/1/edit` answers 501 (below); multilingual admin links: `?destination=` without the `/en` prefix, Workflows "Add a new state/transition" links without it; config_translation's "Translate" operations on config entity lists and the `translate *` permissions of content_translation not listed; the media type row of the editorial workflow form; contextual link groups of menu and views blocks on front-end pages |

Masked: nothing beyond the harness normalization (`parity/README.md`). Fixed for these runs:
stark had no blocks (default regions), `/admin/people` printed "Never",
demo_umami's navigation warning (`DemoUmamiHooks::navigationContentTop()`), raw readers of
converted rows (comment statistics, locale, content translation fields).

`/node/1/edit` on umami: the recipe form display uses the widgets `number`
(`field_cooking_time`, `field_number_of_servings`, `field_preparation_time`), `options_select`
(`field_difficulty`) and `options_buttons` (`field_recipe_category`, an entity reference shown
as checkboxes). None has a Rupal behavior (`rupal_field::widget::REGISTERED`), so
`ContentEntityForm::form()` answers 501 (`X-Rupal-Not-Implemented: entity.node.edit_form (page:
widget number of field_cooking_time)`, security review R15). Not the importer; not ported here
(three widgets with build, value extraction and validation, the options of an entity reference
selection).

After these runs the merge (cron and update module data in PHP format) added three
`state` keys (`system.cron_last`, `update.last_check`, `update.last_email_notification`) and
the update collections to the kept rows. Repeated after the merge on std and umami: `state` 7
and 8 converted, 7 kept by key on each (byte-equal); kept tables 44/44 (335 rows) and 92/92
(5047 rows); parity std 15/15 and 9/9, umami 10/10, umami admin unchanged (2/10); minimal and
sqlite were not repeated.

### PHP on the imported database (`import_sites.sh phpboot`)

| Import | Before `drush cr` | `drush cr` | After |
|---|---|---|---|
| default (one-way), std | every path 404 (router emptied) | fails: `array_flip(): ... false given` in `MatcherDumper.php:89` (`state` `routing.menu_masks.router` is JSON) | - |
| `--keep-php-format`, std | 6/6 paths: the original's status | ok | 6/6 |
| `--keep-php-format`, minimal | 5/5 | ok | 5/5 |
| `--keep-php-format`, umami | 5/5 | ok | 5/5 |

watchdog errors on the boot copies: only the ones copied from the original (update fetch
without network). PostgreSQL (`pg`) was not run in this round: `rupal-ref-postgres` was not
started.

## Rules for changes

- A new table or collection that Rupal reads or writes gets a rule in `rules.rs` (and a row in
  the tables above). The default for unknown data is "keep and report", never "delete".
- Rupal's own format decides the rule: "PHP format" rows of
  `docs/guides/data-formats.md` are kept, "Rust format" rows are converted. A module that reads
  a collection in PHP format with objects registers a `rupal_keyvalue::PhpFormatReader`.
- A conversion must be lossless: `values::lossless_json()` checks the PHP round trip and that
  `rupal_keyvalue::decode_stored()` reads the same value. A value that fails stays as it is and
  is listed.
- Steps are idempotent; `apply()` refuses when the report has errors.

## Round 5: the admin side of demo_umami

Scratch import with `IMP_PREFIX=um` (`install umami`, `copy umami`, `import umami`). Admin pages:

    IMP_PREFIX=um OUT=<dir> crates/rupal-import/tests/fixtures/import_sites.sh parity umami \
      parity/scenarios-html-umami-admin <free port>

A fresh umami site has no `system.private_key` until a page needs one, so PHP and Rupal each
generate their own and every contextual and CSRF token differs: before the page check, write the
PHP site's key (`key_value` `state`, PHP-serialized) into the copy as a JSON string.

15 pages as admin: the recipe page (`/node/1`, `/en/recipes/...`), the recipe edit and add forms
(en, es), workflows, structure, config, content (en, es), people, content types, menus. The
import report's rebuild check shows 0 added, 0 updated, 0 removed `menu_tree` rows (the
`views_view` deriver).

Recipe journey (DB rows of PHP on `um_umami` and Rupal on `um_umami_copy`, both from one copy;
run `copy` and `import` again before a second run, the journey does not restore the recipe):

    JOURNEY_HOST=um-umami python3 -I parity/journeys/umami/recipe.py http://127.0.0.1:<ddev web port> <dir>/php um_umami
    JOURNEY_HOST=um-umami python3 -I parity/journeys/umami/recipe.py http://127.0.0.1:<rupal port> <dir>/rupal um_umami_copy
    python3 -I parity/journeys/umami/compare.py <dir>/php <dir>/rupal

Rupal serves the copy like the `parity` step does (`--settings .../sites/um-umami/settings.php
serve --docroot <OUT>/umami-root`). The recipe create form is not part of the journey: the
required media field needs the media library's AJAX selection.

## Round 7 (2026-12-04): the imported site on Rupal's themes, without Drupal files

The default import now ends the PHP themes' role: `system.theme` names `rupal_front` and
`rupal_admin`, the PHP blocks are copied into Rupal's regions, a custom logo becomes the global
logo; the PHP themes' config stays.
The site then runs from its database, its `settings.php` and the `--copy-files` copy of its
files: `rupal serve --docroot <copy>`.

Script: `import_sites.sh standalone <kind> <port> standalone-<kind>.txt` (`IMP_PREFIX=imp3`):
the site's `settings.php` and its copied `sites/<site>/files` (no PHP code) in a folder, then
`rupal serve` and `standalone_crawl.js` (Playwright) inside `scripts/without-drupal.sh` (no
`tmp/drupal`, the reference docroots hidden, loopback only; MySQL through `db_bridge.py`). Each page: status as expected, no `<!-- rupal: no template for ... -->`, no request
below `/core/`, and axe-core WCAG 2.x A/AA on the pages marked `axe`. Run order: `copy`,
`import`, `data`, `standalone` (the crawl logs in and runs cron).

Sites: `imp3-std` (standard + `import_setup.php`, `import_setup_private.php` and the new
`import_setup_front.php`: comment type and field, a comment, main and footer menu links, a
content block placed in `default_admin`'s `highlighted`, a custom logo, the front page view
enabled), `imp3-minimal` (minimal + `import_setup_minimal.php`), `imp3-umami` (demo_umami,
en/es).

### The theme step

| Site | PHP default / admin | Rupal blocks: own, mapped, covered, skipped | Mapped PHP blocks (Rupal region) |
|---|---|---|---|
| std | `default_admin` / `default_admin` | 24, 3, 17, 0 | the content block (`rupal_front` and `rupal_admin` `highlighted`), the login block (`rupal_admin` `content`, request path condition kept); logo `public://imp-logo.svg` → `system.theme.global` |
| minimal | `stark` / (none) | 21, 3, 11, 3 (help: module off; `content` menu: no navigation) | the Administration and Tools menus (`rupal_front` `sidebar`), Tools in `rupal_admin` `content` |
| umami | `umami` / `default_admin` | 24, 8, 18, 0 | banners and the promoted items view (`content_above`), the language switcher (`secondary_menu`), the footer promo and the disclaimer (`footer`), the articles aside view (`sidebar`), the recipe collections view (`content` +100) |

No PHP region was without an equivalent. The rebuild check booted every imported site without
a docroot (default and admin theme ok).

### No data loss (`import_sites.sh data`, before serving)

| Site | Kept tables | `config` rows | `key_value` outside the converted collections | `state` boot keys | Queue |
|---|---|---|---|---|---|
| std | 48/48 (205 rows) | 141/141 byte-equal; replaced: `core.extension` (41/41 entries kept), `system.theme`, `system.theme.global` (originals in `state` `rupal_import.php_themes`); added 27 `block.block.rupal_*` | 153/153 | 7/7 | same 2 items |
| minimal | 15/15 (76 rows) | 69/69; replaced: `core.extension` (15/15), `system.theme`; added 24 | 64/64 | 5/5 | same 2 items |
| umami | 90/90 (4402 rows) | 326/326 (with the `language.es` collection); replaced: `core.extension` (51/51), `system.theme`; added 32 | 345/345 | 5/5 | no items |

`--keep-php-format` skips the step: PHP on such a copy of std (`KEEP_PHP_FORMAT=1
import_sites.sh phpboot std / /node/1 /user/login /admin`) answered 4/4 paths like the
original, before and after `drush cr`.

### Rupal's themes without Drupal files (`import_sites.sh standalone`)

| Site | Pages (anonymous + admin) | Status as expected | axe A/AA (pages) | Requests below `/core/` | Missing templates | Failed subrequests |
|---|---|---:|---|---:|---:|---:|
| std | 32 (13 + 19) | 32/32 | 0 violations (8) | 0 | 0 | 0 |
| minimal | 13 (6 + 7) | 13/13 | 0 violations (5) | 0 | 0 | 0 |
| umami | 26 (13 + 13, `/en` and `/es`) | 26/26 | 0 violations (8) | 0 | 0 | 0 |

Front pages, articles with the image and the imported comment, recipes, term pages, the
language switcher, `/rss.xml`, the logo and the public and private files (served from the
copied files), login, 403/404; admin pages: dashboard, content (en/es), structure, block
layout, content types and fields, taxonomy, menus, people, config, workflows, media types,
dblog, the welcome page, node, comment and user edit forms. Each page is in the theme it
belongs to (`rupal_front` for the front end, `rupal_admin` for admin routes).

Found and fixed on the way (all on Rupal's themes, not only imported sites): templates for
`big_pipe_interface_preview` (the comment edit page), `media` (umami's footer promo),
`views_view_grid_responsive` (umami's recipe collections) and `media_library_item` (the
recipe edit form) in `rupal_base`; the branding template prints the site logo; the active link
of the dark `rupal_front` footer had a contrast of 1:1 (axe `color-contrast`).

Not import-related, seen and not fixed: a 404 below an admin path that names a missing config
entity (`/admin/structure/taxonomy/manage/tags/overview` on a site without the `tags`
vocabulary) answers 501 on Rupal (`system_breadcrumb_block on route system.404: breadcrumb not
built`), PHP 404; the rebuild check of std names `menu_link_content:<uuid>` of the "Articles"
link (`internal:/node`, stored by PHP with `discovered = 1`): a Rupal menu rebuild would remove
it (like the `views_view` links), the import keeps the row. In an earlier umami run
under load the AVIF derivative of `umami-bundle.png` answered 503 to concurrent requests (the
derivative lock; PHP answers the same while a derivative is generated).

Not run this round: the PostgreSQL and SQLite kinds (the `standalone` mode supports SQLite;
MySQL only through the socket bridge), PHP's own pages for comparison (no HTML parity),
screenshots.
