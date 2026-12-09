# layout_discovery and layout_builder

Crates `modules/layout_discovery` (`rupal-module-layout-discovery`) and
`modules/layout_builder` (`rupal-module-layout-builder`).

## Data

| Where | Format | Rust |
|---|---|---|
| `<entity>__layout_builder__layout.layout_builder__layout_section` (one row per section) | PHP `serialize($section)`, objects `Section`, `SectionComponent` | `Section::unserialize()` (allowlist), `Section::serialize()` (byte-equal) |
| `core.entity_view_display.*:third_party_settings.layout_builder` (`enabled`, `allow_custom`, `sections`) | config arrays (`Section::toArray()`) | `Section::from_array()`, `to_array()`, `sections_from_config()` |
| `navigation.block_layout:sections` | config arrays | same (navigation reads section 0) |
| `key_value_expire` `tempstore.shared.layout_builder.section_storage.<overrides\|defaults>`, `...sample_entity` | PHP `serialize()` of `stdClass {owner, data, updated}` with the section storage plugin and its contexts | `tempstore::LayoutItem::decode()`/`encode()` (allowlist `ALLOWED_CLASSES`), `LayoutTempstoreRepository` |

Never unserialize an inline block's `block_serialized` (it holds a serialized
`BlockContent`; saved layouts have `NULL` there).

## Render flow

1. `modules/node` `view::view()`: when the render display (`node.<bundle>.full`, else
   `default`) has Layout Builder enabled, the build gets `_layout_builder` =
   `#lazy_builder [LAYOUT_BUILDER_SECTIONS, [entity type, ID, display ID, view mode]]`,
   `links` is removed (it moves into its extra field block), and the display components
   take the formatter of the first field block of their field in the default sections
   (`LayoutBuilderEntityViewDisplay::getComponent()`).
2. `layout_builder::request_callbacks()` registers the lazy builder;
   `render::build_sections()` loads the node, picks the storage (`storage::find()`:
   overrides when the display is overridable and the field has items, else defaults),
   loads inline block revisions and reusable blocks, and builds each section:
   components → `#theme block` elements in their region (by UUID, `#weight`), then the
   layout plugin's `build()` (`#theme layout__<template>`, `#settings`, `#layout`,
   `#attached` library, `#entity`).
3. The layout templates (Twig, docroot) render with `preprocessLayout()`
   (`region_attributes`).

To add a layout: a `#[plugin(Layout, id = "...", definition = ...)]` struct with a
`LayoutDefinition` and a `LayoutPlugin` implementation (`LayoutDefault` or a wrapper), and
the theme hook in the extension's `hook_theme()`.

## UI (no JavaScript)

| File | Part |
|---|---|
| `src/tempstore.rs` | `LayoutTempstoreRepository`: get/set/delete of PHP's rows. A change replaces only the sections in the object tree that was read. New rows are built like PHP's `PrepareLayout` builds them. |
| `src/ui.rs` | `SectionStorage` (param converter: tempstore or stored sections), the `layout_builder` element in preview mode, `OverridesEntityForm` (`entity_form.node.layout_builder`), `DefaultsEntityForm` (`entity_form.entity_view_display.layout_builder`), `DiscardLayoutChangesForm`, `RevertOverridesForm`. |
| `src/section_forms.rs` | Choose/configure/remove section, choose/add/update/remove/move block (the no-JS forms). |
| `src/display.rs` | Saving the default sections (`calculateDependencies()` of the section plugins) and the revert of an override. |
| `modules/field_ui/src/display.rs` | The Layout options of Manage display (`LayoutBuilderEntityViewDisplayForm`). A change of `enabled`/`allow_custom` answers 501. |
| rupal-http `page.rs`, `menu.rs` | `_layout_builder_access` of both storages, precomputed by the key `<type>:<storage>` (`section_storage_key()`) for local tasks and breadcrumb links. |

Each form writes the tempstore (`SectionStorage::save_tempstore()`). Only "Save layout"
writes the entity or the display. The routes come from
`crates/rupal-extension/src/defs/layout_builder.rs` (dynamic routes). When you run `generate.py`,
give it the Drupal source: it reads the route options of the PHP route provider.

## Check

`parity/layout_builder/run.sh` (scratch site `lb-scratch`, setup in
`parity/layout_builder/setup.php`, Rupal on the scratch database: see the script header);
`cargo test -p rupal-module-layout-builder` (golden section rows,
`tests/fixtures/sections.tsv`); `parity/layout_builder/run-journey.sh` (node edit with a new
revision on both sides from one database dump: layout and block content rows equal;
`run-journey.sh delete`: node delete and `inline_block_usage`).

UI (scratch site `lb2-scratch`, see the headers of the scripts):

- `parity/layout_builder/run-ui.sh <start dump> [out] [step ...]`: the no-JS journey
  `ui_journey.py` on both sides from one dump. Rows are compared through `mask_rows.py`.
  The pages go to `<out>/pages`; compare them with `compare_pages.py <out>/pages`.
- `SITE_URI=http://lb2-scratch RUPAL_PARITY_HOST=lb2-scratch RUPAL_DB=lb2_scratch
  SCENARIOS=parity/scenarios-html-layout-builder scripts/parity-html-admin.sh`: full pages.
  Restore the start dump first: the component UUIDs of the scenarios come from it.
- `parity/layout_builder/tempstore_dump.sh <dir>`: PHP's tempstore rows as files (the
  golden rows in `tests/fixtures/tempstore/`).

## Not ported

These parts answer 501:

- AJAX and the off-canvas dialogs, `MoveBlockController` and `AddSectionController`;
- inline blocks and `choose_inline_block`;
- the configuration forms of field blocks, extra-field blocks and blocks with their own
  `blockForm()`;
- enabling or disabling Layout Builder or `allow_custom` on Manage display, and
  `LayoutBuilderDisableForm`.

Not ported: inline block saving and the `inline_block_usage` rows of new layouts (node
delete clears the layout entity of the usage), `layout_builder_blank`, and entity types
other than node.
