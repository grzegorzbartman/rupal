# Config system (rupal-config)

Status: storage, overrides, export and import of data;
config schema, typed config and validation (tasks 2, 3 runtime part, 6); config entities and
the config dependency manager (task 4); config archive (task 7).

## Storages

| Rust | PHP | Format |
|---|---|---|
| `DatabaseStorage` | `Drupal\Core\Config\DatabaseStorage` | `config` table, PHP `serialize()` bytes |
| `FileStorage` | `Drupal\Core\Config\FileStorage` | `<name>.yml`, collections as subdirectories, YAML from `rupal-yaml` |
| `MemoryStorage` | `Drupal\Core\Config\MemoryStorage` | in memory (archives, tests) |

`FileStorage` and `MemoryStorage` implement `SyncStorage`, the sync side of `export()` /
`import()`.

### Cached storage (`cache_config`)

| Rust | PHP |
|---|---|
| `DatabaseStorage::new(&conn)` | `config.storage.active` (`DatabaseStorage`) |
| `DatabaseStorage::cached(&conn)` | `config.storage` (`CachedStorage` with `cache.config`) |

- Use `cached` for runtime reads (pages, access, sessions). `read_multiple()` is one
  `cache_config` query for all names; misses are read from `config` in one query and cached
  (missing objects as `b:0;`). Empty values are left out like PHP's `array_filter()`.
- Writes and deletes of **both** kinds set or delete the cache item and write
  `last_write_timestamp_cache_config` (PHP `ChainedFastBackend::markAsOutdated()`), so a cached
  reader in Rupal or in PHP (APCu) never sees old data.
- Rows are PHP format (`serialized = 1`, the bytes of the `config` row, `expire = -1`, no
  tags, checksum `0`): the exception, because PHP reads a JSON row of this bin as a
  missing config. Rupal and PHP share these rows on one database.
- Inside a transaction the cache is not read.
- `list_all_prefixes(collection, &[prefixes])`: `listAll()` for several prefixes in one query
  (PHP caches `listAll()` per request only).
- Writing the `config` table with SQL behind the storage leaves the cache stale (also in
  PHP): use the storage, or empty `cache_config` (`rupal cache:rebuild`).

## Config factory and overrides (`ConfigFactory`)

```rust
let factory = ConfigFactory::new(&storage)          // default collection of a DatabaseStorage
    .with_schema(&registry)                         // Config::save() casts with the schema
    .with_settings_overrides(SettingsOverrides::from_settings_php(&php)) // $config[...]
    .with_hook_overrides(&hooks);                   // modules' ConfigFactoryOverrides hook
let site = factory.get("system.site").await?;       // ImmutableConfig, with overrides
site.get("page.front");                             // nested key; "" = all data
site.get_original("", false); site.has_overrides("name"); site.raw_data();
let mut c = factory.get_editable("system.site").await?; // Config, raw data
c.set("name", Value::str("x"))?; c.save().await?;
```

- Order as in PHP: storage data, then module overrides, then `$config` from `settings.php`,
  each merged with `NestedArray::mergeDeepArray(.., TRUE)` (integer keys replaced by
  position, not appended).
- Module overrides: `trait ConfigFactoryOverride` (`loadOverrides($names)`, async; it gets the
  storage). Register with `ConfigFactory::add_override(priority, ..)` or the hook
  `ConfigFactoryOverrides` (`collector.add(priority, Arc::new(..))`). Higher priority wins
  (`loadOverrides()` merges each override under the earlier ones).
- `LanguageConfigOverride { langcode }` = `LanguageConfigFactoryOverride`: the
  `language.<langcode>` collection (priority -254 in core). Page requests of a multilingual
  site merge the interface language's collection into the page config objects
  (`rupal-http/src/language.rs::apply_overrides()`).
- `StaticOverride(PhpArray)`: fixed overrides (tests, simple modules).
- A config that does not exist is `is_new()` and still gets its overrides.
- Not done: the static cache of `ConfigFactory` (one object per request), config events,
  cache metadata of overrides.

## Config entities (`rupal_config::entity`)

- `ConfigEntityType`: id, provider, `config_prefix` (`getConfigPrefix()` =
  `<provider>.<prefix or id>`), entity keys (with the `EntityType` defaults and `uuid`,
  `langcode`), `config_export`, `getPropertiesToExport()` (uuid, langcode, status,
  dependencies, third_party_settings, _core first), lookup keys. `core_config_entity_types()`
  has the 27 core types (generated from PHP by `tests/fixtures/entity/gen_core_types.py`).
- `ConfigEntity`: values as a `PhpArray`; `id()`, `uuid()`, `status()`, `get/set`,
  `add_dependency()` (`DependencyTrait`), `to_array()` (export order, `status` default
  `TRUE`, empty `third_party_settings`/`_core` left out, `FilterFormat` drops `roles`).
  `_core.default_config_hash` is kept.
