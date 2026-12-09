# Menu system: menu links, menu tree, local tasks and actions, breadcrumbs, admin pages

Crates: `rupal-menu` (data and algorithms), `rupal-page` (`MenuContext`, tabs and actions
blocks, `MenuPreprocess`), `modules/system` (`admin`: admin overview controllers and
preprocess), `rupal-http` (`menu.rs`: definitions at boot, route access for menu links).
PHP source: `core/lib/Drupal/Core/Menu/*`, `core/lib/Drupal/Core/Breadcrumb`,
`core/modules/system/src/{PathBasedBreadcrumbBuilder.php,SystemManager.php,Controller/SystemController.php,Access/SystemAdminMenuBlockAccessCheck.php,Theme/SystemAdminThemePreprocess.php}`.

## API

```rust
use rupal_menu::links::{discover, rebuild_rows, load_rows, DiscoveryInput};
use rupal_menu::tree::{check_access, generate_index_and_sort, flatten, link_url, LinkContext};
use rupal_menu::{MenuTreeParameters, MenuTreeStorage};

let defs = discover(&DiscoveryInput { extensions, node_types, route_exists, static_overrides, menu_link_content })?;
let rows = rebuild_rows(&defs);                      // MenuTreeStorage::rebuild() on an empty table
let storage = MenuTreeStorage::new(load_rows(&conn).await?);   // the menu_tree rows of the site
let params = MenuTreeParameters::default().root("system.admin").exclude_root().top_level_only().only_enabled_links();
let mut tree = storage.load_tree("", &params);       // MenuLinkTree::load()
check_access(&mut tree, &access)?;                   // menu.default_tree_manipulators:checkAccess
let tree = generate_index_and_sort(tree, &LinkContext { authenticated: true });
let tasks = LocalTaskManager::new(local_task_definitions(&extensions, &themes, "default_admin")?);
let levels = tasks.tasks("system.admin", &raw_parameters, &route_variables);   // getLocalTasksForRoute()
let crumbs = rupal_menu::breadcrumb::path_based("/admin/structure", front, false, "/", &env)?;
```

