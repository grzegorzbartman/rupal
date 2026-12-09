# Entity API and TypedData

Crates: `rupal-typed-data`, `rupal-entity`. (save, validation environment, entity
query).

## rupal-typed-data

| Item | PHP | Notes |
|---|---|---|
| `DataDefinition` | `DataDefinition`, `ListDataDefinition`, `MapDataDefinition`, `ComplexDataDefinitionBase`, `DataReferenceTargetDefinition` | One struct, `kind` = `Data`, `List { item }`, `Complex { properties, main_property }`. Builders: `create`, `list`, `list_of`, `map`, `complex`, `reference_target`. |
| `get_constraints()` | `DataDefinition::getConstraints()` + `TypedDataManager::getDefaultConstraints()` | Own constraints first, then `PrimitiveType`, type constraints, `NotNull`, `AllowedValues`. |
| `class_constraints` | `getConstraints()` overrides of item and list classes | Ordered list; appended after the definition constraints. |
| `data_type::DataTypeInfo` | `#[DataType]` plugins | `inventory` registry. Core types here; `field_item:*` and `entity_reference` from `rupal-entity`. `unwrap` = `unwrap_for_canonical_representation`. |
| `TypedData`, `TypedDataManager::create` | `TypedDataManager::create()` | Raw PHP value kept; `value()`, `casted_value()`, `string()`, `is_empty()`. |
| `validate(&data, &env)` | `TypedDataInterface::validate()` | `ValidationReport { violations, unsupported }`; `Err(ValidationError)` where PHP throws. |
| `Constraint` plugin type | `validation.constraint` | `ConstraintPlugin::validate(data, value, ctx)`. Register with `simple_constraint!` or `#[plugin(Constraint, ...)]`. |
| `ValidationEnvironment` | services the validators call | Settable values, entity existence, unique values, stored changed time, permissions. `None` = unsupported. |
| `php` module | PHP casts, `filter_var`, `formatValue`, `DrupalTranslator` | `translate()` renders `%x` as `<em class="placeholder">`. |

Core constraints (`constraints.rs`): `NotNull`, `NotBlank`, `Length`, `Range`, `Count`,
`Choice`, `AllowedValues`, `Regex`, `Email`, `Uuid`, `PrimitiveType`, `ComplexData`.
The link module's 5 constraints are plugins of the same type (`modules/link`).

### Message rules

- Drupal constraint classes use `%limit` etc.; Symfony parameters `{{ limit }}` become `%limit`.
- A template with `|` is plural: `setPlural($limit)` picks the form (Length, Count).
- `PrimitiveType` passes `%value` but its message does not use it.

### PHP fixture traps

- `TypedDataManager::getPropertyInstance()` caches item prototypes by root item type,
  settings hash and property path. Two list definitions with the same item type in one
  PHP process share the first one's item constraints. Give each case a unique setting
  (`typed_data.php` uses `rupal_case`).
- PHP 8.5 `(int) 1e20` wraps modulo 2^64 (`7766279631452241920`), it does not give 0.

## rupal-entity

| Item | PHP |
|---|---|
| `entity_type::EntityTypeDefinition`, `entity_types()` | `ContentEntityType` of block_content, file, menu_link_content, node, path_alias, taxonomy_term, user |
| `base_field::BaseFieldDefinition` | `BaseFieldDefinition` (`settings()`, `columns()`, `property_definitions()`, `item_definition()`, `list_definition()`) |
| `base_field::FieldStorage` | `FieldStorageDefinitionInterface` for base and configurable fields |
| `field_type::FIELD_TYPES` | 17 field types: settings, properties, columns, constraints |
| `table_mapping::TableMapping` | `DefaultTableMapping::create()`, `getColumnNames()`, `getAllColumns()` |
| `sql::SqlContentEntityStorage` | `SqlContentEntityStorage::load()` (default revision, default translation) on `rupal-database` |
| `save::ContentEntity`, `storage.create()`, `load_entity()`, `set_php()`, `save()` | `ContentEntityStorageBase::create()`, `$entity->set()`, `save()` (new entity, update, new revision) |
| `save::SaveContext` | `datetime.time` (`TimeInterface`, `ManualTime` in tests), current user, default langcode |
| `validation::validate_entity()` | `$entity->validate()` (`EntityAdapter`, `EntityDataDefinition`) |
| `validation::EntityValidationEnvironment::prepare()` | the services the entity constraints call (entity storage, `currentUser`, filter formats, language manager) |
| `query::EntityQuery`, `ConditionGroup` | `\Drupal::entityQuery()` SQL backend (`Query`, `Condition`, `Tables`) |
| `access::access()`, `create_access()`, `field_access()`, node grants | entity access control handlers, `fieldAccess()`, `NodeGrantDatabaseStorage` (guide: [access.md](access.md)) |