- `ConfigEntityStorage`: `load`, `load_multiple` (with overrides), `load_override_free`,
  `save` (`toArray()` → editable config → schema cast; new entity with an existing ID or a
  changed UUID is an error; renames when the ID changed), `delete`.
  Dependencies on save: `DependencyCalculation::Keep` (default: keep + third party
  providers) or `Base` (`ConfigEntityBase::calculateDependencies()` only); the type-specific
  calculation (plugins, bundles) is not ported.
- `ConfigDependencyManager`: `from_factory()` (all config with a `uuid`, like
  `ConfigManager::getConfigDependencyManager()`), `sort_all()`, `get_dependent_entities()`;
  graph from `rupal_component::graph`, names ordered with PHP `strnatcasecmp`.

## Config archive (`rupal_config::archive`)

```bash
rupal config:export --archive config.tar.gz   # = config module "Export" download
rupal config:import --archive config.tar.gz   # the importer, like config:import --source
```

Layout of `ConfigController::downloadExport()`: `<name>.yml` for the default collection,
then `<collection with / for .>/<name>.yml`; YAML bytes = `drush config:export`.

## Configuration import (`rupal_installer::config_importer`)

The importer of the config module's pages (`config.import_single`, `config.import_full`,
`config.sync`; UI in `modules/system`):

```rust
let source = StorageData::files(&FileStorage::new(sync_dir))?;   // or StorageData::active() + replace()
let mut importer = ConfigImporter::new(&conn, source).await?;
if importer.validate(&conn, false).await? {                       // errors: importer.errors()
    importer.prepare();
    for step in importer.steps() { importer.run_step(&conn, &module_opts, step).await?; }
}
```

- `StorageComparer::new(source, target)`: create, update, delete, rename per collection; the
  default collection sorted by `ConfigDependencyManager::sortAll()`, a new UUID under the same
  name is a delete and a create, renames match UUIDs.
- `validate()`: PHP's subscribers in order (empty import, site UUID, names, modules, themes,
  dependencies, bundles with content, the config module); messages are `Msg` (source strings
  for `t()`/`formatPlural()`); `ImportError::NotPorted` (501) for theme uninstalls, index
  changes of a storage with data, image fields with a
  default image, menus with static links, field and menu renames, workflow changes with content
  moderation (`check_ported_field_and_menu_changes()`).
