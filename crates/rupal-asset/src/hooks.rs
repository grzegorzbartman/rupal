//! The hooks that library discovery and the asset resolver invoke.
//!
//! PHP invokes them through the module handler and the theme manager
//! (`library_info_build`, `library_info_alter`, `css_alter`, `js_alter`,
//! `js_settings_build`, `js_settings_alter`). Here a caller passes the
//! implementations with their module (or theme) name, in invocation order:
//! modules first, then the active theme.

use indexmap::IndexMap;
use rupal_php_compat::PhpArray;

use crate::extension::ExtensionList;
use crate::resolver::{AssetResolver, AttachedAssets, CssAsset, JsAsset};

/// What a `hook_library_info_alter()` implementation may read.
#[derive(Debug, Clone, Copy)]
pub struct LibraryAlterContext<'a> {
    /// The enabled modules and known themes.
    pub extensions: &'a ExtensionList,
    /// The Drupal version (`\Drupal::VERSION`).
    pub drupal_version: &'a str,
}

/// Implementations of the asset hooks of one module or theme. Every method
/// has an empty default.
pub trait AssetHooks: Send + Sync + std::fmt::Debug {
    /// `hook_library_info_build()`: dynamic libraries of the module itself
    /// (PHP invokes only the implementation of `$extension`).
    fn library_info_build(&self, _extension: &str) -> Option<PhpArray> {
        None
    }

    /// `hook_library_info_alter(&$libraries, $extension)`.
    fn library_info_alter(
        &self,
        _libraries: &mut PhpArray,
        _extension: &str,
        _ctx: &LibraryAlterContext<'_>,
    ) {
    }

    /// `hook_css_alter(&$css, $assets, $language)`.
    fn css_alter(
        &self,
        _css: &mut IndexMap<String, CssAsset>,
        _assets: &AttachedAssets,
        _resolver: &AssetResolver<'_>,
    ) {
    }

    /// `hook_js_alter(&$javascript, $assets, $language)`.
    fn js_alter(
        &self,
        _js: &mut IndexMap<String, JsAsset>,
        _assets: &AttachedAssets,
        _resolver: &AssetResolver<'_>,
    ) {
    }

    /// `hook_js_settings_build(&$settings, $assets)`.
    fn js_settings_build(
        &self,
        _settings: &mut PhpArray,
        _assets: &AttachedAssets,
        _resolver: &AssetResolver<'_>,
    ) {
    }

    /// `hook_js_settings_alter(&$settings, $assets)`.
    fn js_settings_alter(
        &self,
        _settings: &mut PhpArray,
        _assets: &AttachedAssets,
        _resolver: &AssetResolver<'_>,
    ) {
    }
}
