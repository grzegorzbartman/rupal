# Menu admin UI: modules `menu_ui` and `menu_link_content`

Crates: `modules/menu_ui` (`rupal-module-menu-ui`), `modules/menu_link_content`
(`rupal-module-menu-link-content`); `menu_tree` writes in `rupal-menu` (`links::save_link`,
`links::delete_link`).
Menu system: `docs/guides/menu.md`.
PHP source: `core/modules/menu_ui/src/{MenuListBuilder.php,MenuForm.php}`,
`core/modules/menu_link_content/src/{Entity/MenuLinkContent.php,Form/*,Controller/MenuController.php}`,
`core/lib/Drupal/Core/Menu/MenuTreeStorage.php`.

## Pages

| Route | Rupal | `<main>` vs PHP (admin) |
|---|---|---|
| `entity.menu.collection` (`_entity_list: menu`, controller ID `entity_list.menu`) | `MenuListController` | **equal** |
| `entity.menu.edit_form` | `MenuEditController`, `MenuForm` (links table: tree of the menu, access, `generateIndexAndSort`, enabled, weight, operations, hidden id/parent) | **equal** (`main`, `footer`) |
| `entity.menu.add_form` | `MenuAddController`, `MenuForm` (new: machine name enabled, no links table) | **equal** |
| `entity.menu.delete_form` | `MenuDeleteController`, `MenuDeleteForm` (links count warning) | **equal** (journey menu) |
| `entity.menu.add_link_form` | `AddLinkController` (`MenuController::addLink()`), `MenuLinkContentForm` | differs: widgets, layout |
| `entity.menu_link_content.canonical` / `.edit_form` | `EditLinkController`, `MenuLinkContentForm` | not compared |
| `entity.menu_link_content.delete_form` | `DeleteLinkController`, `MenuLinkContentDeleteForm` | not compared |

`route_controller_id()` (rupal-page) maps `_entity_list: <type>` to `entity_list.<type>`.
rupal-http: `_entity_access` for `block`, `menu` (locked menus cannot be deleted) and
`menu_link_content`, `_entity_create_access` for `menu`/`menu_link_content`/`block`
(admin permissions), and `_access_theme` (installed theme with a UI).

## Save (`MenuLinkContentForm::save()`)

1. Entity values from the form (`title[0][value]`, `link[0][uri]` → `internal:/node/1` like
   `LinkWidget::getUserEnteredStringAsUri()`, `enabled`, `expanded`, `weight`, `description`,
   `menu_parent` = `<menu>:<parent>`); empty strings stay NULL; `link__options` `a:0:{}`;
   `rediscover` 1 for `internal:` links (`preSave()`).
2. `SqlContentEntityStorage::save()` (rupal-entity): `menu_link_content`,
   `menu_link_content_data`, the revision tables; tags `menu_link_content_list(:bundle)`,
   `4xx-response` (canonical link template), `menu_link_content:<id>` on update.
3. `getPluginDefinition()` (`internal:` paths matched by the router: `entity.node.canonical`,
   `node=1`; options `query: []`) → `rupal_menu::links::save_link()`; a NULL description is
   written as NULL; tag `menu_link_content:<id>:revisions`.

Delete: `delete_link()` (row, parent `has_children`, `config:system.menu.<menu>`), the entity
rows, tags; redirect to the menu edit form.

## MenuForm save

- `submitForm()` → `submitOverviewForm()`: for each link of the table (tree order) the
  changed `weight`, `parent`, `enabled` (compared with the tree) go to
  `rupal_module_menu_link_content::update_link()` (`MenuLinkContent::updateLink()`: entity
  fields, entity save without a new revision, `postSave()` → `save_link()`, tag
  `menu_link_content:<id>:revisions`). Static links (`MenuLinkDefault`) save their override in
  `core.menu.static_menu_link_overrides` and their tree row, a views link the changed keys
  into its view's `menu` option (`ViewsMenuLink::updateLink()`) and its tree row.
- `save()`: the menu config entity (label, description; a new menu also id, `locked: false`)
  through `ConfigEntityStorage`, tags `config:system.menu.<id>` (existing) and
  `config:menu_list`, `cache_menu` emptied (`Menu::save()`), message, `menu` notice
  ("Menu %label has been added./updated." with the Edit link), redirect to the edit form.
- `MenuDeleteForm`: config delete, tags, `cache_menu`, message, notice "Deleted custom menu
  %title and all its menu links."; a menu with links is refused (not ported).
- The parent select of the link form is `rupal_menu::tree::parent_select_options()`.

## Journey (`parity/journeys/menu/`)

`journey.py <base> <out.json>`: add "RJourney" → `/node/1` in `main`, reorder and disable it
in the menu edit form (MenuForm save: weight 7, enabled off), edit title and weight (5),
delete; add the menu "RJourney menu" (`rjourney-menu`) and delete it (its delete page
`<main>` is written to `<out>.delete.main.html`); after each step the link's entity rows and `menu_tree` row (modulo IDs, UUID,
mlid, timestamps), the whole `menu_tree` by plugin ID (path columns as plugin IDs) and
the grown cache tags; after the menu steps the menu config row and tags. Compare with
`../block/compare.py`. Result 2026-12-02: **all 6 steps equal** (rows, link tree row,
whole `menu_tree`, menu config, tags).

