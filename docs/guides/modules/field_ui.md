# Field UI and node type forms (`modules/field_ui`, `modules/node/src/node_type.rs`)

 Read `docs/guides/form.md`
(Form API, entity forms), `docs/guides/field.md` (field config, displays, `crud`) and
`docs/guides/modules/node.md` (running `rupal serve` on the reference site) first.

PHP source: `core/modules/node/src/{NodeTypeListBuilder.php,Form/NodeTypeForm.php,
Form/NodeTypeDeleteConfirm.php,Hook/NodeHelpHooks.php}`, `core/modules/menu_ui` (node type
form alter), `core/modules/field_ui/src/{Routing/RouteSubscriber.php,FieldConfigListBuilder.php,
Controller/*,Form/*,Hook/FieldUiHooks.php}`, `core/lib/Drupal/Core/Entity/EntityDisplayBase.php`,
`core/modules/field/src/Entity/{FieldStorageConfig.php,FieldConfig.php}`,
`core/lib/Drupal/Core/Entity/Sql/SqlContentEntityStorageSchema.php`.

## Pages and controllers

| Route | Controller plugin ID | Rupal |
|---|---|---|
| `entity.node_type.collection` (`_entity_list: node_type`) | `entity_list.node_type` | `NodeTypeListController`: table with the operations dropbutton (`field_ui` operations 15/20/25, edit 30, permissions 50, delete 100) |
| `node.type_add`, `entity.node_type.edit_form` | `entity_form.node_type.add`, `.edit` | `NodeTypeForm` + `menu_ui` alter (menu details) + `field_ui` alter (Save and manage fields) |
| `entity.node_type.delete_form` | `entity_form.node_type.delete` | `NodeTypeDeleteForm`: "is used by N pieces of content" or the confirm form |
| `entity.node.field_ui_fields` | `Drupal\field_ui\Controller\FieldConfigListController.listing` | Manage fields table (label, machine name, cardinality pill, field type, summary) |
| `field_ui.field_storage_config_add_node` | `...FieldStorageAddController.getFieldSelectionLinks` | field type categories (`*.field_type_categories.yml`) and single types |
| `field_ui.field_storage_config_add_sub_node` | `Drupal\field_ui\Form\FieldStorageAddForm` | label, machine name (`field_` prefix), type of the category; writes the tempstore |
| `field_ui.field_add_node` | `...FieldConfigAddController.fieldConfigAddConfigureForm` | `FieldConfigEditForm` of a new field (from the tempstore) |
| `entity.field_config.node_field_edit_form`, `..._delete_form` | `entity_form.field_config.edit`, `.delete` | field settings, delete confirm |
| `entity.entity_form_display.node.default`, `entity.entity_view_display.node.default` | `entity_form.entity_form_display.edit`, `entity_form.entity_view_display.edit` | rows with weight, parent, region, plugin (label) |
| `entity.entity_view_display_overview.node` | `...EntityViewDisplayOverviewController.overview` | enabled and disabled view modes (enable links with CSRF tokens) |

The Field UI routes of node bundles are generated into
`crates/rupal-extension/src/defs/field_ui.rs` (dynamic routes) (`generate.py` `DYNAMIC`). Access:
`_field_ui_form_mode_access` / `_field_ui_view_mode_access` (default mode: the permission),
`_entity_access` of `node_type` and `field_config` (`config_entity_access()` in rupal-http,
also precomputed for the local tasks in `page.rs`). Help texts of `NodeHelpHooks::help()` for
these routes are in rupal-page's `HelpBlock`.

### Other fieldable entity types

Every Field UI page and form works for the `field_ui_base_route` of `node`, `user`
(`entity.user.admin_form`), `block_content` (`block_content_type`) and `taxonomy_term`
(`taxonomy_vocabulary`, base path `.../overview`). `field_ui::Target::of()` maps the route's
`entity_type_id` default to the bundle parameter and base path; route names come from
`Target::route()`/`Target::url()`. `generate.py` adds the Field UI routes of the four entity
types (`FIELD_UI_ENTITY_TYPES`, `FIELD_UI_ROUTE`; the alternation lists `add_sub` before `add`).

