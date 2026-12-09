# Field API (`rupal-field`)


Read `entity-typed-data.md` first: base fields, TypedData and the table mapping live in
`rupal-entity`.

## Map

| Part | Where | PHP |
|---|---|---|
| Field type behavior (settings, properties, schema, constraints, attribute values) | `rupal_entity::field_type::FIELD_TYPES` | `FieldItemInterface` static methods, `#[FieldType]` |
| Field type plugins (one per type, module = provider) | `rupal_field::field_types` | `plugin.manager.field.field_type` |
| `isEmpty()` on stored values | `rupal_field::field_types::item_is_empty` | `FieldItemInterface::isEmpty()` |
| Config entities `field.storage.*`, `field.field.*`, `core.base_field_override.*` | `rupal_field::definitions::{FieldStorageConfig, FieldConfig, FieldConfigSet}` | `FieldStorageConfig`, `FieldConfig`, `BaseFieldOverride` |
| Field definitions of a bundle | `rupal_field::definitions::field_definitions()` | `entity_field.manager->getFieldDefinitions()` |
| Dedicated tables of a new field storage | `rupal_field::schema::dedicated_table_schema()` | `SqlContentEntityStorageSchema::getDedicatedTableSchema()` |
| Core formatters | `rupal_field::formatter::{default_settings, settings, settings_summary, view_elements}` | `FormatterInterface` |

## Use

```rust
let set = FieldConfigSet::from_config(objects.iter().map(|(n, a)| (n.as_str(), a)))?;
let fields = field_definitions("node", "article", &set)?;      // base + overrides + config
let storage = set.storage("node", "field_tags").unwrap();
let tables = dedicated_table_schema(entity_type("node").unwrap(), storage);
let render = view_elements("number_integer", &stored_settings, ctx, &items)?;
```

`objects` are the stored config objects (name, unserialized data), for example from
`rupal_config::DatabaseStorage::read_multiple()` with the names of `list_all()` for the
prefixes in `definitions::CONFIG_PREFIXES`.

## Golden fixtures

All in `crates/rupal-field/tests/fixtures/`, made with
`crates/rupal-field/tests/fixtures/gen.sh <name> [rupal-ref-postgres]` (read-only Drush
scripts, run as root):

| Fixture | Test | Content |
|---|---|---|
| `field_types.json` | `field_types_parity.rs` | 28 types, 46 settings variants; enabled module list |
| `field_definitions.json`, `.postgres.json` | `field_definitions_parity.rs` | every bundle of the two reference sites |
| `storage_schema.json` | `storage_schema_parity.rs` | 130 dedicated tables (node, user, taxonomy_term) |
| `formatters.json` | `formatters_parity.rs` | 13 formatters, 22 cases |

## Rules found by the fixtures

- `FieldStorageConfig::getSettings()` is `stored + defaults` (stored keys first);
  `FieldConfig::getSettings()` is `field settings + storage settings`.
- `FieldStorageConfig::getProvider()` is `field`, not the module of the field type.
- `Term::bundleFieldDefinitions()` clones `parent` per vocabulary with
  `handler_settings.target_bundles = [bundle => bundle]` and the target bundle set.
- `string_long` with `case_sensitive` is a `blob` column. `text` uses `varchar` for
  `format`, `text_long` uses `varchar_ascii`.
- Index names of a dedicated table are `<field>_<index>`, also for unique and foreign keys.
- `number_format()` in PHP 8 never returns `-0` (`-0.4` with scale 0 is `0`).
- `number_unformatted` returns the raw value (an integer in `#markup`).
- Entity reference formatters: label without link has the entity access cache contexts,
  with link the URL access contexts (`user.permissions`).

## Gaps

- `text_trimmed` and `text_summary_or_trimmed`: `processed_text` with
  `TextTrimmedFormatter::preRenderSummary()` (`rupal_module_filter::text_summary()`, the
  algorithm of `TextSummary::generate()`; expected values from PHP in its unit tests).
- Formatters not ported: `timestamp_ago`, `datetime_*` (need the date
  formatter), `image_url`, `file_*`, `user_name`,
  `language`, `entity_reference_entity_view`, `entity_reference_rss_category`,
  `list_default` (the PHP fixture needs a field on the host entity for the options
  provider). `string` with `link_to_entity` on a saved entity (needs entity URLs).
