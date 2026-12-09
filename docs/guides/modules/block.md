# Block module: page variant and admin UI

Crate: `modules/block` (`rupal-module-block`).
(page variant, visibility, `BlockViewBuilder`)
(admin UI)
(visibility conditions). PHP source: `core/modules/block/src/{BlockListBuilder.php,BlockForm.php,
Controller/*,Form/BlockDeleteForm.php,Entity/Block.php}`.

## Pages (`src/admin.rs`)

| Route | PHP | Rupal | `<main>` vs PHP |
|---|---|---|---|
| `block.admin_display`, `block.admin_display_theme` | `BlockListController::listing()` → `BlockListBuilder` (form `block_admin_display_form`) | `BlockListController`, `BlockListForm` | **equal** |
| `block.admin_library` | `BlockLibraryController::listBlocks()` | `BlockLibraryController` | **equal** |
| `block.admin_add` | `BlockAddController::blockAddConfigureForm()` → `BlockForm` | `BlockAddController`, `BlockForm` | **equal** |
| `entity.block.edit_form` | `BlockForm` | `BlockEditController`, `BlockForm` | **equal** |
| `entity.block.delete_form` | `BlockDeleteForm` | `BlockDeleteController`, `BlockDeleteForm` | **equal** |
| `entity.block.enable`, `entity.block.disable` | `BlockController::performOperation()` | `BlockOperationController` | redirect (journey) |

- The layout form: regions from the theme's `*.info.yml` (`listVisibleRegions()`), blocks
  sorted like `Block::sort()`, `#tabledrag` settings, weight delta `round(count / 2)`,
  operations Configure / Disable or Enable (CSRF token of the path, `?destination=`) / Remove.
  Submit saves every block of the theme with its weight and region (like PHP).
- The library and the categories come from the recorded definitions
  (`src/block_definitions.rs`, a Rust declaration): navigation blocks, inline blocks and `broken` are
  hidden; sorted by category and admin label.
- `BlockForm`: `settings` (admin label, title, display title; Powered by Drupal hides its title
  by default), machine name with the live preview suffix, `theme`, `weight`, `region`; the
  machine name default is `<theme>_<admin label without non-alphanumerics>`.
- Visibility (`src/visibility.rs`): the vertical tabs `visibility_tabs` with one
  details per condition of the reference site, in PHP's order: `language` (multilingual
  sites only: `langcodes`, the language context as a value or, with more than one
  configurable language type, a required select, `response_status`,
  `request_path` (Pages, negate as radios), `user_role` (Roles), `entity_bundle:node`
  (Content type), `entity_bundle:taxonomy_term` (Vocabulary, when taxonomy is enabled).
  Negation is a `value` for language, response status, roles and content type
  (`$disable_negation`). The context mapping is a `value` (one matching context). Saving
  stores only conditions that differ from their defaults
  (`ConditionPluginCollection::getConfiguration()`, loose compare), keys `id`, `negate`,
  `context_mapping`, settings, in the stored order with new conditions at the end; stored
  conditions that the form does not show are kept. `dependencies.module` gets the condition
  providers (`system`, `user`, `language`, and the entity type's module for `entity_bundle`:
  `node`, `taxonomy`; no `dependencies.config`).
  Evaluation: `src/conditions.rs` (`request_path` on the alias and the path, `user_role`,
  `response_status`, `language` with the mapped current language of a configurable type,
  `entity_bundle:node`/`entity_bundle:taxonomy_term` with the route contexts: a missing value
  hides the block even when negated; `entity_bundle` of the other entity types with
  bundles hides the block: no core context provider).
- Derivatives that the snapshot cannot know are made by their base plugin
  (`config_derivative_exists()`): `block_content:<uuid>` and `system_menu_block:<menu>` when
  `system.menu.<menu>` exists; the plugin reads its derivative from `settings.id`.
- Config writes: `DatabaseStorage::cached()`. Tags: new block `config:block_list`;
  update, enable, disable, delete also `config:block.block.<id>`.
- Help texts (`hook_help()`) of `block.admin_display`, `block.admin_add`,
  `entity.block.edit_form` (Powered by Drupal) are in rupal-page's help block stand-in. PHP
  renders the help block as a BigPipe placeholder for sessions: the journey diff masks it.

New element types in rupal-form (`admin_elements.rs`): `table` (`preRenderTable()`,
`#tabledrag` → `drupalSettings.tableDrag`), `dropbutton`, `operations` (with default_admin's
extrasmall pre-render). default_admin's table preprocess (`draggable-table`,
`tabledrag-cell`) and select preprocess (`form-element--extrasmall` for block selects) are in
rupal-theme / rupal-page.

## Journey (`parity/journeys/block/`)

`journey.py <base> <out.json>`: place Powered by Drupal in `content` with the title
"bmenu Powered" (display title on), move it to `highlighted` (block form), limit it to the
page `/node/1` (visibility `request_path`, block form), weight -3 (layout form), disable,
enable, delete. After each step: the config row (without uuid), the grown cache tags, and
whether `/node/1` and `/node/2` show the block for anonymous users.
`compare.py php.json rupal.json`. Result 2026-12-02: **all 7 steps equal** (config with the
stored visibility, `/node/1` shown and `/node/2` hidden after the visibility step, tags). The
other 10 block configs that the layout form re-saves have the same bytes after PHP and after
Rupal.

`visibility.py <base> <out.json>` (two-language scratch site through
`parity/multilingual/run.sh <out> block-vis`): the `language` condition (German), plus
`entity_bundle:node` (article), English plus `request_path`, the language emptied, delete;
the config row, the grown tags and the presence of the block on `/node/1`, `/de/node/1`,
`/user/login`, `/de/user/login` after each of 6 steps.

## Gaps

- A `Condition` plugin type (the condition list is fixed in `visibility.rs`; `entity_bundle`
  evaluates every context mapping like PHP since another type's context, the
  current user or language, PHP's 500 for an unknown plugin or service), block context
  mapping of block plugins, the block access cacheability of
  the conditions on the page (`route`, `url.path`, `user.roles`),
  plugin-specific settings forms, the theme select of a block without theme,
  `block.admin_demo`.
- Blocks whose build queries the database (views blocks, content blocks) are deferred builds
  (`BlockPlugin::deferred_build()`): the page builder runs them with the request
  before the page renders, so preprocess and suggestions see `content` (umami's
  `block__bundle__<bundle>`). A views block derivative is created from the base plugin
  `views_block` when its view is in the page config.
- `BlockForm` with `?weight=`/`?region=` from the library dialog works; the modal dialog
  (`use-ajax`) and `block-placement` highlighting in JS are front-end only.
- PHP logs `The block %label has been deleted.` to `watchdog`; Rupal does not log.