The reference site has no main menu block in default_admin (front theme): the journey checks
the menu edit page and the tree, not a front-end menu.

## Gaps

- The block
  plugin derivative of a new menu (the block library uses recorded definitions). Done (2026-12-07): the menu delete form removes the `entity.menu.edit_form` links
  first (PHP's query with the menu name `'1'`), deletes the menu's `system_menu_block` blocks
  (`ConfigEntityBase::preDelete()`) and takes the menu out of the content types'
  `available_menus`/`parent` (`MenuUiHooks::menuDelete()`); the menu form's reorder saves a
  static link's override (`core.menu.static_menu_link_overrides`); PHP golden
  `parity/journeys/menu/delete_hooks.php`, test `crates/rupal-cli/tests/block_visibility_menu_move.rs`.
- The link widget (entity autocomplete `label (id)` input, `link_default`), the string,
  boolean and number widgets and default_admin's entity form layout of the link form.
- PHP logs `The custom menu link %label has been deleted.`; Rupal does not log.
- A translatable link of a node (`addTranslation()`), the link's revisions for pending node
  revisions, the `MenuSettings` constraint.

## Deleting a menu with links, children of deleted links

`MenuDeleteForm` deletes the links of the menu (`deleteLinksInMenu()`, `delete_links_in_menu()`
in `modules/menu_ui/src/lib.rs`): content links with their entities, static links with an
override reset, then the content links left (`menuDelete()`). Every `menu_link_content` delete
(`rupal_entity_form::menu_link::delete_menu_link_content()`: the link delete form, an entity
delete, the node form) saves the link's children with its parent, in `menu_tree` and in their
entities (`MenuLinkContent::preDelete()`). The request invalidates each cache tag once.
Proof: `crates/rupal-cli/tests/block_visibility_menu_move.rs`, the steps
`menu_delete` and `node_delete` of `parity/journeys/menu/move.py`.

## The node form's "Menu settings"

`modules/menu_ui/src/form_alters.rs`: `formNodeFormAlter()` with the node's link
(`NodeForm::menu_link`, `getMenuLinkDefaults()`, loaded in `modules/node/src/form.rs` with the
parent options of the type's `available_menus` and the default parent), and
`formNodeFormSubmit()` (`NODE_FORM_SUBMIT`, an async form callback) after `::save`: unchecked
deletes the link (`rupal_entity_form::menu_link::delete_menu_link_content()`), checked creates
the link `entity:node/<nid>` in the node's language or updates it when a field changed
(`menuUiNodeSave()`, saved by `rupal_module_menu_link_content::save_entity()`). An empty link
title is the node title. Deleting any content entity deletes the `menu_link_content` links to
its routes (`entityPredelete()` in `rupal_entity_form::delete_entity()`).
Proof: `crates/rupal-cli/tests/node_menu_link.rs` against PHP's rows
`crates/rupal-cli/tests/fixtures/node_menu_link/php.json`, written by
`parity/journeys/menu-ui-node/journey.py` on a scratch site (`standard` + a `page` type:
Drupal 12's `standard` has no node types).

## Static menu links

`link_forms.rs`: `MenuLinkEditForm` with `MenuLinkDefaultForm` for the links that modules declare
(`/admin/structure/menu/link/{menu_link_plugin}/edit`): enabled, expanded, parent and weight go
to `core.menu.static_menu_link_overrides` (`StaticMenuLinkOverrides::saveOverride()`: the five
keys, PHP's order and casts, `__` for `.` in the ID) and the link's `menu_tree` row is saved like
`MenuTreeStorage::save()` (`discovered` 0, like PHP). `MenuLinkResetForm`
(`linkIsResettable()`: an override exists) deletes the override and saves the discovered
definition. The `menu_link_plugin` parameter converter is in rupal-http (`params.rs`).
`parent_options.rs`: `MenuController::getParentOptions()` (the posted `menus[]`, labels are the
machine names, JSON). Proof: `parity/journeys/standard-501` (`menu-link-edit-reset`).

a link whose parent or menu changes takes its subtree along
(`moveChildren()` in `rupal_menu::links::save_link()`: menu, `p1`..`p9`, depth of each row);
`delete_link()` first saves each child with the deleted link's parent, and the
`menu_link_content` delete form saves the child entities with it (`preDelete()`). The links of
views (`views_view:views.<view>.<display>`) have `ViewsMenuLinkForm`: title and description
fields, the "provided by the Views module" message (with the view's edit link when views_ui is
enabled); the submit sets the changed `menu` options of the display (new keys at the end), saves
the view (`config:view_list`, `views_data`) and the tree row. `help.page.menu_ui` is
`MenuUiHooks::help()`. Journey `parity/journeys/menu/move.py` (`move_setup.php` first; through
`parity/multilingual/run.sh <out> menu-move`): three content links under Home, Home moved under
a content link, to `footer` and back, the views link edited, the middle content link deleted,
Home reset; the `menu_tree` rows, overrides, the view's `menu` option, the entities' parents and
the grown tags after each of 7 steps. Test: `crates/rupal-cli/tests/block_visibility_menu_move.rs`.
