# Assets: libraries, dependency resolution, CSS/JS lists

Crate: `rupal-asset`. PHP source: `core/lib/Drupal/Core/Asset/` of Drupal 12.0.0-rc1
(`LibraryDiscoveryParser`, `LibraryDiscoveryCollector`, `LibraryDependencyResolver`,
`AssetResolver`, `LibrariesDirectoryFileFinder`), `Theme/ThemeInitialization::getActiveTheme()`,
`Theme/ComponentPluginManager` (SDC libraries) and `system_js_settings_alter()` (ajaxPageState).

**Legacy path only**: this crate serves sites on Drupal themes. Its users
are `rupal_page::legacy_theme` (`LegacyAssets`, not built for a Rupal theme) and
`rupal-http/src/assets.rs`. A Rupal theme uses Rupal's own libraries and aggregates
(`rupal_template::libraries`, `docs/guides/templates.md` section 5); Drupal library names that
server code attaches resolve through `rupal_template::library_map`.

## API

```rust
use rupal_asset::*;

let mut extensions = ExtensionList::new();
extensions.add_module("node", "core/modules/node", 0);            // enabled modules, in module order
extensions.add_theme("default_admin", "core/themes/default_admin", true); // known themes (installed or not)
let info = ThemeInfo::load(&app_root, "default_admin", "core/themes/default_admin")?;
let theme = ActiveTheme::new(&info, &base_themes);                // libraries-override / -extend
let components = discover_components(&app_root, &extensions);     // SDC: core/components.*
let hooks: Vec<(String, Arc<dyn AssetHooks>)> = vec![/* module, implementation */];
let parser = LibraryDiscoveryParser::new(DiscoveryConfig::new(&app_root, "12.0.0-rc1"),
    extensions, theme, hooks, components);
let discovery = LibraryDiscovery::new(parser);                    // library.discovery (one theme)

let lib = discovery.library_by_name("core", "drupal.dialog")?;     // Option<Arc<Library>>
let resolver = AssetResolver::new(&discovery);                    // asset.resolver
let assets = AttachedAssets::with_libraries(["node/drupal.node"]).already_loaded(["core/drupal"]);
let css: Vec<CssAsset> = resolver.css_assets(&assets)?;          // getCssAssets($assets, FALSE)
let js: JsAssets = resolver.js_assets(&assets)?;                  // getJsAssets(): header, footer
let ordered = resolver.libraries_with_dependencies(&libs)?;       // LibraryDependencyResolver
let minimal = resolver.minimal_representative_subset(&libs)?;
let state = resolver.ajax_page_state_libraries(&assets)?;         // before compressQueryParameter()
```

## Model

- `Library::definition` is the PHP array that `getLibraryByName()` returns. It stays a
  `PhpArray` because hooks (`hook_library_info_alter`) and `libraries-extend`
  (`NestedArray::mergeDeep()`) work on that shape, and PHP keeps every unknown option.
  The typed fields (`dependencies`, `css`, `js`, `fonts`, `header`, `drupal_settings`,
  `license`, `aggregate_target`, `after`, `before`) are read from it once.
- `AssetOptions` (one file of a library): `data`, `kind` (`file`/`external`), `group`,
  `weight` (`Number`: PHP int or float), `options` (all keys).
- `CssAsset`, `JsAsset`: the resolver output with `library`, `scope` (`Header`/`Footer`),
  `preprocess`, `media`; `JsItem::Settings` is the `drupalSettings` item.
- `AssetHooks`: `library_info_build`, `library_info_alter`, `css_alter`, `js_alter`,
  `js_settings_build`, `js_settings_alter`, registered with their module name, in module order
  then the theme. Core implementations that matter for the reference site:
  `ckeditor5` (library_info_alter, js_alter) and `system`/`user` (js settings). They live in
  `tests/fixtures.rs` until the module crates exist.
- `AssetError`: one variant per PHP exception; `php_class()` gives the PHP class name.

## Algorithm (same order as PHP)

Discovery of one extension (`buildByExtension()`):

1. `<path>/<ext>.libraries.yml` (missing file: no libraries). For `core`, the SDC libraries
   come first (`array_merge($components, $yaml)`), then `components.all`.
2. `library_info_build` of the extension itself (`mergeDeep`), then all `library_info_alter`.
3. `libraries-override` for each theme path (base themes first): `moved_files` rewrites
   overrides of moved files to the new library; a string or `false` marks the whole library
   (`override` key); an array replaces or removes single files (`/<theme path>/<file>` for
   relative replacements). `drupalSettings` overrides are an error.
4. Each library: needs `js`, `css`, `drupalSettings` or `dependencies`; `header` must be a
   bool; `version: VERSION` → Drupal version, `v1.2` → `1.2`; `remote` needs `license`;
   default license GPL-2.0-or-later; `aggregate_target` gets `css`/`js` `false`.
