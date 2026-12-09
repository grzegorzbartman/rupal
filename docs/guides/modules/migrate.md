# migrate (Phase 9.4)

Crate `modules/migrate` (`rupal-module-migrate`). PHP: `core/modules/migrate/src/`
(`MigrateExecutable`, `Plugin/MigrationPluginManager`, `Plugin/Migration`,
`Plugin/migrate/{source,process,destination,id_map}`, `Row`, `MigrateMessage`) and drush 13's
`Drush\Commands\core\MigrateRunnerCommands` with `Drush\Drupal\Migrate\MigrateExecutable`.

## What 12.0.0-rc1 ships

- `migrate` (stable). `migrate_drupal` and `migrate_drupal_ui` are obsolete stubs (an info file
  and a post update file each): not ported.
- No core module ships `migrations/*.yml`. Migrations come from contrib or custom modules.
- Counts in `core/modules/migrate/src/Plugin/migrate`: 8 source files (4 plugin IDs), 31
  process files (29 IDs), 14 destination files (10 IDs, 2 of them derivers), 2 id maps. Other
  core modules: 13 destination classes, 2 process classes.

## Parts

| Rupal | PHP |
|---|---|
| `definition::discover()` | `MigrationPluginManager`: YAML discovery of `<module>/migrations/*.yml` of the installed modules, `NoSourcePluginDecorator`, `hook_migration_plugins_alter()`, `createInstances()` (`requirements`, `expandPluginIds()`), `buildDependencyMigration()` (strnatcmp, required then optional) |
| `hooks` | `hook_migration_plugins_alter()` (`MigrationPluginsAlter`), `hook_migrate_prepare_row()` and `hook_migrate_MIGRATION_ID_prepare_row()` (`MigratePrepareRow`, the ID is `args.migration_id`) |
| `executable::Executable` | `MigrateExecutable`: `import()` (status, requirements, `processRow()`, `processPipeline()` with `multiple`/`handle_multiples`, skip rows, the destination save, map rows, messages, `MigrateException` levels and statuses), `rollback()` (map rows in reverse, the destination's rollback action, `preRollback` high water reset), stubs (`createStub()` of `migration_lookup`), interruptions |
| `id_map::SqlIdMap` | `id_map` `sql`: `migrate_map_<id>` and `migrate_message_<id>` with PHP's DDL (`sourceidN`/`destidN` from the source and destination IDs, `source_ids_hash` sha256, the 63-byte table name cut), `saveIdMapping()`, `lookupDestinationIds()`, `getRowBySource()`, `prepareUpdate()`, `setUpdate()`, `deleteDestination()`, the counts |
| `source::Source` | `SourcePluginBase` (`next()`: row = data + configuration, map lookup, messages delete, `prepareRow()`, high water, track changes hash), `embedded_data`, `empty`, `config_entity`, `content_entity:<type>` (`bundle`, `include_translations` off, `include_revisions` off), `SqlBase` (map join on the site connection, high water condition and order, `batch_size`, `ignore_map`, count) |
| `source::SqlSource` | the abstract part of a `SqlBase` plugin (`query()`, `fields()` ids, `prepareRow()`); register with `inventory::submit! { SqlSourceRegistration(&MySource) }` |
| `process` | the 24 ported process plugins (list below) |
| `destination::Destination` | `entity:<type>` (`EntityContentBase`, `EntityFile`, `EntityUser`, `EntityTaxonomyVocabulary`, `EntityConfigBase` for `taxonomy_vocabulary` and `user_role`), `entity_revision:<type>`, `config`, `null` |
| `structure` | `entity:node_type` (`EntityNodeType`), `entity:field_storage_config` (`EntityFieldStorageConfig`), `entity:field_config` (`EntityFieldInstance`): the IDs (`entity_type`, `field_name`, `bundle`; `generateId()` joins them with `.`), `NodeType`'s class defaults and `getEntity()` (`''` → `NULL`), `FieldStorageConfig::__construct()`/`postCreate()`/`preSave()` (supported settings plus defaults, `module`, name length, reserved base field names, the dedicated tables of `onFieldStorageDefinitionCreate()`, `preSaveUpdated()` with `onFieldStorageDefinitionUpdate()`), `calculateDependencies()`, `FieldConfig::__construct()`/`postCreate()` (the storage check) with the save of `rupal_recipe::entity::save()` (defaults, settings, dependencies, the bundle field map, the key store), the rollback: `FieldConfig::postDelete()` (the storage without fields is deleted with its tables), `FieldStorageConfig::postDelete()` |
| `drush` | `migrate:import` (`--all`, `--tag`, `--limit`, `--update`, `--force`, `--execute-dependencies`, `--idlist`, `--continue-on-failure`), `migrate:rollback` (`--all`, `--tag`, `--idlist`), `migrate:status` (`--tag`, `--format=json|table`), `migrate:messages` (`--idlist`, `--format`), `migrate:reset-status`, `migrate:stop` |
| `updates` | `hook_update_last_removed()` (10100) and the removed post update of `migrate.post_update.php` |
| `crates/rupal-cli/src/migrate.rs` | `rupal migrate:import|rollback|status|messages|reset-status|stop` (aliases `mim`, `mr`, `ms`, `mmsg`, `mrs`, `mst`) |

Process plugins ported: `array_build`, `callback`, `concat`, `default_value`, `entity_exists`,
`explode`, `extract`, `file_copy`, `flatten`, `format_date`, `get`, `link_options`, `log`,
`machine_name`, `make_unique_entity_field`, `migration_lookup`, `null_coalesce`,
`skip_on_empty`, `skip_row_if_not_set`, `static_map`, `sub_process`, `substr`, `urlencode`,
`user_langcode`.

`callback` takes the PHP functions of `php::call_function()` only: `strtoupper`,
`strtolower`, `mb_strtoupper`, `mb_strtolower`, `ucfirst`, `lcfirst`, `ucwords`, `trim`,
`ltrim`, `rtrim`, `intval`, `floatval`, `doubleval`, `boolval`, `strval`, `strlen`,
`mb_strlen`, `strrev`, `str_repeat`, `json_encode`, `strip_tags`, `urlencode`,
`rawurlencode`, `urldecode`, `abs`, `count`, `array_filter`, `array_values`, `array_keys`,
`array_unique`, `implode`, `nl2br`, `html_entity_decode`, `htmlspecialchars`, `is_numeric`,
`base64_encode`. Other callables (class methods, closures, other functions) answer NotPorted.

## Storage

Same tables and rows as PHP (`docs/guides/data-formats.md`): `migrate_map_*`,
`migrate_message_*`; `key_value` `migrate_status`, `migrate:high_water`,
`migrate_last_imported` (drush, milliseconds as a PHP float), `migrate_interruption_result` in
PHP format. Entity and config rows go through rupal-entity (`syncing`) and rupal-recipe's
config entity save.

## PHP behaviors kept

- `SqlBase` increments the `destid` counter by 2 when it builds the map join fields: the joined
  columns are `destid1`, `destid3`, ... for a destination with more than one ID.
- `preRollback` resets the high water of every migration that is rolled back, not only of
  those with a high water property.
- The rollback order of `--tag` and `--all` is `createInstances()` in dependency order per
  tag, reversed; only `migrate:status` sorts by ID.
- A `null` destination returns `NULL` from `import()`, so each row is saved as failed with
  "New object was not saved, no error provided".
- `entity_revision` has no `rollback()` of its own: `Entity::rollback()` loads the first
  destination ID (the revision ID) as an entity ID and deletes that entity.
- `entity:field_storage_config` and `entity:field_config` have several destination IDs:
  `Entity::getEntity()` loads `reset($old_destination_id_values)` (the entity type, `node`) on
  `--update`, finds nothing, creates the entity again and the row fails with "'field_storage_config'
  entity with ID 'node.field_x' already exists."; the map row keeps its destination IDs (the
  merge of `saveIdMapping()` without them). A node type (one ID) updates.
