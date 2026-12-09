# Data format rules as built

This guide gives the data format rules that the code follows. The column "First plan" is the
rule the port started with; "As built" is what the code does now.

Terms:

- **Same**: the same schema and the same values as PHP Drupal 12.0.0-rc1.
- **PHP format**: PHP `serialize()` bytes. PHP can read the row.
- **Rust format**: JSON. PHP cannot read the row. Rupal marks cache rows with `serialized = 2`.
- **Not written**: Rupal does not write the row. PHP rows stay as they are.

## Tables and values

| Table or data | First plan | As built | Record |
|---|---|---|---|
| Content entity tables (`node`, `node_field_data`, `<entity>__<field>`, revision tables) | Same | Same. `rupal_entity::save` writes them. `rupal_field::crud` makes the dedicated tables. | |
| Serialized field columns with arrays only (`link` options, `map` fields) | PHP format | PHP format | |
| `layout_section` field (`Section` objects) | PHP format, class allowlist | PHP format, class allowlist, byte-equal to PHP ("Save layout", revert). | |
| `config` | PHP format | PHP format. Config entities keep the key order of the PHP rows. | |
| Default config of extensions (`default_config/<extension>.yml` in the crates) | (files of the docroot) | Config data in the YAML format of `config:export` (keys `install`, `optional`), Rupal's own source. The installer adds `_core.default_config_hash` = `Crypt::hashBase64(serialize($data))` as PHP does; equal to PHP's while the data is equal. | |
| `cache_config` | Rust format (all `cache_*`) | **PHP format** (`serialized = 1`, `expire = -1`, no tags): the bytes of the `config` row. PHP and Rupal read the rows of each other. | |
| `cache_render` | Rust format | Rust format with PHP's cache IDs after the prefix `rupal:` (`rupal_cache::PrefixedBackend`). Tags, checksums and expiry are PHP's. | |
| `cache_dynamic_page_cache` | Rust format | Rust format with the prefix `rupal:`. PHP values inside a row are PHP `serialize()` strings with a class allowlist. | |
| `cache_page` | Rust format | Rust format (`{status, headers, body}`). No prefix: the cache ID holds the host. | |
| `cache_entity` | Rust format | Rust format with PHP's cache IDs after the prefix `rupal:` (`rupal:values:<type>:<id>`: the stored values and the translations' langcodes; `rupal:field_definitions:<type>`: the field definition inputs). Tags: `entity_field_info` and the entity's tag (`node:27`), so PHP's save, which deletes only its own item, invalidates Rupal's. Rupal never writes PHP's cache ID (PHP fails on a row it cannot unserialize) and never reads PHP's rows. A Rupal save or delete deletes both items. | |
| `cache_data` (Views results) | Rust format | Not written. | |
| Other `cache_*` bins | Rust format | Rust format. A PHP row (`serialized = 1`) is a cache miss for Rupal. | |
| `cachetags` | Rust format | Same integer counters as PHP. An invalidation by one side invalidates the rows of the other side. | |
| `key_value`: `entity.definitions.installed` | Rust format | Not written (PHP objects). PHP falls back to the code definitions. | |
| `key_value`: `entity.storage_schema.sql`, `entity.definitions.bundle_field_map` | Rust format | Not written. The arrays are computed and compared with PHP in tests. | |
| `key_value`: `system.schema`, `post_update`, `config.entity.key_store.*` | Rust format | **PHP format** (install and `rupal updatedb`). | |
| `key_value` `state`: keys that PHP reads at boot (`install_time`, `install_task`, `system.cron_key`, `asset.css_js_query_string`, `system.profile.files`, `system.maintenance_mode`, `node.node_access_needs_rebuild`) | Rust format | **PHP format** when the installer or an update writes them, and `system.maintenance_mode` from the maintenance mode form (with the `cache_bootstrap` row `state` deleted). | |
| `key_value` `media`: `oembed_providers` | Rust format | **PHP format**: PHP serialized `Provider`/`Endpoint` objects with PHP's property order and `r:` back references, byte-equal to PHP's row except `expires` (`parity/journeys/media/oembed_journey.py`). | |
| Cron and update: `state` `system.cron_last`, `update.last_check`, `update.last_email_notification`; `key_value` `update_fetch_task`; `key_value_expire` `update`, `update_available_releases`; `queue` items of `update_fetch_tasks` | Rust format | **PHP format**, the same bytes as PHP's rows (`parity/journeys/cron`). After a `state` write the `cache_bootstrap` rows `state` and `last_write_timestamp_cache_bootstrap` are deleted. | |
| `key_value` `entity_autocomplete` (selection settings of the autocomplete elements, by HMAC key) | Not written (memory) | **PHP format**: the element's `has()`/`set()` after the form build, byte-equal to PHP's row; the autocomplete route reads PHP's and Rupal's rows (`parity/multilingual`). | |
| `key_value` `state`: `field.field.deleted`, `field.storage.deleted` (the deleted fields repository) | Rust format | Rust format: the config data of each deleted field or storage with `deleted: true`, by UUID. PHP's rows (serialized `FieldConfig`/`FieldStorageConfig` objects) are read with a two-class allowlist; the next write is JSON. | |
| `key_value`: other collections, other `state` keys | Rust format | Rust format. Reads accept PHP data of scalars and arrays. Objects are refused. | |
| `key_value_expire` (form cache, private and shared tempstore) | Rust format | Rust format, with the same read fallback. | |
| `key_value_expire` `tempstore.shared.layout_builder.*` | Rust format | **PHP format**: PHP's `stdClass` row with the section storage plugin (class allowlist); Rupal changes only the sections. PHP and Rupal read the rows of each other. | |
| `key_value_expire` and `key_value` collection `announcements_feed` (`announcements`, `last_fetch`) | Rust format | **PHP format**: the filtered feed items as PHP's `fetch()` stores them, the last fetch time. | |
| Migrate: `migrate_map_*`, `migrate_message_*`; `key_value` `migrate_status`, `migrate:high_water`, `migrate_last_imported`, `migrate_interruption_result` | (not named) | **Same** tables (PHP's DDL) and rows; the `key_value` rows in **PHP format**. drush on PHP reads what `rupal migrate:*` wrote and the other way round (`modules/migrate/tests/fixtures/migrate_parity.sh`). | |
| `config_snapshot` | PHP format | **PHP format**: a copy of the `config` rows, written by the rollback of a failed recipe run (PHP's `ConfigSnapshotSubscriber`). | |
| `queue.data` | Rust format | Rust format (`update_fetch_tasks`: PHP format, see above) | |
| `semaphore`, `flood` | Rust format | Same values as PHP (no serialized columns). | |
| `watchdog.variables` | (not named) | PHP format. The PHP dblog pages read the rows. | |
| `sessions.session` | Rust format | Rust format with PHP's bag keys (`_sf2_meta`, `_sf2_attributes`, `_symfony_flashes`). A PHP row starts a new, empty session. Session IDs have 43 characters (PHP: 32). The cookie name is PHP's. | |
| `users_field_data.pass` | PHC string | PHC string. New hashes are argon2id with PHP's defaults. Rupal verifies phpass and bcrypt hashes and rehashes them. | |
| `router` | Rust format | Not written. Rupal builds its route table in memory from YAML, generated route files and the `RoutesAlter` hook. | |
| `menu_tree` | Rust format | Same rows as PHP. Rupal writes one link at a time (`rupal_menu::links::save_link`). | |
| `batch` | Rust format | Not written. The update runner keeps its sandbox in memory. | |
| `file_managed`, `file_usage`, files (`public://`, `private://`) | Same | Same rows and the same paths. | |
| Image style derivatives | Same paths | Same paths and `itok` tokens. The bytes differ from GD: tests compare type, size and pixels. | |
| CSS/JS aggregates | (not named) | Same file names and the same bodies as PHP. Rupal serves them from memory. | |

## After an import (`rupal import:php-site`)

The importer keeps every "Same", "PHP format" and "Not written" row byte for byte, empties the
`cache_*` bins and `cachetags`, deletes the PHP rows of `sessions`, `semaphore` and the PHP form
cache, and converts `state` to JSON where the conversion is lossless (also the boot keys above,
so PHP no longer serves the site; `--keep-php-format` skips this). Rules per table and
collection: `crates/rupal-import/src/rules.rs`, [import.md](import.md).

The import also rewrites `entity.definitions.installed` (PHP objects, read with the
6-class allowlist of `rupal_import::definitions`) as the JSON of the typed definitions, converts
`entity.storage_schema.sql` to JSON where lossless, converts temp store items with array data to
Rupal's JSON items and deletes the ones with PHP objects (edit sessions). `--keep-php-format`
skips all of these.

sets the target: after an import the database has the formats of a site that
Rupal installed, row by row as in the table above. So the import converts only the "Rust format"
rows and keeps every "PHP format" row:

- `state`: converted, except the boot keys and the cron/update keys of the rows above (kept in
  PHP format by `rupal_import::rules::key_rule`).
- `key_value_expire` `tempstore.shared.views` (Views UI's `ViewUI` items, PHP format, `key_value` `media`, the `announcements_feed` collections and the update module
  data (`update_fetch_task`, `update`, `update_available_releases`, the
  `update_fetch_tasks` queue): kept.
- `queue.data` of other queues: converted where lossless (items with PHP objects stay and are
  listed).
- `router`, `cache_container` and `key_value` `hook_data` (PHP's compiled container data):
  emptied. `--keep-php-format` keeps `router` (PHP serves its pages without a rebuild).

A Rupal reader that selects `key_value` rows itself must read both formats
(`rupal_keyvalue::decode_stored_php`); a collection that a module reads in PHP
format with its own class allowlist registers a `rupal_keyvalue::PhpFormatReader` so that the
import report counts its rows as readable.

## Values that Rupal sends to the database

| Driver | Rule | Record |
|---|---|---|
| MySQL, MariaDB | Rupal quotes values into the SQL text like PDO emulated prepares (`placeholder::quote_mysql`). Rupal sets `sql_mode = 'ANSI,TRADITIONAL'` and refuses `NO_BACKSLASH_ESCAPES`. | |
| PostgreSQL, SQLite | Rupal binds values (PHP's pgsql driver emulates: a known gap). | |

## Rules

1. Write PHP format when PHP must read a shared row to boot or to work.
2. Write Rust format for data that only Rupal reads, and mark cache rows with `serialized = 2`.
3. Do not write a row that PHP reads as an object. Leave PHP's row, or delete it.
4. Before you write a new kind of row in a shared table, do the probe:
   write one row, then read it with PHP (`drush php:eval`).
5. Parity compares the rows with "Same" or "PHP format". It compares decoded values for
   Rust-format rows.
6. PHP and Rupal must not serve the same host on one database with the page cache on.