| PHP | Rupal |
|---|---|
| `YamlDiscovery('links.menu')` + `title_context`/`description_context` | `links::yaml_definitions`, `links::translatable` (`Title::Translatable`) |
| `hook_menu_links_discovered_alter()` | editor, navigation (`NavigationContentLinks`: content links, node type create links, route existence check), dblog (search) |
| `MenuLinkContentDeriver`, `MenuLinkContent::getPluginDefinition()` (`Url::fromUri()` of the link: `internal:` through the path validator with `_raw_variables`, `entity:`, `route:`, `base:`, external; link options) | `content::rediscovered_definitions()` (the `rediscover = 1` entities) into `DiscoveryInput::menu_link_content`; `content::plugin_definition()` (also the entity's `postSave()` in `rupal-module-menu-link-content`) |
| `ViewsMenuLink` deriver | no derivatives (no view with a menu link on the reference site) |
| `processDefinition()` defaults, provider check, `StaticMenuLinkOverrides` | `MenuLinkDefinition::new`, `discover()` |
| `MenuTreeStorage::rebuild()` (`saveRecursive`, `findParent`, `setParents`, `updateParentalStatus`, orphans) | `rebuild_rows()`: an empty table, rows in memory, `mlid` in save order |
| `MenuTreeStorage::rebuild()` on a table with rows (`doSave()` with the preloaded originals, `findParent()` in the table, `moveChildren()`, `purgeMultiple()`) | `links::write_rebuild_in_place(conn, definitions)` (`src/rebuild.rs`: PHP's algorithm on the rows in memory, then the inserts, updates, deletes); `HttpSite::rebuild_menu_links()`, called by `rupal cache:rebuild`, `pm:install`/`pm:uninstall`, `site:install` and the site swap. Golden: `crates/rupal-cli/tests/menu_rebuild.rs` (77/77 rows equal to `drush cr`, `menu_link_content` links included) |
| `menu_tree` serialized columns (`TranslatableMarkup` objects, `asort()` of route parameters, `route_param_key`) | `MenuTreeRow::serialized()`, `route_param_key()` |
| `loadTreeData()`, `doBuildTreeData()`, `treeDataRecursive()` | `MenuTreeStorage::load_tree()` |
| `loadByRoute()`, `MenuActiveTrail::getActiveLink()` | `MenuTreeStorage::load_by_route()` |
| `DefaultMenuLinkTreeManipulators` | `check_access` (inaccessible links lose their subtree), `generate_index_and_sort` (`(50000+weight) title id`, byte order), `flatten` |
| `MenuLinkBase::getUrlObject()`, `LoginLogoutMenuLink` | `link_url`, `link_title`, `link_route_name` |
| `SystemAdminMenuBlockAccessCheck` (`_access_admin_menu_block_page`, `_access_admin_overview_page`) | `tree::admin_menu_block_access` |
| `LocalTaskManager::getDefinitions()` (micro weights `+= n * 1e-6`), `getLocalTasksForRoute()`, `isRouteActive()`, `LocalTaskDefault::getRouteParameters()/getWeight()/getOptions()` | `tasks::local_task_definitions`, `LocalTaskManager::tasks` |
| `ThemeLocalTask` derivers of system and block | ported |
| field_ui, layout_builder, views, entity version history, bundle permission derivers (+ the `local_tasks_alter` of node, views, field_ui) | declared: `crates/rupal-menu/src/derived_data.rs` (a `Lit` declaration drafted from the golden fixture `tests/fixtures/menu.json`; `tests/golden.rs` checks it) |
| `LocalActionManager::getActionsForRoute()` | `tasks::actions_for_route` |
| `PathBasedBreadcrumbBuilder::build()` | `breadcrumb::path_based` with a `BreadcrumbEnv` (match, access, title). rupal-http's env skips a parent whose entity does not exist (`ParamNotConvertedException`), checks the parents' `_entity_access` (computed per page, `page.rs` `menu_context()`) and labels their entities: the 403/404 pages under entity paths (`crates/rupal-cli/tests/exception_pages.rs`) |
| `BreadcrumbManager::build()` (builders by priority: `TermBreadcrumbBuilder` 1002, `HelpBreadcrumbBuilder` 900, path-based 0; `applies()` adds `route`), `hook_system_breadcrumb_alter()` of layout_builder and menu_ui, `Breadcrumb` cacheability | `breadcrumb::build` with `BuilderFacts` (term ancestors, help, layout_builder defaults, menu of a link) and the env's `access_contexts`/`route_url`; the result is a `Breadcrumb` (links, contexts, tags). rupal-http fills the facts (`src/breadcrumb.rs`); the `system_breadcrumb_block` and the navigation top bar read `ctx.breadcrumb` |

## Page integration

- `rupal-http` builds the local task and action definitions at boot (`menu::boot_definitions`)
  and, per HTML page, a `rupal_page::MenuContext` (all `menu_tree` rows, `MenuAccess` = route
  access of the current user, raw parameters of the route match).
- `MenuAccess` runs `access::check_route()` for a route, with `SystemAdminMenuBlockAccessCheck`
  and the ported `_custom_access` callable (`WelcomeController::access`: state
  `standard.show_welcome`) and `_layout_builder_access` for the navigation section storage.
  A route with another unported check is "not implemented" (the page is 501).
- `AccessRouteAlterSubscriber` is ported in `rupal-http/src/routes.rs`.
- Blocks: `local_tasks_block` (levels with more than one visible tab), `local_actions_block`
  (`rupal-page/src/blocks.rs`); `help_block` is empty unless a core module's `hook_help()`
  answers the route (`HELP_ROUTES`, then 501).
- Controllers (`modules/system/src/admin.rs`): `SystemController::systemAdminMenuBlockPage`
  (`system.admin`, `system.admin_structure`, ...) and `SystemController::overview`
  (`system.admin_config`). Preprocess: `SystemAdminThemePreprocess` (`admin_block_content`,
  `admin_page` with the compact link), default_admin `admin_block`, `admin_block_content`,
  `MenuPreprocess` + default_admin `menu_local_task(s)`, `menu_local_action` (rupal-page).
  Modules register preprocess callbacks with the hook `rupal_page::hooks::RegisterPreprocess`.

## Golden data and counts

`crates/rupal-menu/tests/fixtures/generate.sh` (read-only on the reference site; uid 1 via
`account_switcher`): `menu.json` and the `*.links.*.yml` files of the enabled extensions.
`cargo test -p rupal-menu --test golden` (2026-12-02, standard profile, MySQL):

| Check | Result |
|---|---|
| Menu link definitions (`getDefinitions()`) | 66/66 (menu, parent, route, title, description, weight, provider, class) |
| `menu_tree` rows of `rebuild()` vs the table | 66/66 rows, every column except `mlid` (materialized path compared as plugin IDs), serialized columns byte-equal |
| Local task definitions | 120/120 (ids, order, route, base route, parent, title, micro weights) |
| Local action definitions | 25/25 |
| Local tasks per path (levels 0 and 1, ids and active flag) | 48/48 paths |
| Local actions per path | 48/48 paths |
| Breadcrumbs | 39/48 equal, 9 need a `_title_callback` (entity labels, views) and are skipped |
| Admin blocks (`getAdminBlock()` of 5 links: keys, titles, descriptions, URLs) | 5/5 |

The reference `menu_tree` has the `mlid` values of the install history (modules installed one
by one); a rebuild on an empty table numbers links in save order, so rows are compared by ID.

## Admin pages (uid 1)

`parity/scenarios-html/020-admin-pages.yml`: `/admin`, `/admin/structure`, `/admin/config`.
Rupal logs in with `rupal serve --debug-login` (`rupal-parity capture --login rupal-debug`,
which also works for full captures now). On 2026-12-02 all three pages are 200 and the main
canvas (`<div class="page-wrapper dialog-off-canvas-main-canvas">`: page title, primary tabs,
messages, help region, admin blocks, compact link, panels) is **equal to PHP on 3/3 pages**
after normalization. At that time the full page still differed, for the reasons below. The
first four rows are fixed since then: navigation and contextual, BigPipe and the
JS settings alters (rupal-page `js_settings_alter()`). `scripts/parity-html-admin.sh` now
reports "No differences" on the admin pages (parity reruns).

| Difference (first run) | Reason (first run) |
|---|---|
| `page_top` admin sidebar (`navigation` module top bar and menus), `body` classes from navigation | navigation module not ported |
| BigPipe `<noscript>` refresh and placeholder scripts | BigPipe is not in the page pipeline (logged-in pages only) |
| CSS/JS of navigation, contextual, `default_admin/navigation`, `drupal.nav-tabs` order | the libraries those modules attach; contextual links (`contextual` module: `hook_page_attachments`, `data-contextual-id`) not ported |
| `drupalSettings`: `path`, `contextual`, `default_admin` colors order and `dark_mode` | `system_js_settings_alter()` path settings for authenticated pages and the admin theme settings of logged-in users are not ported |
| `/admin/config` status report error message | `SystemManager::checkRequirements()` not ported: Rupal assumes no requirement errors |

## Messenger and pager

| PHP | Rupal |
|---|---|
| `messenger` (`Messenger`: `addMessage()` without repeats, `all()`, `deleteAll()`, `deleteByType()`) on the session flash bag `_symfony_flashes` | `rupal_session::messenger::Messenger` (`Message::Plain` escaped, `Message::Markup` as is; stored as a string or `{"__markup": ...}`) |
| Form API messenger | `rupal_form::SessionMessenger` (implements `rupal_form::Messenger`; `MemoryMessenger` is the default of `FormBuilder`; the form pages pass the session messenger, `rupal_page::form::form_context()`) |
| `StatusMessages::renderMessages()` (lazy builder of `status_messages`) | `rupal-page` `render_messages()`: the page takes the messages of the session (`deleteAll()`) into `PageContext::messages` |
| `pager.manager`, `pager.parameters`, `Pager` | `rupal_page::pager::{PagerManager, Pager}` (`?page=a,b` per element, clamped current page, `getUpdatedParameters()`) |
| `PagerPreprocess::preprocessPager()` | `pager::pager_items()` + the registered preprocess (`items`, `current`, `ellipses`, `heading_id`, `pagination_heading_level`) |

Golden: `crates/rupal-page/tests/fixtures/pager.php` (12 cases: totals, limits, out-of-range and
negative pages, quantities, two pager elements, extra query arguments) → `pager.json`;
`cargo test -p rupal-page --test pager`: 12/12. `crates/rupal-page/tests/fixtures/messages.php` →
`messages.html` (status, error, warning; strings and markup; default_admin template): the
messages block of `/admin` after `GET /_rupal/debug/message?type=...&text=...[&markup=1]`
(debug login only) is equal to it after whitespace normalization, and the next request has no
messages (flash bag emptied). The `pager` element type (`Pager::preRenderPager`) is not
registered: Views renders its pagers with `#theme pager` directly
(`modules/views/src/render.rs`); other controllers that need a pager are not ported.

## Menu blocks (`rupal_menu::block`, `modules/system`)

`SystemMenuBlock::build()`: `MenuBlockConfig` (`level`, `depth`, `expand_all_items`,
`ignore_active_trail`; `shouldSetActiveTrail()`, cache context
`route.menu_active_trails:<menu>`, tag `config:system.menu.<menu>`), the active trail
(`MenuTreeStorage::active_trail_ids()`: first enabled link of the route, `<front>` links on the
front page, `getRootPathIds()` deepest first, then `''`), `getExpanded()`
(`MenuTreeStorage::expanded()`), level > 1 roots from the trail, `checkAccess` with the URL
object's route (`check_url_access`: the account menu's `LoginLogoutMenuLink` checks
`user.login` for anonymous users) and `build_items()` (`MenuLinkTree::buildItems()`).
`rupal_module_system::blocks::menu_build()` makes the `#theme menu__<menu>` render array.

Golden: `crates/rupal-menu/tests/fixtures/menu_block.{php,json}` (reference site, anonymous,
read-only: 3 routes × main/account/footer × 5 configurations): `system_menu_block_matches_php`
checks contexts, tags, trail, items and `#cache` (45 cases);
`modules/system/tests/menu_block_html.rs` renders each build under default_admin and compares
the HTML with PHP's `renderInIsolation()`. The reference site's main menu has one link and the
footer menu none, so deeper trees are covered only by the shared tree code (`load_tree`).

## Gaps

- Title callbacks for breadcrumbs (other than entity labels); the access result cacheability
  of parent routes is derived from the requirement keys (`_permission` and other checks:
  `user.permissions`, `_user_is_logged_in`: `user.roles:authenticated`), not from the
  access checks themselves. A parent route without a title gives no link (PHP
  `isset($title)`; the old `ucfirst` fallback was Drupal 7's).
- `system_menu_block` has no deriver: menus are config entities and a deriver has no config
  service, so a placed `system_menu_block:<menu>` is not found and fails when its page prints
  it. The access results' cacheability is not collected into the menu build (the route
  access checker returns a boolean); only the links' own contexts (`LoginLogoutMenuLink`) are.
- Contextual links (`*.links.contextual.yml`), `hook_menu_local_tasks_alter()`,
  `hook_menu_local_actions_alter()`, `LocalActionWithDestination`.
- Menu link writes (`MenuTreeStorage::save()`, rebuild into the table, `menu_link_content` CRUD).
- Recorded derivatives stand in for field_ui, layout_builder, views and the entity derivers until
  those modules are ported.

## Writes

`links::save_link()` / `links::delete_link()` write one `menu_tree` row like
`MenuTreeStorage::save()` / `delete()` (`addDefinition()`, `updateDefinition()`,
`removeDefinition()` of a `menu_link_content` link): the mlid of an existing row is kept, the
materialized path comes from the parent row, the parent's `has_children` is updated and
`config:system.menu.<menu>` is invalidated. `moveChildren()` and a full rebuild are not
written. Menu admin pages: `docs/guides/modules/menu_ui.md`.