- The message of a failed row that PHP saves from an `\Exception` ends with
  ` (<file>.php:<line>)` (`handleException()`); Rupal's has no PHP file (the parity masks it).
- `migrate:messages` names the source ID columns `src_<name>` and the destination ID columns
  `dest_<name>` and joins several values with ` : `.

## Not ported (each answers "... is not ported to Rupal.")

- Process plugins: `download` (HTTP), `link_uri` (router), `menu_link_parent` (menu link
  manager), `route` (router), `timezone` (PHP's abbreviation table). `make_unique_entity_field`
  with `migrated: true`. `file_copy` of a remote file.
- Destinations: `entity:block`, `entity:comment`, `entity:comment_type`, `entity:image_style`,
  `entity:date_format`, `entity:base_field_override`, `entity:entity_view_mode`,
  `component_entity_display`, `component_entity_form_display`, `default_langcode`, `user_data`;
  the contrib IDs `entity_complete`, `url_alias`, `d7_field_option_translation`; config entity
  types other than `taxonomy_vocabulary`, `user_role`, `node_type`, `field_storage_config` and
  `field_config`.
- Of the structure destinations: the rollback of a field or field storage with data (PHP's
  deleted fields repository and purge), an update of a `list_*` storage
  (`hook_field_storage_config_update_forbid()`), an index change of a storage with data. The
  `key_value` rows of a new storage that PHP keeps as objects or schema data
  (`entity.definitions.installed` `<type>.field_storage_definitions`,
  `entity.storage_schema.sql` `<type>.field_schema_data.<field>`) are not written.
- Destination options: `translations`, `validate`, `md5_passwords` (user).
- Stubs of `user` and `file` (they need `generateSampleValue()` of required fields), stubs of
  bundled entity types without `default_bundle`, a required base field with a default value
  callback of a module that Rupal does not have.
- Deleting a config entity on rollback when other config depends on it.
- The `null` id map. A source database other than the site's (`key` other than `default` or a
  `migrate` key that `settings.php` defines, `database_state_key`, `database`).
