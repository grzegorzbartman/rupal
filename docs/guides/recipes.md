# Recipes, config actions and default content

Crate `rupal-recipe`. It ports
`Drupal\Core\Recipe`, `Drupal\Core\Config\Action` and `Drupal\Core\DefaultContent` of
Drupal 12.0.0-rc1. The CLI command is `rupal recipe <path>` (= `drush recipe`).

## Use

```
RUPAL_DATABASE_URL=mysql://... RUPAL_HASH_SALT=... \
  target/debug/rupal --settings <site>/settings.php recipe <recipe dir> \
  [--input=<recipe>.<name>=<value>]... [-v] [--site-root <dir>]
```

- The recipe path is a directory with a `recipe.yml`, as for drush. `--site-root` (default `.`,
  env `RUPAL_SITE_ROOT`; with the `drupal-themes` build also `--drupal-root`/`RUPAL_DRUPAL_ROOT`)
  is the folder of `sites/` and of recipes named with a `/` (`core/recipes/...`, PHP's app root):
  Rupal reads the recipes given and the ones they name, as input.
- `-v` prints the batch messages (`Installed Node module.`, `Installed configuration for Rupal test
  recipe.`, `Created content for Rupal test recipe.`).
- The command ends with ` [OK] <name> applied successfully`, like drush.
- After a run that changed the site, the command rebuilds the menu links and flushes the caches
  (like `rupal pm:install`). It also rebuilds the menu links after each module install chunk, like
  `ModuleInstaller::install()` (`router.builder->rebuild()`), so new `menu_tree` rows get PHP's
  `mlid` order.
- An input that has no `--input` answer takes its default (`value`, `config`, `env`). Rupal never
  asks interactively.

## Flow (`runner::apply`)

1. `RecipeLoader::create_from_directory()` = `Recipe::createFromDirectory()`. It parses
   `recipe.yml`, validates it with PHP's messages in PHP's order ("Validation errors were found in
   <file>: - [name]: This field is missing. ..."), loads the sub-recipes, then builds the install,
   config, input and content configurators. Errors: `RecipeFileException`,
   `UnknownRecipeException`, `RecipeMissingExtensionsException`,
   `RecipePreExistingConfigException` (the strict check: "The configuration '<name>' exists
   already and does not match the recipe's configuration").
2. The checkpoint "Backup before the '<name>' recipe." (`checkpoint.rs`). It is written to state
   `config.checkpoints` and to the key value collection `config.checkpoint.<id>`, in PHP's format.
   - A new config object gets `FALSE`. A changed one gets its original data.
   - No new checkpoint is made while the active one has no data.
   - The IDs are 40 hex digits like PHP's, but not PHP's values: the first is random, the next
     ones hash the parent and the recorded names (sha256, cut to 40 digits).
   - Rupal records the original data from a snapshot of the `config` table. PHP records it from
     the config save events. The rows are the same.
3. Each recipe, sub-recipes first, each recipe path once (`toBatchOperationsRecipe()`):
   - The modules that this run has not installed yet, in chunks of 20
     (`RecipeRunner::installModules()`): `module_installer::install_syncing()` with the recipe's
     config storage as the source. Simple config of the recipe overrides the module's
     (`RecipeOverrideConfigStorage`).
   - The themes (`install_theme_syncing()`).
   - `installConfig()`: `installRecipeConfig()` creates the recipe storage's names that are not
     active. They are sorted with `ConfigDependencyManager::sortAll()` twice, as in PHP;
     the menu links are rebuilt after each module chunk. Then the config actions run, with `${input}` replaced.
   - `installContent()`: the default content import.
4. A failure after the checkpoint rolls back (`runner::roll_back` =
   `RecipeCommand::rollBackToCheckpoint()`):
   - the modules that the run installed are uninstalled (the menu links are rebuilt then);
   - each config row of each collection that differs from the snapshot taken before the run is
     written back byte for byte, new rows are deleted;
   - the `config.entity.key_store.*` rows are restored;
   - the active config is copied into `config_snapshot` (created like `config`), as PHP's
     `ConfigSnapshotSubscriber` does after a config import.
   Nothing is done when nothing changed. The error is then returned; `rupal recipe` does not
   rebuild the menus after a failure.

The recipe config storage (`storage.rs`) is the recipe's `config/` directory first, then the
`config/install` and `config/optional` of each `config.import` extension (`*` or a list of names).
With `strict: false` the active names are filtered out. An unknown extension gives "<ext> is not
a theme or module".

## Config actions (`action.rs`)

`apply_action(site, action_id, config_name, data)` = `ConfigActionManager::applyAction()`.
- `?name` (optional) and `*` wildcards work.
- The shorthand IDs are resolved per entity type in PHP's order, with PHP's errors: `The
  "<id>" plugin does not exist.`, `The "<type>" entity does not support the "<action>" config
  action. Valid config actions for <type> are: ...`, `Cannot determine a config entity type from
  <name>`.

Ported plugins:

| Plugin | Notes |
|---|---|
| `simpleConfigUpdate` | "Config <name> does not exist so can not be updated" |
| `entity_create:create` / `createIfNotExists` | "Entity <name> exists" |
| `setProperties` | "Entity key '<key>' cannot be changed by the setProperties config action." |
| `permissions_per_bundle` (`grantPermissionsForEach<BundleType>` of the installed bundle entity types) | "Cannot determine role from <name>" |
| `placeBlockInDefaultTheme` / `placeBlockInAdminTheme` | |
| entity methods | `set` (`setMultiple`), `enable`, `disable`, `setStatus`, `setThirdPartySetting(s)`, `setLabel`, `setDescription`, `setTranslatable`, `setSettings`, `setRequired`, `setDefaultValue` (`normalizeValue()`: a scalar becomes `[[<main property> => value]]`), `hideComponent(s)`, `setComponent(s)` (node displays), `addImageEffect(s)`, `setFilterConfig(s)`, `setNewRevision`, `setDisplaySubmitted`, `setPreviewMode`, `grantPermission(s)`, `setFieldMap`, `setRegion`, `setWeight`, `setName` |

The plugins (`plugins.rs`):

| Plugin | Notes |
|---|---|
| `cloneAs` (`entity_clone`) | `id` or `{id, fail_if_exists}`; a `%` part of the ID takes the original's part; `createDuplicate()` (new UUID, `_core` kept), then `entity_create:createIfNotExists` (or `create`) |
| `createForEach` / `createForEachIfNotExists` | `%bundle` and `%label` in strings, `%bundle` in string keys (moved to the end). PHP drops the replaced value of an integer key, so list items keep `%bundle` |
| `addToAllBundles` (field) | bundles in config name order; "Field <id> already exists." with `fail_if_exists`; "The \`label\` property must be set for <id>." |
| `addItemToToolbar` / `addItemsToToolbar` (ckeditor5) | `item_name`, `position` (`array_splice()`), `replace`, `allow_duplicate`; the default configuration of the plugin that provides the item; saved only when changed |
| `addNodeTypes` / `addTaxonomyVocabularies` (content_moderation) | `*` = all bundles; natsort; "only works with Content Moderation workflows." |
| `overrideMenuLinks` | `core.menu.static_menu_link_overrides` only; rebuilds the menu links first (the CLI's callback, `Site::rebuild_menu`); `null` deletes an override; unknown links are skipped |
| `addNavigationBlock` (navigation) | `navigation.block_layout` only; `Section::insertComponent()` at `delta` (weights of the next components + 1) or `appendComponent()` |

After each action on each matched name, and after `installRecipeConfig()` for each created name,
config whose schema root has `FullyValidatable` is validated (`validate.rs`). A violation stops
the run with `InvalidConfigException`'s message ("There were validation errors in <name>:" and
"- <path>: <message>" lines). The validator is rupal-config's; constraints it cannot check are
skipped (plugin managers, `Choice` callbacks other than the langcodes), so Rupal can accept config
that PHP refuses, never the reverse.

The saves of the actions run each type's `preSave()` that changes stored data:
- `Role::preSave()` with `calculateDependencies()`. The permission providers come from
  `permissions.rs`: the static `*.permissions.yml` and the ported permission callbacks of node,
  media, taxonomy, block_content, filter, content_moderation and field_ui.
- `Role::$is_admin = FALSE`.
- `Block::calculateDependencies()`, with `visibility` = `[]` and `weight` = 0 by default, and
  `Block::preSave()`: an enabled block outside the theme's regions goes to the first region and
  is disabled.
- `EntityDisplayBase::preSave()`.
- `FieldConfig`: the required keys ("Attempt to create a field without a field_name." ...), the
  storage ("... that does not exist on entity type ..."), the `FieldConfigBase` defaults (label =
  field name, `translatable: true`), the field type's settings
  (`array_intersect_key() + defaults`), the dependencies (field type provider, entity reference
  target bundles, bundle, storage) and, for a new field, `entity.definitions.bundle_field_map`.
- `Workflow` of type `content_moderation`: module `content_moderation` and the bundle configs.
- `Editor`: `hook_editor_presave()` of ckeditor5.
- New entities get their `config.entity.key_store.*` entries.

Config that the recipe creates gets ckeditor5's `hook_editor_presave()` (`presave.rs`), after the
`_core.default_config_hash` was computed from the original data, as in PHP.

## Default content (`content.rs`)

- `Finder::new(<recipe>/content)` = `Finder`: YAML files per entity type, sorted with
  `Graph::searchAndSort()` on `_meta.depends` and then by weight.
- `Importer::import()`:
  - Entities whose UUID exists are skipped.
  - `entity: <uuid>` references are resolved only through `_meta.depends`. An unresolved
    reference empties the item, and the empty item is filtered out.
  - The owner defaults to user 1.
  - Path aliases are saved (`PathItem::postSave()`).
  - Entity validation runs before the save (`InvalidEntityException`).

## Not ported (an error names it)

These raise `RecipeError::NotPorted`: "<part> is not ported to Rupal yet".
- Config actions: layout_builder's `addComponent`, and `setComponent(s)` on displays of other
  entity types than node.
- Recipes that install a module this binary does not have: "The recipe needs modules that this
  Rupal binary does not have (...); applying it is not ported to Rupal yet".
- Roles with permissions of modules whose permission callback is not ported (content_translation,
  rest). layout_builder's `LayoutBuilderOverridesPermissions::permissions()` is ported.
- Default content: file entities (the file copy), translations, users with a plain text
  password, inline entities, and content in a language that is not installed.
- Rollback: the tables of field storages that the failed run created stay (PHP's importer
  deletes the storages and purges their empty tables); the content dependencies of field default
  values are not calculated.
- The interactive input prompts (`--input` or the defaults only). `recipe:info`,
  `recipe:unpack` and the Project Browser integration are not ported.

## Proofs

- Unit tests: `cargo test -p rupal-recipe` (shorthand IDs, grant order, sort order, helpers).
- `crates/rupal-recipe/tests/fixtures/recipe_parity.sh` applies 21 recipe steps on two scratch
  sites (`rcp-php` with drush, `rcp-rust` with `rupal recipe`), both installed with
  `drush site:install minimal`. It compares the DB change of each step with `recipe_delta.py`:
  config added/changed/removed, `key_value` collections, `menu_tree`, new tables, content rows.
  It also compares the error messages of three bad recipes (`tests/fixtures/recipes/bad_*`).
  - The goldens in `tests/fixtures/recipes-golden/` come from `recipe_parity.sh golden`.
  - Masks: generated UUIDs (config, `uuid` columns of content rows, and the UUIDs that each
    site's install generated inside the checkpoint's original data); checkpoint IDs (compared by
    position) and timestamps; the time columns of content saves (`changed`, `revision_*`,
    `timestamp`, and `created`/`access`/`login` when they hold the current time); the
    `system.theme.files` state (runtime data); the recipe directory in messages. Entity IDs and
    `_core.default_config_hash` are compared unmasked.
  - The test recipe `rupal_test` covers sub-recipes (`tags_taxonomy`, `content_editor_role`),
    `config.import`, `strict: false`, entity method and plugin actions, an `?optional` name and
    default content (users, taxonomy terms, nodes). It runs twice: the second run must change
    nothing but the checkpoint.
  - `rupal_actions` (after `standard`) uses every plugin and method on the
    standard site; `rupal_rollback` installs a module that is already there, changes
    `system.site` and then sets an invalid `system.logging:error_level`: both sides refuse it
    with the validation message and roll back (the delta is the checkpoint and
    `config_snapshot`).
  - Nested UUIDs that each site generates (image effects, navigation components, the config
    copied into `config_snapshot`) are numbered in order of appearance at compare time, per
    value, when only one side has them.
  - Last run: 23/23 step deltas equal on every compared part (config, key_value, menu_tree,
    tables, content rows: 29/29 in `rupal_test`, 210/210 `config_snapshot` rows in
    `rupal_rollback`); 5/5 refusal messages equal (`example`, `rupal_rollback` and the three bad
    recipes).
- `RCP_EACH=1 recipe_parity.sh golden|<rupal binary>` is Drupal's own check
  (`GenericRecipeTestBase::testRecipeCanBeApplied()`): each of the 21 core recipes on a fresh
  minimal site (a restored dump of one `drush site:install minimal`, files directory included),
  applied twice; goldens in `tests/fixtures/recipes-golden/each/` (`<name>.json` for the first
  apply, `<name>.again.json` for the second, `<name>.txt` for a refusal). `RCP_ONLY_EACH="a b"`
  runs some recipes only.
  - Last run (2026-12-05): 21/21 recipes apply on a fresh minimal site; 20/21 apply twice, and
    `example`'s second apply is refused by both sides with the same message (`text.settings` was
    changed by its own `simpleConfigUpdate`, so the strict import check fails; PHP has no
    `GenericTest` for `example`); 42/42 deltas equal to drush (286 config objects added or
    changed, 631 `key_value` entries).