Shortcut is not in Drupal 12. Comment is not enabled on the reference site.

### Loaded values

`load()` returns the stored values like PHP `toArray()` of a loaded entity: all values as
the database returns them (PDO returns text). A single-column field with NULL is an empty
list; a multi-column item with all NULLs is kept (`description: [{value: null, format: null}]`).
The computed `path` field gives `[{langcode}]` (no alias lookup yet).

### Save

`save()` writes what PHP writes for the same values and request time:

- `create()`: given values (PHP shapes: scalar = main property, map = one item, list =
  items), else literal defaults, `getDefaultEntityOwner` (current user), `created`/`changed`
  (request time), `uuid` (new UUID), `language` (site default).
- `preSave()`: `filterEmptyItems()` on every field (a default `''` is stored as NULL),
  `ChangedItem` (request time if the value is unchanged and the translation has changes),
  `Node` (owner 0 if empty, revision user = owner), `Term` (parent 0 if empty),
  `revision_default`, `revision_translation_affected` (1 if changed, NULL for a new revision
  without changes).
- Storage: `castValue()` (NULL in a NOT NULL column becomes 0 or `''`), empty serial columns
  are left out; base, revision, data and revision data tables; dedicated tables
  (`<entity>__<field>`, `<entity>_revision__<field>`) with `bundle`, `deleted`, `entity_id`,
  `revision_id`, `langcode`, `delta`. One transaction.
- Side effects with rows, from core infrastructure modules: `taxonomy_index` (taxonomy
  `hook_node_insert/update`: published default revisions, all `taxonomy_term` references)
  and `file_usage` (`FileFieldItemList::postSave()`: +1 for each file on insert and on each
  new revision, -1 for removed files).

Not ported (no row in the parity tables depends on them, or the module is not ported yet):
translations other than the default one (no language module), path aliases of the `path`
field (path module, phase 5), `file_managed.status` = temporary when a usage count drops to 0,
node access grants (`node_access`: no `hook_node_grants` module is enabled; phase 3.8),
password hashing (`User::preSave()`; rupal-password has the hasher), comment statistics,
search index, menu links (`menu_ui`), cache tag invalidation, `hook_entity_*` invocations.

### Validation

`validate_entity()` builds the `entity:<type>:<bundle>` definition (field lists of the base
fields and of `field.field.*` config; constraints `EntityType`, `Bundle` and the entity type's
constraints) and runs the validator. The validator is synchronous, so
`EntityValidationEnvironment::prepare()` reads first: reference targets (content tables,
config entities `node_type`, `taxonomy_vocabulary`, `user_role`, `filter_format`), unique
values (`name`, `mail`: `LIKE`, case-insensitive), the stored values of a saved entity
(`changed`, `mail`), enabled text formats. User 1 has every permission.

