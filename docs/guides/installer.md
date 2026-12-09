# Installer: `rupal site:install`

Crate: `rupal-installer`. Command: `rupal site:install` in `rupal-cli`.
Entity table schema: `rupal_entity::storage_schema` (port of
`SqlContentEntityStorageSchema::getEntitySchema()`).

## Use

```sh
rupal site:install <minimal|standard> --db-url mysql://root:root@127.0.0.1:<port>/<empty db> \
  --site-name Rupal --account-name admin --account-pass admin
```

The database must be empty (no `config` table). Without `--db-url` the database of the
settings (`--settings`, `RUPAL_DATABASE_URL`) is used. No Drupal root is read (the
`--drupal-root` option is gone; the extensions are the declared ones, and `media`'s type
icons are Rupal's own). The default config (`install`, `optional`), the config schema and the
update facts (schema versions, existing post updates) come from the crates (`default_config/<extension>.yml`, `config_schema!`, the `rupal_update` registrations); a core
extension whose crate is not linked is an install error. Then `rupal serve` and PHP Drupal
(with a `settings.php` that points to the database) both run on it.

**Rupal's defaults.** Without `--drupal-defaults` (`InstallOptions::defaults`
= `Defaults::Rupal`) the install differs from `drush site:install` in three points:
`install_profile_themes` installs the Rupal themes (`rupal_themes()`: `rupal_base`,
`rupal_admin`) instead of the profile's `themes` (`default_admin`, `stark`); the profile's
`config/install` objects that depend on a theme that is not installed are left out
(`block.block.default_admin_login`, `block.block.stark_*`); after the profile,
`install_rupal_defaults()` writes the profile's `rupal` default config (`standard`: the
`article` and `page` content types with their fields and displays, the content editor's
permissions for them), the Rupal themes' block placements (`rupal_template::block_configs()`,
a block whose module or menu is missing is left out) and `system.theme` (`RUPAL_DEFAULT_THEME`,
`RUPAL_ADMIN_THEME`). PHP Drupal does not boot on such a database (it has no Rupal theme): the
PHP-boots check (`boot_check.sh`), the goldens (`tests/parity.rs`), `site_install.rs` and the
`pm_*.sh` scripts use `--drupal-defaults`. Proof: `crates/rupal-cli/tests/rupal_defaults.rs`
(both profiles, `config:inspect` 0 violations).

## Steps (`install.core.inc`)

| PHP step | Rust |
|---|---|
| `install_base_system` | `config` table, `core/config/install`, `core.extension.profile` |
| `install_profile_modules` | `ExtensionList::profile_modules()`: PHP's order (`install_profile_info()` list, driver module first, `requires` appended, required modules first, descending graph weight of `buildModuleDependencies()` over all core modules); `install_batches()`: groups of 20; `Installer::install_modules()` each batch |
| `ModuleInstaller::doInstall()` | per batch: `core.extension` with all its modules, `modules::hook_schema()` of each, entity type tables of each (`schema::entity_type_tables()`), simple config + `system.schema` of each, then per module its config entities + `modules::hook_install()`; `post_update` of the batch (module name order) |
| `install_profile_themes` | `core.extension.theme`, the theme's post updates, theme `config/install` (Rupal's defaults: the Rupal themes) |
| `install_install_profile` | `installOptionalConfig()` (candidates in `getAllFolders()` order, sorted, `validateDependencies()`, sorted again), then the profile (weight 1000) |
| `install_configure_form` | `system.site` name and mail, `system.date` time zone, `update` module and `update.settings` e-mail, user 1 (argon2id hash, the `is_admin` roles) |
| `install_finished` | `router` and `menu_tree` tables (`router` rows: PHP runtime data), state `install_task`, `install_time`, `system.profile.files`; `rupal site:install` (CLI) then writes the `menu_tree` rows of the menu link rebuild (`HttpSite::rebuild_menu_tree()`) |