What differs per entity type is in `bundles.rs`:

| | node | user | block_content | taxonomy_term |
|---|---|---|---|---|
| Bundle dependency (`BundleDependency`) | config `node.type.<b>` | module `user` | config `block_content.type.<b>` | config `taxonomy.vocabulary.<b>` |
| Delete message `%source_label` | content type | entity type | block type | taxonomy vocabulary |
| Form display base fields (configurable) | title, uid, created, path, status, promote, sticky | none (langcode hidden, not stored) | info | status, name, description (`text_textfield`, kept as PHP stores it), path |
| View display base fields | title, uid, created (not configurable) | created (configurable, hidden) | none | name (not configurable), description |
| Extra fields | view: links | form: account, language, timezone (when users may set it); view: member_for (hidden) | none | none |

The new field's displays: `EntityDisplayRebuilder::rebuildEntityTypeDisplays()` saves every
stored display of the bundle's view and form modes first (the field lands in `hidden`), then
the default mode gets the component (`configureEntityFormDisplay()`/`ViewDisplay()`).

Re-use (`FieldStorageReuseForm`): the storages of the entity type without a field on the
bundle, sorted by field type label and name; "Re-use" copies description, settings, required
and the default value of the first bundle's field (sorted) and its components of every form and
view mode (an enabled display of the target bundle in that mode gets it, a new display counts as
enabled), then redirects to the field edit form. "Change field type" of the add form is
`FieldStorageAddController::resetField()` (the tempstore entry goes).

Displays: the form and view display forms of every mode (`form_mode_name`/`view_mode_name`).
The default form mode has the "Custom display settings" (`display_modes_custom`: a newly
checked mode without a display gets a copy of the stored default display, then the statuses of
the other displays follow the checkboxes). The view modes are toggled on the Manage display
overview (`EntityViewDisplayStatusController::toggleStatus()`: an enabled mode without a
display gets `LayoutBuilderEntityViewDisplay::createCopy()` of the default display; CSRF
token). The cog buttons (`<field>_settings_edit`, `ImageButton`) open the plugin's settings
subform (`plugin_settings.rs`, the widgets and formatters of every Field UI
field type of the standard profile, see below); a plugin outside that list answers 501. "Update"
keeps the components in the cached form state (`field_ui_components`) until "Save". Without
JavaScript the form is rebuilt; with Rupal's themes the htmx request gets
`multistepAjax()`'s replacement of `#field-display-overview-wrapper`.

The field edit form: a storage change that alters the dedicated table schema (`max_length`)
drops and creates the empty tables (`update_field_storage()`, PHP's
`onFieldStorageDefinitionUpdate()`); with data it answers 501. An input of the storage subform
(cardinality) rebuilds the form over AJAX (`#field-combined`).

`_field_ui_field_reuse_access` (`field_ui.field_storage_config_reuse_*`): allowed when a field
storage of the entity type, not locked and not `no_ui`, has no field on the bundle
(`rupal_http::access::field_reuse_access`, storages loaded by `pipeline::reusable_field_storages`,
also for the local actions in `menu.rs`). On the standard site it is 403 for all four, like PHP.
`FieldConfigAddController` without a tempstore entry answers 404 like PHP's
`NotFoundHttpException`.

Full pages on `db`: `parity/scenarios-html-admin-full/070-field-ui.yml` (10 pages, 0 lines).

### Plugins and field settings

`plugin_settings.rs` has, for the field types of the Field UI (`string`, `string_long`, `text`,
`text_long`, `integer`, `decimal`, `boolean`, `email`, `link`, `timestamp`, `datetime`,
`list_string`, `list_integer`, `file`, `image`, `entity_reference` to node, taxonomy term and
user) and the base fields of the four bundles:

- `plugin_options()`: `getApplicablePluginOptions()` in the managers' order (the
  `entity_reference_rss_category` formatter only for term targets, `author` only for user
  targets, `file_size` on integers like PHP);