5. CSS: `validateCssLibrary()` (PHP `assert()`, always on in Rupal), category weight
   (`CSS_BASE` -200, `CSS_LAYOUT` -100, `CSS_COMPONENT` 0, `CSS_STATE` 100, `CSS_THEME` 200)
   added to `weight`, `category` kept; group `CSS_AGGREGATE_THEME` (100) for themes and
   `components.*`, else 0. JS: positive weight is an error; group `JS_LIBRARY` (-100);
   `minified` defaults to `false` for files.
6. `data`: external stays; `/x` → `x` (`/libraries/` via the libraries finder); `//x` →
   external; a registered stream wrapper URI stays; any other `a://b` → external; else
   `<extension path>/<file>`. `version` of each file: the library version or `-1`.

Collector (`getLibraryDefinitions()`): `override: false` removes the library, a string
replaces it with that library (built on demand, may be another extension); otherwise
`libraries-extend` merges each extending library (`mergeDeep`, lists appended).

Resolver: `getLibrariesWithDependencies()` builds the graph in DFS pre-order (unknown
libraries dropped), adds `after`/`before` edges, runs `Graph::searchAndSort()`
(`rupal_component::graph`) and orders by weight descending (stable). Libraries to load =
with dependencies minus already loaded (with dependencies), filtered by type, sorted,
reduced to the minimal subset, expanded again, filtered again. CSS: first occurrence of a
file wins, defaults (`media: all`, `preprocess: true`), no preprocess for a `?` in the path,
sorted by group then weight (stable). JS: header libraries plus their dependencies are
`scope: header`; `preprocess` is false with `cache: false` or attributes; `drupalSettings` is
merged from the JS libraries (`mergeDeepArray(..., TRUE)`), then hooks; the settings item is
first in the header when `core/drupalSettings` is a header library, else first in the footer,
and only when `core/drupalSettings` is loaded. `ajaxPageState.libraries` = minimal subset of
attached + already loaded, sorted, joined with `,`, then `compressQueryParameter()`.

## Pass counts (golden fixtures from PHP, `crates/rupal-asset/tests/fixtures/`)

| Set | What is compared | Pass |
|---|---|---|
| `libraries.json.gz`: every library of core, 39 enabled modules, default_admin, stark; active theme default_admin, stark and a synthetic theme (`synthetic-theme.info.yml`: moved_files, removal, string override, URL/absolute replacements, base theme) | `getLibraryByName()` JSON and library order per extension | 710/710 |
| `resolve.json.gz`: 71 page sets (`ajaxPageState.libraries` of admin pages, `pages.json`), 237 single libraries, 200 random sets (50 with already loaded libraries), 22 page halves as AJAX (half already loaded); themes default_admin and stark (1060 sets) | with dependencies, minimal subset, CSS list (data, type, group, weight, media, preprocess, library), JS header and footer (data, type, group, weight, preprocess, minified, attributes, version, library; settings item position), library `drupalSettings`, `ajaxPageState.libraries` | 9918/9918 checks |
| `parse.json.gz` files: `buildByExtension()` of all 94 `core/**/*.libraries.yml` (disabled and test modules too) | definitions, or the PHP exception class and message (8 errors) | 94/94 (302 libraries) |
| `parse.json.gz` resolve: single and random sets over all of them (attributes, external, header JS, JS weights) | CSS, JS header and footer | 452/452 |
| `tests/errors.rs` | override/extend errors, extend recursion | 5 tests |

Regenerate: `crates/rupal-asset/tests/fixtures/generate.sh` as root (`--fetch-pages` also
fetches `pages.json` again, logging in as admin/admin). The generator builds its own
`LibraryDiscoveryCollector` with a memory cache: the site's `library.discovery` reads
the cache item `library_info:<theme>`, which can be stale.

## Aggregation

PHP source: `CssCollectionGrouper`, `JsCollectionGrouper`, `CssCollectionOptimizerLazy`,
`JsCollectionOptimizerLazy`, `AssetGroupSetHashTrait`, `CssOptimizer`, `JsOptimizer` (Peast),
`system/src/Controller/{AssetControllerBase,CssAssetController,JsAssetController}.php`,
`system/src/Routing/AssetRoutes.php`. Rust: `rupal-asset/src/aggregate.rs`,
`css_optimizer.rs`, `js_optimizer.rs`.

```rust
let ctx = AggregateContext { docroot, hash_salt, theme: "default_admin".into(),
    language: "en".into(), assets_url: "/sites/default/files".into() };
let css: Vec<CssAsset> = resolver.css_assets_optimized(&assets, &ctx)?;  // getCssAssets($a, TRUE)
let js: JsAssets = resolver.js_assets_optimized(&assets, &ctx)?;          // getJsAssets($a, TRUE)
// The route: AssetControllerBase::deliver() without the file system.
match resolver.deliver_aggregate(AggregateKind::Css, "css_<hash>.css", &query, &ctx)? {
    Delivery::Aggregate(bytes) => …,      // 200, Cache-Control: private, no-store
    Delivery::Redirect(file_name) => …,   // 301: the hash of the URL is outdated
    Delivery::BadRequest(message) => …,   // 400
}
```