| Constraint | Status |
|---|---|
| `EntityChanged`, `ValidReference`, `UserName`, `UserNameUnique`, `UserMailUnique`, `UserMailRequired` | ported |
| `ProtectedUserField` | ported for admins and other users' accounts; own account without `administer users`: unsupported |
| `EntityType`, `Bundle` | pass (the definition is made from the entity); a missing bundle throws `PluginNotFoundException` like PHP |
| `EntityUntranslatableFields`, `MenuSettings`, `TaxonomyHierarchy` | pass: they only report for non-default translations or revisions |
| `PathAlias` | pass without an alias; with an alias: unsupported |
| `ReferenceAccess`, `FileValidation` | unsupported (entity access and file validators: phase 3.8) |
| `AllowedValues` | text formats, language items (default language, `und`, `zxx`), booleans; callbacks `User::getAllowedTimezones` (bundled tzdb names, an approximation of `DateTimeZone::listIdentifiers()`) and `getAllowedConfigurableLanguageCodes` |

`EntityReferenceItem::getConstraints()` removes `AllowedValues` (also for file and image
items): `DataDefinition::class_removed_constraints`.

### Entity query

`EntityQuery` builds the same SQL shape as PHP: `base_table`, joins per field (`INNER` in
`AND` groups, `LEFT` in `OR` groups, for `IS NULL` and sorts; dedicated tables on
`entity_id` and `deleted = 0`), `GROUP BY` the ID columns and `MIN()`/`MAX()` sorts when a
range or count is set on an entity type with a data table, `fetchAllKeyed()` order.
`=`/`<>` on properties with `case_sensitive: FALSE` become `LIKE`/`NOT LIKE`; `CONTAINS`,
`STARTS_WITH`, `ENDS_WITH` use `LIKE` (`LIKE BINARY` when case-sensitive).
Relationships follow `Tables::addField()`: `uid.entity.name`, `uid.entity:user.uuid`,
`field_tags.entity:taxonomy_term.parent.entity.name`, deltas (`field_tags.1.target_id`),
`%delta`, revision metadata fields (`revision_uid` joins `node_revision`); the target's base
table is `LEFT OUTER` joined on the reference column. A multi-value field gets one join per
`AND` group (`tableIndexPrefix`). `execute()` loads the storages of the related entity types
(`related_storages()`); `build()` alone fails with `RelatedStorage`, use `build_with()`.
Not ported: `langcode` arguments, `allRevisions()`,
`latestRevision()`, aggregation, pagers, PostgreSQL `LOWER()` for `IN` on case-insensitive
fields. `accessCheck(TRUE)` adds the `<type>_access` tag; `execute_for(storage, ctx, account)`
also runs `query_node_access_alter` for node queries (node grants, [access.md](access.md)).

### Entity caches

- `memory_cache`: PHP `entity.memory_cache` per request (a `tokio::task_local!` scope that
  rupal-http opens for each request, like `DatabaseScope`). `SqlContentEntityStorage::load()`
  reads it first; it also keeps the configurable field storages of an entity type and the
  field names of a bundle for the request. Outside a scope (CLI, tests) nothing is cached.
- Invalidation: `save()` and the delete helpers call `memory_cache::reset_cache(conn, type,
  ids)`, which also deletes PHP's persistent item `cache_entity` `values:<type>:<id>`;
  `rupal_field::crud::invalidate()` with `entity_field_info` clears the field definitions.
- `cache_entity` (PHP `persistent_cache`, TRUE for all core content entity types): Rupal never
  writes it. A Rupal-format row makes PHP fail with a `TypeError` (probe); PHP's rows
  are serialized entity objects.
- Code that changes entity tables with raw SQL must call `reset_cache()` too.

## Tests and fixtures