- `settings_form()` (`None`: not ported, 501; an empty form: no cog) and `settings_summary()`
  of the widgets `string_textfield`, `string_textarea`, `text_textfield`, `text_textarea`,
  `number`, `boolean_checkbox`, `email_default`, `link_default`, `datetime_datelist`,
  `file_generic`, `image_image`, `entity_reference_autocomplete(_tags)` and of the formatters
  `string`, `number_integer`, `number_decimal`, `boolean`, `text_trimmed`,
  `text_summary_or_trimmed`, `link`, `link_separate`, `timestamp`, `timestamp_ago`,
  `datetime_default`, `datetime_plain`, `datetime_custom`, `datetime_time_ago`, `file_default`,
  `file_table`, `image`, `image_url`, `entity_reference_label`, `entity_reference_entity_view`,
  `comment_default` (plus the plugins without settings). `SiteFacts`: image styles, view modes of the reference
  targets, date formats, the request time and the site time zone.
- Defaults of the formatters Rupal offers but does not render are in
  `rupal_field::crud::plugin_default_settings()` (also used by `prepareConfiguration()`).

`field_settings.rs`: the storage and field settings forms that `FieldEditForm` shows
(decimal precision/scale, date type, boolean labels, link type/text, the allowed values table
of the list types with "Add another item" and "Remove" kept in the cached form state,
`validateAllowedValues()` and `storageSettingsToConfigData()`; the reference target type and
the selection handler settings of `DefaultSelection`/`TermSelection`/`UserSelection` with
"Update form"; the values in use of a list (key and "Remove" disabled, a lost key refused
on save with PHP's message, `crud::list_values_in_use()`); file and image settings with `validateExtensions()`,
`validateMaxFilesize()`, `validateResolution()`). The add form offers PHP's preconfigured
reference options (`field_ui:entity_reference:<type>` for node, media, taxonomy term, user); the
target type goes to the tempstore entry. A reference field's handler is
`default:<target type>` (`fieldConfigCreate()`), its config dependencies include the target
bundles (`crud::field_dependencies()`), its storage the target type's module
(`crud::field_storage_dependencies()`).

Golden test: `tests/plugins_golden.rs` (133 cases from `plugins.php`).

## Saving (`rupal_field::crud`)

| PHP | Rupal |
|---|---|
| `FieldStorageConfig::create()` + `save()` + `onFieldStorageDefinitionCreate()` | `new_field_storage()` + `create_field_storage()` (config, then `CREATE TABLE` of the data and revision tables) |
| `FieldConfig::create()` + `save()` | `new_field()` + `create_field()` |
| `EntityDisplayRepository::getFormDisplay()` / `getViewDisplay()` | `EntityDisplay::load()` (stored or new, then `init()`) |
| `setComponent()` / `removeComponent()` | same names; `prepareConfiguration()` filters the settings to the plugin's defaults |
| `preSave()` + `calculateDependencies()` + `toArray()` | `EntityDisplay::to_config()`; `save()` |
| `FieldConfig::delete()` (no data) | `delete_field()`: displays without the field, field, orphaned storage and its tables |
| `FieldConfig::delete()` with data, then the form's `purgeBatch(10)` | `delete_field()` with `rupal_field::purge`: the field and storage in the deleted fields repository (`state`, Rust format), rows `deleted = 1`, tables renamed to `field_deleted_*`; `purge_batch(10)`, the rest on cron (`parity/journeys/field-purge`) |
| `NodeType::delete()` | `node_type::delete_node_type()`: fields, displays, base field overrides, type |
| `NodeTypeForm::save()` | `NodeTypeForm::save()`: type, `third_party_settings.menu_ui`, base field overrides of `title` (label) and `status`/`promote`/`sticky` (default value) |

Facts found by the journey (PHP behavior, kept):

- The view display depends on module `user` although it stores no `uid` component:
  `calculateDependencies()` runs on the components that `init()` added in memory (the
  non-configurable `uid` with the `author` formatter); `toArray()` drops them afterwards.
- The form display stores `title`, `uid`, `created`, `path`, `status` and hides `promote` and
  `sticky`; `langcode` and `revision_log` are not display-configurable.
- New field components get `highest weight + 1` (form: 121 after `status` 120; view: 101 after
  `links` 100).
- `FieldConfigEditForm::save()` deletes the tempstore entry only `if ($this->entity->isNew())`
  after the save, which is never true: the `tempstore.private.field_ui` row stays (Rupal too).
- The first tempstore write creates `key_value_expire` on a site without it (DDL).
- Integer field settings `min`/`max` are stored as `NULL` when empty (schema cast).

## Journey (`parity/journeys/field_ui/`)

See its README. Result (2026-12-02, reference site, PHP then Rupal, same steps):

| Step | Config rows | Tables (`SHOW CREATE TABLE`, `sql_mode ''`) | Differences |
|---|---|---|---|
| type | 3 equal (modulo UUID) | none | router rebuild tags; `config.entity.key_store.*` |
| text | 7 equal | 2 byte-equal | `key_value` (installed, schema, bundle map, key store) |
| int | 9 equal | 4 byte-equal | same `key_value` rows |
| form | 9 equal | 4 byte-equal | same |
| display | 9 equal | 4 byte-equal | same |
| deltext | 7 equal | 2 byte-equal | same |
| deltype | 0 / 0 | 0 / 0 | none |

## `<main>` parity (admin, `parity/journeys/field_ui/pages.txt`, 2026-12-02)

| Page | Result |
|---|---|
| `/admin/structure/types` | **equal** |
| `/admin/structure/types/manage/article/fields` | **equal** |
| `/admin/structure/types/manage/article/fields/add-field` | **equal** |
| `/admin/structure/types/manage/article/display` | **equal** |
| `/admin/structure/types/manage/article/delete` | 3 lines: PHP prints the help block as a BigPipe placeholder (empty help) |
| `.../fields/add-field/plain_text/true`, `.../number/true` | **equal** (`label` element, radios with `form_element__new_storage_type` and `item_list` descriptions) |
| `/admin/structure/types/add`, `/admin/structure/types/manage/article` | 178 → 3 lines (vertical tabs, fieldset/radios/checkboxes preprocess, parent options from the access-checked tree); the rest is a stale `menu_tree` row of an earlier run |
| `.../fields/node.article.body` | 72 → 25 lines (storage subform with the cardinality fieldset, `#ajax` attributes, allowed text formats, actions); left: the default value widget (`text_format`, editor) |
| `.../form-display`, `.../display/default` | **equal** (`field_ui_table` with regions, machine name column, plugin options in the managers' order, settings summaries, settings edit image buttons, Layout Builder options) |

`scripts/parity-html.sh` stays "No differences".

## Journey of the other bundles (`parity/journeys/field-ui-bundles/`)

See its README. 60 steps on a PHP scratch site and a copy of it served by Rupal (user, block
type, vocabulary, content type: add two fields, edit field and storage settings, form display,
widget settings, view display, formatter settings, view mode on/edit/off, user's register form
mode, re-use, delete): 60/60 steps equal, config rows 1659/1659 byte-equal serialized (UUID
masked), DDL 182/182, tempstore names 60/60, requests 148/148 (status, redirect, messages).
`ui-check.js`: 58/58 pages of the same forms on Rupal's themes with JavaScript, axe 0.
Golden test without a database: `tests/bundles_golden.rs` (fixtures from the PHP run).

## Gaps

- `key_value` rows of a new storage are not written; PHP's router is not rebuilt.
- The settings forms of plugins outside `plugin_settings.rs` (501: media and other modules'
  plugins; `text_textarea_with_summary` and `responsive_image` are ported, the widget against the contributed module's source only), the third party
  settings forms (`hook_field_widget_third_party_settings_form()`, `content_translation`'s
  field settings alter), storage changes of tables with data, the default
  value widget ("Set default value" keeps a stored default value, unchecked empties it, checked
  without one answers 501), the default image upload of image fields
  (the stored `default_image` is kept), the "Views" selection handler's settings, the user
  timezone in `SiteFacts` (the site default is used).
- Widget and formatter options and summaries of the display forms are data for the core
  field types (`plugin_settings.rs`), not plugin classes.
- HTML of the forms (vertical tabs, machine name JS settings, radios with descriptions,
  `field_ui_table`) differs from PHP; see the parity table in the README.