- **Page**: `rupal-page` uses the optimized lists when `system.performance`
  `css.preprocess` / `js.preprocess` is on. An aggregated item has `preprocessed` in its
  options and keeps its URL (no `?<query string>`); other items render as before.
- **Groups** are `PhpArray`s with PHP's key order: the file name is
  `hmacBase64(serialize(['asset_group' => [type, group, media, browsers of the group,
  'items' => items without those keys and weight, version = xxh64 of the file]]), salt)`.
- **URLs**: `delta` (string), `language`, `theme`, `include` (`compressQueryParameter()` of
  the minimal representative subset of the libraries to load of that type), `exclude`
  (already loaded, AJAX); a group that holds whole libraries has only `language`, `theme`,
  `libraries` (and `category` for CSS). JS URLs start with `scope`. `compressQueryParameter()`
  is the C zlib (flate2 `zlib` feature): the same bytes as PHP's `gzcompress()`.
- **CSS bodies**: per file `processFile()`: `@charset` cleanup, comment and whitespace regexes
  (PCRE `\s` = `[\t\n\x0B\x0C\r ]`), nested `@import` inlining with `url()` rebasing, `@media`
  wrapping for other media, `url()` rewriting to root-relative URLs (`../` collapsed); per
  group a `/* @license … */` line when the license changes and `@import` rules moved to the top.
- **JS bodies**: per file Peast's compact rendering (parser + `Peast\Renderer` port: raw
  literals, parentheses kept, braces only where `needsBrackets()` wants them, `;` after every
  statement that needs one), minified files as they are, `;\n` after each file, then
  `sourceMappingURL` comments removed. A file that does not parse stays unchanged.
- **HTTP** (`rupal-http/src/assets.rs`): the paths `/<assets path>/css/*` and `/js/*` are
  handled before the static file rules; Rupal builds the aggregate in memory and never writes
  it. A file on disk is served only when Rupal would answer 301/400 (as nginx serves existing
  files before PHP). Another `theme` than the site's falls through to the static rules.

Goldens (`tests/aggregate.rs`, regenerate with `tests/fixtures/aggregate/generate.sh`):

| Set | Pass |
|---|---|
| `js-min.json.gz`: Peast compact output of the 70 non-minified JS files of `core/misc` and `default_admin` | 70/70 |
| `aggregates.json.gz`: tag URLs (CSS, JS header, JS footer) of the admin page library sets of `pages.json` and their AJAX halves, salt `rupal-aggregate-fixture` | 50/50 sets (43 skipped: ckeditor5 alters `core/drupal.dialog`) |
| same: `CssAssetController`/`JsAssetController` bodies (sha256) | 93/93 |
| live: `scripts/parity-assets.py` over the 12 GET pages of `parity/scenarios-html` | tags 12/12 pages, bodies 9/9 per page |

The aggregate test needs a Drupal root for the file contents (`RUPAL_AGG_DOCROOT`, the
reference site's `web/` or `tmp/drupal`); without one it is skipped.

## Known differences and gaps

- **Aggregation gaps**: libraries that the ckeditor5 hooks alter (no ckeditor5 hooks in
  Rupal's `PageSite`); external minified CSS (not fetched); the language is always `en`;
  no in-process cache of built aggregates; `css.gzip`/`js.gzip` files are not written.
- **SDC order**: PHP lists the components of one provider in directory order (not sorted);
  Rupal does the same (`read_dir`), so `components.all` depends on the file system. The
  fixture test takes the PHP order. SDC discovery reads only `libraryOverrides` and the
  `<name>.css`/`<name>.js` files, not the schema or the template.
- **Recursion**: `libraries-extend` (or a whole-library override) that needs the extension
  being built: PHP recurses until the process dies; Rupal returns `AssetError::Recursion`.
- **CSS validation**: PHP checks with `assert()` (off on production sites, where invalid CSS
  definitions are processed with PHP warnings); Rupal always returns the error.
- In this crate's tests the hooks of ckeditor5, system, user and the locale translations are
  test implementations. In the page path, rupal-page has the real ones:
  `rupal_page::asset_hooks` (ckeditor5 `libraryInfoAlter()`) and
  `rupal_page::render::js_settings_alter()` (`hook_js_settings_alter()` of system and user).
  Module crates cannot add asset hooks yet ([contrib-porting.md](contrib-porting.md)).
  Fonts are parsed but `getFontAssets()` is not ported.
- No cache: `LibraryDiscovery` keeps built extensions in memory per active theme; there is no
  `library_info` cache backend or tag invalidation yet. Language is not part of the API
  (only the locale/ckeditor5 translation hooks use it).
- Edge cases outside core data: numeric library names or file keys, non-array
  `aggregate_target`, overrides with non-string truthy replacements.