- `migrate:import --sync`.
- The migration messages UI: `migrate.messages` and `migrate.messages.detail`
  (`/admin/reports/migration-messages[/{migration_id}]`) answer 501 with
  `X-Rupal-Not-Implemented` (checked on the scratch site as admin).
- `hook_migrate_prepare_row()` runs after drush's `--idlist`/`--limit` check; PHP orders it with
  drush's own hook by the module handler. The two only differ when a module hook skips a row
  under `--limit`.

## Proofs

- `modules/migrate/tests/fixtures/migrate_parity.sh golden|<rupal binary>|cleanup`: scratch
  sites `mig-php`/`mig-rust` (databases `mig_php`/`mig_rust`, never `db`), `standard` profile,
  the test module `reference/modules/rupal_migrate_test` (9 migrations, the `rmt_sql` source,
  the hooks; Rust port `modules/rupal_migrate_test`), the fixed clock. 18 steps: 12 database
  deltas (253/253 rows equal), 18/18 console outputs equal, files equal. Masked: `uuid`
  columns, `last_imported` of the map tables and of `migrate_last_imported`, drush's timings
  and progress bars, `last_imported` in `migrate:status` output.
- The structure steps of the same script (migrations `rmt_node_types`,
  `rmt_field_storages`, `rmt_field_instances`, tag `rmt_structure`): import, messages, the node
  type's name edited in the config, `--update` of the node types, status, rollback, a second
  import, `--update` of the storages (PHP's "already exists" failure), messages. Numbers `cargo test -p rupal-module-migrate --test structure` runs the same
  migrations on SQLite.
- `modules/migrate/tests/fixtures/pm_migrate.sh golden|<rupal binary>|cleanup`:
  `pm:install migrate` on a `minimal` scratch site (`pm_mig_php`/`pm_mig_rust`), config 1/1,
  key_value 2/2, menu_tree 1/1.
