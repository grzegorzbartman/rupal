//! Drupal asset libraries (`Drupal\Core\Asset`, Drupal 12.0.0-rc1).
//!
//! - [`LibraryDiscovery`]: `library.discovery` (`LibraryDiscoveryCollector` +
//!   `LibraryDiscoveryParser`). Reads `<extension>.libraries.yml` of core,
//!   modules and themes, adds the single-directory component libraries of
//!   core, runs the `library_info_build` / `library_info_alter` hooks, applies
//!   the active theme's `libraries-override` and `libraries-extend`, and
//!   normalizes each library (SMACSS CSS weights, groups, file paths,
//!   versions, licenses).
//! - [`AssetResolver`]: `asset.resolver` and `library.dependency_resolver`.
//!   Orders the libraries of a page by their dependencies, builds the CSS
//!   and JS asset lists (aggregation off), splits JS into header and footer,
//!   merges `drupalSettings` and computes `ajaxPageState.libraries`.
//!
//! Library definitions keep the PHP array shape ([`Library::definition`]),
//! because hooks and `libraries-extend` (`NestedArray::mergeDeep()`) work on
//! that shape; the resolver reads the typed fields of [`Library`].
//!
//! - Aggregation: the collection groupers, the lazy
//!   collection optimizers (aggregate URLs and file names), the CSS
//!   optimizer (PHP's regex minifier) and the JS optimizer (a parser plus
//!   a port of Peast's compact renderer), and the controller logic of
//!   `system.css_asset` / `system.js_asset` ([`AssetResolver::deliver_aggregate`]).
//!
//! See `docs/guides/assets.md`.

mod aggregate;
mod components;
mod css_optimizer;
mod discovery;
mod error;
mod extension;
mod hooks;
mod js_optimizer;
mod library;
mod parser;
mod resolver;
mod theme;

pub use aggregate::{
    AggregateContext, AggregateKind, Delivery, generate_hash, group_css, group_js,
    optimize_css_group, optimize_js_group,
};
pub use components::{Component, discover_components};
pub use discovery::LibraryDiscovery;
pub use error::AssetError;
pub use extension::{ExtensionKind, ExtensionList, ExtensionRef};
pub use hooks::{AssetHooks, LibraryAlterContext};
pub use js_optimizer::minify as js_minify;
pub use library::{AssetKind, AssetOptions, Library, LibraryId, Number};
pub use parser::{DiscoveryConfig, LibraryDiscoveryParser};
pub use resolver::{AssetResolver, AttachedAssets, CssAsset, JsAsset, JsAssets, JsItem, Scope};
pub use theme::{ActiveTheme, ThemeInfo};

/// `CssOptimizer::processCss($contents, TRUE)` of CSS text in the directory
/// `base`: comments and whitespace removed, `@import` of files below
/// `docroot` inlined. For the fuzz targets.
pub fn css_process(contents: &str, base: &str, docroot: &std::path::Path) -> String {
    css_optimizer::process_css(contents, base, docroot)
}

/// `CssOptimizer::rewriteFileURI()`: the `url(...)` of `path` in a file of
/// the directory `base` (with `/` at the end).
pub fn css_rewrite_file_uri(base: &str, path: &str) -> String {
    css_optimizer::rewrite_file_uri(base, path)
}

/// The `@import` hoisting of `CssCollectionOptimizerLazy::optimizeGroup()`.
pub fn css_hoist_imports(data: &[u8]) -> Vec<u8> {
    css_optimizer::hoist_imports(data)
}

/// `CSS_AGGREGATE_DEFAULT`: CSS group of module and core libraries.
pub const CSS_AGGREGATE_DEFAULT: i64 = 0;
/// `CSS_AGGREGATE_THEME`: CSS group of theme and component libraries.
pub const CSS_AGGREGATE_THEME: i64 = 100;
/// `CSS_BASE`: weight added to CSS files in the `base` category.
pub const CSS_BASE: i64 = -200;
/// `CSS_LAYOUT`: weight of the `layout` category.
pub const CSS_LAYOUT: i64 = -100;
/// `CSS_COMPONENT`: weight of the `component` category.
pub const CSS_COMPONENT: i64 = 0;
/// `CSS_STATE`: weight of the `state` category.
pub const CSS_STATE: i64 = 100;
/// `CSS_THEME`: weight of the `theme` category.
pub const CSS_THEME: i64 = 200;
/// `JS_SETTING`: group of the `drupalSettings` asset.
pub const JS_SETTING: i64 = -200;
/// `JS_LIBRARY`: group of all library JS files.
pub const JS_LIBRARY: i64 = -100;
/// `JS_DEFAULT`: default JS group.
pub const JS_DEFAULT: i64 = 0;
/// `JS_THEME`: JS group of themes.
pub const JS_THEME: i64 = 100;

/// The weight constant of a SMACSS CSS category (`constant('CSS_' . strtoupper($category))`).
pub fn css_category_weight(category: &str) -> Option<i64> {
    match category.to_ascii_uppercase().as_str() {
        "BASE" => Some(CSS_BASE),
        "LAYOUT" => Some(CSS_LAYOUT),
        "COMPONENT" => Some(CSS_COMPONENT),
        "STATE" => Some(CSS_STATE),
        "THEME" => Some(CSS_THEME),
        // Other `CSS_*` constants are accepted by PHP's constant() too.
        "AGGREGATE_DEFAULT" => Some(CSS_AGGREGATE_DEFAULT),
        "AGGREGATE_THEME" => Some(CSS_AGGREGATE_THEME),
        _ => None,
    }
}