| Test | Fixture | Regenerate |
|---|---|---|
| `rupal-typed-data/tests/php_parity.rs` | `typed_data.json` | `crates/rupal-typed-data/tests/fixtures/typed_data.sh` |
| `rupal-entity/tests/definitions_parity.rs` | `definitions.json` | `crates/rupal-entity/tests/fixtures/definitions.sh` |
| `rupal-entity/tests/live_load.rs` (needs `RUPAL_REF_MYSQL_URL`) | `entities.json` | `crates/rupal-entity/tests/fixtures/entities.sh` |
| `rupal-entity/tests/live_save.rs` | `save/scenario.json` (13 operations) | `save/save_parity.sh <mysql\|pgsql\|sqlite>` before each run |
| `rupal-entity/tests/live_validate.rs` | `save/validation_cases.json` (74), `save/validation.<driver>.json` | same script; cases: `save/gen_validation_cases.py` |
| `rupal-entity/tests/live_access.rs` | `access/access.{nogrants,grants,reference}.json` | `access/access_parity.sh` (see [access.md](access.md)) |
| `rupal-entity/tests/live_query.rs` | `save/query_cases.json` (60), `save/query.<driver>.json`, `save/query.reference-<driver>.json` | same script; cases: `save/gen_query_cases.py` |
| `rupal-entity/tests/live_query_relationships.rs` | `relationship_query/cases.json` (33: SQL text + arguments + IDs) | `relationship_query/golden.php` on the JSON:API scratch site; `RUPAL_JSONAPI_SCRATCH_URL` |

### Scratch sites for save parity

`save_parity.sh` (as root) installs a standard site once per driver with
`drush site:install --sites-subdir=rupal-scratch-<driver>` into a scratch database
(`rupal_scratch_php`: MySQL server of `~/rupal-ref`, PostgreSQL server of `~/rupal-ref-postgres`,
an SQLite file in that site folder), runs `setup.php` (article, tags, body, field_tags,
field_image, a file), snapshots it to `rupal_scratch_base`, then on each run resets
`rupal_scratch_php` and `rupal_scratch_rust` from the snapshot, runs the scenario in PHP
(`run.php`, clock set per operation), writes the validation and query golden data, and
prints `RUPAL_SAVE_<DRIVER>=<php url>|<rust url>`. The PHP scripts boot the scratch site with
`DrupalKernel::setSitePath()` (`boot.inc.php`); the reference sites' databases are only read
(queries). The Rust test runs the scenario on `rupal_scratch_rust` and compares every row of
25 tables, all columns: UUIDs are given and both copies start equal, so the auto IDs are equal too (no ID mapping needed).

Results (2026-12-02):

| Test | MySQL 8.0 | PostgreSQL 18 | SQLite |
|---|---|---|---|
| Save: tables equal (61 rows) | 25/25 | 25/25 | 25/25 |
| Validation: cases equal (49 violations) | 74/74 | 74/74 | 74/74 |
| Entity query, scratch site | 60/60 | 60/60 | 60/60 |
| Entity query, reference site (read-only) | 60/60 | 60/60 (no content there: 14 PHP `QueryException`s compared) | - |

Run:

```sh
for d in mysql pgsql sqlite; do crates/rupal-entity/tests/fixtures/save/save_parity.sh $d | tail -1; done
export RUPAL_SAVE_MYSQL=... RUPAL_SAVE_PGSQL=... RUPAL_SAVE_SQLITE=...   # the printed lines
export RUPAL_REF_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db RUPAL_REF_PGSQL_URL=postgres://db:db@127.0.0.1:<port>/db
cargo test -p rupal-entity --test live_save --test live_validate --test live_query
```

`gen_definitions.py <repo>` transcribed `src/definitions.rs` once; edit the builders by hand now.

## Open work

- Translations (needs the language module), path aliases, `ReferenceAccess` and selection
  handler filters in `ValidReference` (entity access itself is ported: [access.md](access.md)),
  node grant writes on save, file validators (`FileValidation`).
- Save, validation and query for block_content, file, menu_link_content and path_alias
  (the code is generic; no parity scenario yet), and `hook_entity_presave/insert/update`
  invocations for modules.
- Entity query: `langcode`, revisions, aggregation, pager.
- Live load tests on PostgreSQL and SQLite (the save test loads entities on all three).
- `rupal-config` should use `rupal_typed_data::php` and the constraint plugins instead of its
  own copies (`crates/rupal-config/src/schema/validate.rs`) — left for the config owner.