- Steps: `ConfigImporterFieldPurger::process` first when a deleted storage's field type
  provider is uninstalled by the import (the storage and its fields deleted, then purged to the
  end, extensions (module installs while syncing:
  `SyncSource::config_import`), configurations
  (entities through `ConfigEntityStorage` with `DependencyCalculation::Syncing`, simple config
  with the schema cast), missing content (nothing), finish (`config_snapshot`).
- Field storages, fields and menus: a storage update runs `preSaveUpdated()` with
  PHP's messages and `updateDedicatedTableSchema()` (`rupal_field::crud::storage_update()`: the
  empty tables are dropped and created again; data with other columns: PHP's "The SQL storage
  cannot change the schema for an existing field ..." error, nothing written); a field delete
  removes the `bundle_field_map` entry; a storage delete drops the tables and the
  `entity.storage_schema.sql` row; with data the field and storage go to the
  deleted fields repository (`state` `field.field.deleted`/`field.storage.deleted`, Rust
  format), the rows are marked `deleted = 1`, the tables renamed to
  `field_deleted_data_<hash>`/`field_deleted_revision_<hash>`, and cron purges them
  (`rupal_field::purge`); a menu delete deletes its `menu_link_content` links (entity
  rows, `menu_tree` rows).
- `rupal config:import` (`rupal_cli::config_sync`) runs the importer like `drush config:import`
  (validation with `cli = true`, the steps, the `menu_tree` rebuild after extension changes);
  `--data-only` is the plain copy (no validation, no module install, no tables).

## Commands

```bash
rupal config:export --destination <dir>   # alias cex
rupal config:import --source <dir>        # alias cim (the importer; --data-only: the copy)
rupal config:inspect [<name>] [--types] [--site-root <dir>]   # alias config:validate
```

`config:inspect` validates one config object (or all) against its schema and prints
`<name>:<property path><TAB><message>` for each violation, then a summary line and the
constraints that were not checked. `--types` also prints the resolved schema type of each
element. Exit code 1 when there are violations. The schema is the declared schema of the
installed extensions; `--site-root` (default `.`) is the folder of `FileExists` paths (a
`core/` path is unknown without the `drupal-themes` feature).

## Verified (2026-12-02)

- Overrides (`tests/override_parity.rs`, fixture from PHP `ConfigFactory` on a `MemoryStorage`
  with two module overrides, a `language.fr` collection and `$GLOBALS['config']`):
  750/750 `get()`/`hasOverrides()` checks, plus `getOriginal()`, `getRawData()`,
  `getEditable()`, `isNew()`; `\Drupal::config('system.site')->get()` with a temporary
  `$config` override equals Rupal with the same lines in a `settings.php`.
- Config entities (`tests/entity_parity.rs`): 27/27 core definitions; `toArray()` 91/91
  (MySQL site) and 83/83 (PostgreSQL site); load + save into a scratch SQLite `config` table
  is byte-identical to PHP's stored data (91/91, 83/83, also with the keys in reverse order);
  `sortAll()` and `getDependentEntities()` for each module, theme and config name: 167/167,
  158/158.
- Archive (`tests/archive.rs`, live `tests/fixtures/archive/verify.sh`): `rupal cex --archive`
  on the MySQL site: 126 entries; `tar -tzf` names = PHP `ArchiveTar::listContent()` names =
  `drush cex` files; the files that `ArchiveTar` extracts are byte-identical to `drush cex`.
  PHP's own export archive read and written again by Rupal: same names, order and bytes.
  ArchiveTar extracts collections and a 155-character name (GNU long name) of a Rupal archive.

- `rupal cex` on the MySQL reference site: 126 files, byte-identical to `drush config:export`.
- `rupal cex` on the PostgreSQL reference site: 118 files, byte-identical.
- `rupal cim` of a changed `system.site.yml` into the PHP database: PHP shows the new site name. Revert works.
- `drush config:import` of the Rupal export: "There are no changes to import".
- Live test: `crates/rupal-config/tests/live_export.rs` (`RUPAL_TEST_MYSQL_URL`, `RUPAL_TEST_CEX_DIR`).

## Config schema (`rupal_config::schema::SchemaRegistry`)

- The types are Rust declarations: `rupal_config::config_schema!` in each crate's
  `src/config_schema.rs` (core and crate-less extensions: `src/schema/declared/`), one per PHP
  schema file (81 files, 621 types; `package_manager` is out of scope).
  `SchemaRegistry::declared_all()` is all of core in discovery order;
  `SchemaRegistry::installed(profile, modules, themes)` takes the installed extensions like
  `ExtensionInstallStorage` (profile, core, modules in `core.extension` order, themes) and runs
  the `hook_config_schema_info_alter()` ports of `ckeditor5` and `config_translation`; a core
  extension without declarations in the binary is `SchemaError::NotLinked` (link its crate).
- Default config: `rupal_config::default_config` (documents `default_config/<extension>.yml`,
  `default_config!`, `objects(extension, Collection)`).
- Definitions stay PHP arrays (`PhpArray`). `get_definition($type)` is
  `TypedConfigManager::getDefinition()`: base type merged with
  `NestedArray::mergeDeepArray(.., TRUE)`, `type` moved to the end, `definition_class` and
  `unwrap_for_canonical_representation` added; unknown names fall back with
  `getFallbackName()` (`a.b.c` → `a.b.*` → `a.*.*` → `a.*`, colons too) or `undefined`.
- Dynamic type names: `resolve_dynamic_type_name()` = `TypeResolver::resolveDynamicTypeName()`
  (`[%parent.x]`, `[%key]`, `[%parent.%type]`, `[a.b]`; booleans become `0`/`1`, arrays
  `Array`, a missing value keeps the expression; `""` and `"0"` parts end the walk like
  PHP's `while ($name = array_shift($parts))`).

## Typed config (`TypedConfig`, `cast_config`)

- `TypedConfig::create_from_name_and_data(registry, name, data)` builds the element tree
  (`buildDataDefinition()`, `Mapping`, `Sequence`): resolved data type, class, data
  definition and value of each element. `requiredKey` defaults to true unless `deprecated`;
  elements are `required` when the root (or the static type root of a dynamic type) has
  `FullyValidatable` and they are not `nullable: true`.
- `cast_config(registry, name, data)` = `StorableConfigBase::castValue(NULL, $data)` before
  a save: primitives cast by type (`''` → `NULL` for integer/float), mapping keys in schema
  order, sequences sorted with `orderby: key` (`ksort`) or `orderby: value` (`sort`, keys
  renumbered).
- Not done: generated Rust structs for simple config (codegen part).

## Validation (`validate()`, `ValidationServices`)

- `validate(registry, &tree, &services)` = `createFromNameAndData()->validate()`: pre-order
  walk, the constraints of a node (`DataDefinition::getConstraints()` + default
  constraints: `PrimitiveType`, the type's constraints, `NotNull` when required) and then
  its children unless the value is empty. Violation paths are relative to the config
  object (`timezone.default`). Messages are formatted like `DrupalTranslator` +
  `FormattableMarkup` (`{{ value }}` → `%value` → `<em class="placeholder">…</em>`,
  `@x` escaped, plural forms `a|b`).
- Constraints that need runtime data call `ValidationServices`. A method that returns
  `None` means "unknown": the constraint is skipped and listed in
  `ValidationReport::unsupported`. `SiteServices` implements it from the config names,
  `core.extension` and the Drupal source; it has no plugin registries yet.
- PHP exceptions (for example `Regex` on an array value: `UnexpectedValueException`)
  are `Err(ValidationException)` in Rust.

### Constraints (core schema uses 48 names, 349 times)

| Status | Constraints |
|---|---|
| Ported (37) | `AtLeastOneOf`, `Callback` (`Bytes::validateConstraint`, `Block::validateRegion`, others via the trait), `Choice` (callbacks via the trait), `ClassResolver`, `ConfigExists`, `CountryCode` (core list), `CssSelector`, `Email`, `EntityBundleExists`, `ExtensionAvailable`, `ExtensionExists`, `ExtensionName`, `FieldStorageIndexes`, `FullyValidatable`, `IdenticalTo`, `IgnoreActiveTrail`, `Image` (file exists only), `LangcodeRequiredIfTranslatableValues`, `Length`, `MenuLinkDepth` (max depth 9 unless the trait says), `NoFieldItemsExistWithHigherCardinality`, `NotBlank`, `NotNull`, `PluginExists`, `PositiveOrZero`, `Range`, `Regex`, `RoleExists`, `Sequentially`, `Serialized`, `StringEqualsConcatenatedValues`, `UniqueLabelInList`, `UriHost`, `UserCancelMethod` (core list), `Uuid`, `ValidKeys`, `ValidSequenceKeys`; plus the default `PrimitiveType` |
| Not ported (11) | CKEditor 5 (10): `CKEditor5Element`, `CKEditor5EnabledConfigurablePlugins`, `CKEditor5FundamentalCompatibility`, `CKEditor5MediaAndFilterSettingsInSync`, `CKEditor5ToolbarItem`, `CKEditor5ToolbarItemConditionsMet`, `CKEditor5ToolbarItemDependencyConstraint`, `SourceEditingPreventSelfXssConstraint`, `SourceEditingRedundantTags`, `StyleSensibleElement`; `MappingCollection` (inside `AtLeastOneOf` of layout builder inline blocks) |

### Parity (golden fixtures, `crates/rupal-config/tests/schema_parity.rs`)

Fixtures: `crates/rupal-config/tests/fixtures/schema/generate.sh` (PHP 8.5, Drupal 12.0.0-rc1,
DDEV reference sites; values compared as `serialize()` bytes).

| Check | Result |
|---|---|
| All core type definitions, `serialize(getDefinition($type))` | **623/623** identical, same discovery order |
| Resolved types of all core default config (`config/install`, `config/optional`) | 435/435 files |
| Site definitions with alter hooks (MySQL / PostgreSQL site) | 535/535, 535/535 |
| Resolved type of each element of the active config | 126/126, 118/118 |
| Violations of the active config | 126/126, 118/118 (PHP: 1 violation, `system.date` `timezone.default` `''`) |
| Mutations: 12 seeded random per object (wrong type, NULL, array, removed key, unknown key, long string, invalid machine name, invalid choice, control characters, negative, empty string, float) plus targeted ones (for each constraint name of an object, its first element gets 10 bad scalars or 4 bad arrays) | 13257/13344, 12307/12394; all differences are `editor.editor.*` (CKEditor 5 constraints) |
| `castValue()` (as stored, all scalars as strings, reversed key order) | 378/378 |
| `rupal config:inspect` on both sites with `SiteServices` | 0 violations (misses the `system.date` timezone: `DateTimeZone::listIdentifiers` choices are not known) |

`RUPAL_SCHEMA_STRICT=1 cargo test -p rupal-config --test schema_parity` requires full
parity; without it the tests fail only when there are more differences than known (87
mutations per site). Debug builds check every 8th targeted mutation (50 s); release builds
or `RUPAL_SCHEMA_FULL=1` check all of them (30 s in release).

## Not done yet (phase 2)

- Config import events other than the snapshot; theme uninstalls by an import.
- Generated config structs (task 3, deferred).
- Type-specific config entity behavior: `calculateDependencies()` of each entity type,
  `EntityDisplayBase::toArray()`, class property defaults on `create()`, `onDependencyRemoval()`.
- The static config cache and config events of `ConfigFactory`.
- The 11 constraints above; plugin registries for `PluginExists` in `SiteServices`.
- Export storage transforms (`StorageTransformEvent`), `config_exclude_modules`.
