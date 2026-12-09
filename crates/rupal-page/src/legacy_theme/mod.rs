//! The legacy Drupal theme path: what a site whose
//! theme is a Drupal theme (`default_admin`, `olivero`, `umami`, `stark`:
//! Twig templates of the docroot) needs for its assets and nothing else.
//!
//! - [`LegacyAssets`]: Drupal's library discovery (`*.libraries.yml`, SDC
//!   libraries, `libraries-override`/`-extend` of the theme info), the
//!   page's CSS/JS/`drupalSettings`/fonts (`assets`), the assets of AJAX
//!   responses and BigPipe replacements (`ajax_assets`), the lazy aggregates
//!   of `system.css_asset`/`system.js_asset`, and the asset hooks of
//!   CKEditor 5 and locale (`asset_hooks`).
//!
//! The boundary: only this module (and `rupal-http`'s `assets.rs`, the
//! aggregate route) uses `rupal_asset`, the crate of Drupal's library system.
//! A [`PageSite`](crate::PageSite) of a Rupal theme has no
//! [`LegacyAssets`] (`legacy: None`), so its pages cannot reach Drupal's
//! libraries; they load Rupal's own ([`crate::rupal_assets`],
//! `rupal_template::libraries`). The guard
//! `crates/rupal/tests/no_drupal_files.rs` (`rupal_theme_path_reads_no_drupal_files`)
//! keeps the Rupal-theme path files free of `rupal_asset` and of Drupal
//! paths and library names.

pub mod ajax_assets;
pub mod asset_hooks;
pub(crate) mod assets;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rupal_asset::{
    ActiveTheme as AssetTheme, DiscoveryConfig, ExtensionList, LibraryDiscovery,
    LibraryDiscoveryParser, ThemeInfo, discover_components,
};
use rupal_php_compat::Value;

use crate::error::PageError;
use crate::site::{DRUPAL_VERSION, ModuleInfo, PageSiteInput, extension_path};

/// The asset side of a site on a Drupal theme.
#[derive(Debug)]
pub struct LegacyAssets {
    pub(crate) discovery: Arc<LibraryDiscovery>,
    /// The docroot (library files, aggregate hashes).
    pub(crate) docroot: PathBuf,
    /// The `libraries` of the theme info (`ActiveTheme::getLibraries()`).
    pub(crate) theme_libraries: Vec<String>,
}

/// The path, info and regions of the Drupal theme `name` (declared in
/// `rupal-extension`).
///
/// # Errors
///
/// [`PageError::Setup`] for an unknown theme.
pub(crate) fn theme_info(name: &str) -> Result<(String, ThemeInfo, Vec<String>), PageError> {
    let theme_path =
        extension_path(name).ok_or_else(|| PageError::Setup(format!("theme {name} not found")))?;
    let info = ThemeInfo::declared(name)
        .ok_or_else(|| PageError::Setup(format!("theme {name} not declared")))?;
    // A theme without `regions` (stark) has the default regions.
    let regions: Vec<String> = match info.info.get("regions") {
        Some(Value::Array(r)) => r
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect(),
        _ => rupal_config::schema::THEME_DEFAULT_REGIONS
            .iter()
            .map(|(k, _)| (*k).to_owned())
            .collect(),
    };
    Ok((theme_path, info, regions))
}

impl LegacyAssets {
    /// The library discovery of the Drupal theme of `input` (`info`).
    pub(crate) fn boot(input: &PageSiteInput, info: &ThemeInfo) -> Self {
        let mut extensions = ExtensionList::new();
        for m in &input.modules {
            extensions.add_module(&m.name, &m.path, m.weight);
        }
        let mut known_themes = input.installed_themes.clone();
        for t in ["stark", "default_admin", &input.theme] {
            if !known_themes.iter().any(|k| k == t) {
                known_themes.push(t.to_owned());
            }
        }
        for name in &known_themes {
            if let Some(path) = extension_path(name) {
                extensions.add_theme(name, &path, input.installed_themes.contains(name));
            }
        }
        // A Drupal theme's site root is the Drupal docroot.
        let docroot = &input.site_root;
        let asset_theme = AssetTheme::new(info, &[]);
        let theme_libraries = asset_theme.libraries.clone();
        let components = discover_components(docroot, &extensions);
        let parser = LibraryDiscoveryParser::new(
            DiscoveryConfig::new(docroot, DRUPAL_VERSION),
            extensions,
            asset_theme,
            asset_hooks(docroot, &input.modules),
            components,
        );
        Self {
            discovery: Arc::new(LibraryDiscovery::new(parser)),
            docroot: docroot.clone(),
            theme_libraries,
        }
    }

    /// The asset side of an AJAX response of the request `ctx`.
    pub fn ajax_assets<'a>(&'a self, ctx: &'a crate::PageContext) -> ajax_assets::AjaxAssets<'a> {
        ajax_assets::AjaxAssets {
            ctx,
            discovery: &self.discovery,
            docroot: &self.docroot,
        }
    }

    /// `CssAssetController::deliver()` / `JsAssetController::deliver()`
    /// of the theme `theme`.
    ///
    /// # Errors
    ///
    /// [`PageError::Asset`] of the resolver.
    pub(crate) fn deliver_aggregate(
        &self,
        theme: &str,
        kind: rupal_asset::AggregateKind,
        file_name: &str,
        query: &rupal_php_compat::PhpArray,
        hash_salt: &str,
        assets_url: &str,
    ) -> Result<rupal_asset::Delivery, PageError> {
        let ctx = rupal_asset::AggregateContext {
            docroot: self.docroot.clone(),
            hash_salt: hash_salt.as_bytes().to_vec(),
            theme: theme.to_owned(),
            language: "en".to_owned(),
            assets_url: assets_url.to_owned(),
        };
        let resolver = rupal_asset::AssetResolver::new(&self.discovery);
        Ok(resolver.deliver_aggregate(kind, file_name, query, &ctx)?)
    }
}

/// The asset hooks of the enabled modules, in module order.
fn asset_hooks(
    docroot: &Path,
    modules: &[ModuleInfo],
) -> Vec<(String, Arc<dyn rupal_asset::AssetHooks>)> {
    let mut out: Vec<(String, Arc<dyn rupal_asset::AssetHooks>)> = Vec::new();
    for m in modules {
        if m.name == "ckeditor5" {
            out.push((
                m.name.clone(),
                Arc::new(asset_hooks::Ckeditor5::new(
                    docroot,
                    modules.iter().any(|m| m.name == "locale"),
                )),
            ));
        }
        if m.name == "locale" {
            out.push((m.name.clone(), Arc::new(asset_hooks::Locale)));
        }
    }
    out
}