- `timestamp`, `author`, `image` and the display build (`collectRenderDisplays()`, `EntityDisplayBase::init()`, `FormatterBase::view()`, `entity_view.rs`) are in `docs/guides/modules/node.md`.
- Formatters are functions, not `#[plugin(FieldFormatter)]` registrations yet; widgets: see
  "Widgets and form displays" below.
- Field storage DDL is proved on MySQL only (Field UI journey); PostgreSQL and SQLite use
  the same Schema API code without a golden yet. `entity.storage_schema.sql`,
  `entity.definitions.installed`, `entity.definitions.bundle_field_map` and
  `config.entity.key_store.*` are not written.
- `FieldStorageConfig` settings of unknown keys: PHP drops some on create (seen for
  `list_integer` with `unsigned`); stored config has canonical keys, so this is not handled.
- `generateSampleValue()` is skipped (as planned).

## Widgets and form displays

`rupal_field::widget`: the plugin type `FieldWidget` (`plugin.manager.field.widget`); each core
widget is a `#[plugin(FieldWidget)]` whose definition carries a `&'static dyn WidgetBehavior`
(`default_settings()`, `form_element()`, `massage_form_values()`), and `multiple_values`.
It is the only widget plugin type: the link module's `link_default` is registered on it
with `behavior: None` (settings summary only, its form is not ported).
Ported: `string_textfield`, `string_textarea`, `boolean_checkbox` (multiple values),
`entity_reference_autocomplete`, `entity_reference_autocomplete_tags` (multiple values),
`datetime_timestamp`, `path`, `language_select`, `text_textarea` (`text_format`).
`WidgetEnv` carries the database facts: labels and label candidates of referenced entities,
the user's text formats, time zone, hash salt, ckeditor5 (host entity attributes of
`hook_field_widget_single_element_form_alter()`).
`widget_form()` is `WidgetBase::form()` (container `field--type-*`, `widget` child,
`formMultipleElements()` for limited cardinality, `formSingleElement()`); `#after_build`
`WidgetBase::afterBuild` is not added (it only records the widget state for AJAX).
`collect_form_display()` is the view display algorithm on `core.entity_form_display.*`.
The reference site has no `core.entity_form_display.node.article.default`: PHP builds a
runtime display from the base field options only (no body, tags or image widgets).

## Saving field storages, fields and displays (`crud`)

`rupal_field::crud` writes the config entities through `ConfigEntityStorage` on the cached
config storage and runs the DDL of `SqlContentEntityStorageSchema`:

```rust
let values = crud::new_field_storage("node", "field_rj_text", "string", &posted_settings, 1)?;
crud::create_field_storage(&conn, values, "en").await?;     // config + CREATE TABLE node__…, node_revision__…
crud::create_field(&conn, crud::new_field("node", "rjourney", "field_rj_text", "string", "RJ Text", "node.type.rjourney")?, "en").await?;
let mut d = crud::EntityDisplay::load(&conn, spec).await?;  // stored or new, with init()
d.set_component("field_rj_text", PhpArray::new());          // prepareConfiguration(): default plugin + settings
d.save(&conn).await?;                                       // preSave + calculateDependencies + toArray
crud::delete_field(&conn, displays, "node", "rjourney", "field_rj_text").await?; // + DROP TABLE when orphaned
```

`schema::table_spec()` turns a Schema API array into a `rupal_database::schema::TableSpec`
(moved here from rupal-installer). The `DisplaySpec` carries the facts the display
algorithms need from the entity type's module (base field display options and whether they
are configurable, extra fields, the bundle's config dependency); for nodes it is
`rupal_module_node::node_type::display_spec()`.

DDL result: the four dedicated tables of the Field UI journey (`string` and `integer`
storages, data and revision tables) are `SHOW CREATE TABLE` byte-equal to PHP's (MySQL 8.0,
`sql_mode ''`). Config rows of storages, fields and both displays are equal modulo UUID after
each journey step; `modules/field_ui/tests/journey_golden.rs` checks the same values without a
database (and the `entity.storage_schema.sql` arrays PHP writes).