Config objects go through `ConfigInstaller::create_configuration()`: dependency order
(`ConfigDependencyManager::sort_all()`), `_core.default_config_hash`
(`Crypt::hashBase64(serialize($data))`), config entities through `ConfigEntityStorage::save()`
(UUID, `toArray()` order, schema cast) and `config.entity.key_store.<type>` rows, simple
config through `Config::save()` (schema cast).

A config entity that exists already (the profile's copy of `user.role.*`) is updated, not
created. A new `field.storage.*` creates its dedicated tables
(`schema::field_storage_tables()`), a new `field.field.*` its
`entity.definitions.bundle_field_map` entry, a new `language.content_settings.*` with content
translation enabled the `content_translation_*` columns of its entity type
(`rupal_field::content_translation::settings_saved()`, PHP's `languageContentSettingsInsert()`;
`demo_umami` gets them on node, media, terms and content blocks like PHP; the
configuration importer and recipe config actions call it on updates too; revision 8: the columns
are the installed state of the metadata fields on a Rupal-installed site, so the demo content and
later saves fill them like PHP). The installer's config storage is
`DatabaseStorage::without_caches()`: no `cache_config` rows, no cache tag invalidation (PHP's
installer has memory cache backends).

`key_value` rows of the install are PHP `serialize()` data (`KeyValueWriter`): PHP Drupal
must read them to boot; Rupal reads them through the fallback.

Module install data in `modules.rs` / `hook_schema_data.rs` (a `Lit` declaration): `hook_schema()` of node, user, dblog,
file, layout_builder; `hook_install()` of system, user, node, views (weight 10), standard (state
`standard.show_welcome`). Storage schema overrides: `rupal_entity::storage_schema` (node, user,
path_alias, block_content, file, menu_link_content, taxonomy_term with `taxonomy_index`) and
`schema::term_parent_index()`.

## Tests and goldens

| File | What |
|---|---|
| `tests/fixtures/generate.sh` | Installs PHP minimal with drush into scratch database `inst_php` (`--sites-subdir=inst-php`), writes `minimal.mysql.json` (`dump.php`) and `schemas.json` (`schemas.php`); `tests/parity.rs` compares `src/hook_schema_data.rs` with them |
| `tests/fixtures/generate.sh standard` | The same for `standard`: database `std_php`, site `std-php`, `standard.mysql.json`, `schemas.standard.json` (the `file` and `layout_builder` schema that `declared_hook_schema_matches_php` compares) |
| `tests/fixtures/db.sh` | `reset`/`drop`/`dump` of `inst_*` and `std_*` scratch databases in the DDEV MySQL |
| `tests/parity.rs` `entity_type_tables_match_php` | Offline: the 9 tables of node, user, path_alias equal PHP `getEntitySchema()` + dedicated tables |
| `tests/parity.rs` `standard_entity_type_tables_match_php` | Offline: the 25 entity tables of the 7 standard entity types (not the configurable field tables) |
| `tests/parity.rs` `standard_module_order_matches_php` | Offline (Drupal source): module order and batches of `install_profile_modules()` |
| `tests/parity.rs` `install_matches_php_golden` | Live (`RUPAL_INST_DB_URL=mysql://root:root@127.0.0.1:<port>/inst_rust`, `RUPAL_DRUPAL_ROOT`): DDL, config, key_value, users, counts with the masks below |
| `tests/parity.rs` `install_standard_matches_php_golden` | Live (`RUPAL_INST_STD_DB_URL=mysql://root:root@127.0.0.1:<port>/std_rust`): the same for `standard`, plus `user__roles` |
| `crates/rupal-cli/tests/site_install.rs` | Live (`RUPAL_INST_STD_DB_URL`): `rupal site:install standard`, the 66 `menu_tree` rows equal PHP's |
| `tests/fixtures/ct_columns.sh golden\|<rupal binary>\|cleanup` | The `content_translation_*` columns: `SHOW CREATE TABLE` of every table with such a column (`ct_ddl.py`) after `site:install demo_umami` (8 tables) and on `standard` after the recipes `ct_alterable`/`ct_enable` and `pm:install content_translation` (`node_field_data`, `node_field_revision`); goldens `tests/fixtures/ct_columns/*.json`, also read by `crates/rupal-cli/tests/content_translation_columns.rs` and `content_language_settings.rs` |
| `tests/fixtures/boot_check.sh <rupal binary> [root] [profile]` | Acceptance: Rupal login on the installed database; PHP `drush status`, `drush cr`, `GET /` (minimal 200, standard 403 like PHP), `user.auth`, prints `needsUpdates()` |

The DDEV MySQL port: `docker port ddev-rupal-ref-db 3306`.

Masks: top-level `uuid` of config; `uuid:*` keys of `config.entity.key_store.*`; state
`system.cron_key` (length), `install_time`, `asset.css_js_query_string` (type); user `uuid`,
password salt (the hash must verify and have the same parameters), `created`/`changed`.
Listed gaps (the test fails if they change): `entity.definitions.installed`,
`entity.storage_schema.sql`, `hook_data`, state `router.path_roots`,
`routing.menu_masks.router` (standard also `views.view_route_names`), rows of `router`,
`menu_tree`, `watchdog`. Not written either: the `public://styles` directory of
`image_install()`.

Compare DDL in a session with `sql_mode = ''`: Rupal's connections use `ANSI` mode, and MySQL
then prints `SHOW CREATE TABLE` with double quotes and without table options.

## Module install and uninstall on an installed site

`module_installer::install()` reuses `Installer::install_modules()` with `runtime: true`
(optional config of the module and `SiteOptional` config after each group) on the site's
`core.extension`, profile and themes; `module_installer::uninstall()` is
`ModuleInstaller::uninstall()` with the ported validators. CLI: `rupal pm:install`,
`rupal pm:uninstall`; guide: [module-model.md](module-model.md).

| File | What |
|---|---|
| `tests/fixtures/pm_parity.sh golden` | PHP scratch site `pm-php` (database `pm_php`): `drush si minimal`, then `pm:install menu_ui`, refused uninstall (custom menu link), `pm:uninstall menu_ui menu_link_content link`, `pm:install language`, `pm:uninstall language`, refused install of a missing module; writes `tests/fixtures/pm/*.json` (deltas) and `*.txt` (messages) |
| `tests/fixtures/pm_parity.sh <rupal binary>` | The same with `rupal site:install minimal` and `rupal pm:*` on `pm_rust`; compares each delta (`pm_delta.py compare`) and both messages |
| `tests/fixtures/pm_delta.py` | Delta of two `dump.php` dumps: tables (DDL), config (top-level `uuid` masked), `key_value` (key store UUID keys by value), `menu_tree` rows; runtime tables and collections as information |
| `tests/fixtures/pm_live.sh <rupal binary>` | `rupal serve` on `pm_rust` while `pm:*` run in another process: routes 404 → 200 → 404, same process |
| `tests/fixtures/pm_form.sh <url> <module>` | The `/admin/modules` form on a scratch site |

## Cleanup

`db.sh drop inst_php`, `db.sh drop inst_rust` (`std_php`, `std_rust`, `pm_php`, `pm_rust`;
`ct_columns.sh cleanup` drops its own); remove
`web/sites/inst-php`, `web/sites/inst-rust` (`std-php`, `std-rust`, `pm-php`) of the reference project
(and `web/sites/sites.php` if drush created it).

## Journeys on a standard scratch site

The phase 5 journey scripts take a `Host` header and a scratch database:
`JOURNEY_HOST=std-php` (PHP: `http://127.0.0.1:<docker port ddev-rupal-ref-web 80>`), for Rupal
`rupal serve` on `std_rust` with `--settings web/sites/std-rust/settings.php` (written by
`boot_check.sh ... standard`) and `JOURNEY_HOST=std-rust`; Field UI rows: `FUI_DB_NAME=std_php`
(or `std_rust`), `FUI_DB_USER=root`; block and menu rows: `JOURNEY_DRUSH_URI=http://std-php`.
Results.
