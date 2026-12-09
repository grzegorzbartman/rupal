# Theme system: registry, suggestions, preprocess, theme manager

Crate: `rupal-theme` (with `rupal-render` for the `ThemeManager` trait, `rupal-twig` for templates,
`rupal-routing` for `Url` objects in variables and links).
PHP source: `core/lib/Drupal/Core/Theme/` of Drupal 12.0.0-rc1 (`Registry`, `ThemeManager`,
`ThemePreprocess`, `ThemeNegotiator`, `ThemeInitialization`), `core/includes/theme.inc`
(`drupal_find_theme_templates()`), `Template/TwigThemeEngine`, `Template/Loader/ThemeRegistryLoader`,
`Form/FormPreprocess`, `Field/FieldPreprocess`, `Render/Element/Link`, `Utility/LinkGenerator`, and the
theme hooks of the modules `system`, `block`, `user`, `help`, `menu_ui`, `contextual` and the theme
`default_admin`.


## API

```rust
use rupal_theme::*;

// 1. Registry::build() from the hook_theme() registrations (data, not reflection).
//    Each module crate registers its data at link time:
//      rupal_theme::register_extension_theme!(module "node", registration);
//      fn registration() -> ExtensionTheme { ExtensionTheme { hooks, preprocess, registry_alter } }
let input = hook_theme::RegistrySources {
    modules: vec![ExtensionPath { name: "system".into(), path: "core/modules/system".into() }, /* module order */],
    engine: Some("twig".into()),
    base_themes: vec![],               // root first
    theme: Some(ThemeSource {
        name: "default_admin".into(),
        path: "core/themes/default_admin".into(),
        templates: discover_templates(&drupal_root, "core/themes/default_admin"),
    }),
}
.input()?;                             // RegistryInput; Err on two registrations of one extension
let registry = Registry::build(&input);
registry.get("block");                 // Option<ThemeHook>: arguments, template, path, base hook,
                                       // initial preprocess, preprocess functions, type, ...

// 2. The theme manager of rupal-render.
let theme = TwigThemeManager::new(active_theme, registry, drupal_root, extension_paths, module_list)
    .with_urls(|url| generator.to_string(url).ok())             // Url::toString(TRUE)
    .with_internal_paths(|url| /* UrlGenerator::path_from_route */ None);
let mut callbacks = rupal_render::CallbackRegistry::with_core();
theme.register_link_callbacks(&mut callbacks);                   // #type link with #url
let theme = std::sync::Arc::new(theme);
let renderer = rupal_render::Renderer::builder().callbacks(callbacks).theme(theme.clone()).build();

// 3. Theme negotiation.
let name = negotiate_theme(&[&AdminNegotiator { config: config.clone(), may_view_admin_theme }], Some(&route), &config);
```

## Registry inputs: `hook_theme()` registrations

`rupal_theme::hook_theme`:

| Type | PHP |
|---|---|
| `ThemeHookDef::new("block").render_element("elements").initial_preprocess("...")` | one entry of `hook_theme()`; the builder keeps the key order of the PHP source |
| `ExtensionTheme { hooks, preprocess, registry_alter }` | `hook_theme()`, the `preprocess`/`preprocess_HOOK` hooks the extension implements (without its prefix), `hook_theme_registry_alter()` |
| `register_extension_theme!(module "x", f)` / `(theme "x", f)` | the module handler and theme handler finding the implementations |
| `hook_theme::core::common_elements()` | `ThemeCommonElements::commonElements()` (system's `hook_theme()` returns it first) |
| `RegistrySources::input()` | `Registry::build()` inputs: module preprocess lists in module order, suggestion preprocess candidates (`getPrefixGroupedUserFunctions()`) and `preprocess_for_suggestions` of all registrations |

Who registers: `modules/{system,block,node,filter,image,link,user}/src/hook_theme.rs`. Stand-ins for
modules without a `hook_theme.rs` (announcements_feed, big_pipe, block_content, ckeditor5, contextual,
field_ui, file, help, layout_builder, layout_discovery, menu_ui, navigation, standard, taxonomy,
views, views_ui; some of them have a crate now, but their theme data is still a stand-in) and for
the themes default_admin and stark are in `crates/rupal-theme/src/hook_theme/recorded.rs`. When a module gets a crate, move its part to
`modules/<name>/src/hook_theme.rs`
(two registrations of one extension are an error). A module without a registration has no
`hook_theme()`. The registration files were generated once from the PHP fixture by
`crates/rupal-theme/tests/fixtures/gen_hook_theme.py` (like rupal-entity's `gen_definitions.py`)
and are edited by hand from now on. `rupal-page` builds the registry of the default theme from
the registrations of the enabled modules at boot; the binary must link the module crates
(`link_modules!`), and a test binary links them with `use rupal_module_x as _;`.

## Registry build (same as PHP)

`Registry::build()` works on PHP arrays (`PhpArray`), because each step is a PHP array function and
the result keeps PHP's keys and order:

1. `preprocess invokes` (function => module/theme + hook) and `global preprocess`
   (`collectModulePreprocess('preprocess')`) come first.
2. `processExtension()` for each module (`hook_theme()` result): `type`, `theme path`, default
   `template` (`strtr($hook, '_', '-')`), `path` (`<extension>/templates`), `incomplete preprocess
   functions` for hooks with a base hook, `variables`/`render element`/`pattern`/`base hook` inherited
   from an earlier definition, `preprocess functions` = module `preprocess_HOOK` implementations
   (themes: `<theme>_preprocess` and `<theme>_preprocess_HOOK` from `theme_hook_list`), merged with
   `NestedArray::mergeDeep()` (lists are appended, so duplicates appear and later `array_unique()`
   leaves integer gaps: `{"0":..,"1":..,"2":..,"3":..,"8":"default_admin_preprocess_block"}`).
3. For each base theme (root first) and then the theme: the engine step (the engine name, `twig`, is
   the extension name: it never has theme preprocess implementations) with
   `drupal_find_theme_templates()` on the theme's template files, then the theme's own
   `hook_theme()`, then "themes have variable preprocessors even without a template" for every hook.
4. `postProcessExtension()`: suggestion preprocess functions (`node_preprocess_field__node`) by
   suggestion level, `completeSuggestion()` (base hook preprocess functions inherited), `array_unique()`.
5. Module alters, then theme alters (`hook_theme_registry_alter()`), then empty `preprocess functions`
   are removed.

Template discovery: `discover_templates()` walks the theme folder in `read_dir` order (PHP
`scanDirectory()` does not sort); a file name seen twice keeps its first position.
`find_theme_templates()` matches files to hooks by name and by `template`, and makes suggestion
entries (`block--system-menu-block.html.twig` => `block__system_menu_block` with `base hook`).
Sub-theme template paths are skipped (`subtheme_paths` argument).

## Rendering (`TwigThemeManager::render`, same as `ThemeManager::render()`)

1. Hook lookup: the hook, else the hook without its last `__part` (repeated). Not found: `Ok(None)`
   (PHP `FALSE`; the renderer renders the children).
2. Variables: `variables` hooks take each `#name` property of the element; `render element` hooks get
   the element under its name with `#render_children`. Then the hook defaults, `theme_hook_original`.
3. Suggestions (`SuggestionsRegistry`): module `hook_theme_suggestions_HOOK()` (module order), the hook
   itself when it has a base hook, then module alters (`theme_suggestions` and
   `theme_suggestions_HOOK`, per module), then theme alters. The last suggestion in the registry wins.
   Ported: system (`region`, `field`), block (`block`), default_admin alters (`details`,
   `form_element`, `table`). Not ported: `html`/`page` (current path), node, taxonomy, media, views,
   layout_builder, block_content.
4. Default variables (`attributes`, `title_attributes`, `content_attributes`, `title_prefix`,
   `title_suffix`, `db_is_active`, `is_admin`, `logged_in`, `directory`), `#attributes` of the
   element merged into `attributes`.
5. `initial preprocess`, then `preprocess functions`; the global preprocess functions run before the
   first function whose name does not start with `template_` (or after all).
6. `#attached`/`#cache` in the variables bubble (rendered like a render array, `#cache.keys` removed).
7. `attributes`, `title_attributes`, `content_attributes` become `Attribute` objects (a NULL value
   stays NULL).
8. The template is `path/template.html.twig` of the chosen registry entry, rendered by rupal-twig.

Template values: `Markup` => safe string, `Attribute` => `rupal_twig::Attribute`, `Url` =>
`rupal_twig::Url` (generated string). A PHP array (a render array too) is a `PhpArrayValue`: a map
or a list for the template whose items are converted when read (once, so an `Attribute` item is
one object, like a PHP handle). `|without`, loops, `is empty`, `|length`, `|keys` work on it as on
any array (rupal-twig's own filters). Templates are loaded by path, by `@extension/file` or by
name through the registry (`ThemeRegistryLoader`).

Memory: a render array is copied at every step (element to PHP
variables, preprocess, template values, printed array back to an element). `PhpArray` is
copy-on-write like a PHP array (`clone()` shares the entries; a change copies one level), so these
copies are cheap; do not replace them with a structure that deep-copies. The converter of a render
owns the host map (`Url` and recorded objects by address); the template arrays it makes keep it
weakly (`Hosts::Weak`). A strong reference from an array is a cycle (host map → `LinkUrl` →
attribute array → converter → host map) that leaks the render's URL generator and with it the route
table of the site. Tests: `values::tests` (`render_path_shares_nested_arrays`,
`host_objects_do_not_keep_the_render_alive`), `crates/rupal-cli/tests/live_site_swap.rs`.

The template bridge (`src/bridge.rs`, decision 0028 R2 and R5): MiniJinja is synchronous, the
renderer is async. `TwigThemeManager::render` runs the template on a template thread and waits for
requests on a channel. A top-level template (a theme call outside any template) takes a thread from
the pool; a nested template (a theme call while the async side renders an array that a template
printed) runs on the SAME thread, inside the callback where that thread waits (the async side finds
the thread in a tokio task-local). So a render uses one thread whatever its nesting depth. The
number of threads that render at once has a limit (`set_template_thread_limit()`, default 8 per CPU
and at least 16; `rupal serve --template-threads N` or `RUPAL_TEMPLATE_THREADS`, 0 = no limit);
more top-level renders wait asynchronously. Only top-level renders take a permit, and nested ones
never need a second thread, so the limit cannot deadlock. `template_thread_stats()` gives the live
and the highest thread count. Rule: do not `tokio::spawn` a render from inside a render (a lazy
builder, a pre-render callback): the spawned task loses the task-local, its templates count as
top-level, and with the limit reached it would wait for a permit that its parent holds.
Two shortcuts: a printed array with only `#markup` or `#plain_text`
renders where the template runs (`rupal_render::render_markup_only()`, no round trip), and a
template is first rendered on the calling tokio worker with a bridge without renderer; the first
call that needs the renderer stops it and the template runs again from the start on a template
thread (the bridge learns which templates stop). `set_inline_templates(false)` turns the second
shortcut off; `TwigThemeManager::bridge_counts()` counts inline renders, stops, thread renders,
round trips, local arrays and in-place renders of that manager's templates (one request; tests
`tests/bridge_inline.rs`, `tests/in_place.rs`). A runtime that renders templates needs worker
stacks like a template thread's (`rupal serve`: 16 MiB).
rupal-twig's embedder callbacks send the requests:

| Template | Callback | What the async side does |
|---|---|---|
| `{{ content }}`, `render_var()`, `|render`, arrays in `|t` arguments | `set_render_callback` | turns the value back into a PHP array (`Converter::to_php`: `Url` and recorded objects by identity, `Attribute`s with their current classes) and returns `Renderer::render()` |
| `attach_library('x')` | `set_attach_library_callback` | renders `['#attached' => ['library' => ['x']]]` at that place |
| `url(route, params, options)` | `set_url_callback` | `['#markup' => $url]` with the URL's cache contexts (`TwigExtension::getUrl()`) |
| `path(route, params, options)` | `set_url_callback` | the relative URL (no metadata) |
| `active_theme()`, `active_theme_path()` | `set_active_theme` | |

Each printed array renders and bubbles at the moment the template prints it (PHP `render_var()`
order), and the template gets the markup back, so `{{ content|render|striptags|trim is not empty }}`
is right. An empty array prints `''` without a round trip. The first renderer error of a printed
array is the error of the template (its kind is kept).

## Ported preprocess callbacks

| Name | Port |
|---|---|
| `ThemePreprocess:preprocessContainer` | full |
| `ThemePreprocess:preprocessItemList` | full (nested lists) |
| `ThemePreprocess:preprocessLinks` | full except `language` (`data-drupal-link-language`) |
| `ThemePreprocess:preprocessTable` | no colgroups, no table sort (`TableSort::header()`) |
| `ThemePreprocess:preprocessRegion` | full |
| `ThemePreprocess:preprocessPage` | no language object; `is_front` (`PathMatcher::isFrontPage()`) and the route's `node` parameter |
| `default_admin_preprocess_page` | no entity edit link, no form actions |
| `FieldPreprocess:preprocessField` | item `_attributes` from the formatter's `ITEM_ATTRIBUTES` |
| `FormPreprocess:preprocessDetails`, `:preprocessFormElement`, `:preprocessFormElementLabel` | full |
| `BlockHooks:preprocessBlock` | full |
| `UserThemeHooks:preprocessUsername` | anonymous account here; real accounts in `modules/node` ([modules/node.md](modules/node.md)) |
| `contextual_preprocess`, `help_`/`menu_ui_`/`user_preprocess_block` | full |
| `system_preprocess_block` | branding and messages blocks not ported (no-op) |
| `default_admin_preprocess_block`/`_links`/`_links__dropbutton`/`_details`/`_form_element`/`_status_messages` | full (details: no description toggle) |
| `default_admin_preprocess_table` | no-op (draggable rows, sortable headers not ported) |

Theme ports: the umami theme (`crates/rupal-page/src/umami.rs`) registers with
`register_extension_theme!(theme "umami", ...)` (no `hook_theme()`; preprocess names without the
theme prefix), its callbacks (`umami_preprocess_*`) in `themes::register_preprocess` and its
suggestion alters in `themes::suggestions`. A preprocess that needs the database
(`preprocessNodeRecipeFull()`) reads a value that a `rupal_page::PagePreload` step computed in
`prepare_page()` (`PageRequest::preloaded`). Magic properties of host objects
(`node.type.entity`) are `TWIG_PROPERTIES` on recorded objects.

Registered stubs (do nothing, listed by `PreprocessRegistry::stubs()`): `ThemePreprocess:preprocessHtml`,
`node_preprocess_html`, `node_preprocess_field__node`, `default_admin_preprocess_html`. A name with
neither a port nor a stub is recorded by `TwigThemeManager::missing_preprocess()`; the render
golden test fails when one is used. Preprocess callbacks read the active theme, its regions, the
enabled modules, the current route name (`with_current_route()`) and the URL generator from
`PreprocessContext`.

Link element: `register_link_callbacks()` replaces `Link::preRenderLink` so that `#url` works
(`LinkGenerator::generate()`: `<nolink>` => `span`, `<button>` => `button type="button"`, external
URLs, `set_active_class` data attributes, the URL's cache contexts first). Not ported: `#ajax`,
`#states`, `hook_link_alter()`, `hreflang`.

## Single-directory components and icons

- `component::ComponentRegistry::discover(root, modules, themes)`: `components/**/<name>.component.yml`
  of the enabled modules and installed themes (with a `<name>.twig`), `.with_active_theme(theme,
  base_themes)`; `find(id)` applies `replaces` (active theme, then base themes, then modules);
  `template(id)` is rupal-twig's component loader; `pre_render_component()` is
  `ComponentElement::preRenderComponent()` (`#attributes` merged into the `attributes` prop,
  `#variant`, `#slots` and children as slots, scalars as `#plain_text`, the generated
  `{% embed %}` inline template). `#propsAlter`/`#slotsAlter` callbacks are an error (not ported).
- `icon::IconPackManager::discover(root, modules, themes)`: `<extension>.icons.yml` packs,
  extractors `path`, `svg` (`extract_svg()`: root attributes without namespaces, child elements
  serialized like `asXML()`), `svg_sprite` (symbol IDs); `IconFinder` globs (`{group}`,
  `{icon_id}`, `sortByExtension()`, URL sources); `get_icon()`, `pre_render_icon()`
  (`Icon::preRenderIcon()`). Icons are cached per pack in memory.
- `TwigThemeManager::with_components()`, `with_icons()`, `register_component_callbacks()`;
  rupal-page sets them for every request from `PageSite` (built once at boot).
- `#type inline_template` renders through `ThemeManager::render_inline_template()`: on the template
  bridge, so printed render arrays (slots, `icon()`) and `attach_library()` bubble into the element.
- Goldens: `tests/fixtures/sdc/generate.sh` → `sdc.json`; `tests/sdc_fixtures.rs` (needs the Drupal
  source, `RUPAL_DRUPAL_ROOT`): 61/61 component and icon renders, 30/30 `icon_test` icons.

## Theme negotiation

`negotiate_theme()` asks the negotiators in order; the first theme wins, else `system.theme:default`.
`AdminNegotiator`: the admin theme on routes with `_admin_route` when the user has
`view the administration theme`.

## Tests and fixtures

`crates/rupal-theme/tests/fixtures/generate.sh` (root, DDEV reference site) runs `generate.php` with
`drush php:script`. The registry is built in a new `Registry` object with memory caches; stark is not
installed on the reference site, its `ActiveTheme` is made from `extension.list.theme`.

| Fixture | Rust test | Result |
|---|---|---|
| `registry.json`: inputs (hook_theme of 20 modules, module preprocess, theme hook list, template files, suggestion candidates) and `theme.registry->get()` | `registry_fixtures.rs` | default_admin 190/190, stark 152/152 entries identical (keys, order, integer keys of preprocess lists), built from the registrations of the module crates and the stand-ins, the module list of the reference site and the theme's template files |
| `render.json`: 85 `#theme`/`#theme_wrappers`/`#type` render arrays per theme, `renderInIsolation()` output, root `#cache`, root `#attached` | `render_fixtures.rs` | default_admin 85/85, stark 85/85 (one default_admin case is a PHP `TypeError`: Rust fails with the same message) |
| `drupal/`: copies of the 76 templates the cases use | | |

The render test uses the registry that Rust builds (not the PHP one), the templates in `drupal/`
and the URL generator on rupal-routing's router table fixture. `concurrent_renders_do_not_deadlock`
runs 24 golden runs at once on a two-worker runtime (the template bridge must not run out of
threads). `bridge_threads.rs` (its own test binary: the thread counters are process-wide) renders a
page of 10 nested `item_list` templates 64 times at once on four workers: with a limit of 4 the
renders queue and finish (at most 4 template threads), without a limit at most 64 template threads
exist (the old pool started 566 process threads for the same test); a render dropped while its
thread waits at depth 10 frees the thread (with a limit of 1 the next render must still finish).

Full pages after the bridge and the registrations (2026-12-02, `rupal serve` with
`RUPAL_HASH_SALT`): `scripts/parity-html.sh` **No differences** (12 pages: error, node and
anonymous user pages); the admin user scenario (`030-user-pages.yml`) as before: 9 of 12 files
equal, the other 3 with an equal `<main>`.

The PHP fixture renders with a request for `/admin` (route `system.admin`) on the request stack:
default_admin's page preprocess reads the route name. The Rust test sets the same route name.

Earlier failing cases are fixed: `theme_array_candidates` (`#theme` lists, rupal-render
`Element::theme_candidates`), `details_closed_description`/`details_no_title` (method call on
NULL, rupal-twig), `item_list_suggestion_registered` (the PHP `TypeError` of default_admin's
`preprocessItemListMediaLibraryAddFormMediaList()`: `PreprocessContext::fail()`).

## Known gaps

- Template bridge cost: one channel hand-off per template that needs the renderer and one round
  trip per printed array other than `#markup`/`#plain_text` (R5, R6); measured
  in the benchmarks of 2026-12-02 (thread section) and 2026-12-04 (after R6).
- Nesting depth: nested templates run on one 16 MiB template thread stack, and the async side
  polls one nested future per level on its own stack (a tokio worker or a test thread, 2 MiB):
  40 nested templates render in a debug build, 80 overflow that async stack (R5 did not
  change the async side).
- `Url` objects in templates are generated strings (`rupal_twig::Url`, `LinkUrl`): `isRouted`,
  `routeName` and `options` can be read; `url.setAbsolute()` and other
  `Url` methods are not there.
- `html` (placeholder tokens, head title from config),
  `maintenance_page`, menus, local tasks, breadcrumbs, forms, views and entity templates are not
  covered by fixtures.
- Registry inputs: 16 modules and the two core themes still use stand-in registrations
  (`hook_theme/recorded.rs`); themes other than default_admin and stark have no registration
  (no theme preprocess). Base themes come from no info file yet (`base_themes` is empty in
  `rupal-page`). Only the alters of layout_builder and default_admin are ported
  (`registry::core_alters`).
- No theme registry cache, no runtime registry, no theme settings (`theme_get_setting()`), no
  `hook_template_preprocess_default_variables_alter()`, no theme debug output.
- Theme negotiation: only the admin negotiator; no `AjaxBasePageNegotiator`, no `_theme` route
  option, no user theme.
- Base theme chains are implemented in `Registry::build()` but no PHP golden covers them (no core
  theme on the reference site has a base theme).
