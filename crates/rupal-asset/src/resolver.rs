//! `AssetResolver` (service `asset.resolver`) and `LibraryDependencyResolver`
//! (service `library.dependency_resolver`).

use std::cmp::Ordering;

use indexmap::IndexMap;
use rupal_component::graph::search_and_sort;
use rupal_component::nested_array;
use rupal_php_compat::{PhpArray, Value};

use crate::discovery::LibraryDiscovery;
use crate::error::AssetError;
use crate::library::{AssetKind, Library, Number, php_empty};
use crate::{CSS_AGGREGATE_DEFAULT, JS_DEFAULT};

/// `AttachedAssets`: the libraries and settings that a response attaches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AttachedAssets {
    /// `getLibraries()`.
    pub libraries: Vec<String>,
    /// `getAlreadyLoadedLibraries()` (`ajax_page_state` of an AJAX request).
    pub already_loaded: Vec<String>,
    /// `getSettings()`: settings attached with `#attached['drupalSettings']`.
    pub settings: PhpArray,
}

impl AttachedAssets {
    /// Assets with these libraries.
    pub fn with_libraries<I, S>(libraries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            libraries: libraries.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Sets the already loaded libraries.
    #[must_use]
    pub fn already_loaded<I, S>(mut self, libraries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.already_loaded = libraries.into_iter().map(Into::into).collect();
        self
    }
}

/// One CSS asset as `getCssAssets()` returns it.
#[derive(Debug, Clone, PartialEq)]
pub struct CssAsset {
    /// `data`: path or URL (also the key of the PHP array).
    pub data: String,
    /// `type`.
    pub kind: AssetKind,
    /// `group`.
    pub group: Number,
    /// `weight`.
    pub weight: Number,
    /// `media`.
    pub media: Value,
    /// `preprocess`.
    pub preprocess: Value,
    /// `library`: the library that added the file.
    pub library: String,
    /// All options as PHP has them (`license`, `aggregate_target`, ...).
    pub options: PhpArray,
}

/// The JS scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// `<head>`.
    Header,
    /// End of `<body>`.
    Footer,
}

/// One JS file asset as `getJsAssets()` returns it.
#[derive(Debug, Clone, PartialEq)]
pub struct JsAsset {
    /// `data`: path or URL.
    pub data: String,
    /// `type`.
    pub kind: AssetKind,
    /// `group`.
    pub group: Number,
    /// `weight`.
    pub weight: Number,
    /// `scope`.
    pub scope: Scope,
    /// `preprocess` (false when `cache` is false or there are attributes).
    pub preprocess: Value,
    /// `library`.
    pub library: String,
    /// All options as PHP has them (`attributes`, `minified`, `version`, ...).
    pub options: PhpArray,
}

/// One item of a JS list: the `drupalSettings` asset or a file.
#[derive(Debug, Clone, PartialEq)]
pub enum JsItem {
    /// `['type' => 'setting', 'group' => JS_SETTING, 'data' => $settings]`
    /// under the key `drupalSettings`, always first.
    Settings(PhpArray),
    /// A file or external script.
    File(JsAsset),
}

/// The two lists of `getJsAssets()`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JsAssets {
    /// Header JS.
    pub header: Vec<JsItem>,
    /// Footer JS.
    pub footer: Vec<JsItem>,
}

/// `asset.resolver` without aggregation.
#[derive(Debug, Clone, Copy)]
pub struct AssetResolver<'a> {
    discovery: &'a LibraryDiscovery,
}

type Graph = IndexMap<String, IndexMap<String, String>>;

fn sort_assets(a_group: Number, a_weight: Number, b_group: Number, b_weight: Number) -> Ordering {
    a_group.php_cmp(b_group).then(a_weight.php_cmp(b_weight))
}

fn value_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        _ => String::new(),
    }
}

fn default_aggregate_target(library: &Library) -> Value {
    match &library.aggregate_target {
        Value::Null => {
            let mut a = PhpArray::new();
            a.insert("js", Value::Bool(false));
            a.insert("css", Value::Bool(false));
            Value::Array(a)
        }
        v => v.clone(),
    }
}

impl<'a> AssetResolver<'a> {
    /// A resolver over a library discovery (its hooks are invoked too).
    pub fn new(discovery: &'a LibraryDiscovery) -> Self {
        Self { discovery }
    }

    /// The library discovery.
    pub fn discovery(&self) -> &'a LibraryDiscovery {
        self.discovery
    }

    fn do_get_dependencies(
        &self,
        libraries: &[String],
        graph: &mut Graph,
    ) -> Result<(), AssetError> {
        for library in libraries {
            if graph.contains_key(library) {
                continue;
            }
            let definition = self.discovery.library(library)?;
            let Some(definition) = definition else {
                continue;
            };
            graph.insert(library.clone(), IndexMap::new());
            if !definition.dependencies.is_empty() {
                let deps: Vec<String> = definition
                    .dependencies
                    .iter()
                    .map(|d| d.as_str().to_owned())
                    .collect();
                if let Some(edges) = graph.get_mut(library) {
                    for d in &deps {
                        edges.insert(d.clone(), d.clone());
                    }
                }
                self.do_get_dependencies(&deps, graph)?;
            }
        }
        Ok(())
    }

    fn do_process_before_after(&self, graph: &mut Graph) -> Result<(), AssetError> {
        let vertices: Vec<String> = graph.keys().cloned().collect();
        for library in vertices {
            let Some(definition) = self.discovery.library(&library)? else {
                continue;
            };
            for after in &definition.after {
                if graph.contains_key(after.as_str())
                    && let Some(edges) = graph.get_mut(&library)
                {
                    edges.insert(after.as_str().to_owned(), after.as_str().to_owned());
                }
            }
            for before in &definition.before {
                if let Some(edges) = graph.get_mut(before.as_str()) {
                    edges.insert(library.clone(), library.clone());
                }
            }
        }
        Ok(())
    }

    /// `getLibrariesWithDependencies()`: the libraries and all their
    /// dependencies, dependencies first. Unknown libraries are dropped.
    pub fn libraries_with_dependencies(
        &self,
        libraries: &[String],
    ) -> Result<Vec<String>, AssetError> {
        let mut graph = Graph::new();
        self.do_get_dependencies(libraries, &mut graph)?;
        self.do_process_before_after(&mut graph)?;
        let mut sorted: Vec<(String, i64)> = search_and_sort(graph)
            .into_iter()
            .map(|(k, v)| (k, v.weight))
            .collect();
        // uasort() by weight, descending; stable.
        sorted.sort_by_key(|v| std::cmp::Reverse(v.1));
        Ok(sorted.into_iter().map(|(k, _)| k).collect())
    }

    /// `getMinimalRepresentativeSubset()`: the libraries that no other
    /// library of the set (or their dependencies) depends on.
    pub fn minimal_representative_subset(
        &self,
        libraries: &[String],
    ) -> Result<Vec<String>, AssetError> {
        let mut graph = Graph::new();
        self.do_get_dependencies(libraries, &mut graph)?;
        let excluded: std::collections::HashSet<&String> =
            graph.values().flat_map(|e| e.keys()).collect();
        Ok(libraries
            .iter()
            .filter(|l| !excluded.contains(l))
            .cloned()
            .collect())
    }

    fn filter_by_type(
        &self,
        libraries: Vec<String>,
        asset_type: &str,
    ) -> Result<Vec<String>, AssetError> {
        let mut out = Vec::with_capacity(libraries.len());
        for library in libraries {
            if self
                .discovery
                .library(&library)?
                .is_some_and(|d| d.has_assets(asset_type))
            {
                out.push(library);
            }
        }
        Ok(out)
    }

    /// `getLibrariesToLoad()`: libraries with dependencies, minus the
    /// already loaded ones, in a canonical order.
    pub fn libraries_to_load(
        &self,
        assets: &AttachedAssets,
        asset_type: Option<&str>,
    ) -> Result<Vec<String>, AssetError> {
        let loaded = self.libraries_with_dependencies(&assets.already_loaded)?;
        let mut to_load: Vec<String> = self
            .libraries_with_dependencies(&assets.libraries)?
            .into_iter()
            .filter(|l| !loaded.contains(l))
            .collect();
        if let Some(t) = asset_type {
            to_load = self.filter_by_type(to_load, t)?;
        }
        to_load.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        let minimum = self.minimal_representative_subset(&to_load)?;
        let mut to_load: Vec<String> = self
            .libraries_with_dependencies(&minimum)?
            .into_iter()
            .filter(|l| !loaded.contains(l))
            .collect();
        if let Some(t) = asset_type {
            to_load = self.filter_by_type(to_load, t)?;
        }
        Ok(to_load)
    }

    fn definition(&self, library: &str) -> Result<std::sync::Arc<Library>, AssetError> {
        // The library comes from libraries_to_load(): it exists.
        self.discovery.library(library)?.ok_or_else(|| {
            AssetError::InvalidLibrariesOverride(format!(
                "The specified library {library} does not exist."
            ))
        })
    }

    /// `getCssAssets($assets, FALSE)`: the CSS files in page order.
    pub fn css_assets(&self, assets: &AttachedAssets) -> Result<Vec<CssAsset>, AssetError> {
        self.css_assets_with(assets, true)
    }

    /// `getCssAssets($assets, FALSE, NULL, $with_dependencies)`: without
    /// dependencies the attached libraries are loaded as they are (the
    /// aggregate controller of a `libraries` URL).
    ///
    /// # Errors
    ///
    /// [`AssetError`] of the discovery.
    pub fn css_assets_with(
        &self,
        assets: &AttachedAssets,
        with_dependencies: bool,
    ) -> Result<Vec<CssAsset>, AssetError> {
        if assets.libraries.is_empty() {
            return Ok(Vec::new());
        }
        let to_load = if with_dependencies {
            self.libraries_to_load(assets, Some("css"))?
        } else {
            assets.libraries.clone()
        };
        if to_load.is_empty() {
            return Ok(Vec::new());
        }
        let mut css: IndexMap<String, CssAsset> = IndexMap::new();
        for library in &to_load {
            let definition = self.definition(library)?;
            for file in &definition.css {
                if css.contains_key(&file.data) {
                    continue;
                }
                let mut options = file.options.clone();
                for (k, v) in [
                    ("type", Value::str("file")),
                    ("group", Value::Int(CSS_AGGREGATE_DEFAULT)),
                    ("weight", Value::Int(0)),
                    ("media", Value::str("all")),
                    ("preprocess", Value::Bool(true)),
                ] {
                    if !options.contains_key(k) {
                        options.insert(k, v);
                    }
                }
                options.insert("license", definition.license.clone());
                if options.get("type").and_then(Value::as_str) == Some("file")
                    && !php_empty(options.get("preprocess"))
                    && file.data.contains('?')
                {
                    options.insert("preprocess", Value::Bool(false));
                }
                options.insert("library", Value::str(library));
                options.insert("aggregate_target", default_aggregate_target(&definition));
                css.insert(file.data.clone(), css_asset(options));
            }
        }
        for (_, hooks) in &self.discovery.parser().hooks {
            hooks.css_alter(&mut css, assets, self);
        }
        let mut list: Vec<CssAsset> = css.into_values().collect();
        list.sort_by(|a, b| sort_assets(a.group, a.weight, b.group, b.weight));
        Ok(list)
    }

    /// `getJsSettingsAssets()`: the `drupalSettings` of the JS libraries.
    pub fn library_settings(&self, assets: &AttachedAssets) -> Result<PhpArray, AssetError> {
        let mut settings = PhpArray::new();
        for library in self.libraries_to_load(assets, Some("js"))? {
            let definition = self.definition(&library)?;
            if let Some(Value::Array(s)) = &definition.drupal_settings {
                settings = nested_array::merge_deep_array(&[settings, s.clone()], true);
            }
        }
        Ok(settings)
    }

    /// `getJsAssets($assets, FALSE)`: header and footer JS. The
    /// `drupalSettings` item is first in its list when `core/drupalSettings`
    /// is loaded.
    pub fn js_assets(&self, assets: &AttachedAssets) -> Result<JsAssets, AssetError> {
        self.js_assets_with(assets, true)
    }

    /// `getJsAssets($assets, FALSE, NULL, $with_dependencies)`.
    ///
    /// # Errors
    ///
    /// [`AssetError`] of the discovery.
    pub fn js_assets_with(
        &self,
        assets: &AttachedAssets,
        with_dependencies: bool,
    ) -> Result<JsAssets, AssetError> {
        let asset_settings = &assets.settings;
        if assets.libraries.is_empty() && asset_settings.is_empty() {
            return Ok(JsAssets::default());
        }
        let to_load = if with_dependencies {
            self.libraries_to_load(assets, Some("js"))?
        } else {
            assets.libraries.clone()
        };
        let mut header_libraries = Vec::new();
        for library in &to_load {
            if self.definition(library)?.header {
                header_libraries.push(library.clone());
            }
        }
        if to_load.is_empty() && asset_settings.is_empty() {
            return Ok(JsAssets::default());
        }
        let header_libraries = self.libraries_with_dependencies(&header_libraries)?;

        let mut javascript: IndexMap<String, JsAsset> = IndexMap::new();
        for library in &to_load {
            let definition = self.definition(library)?;
            for file in &definition.js {
                if javascript.contains_key(&file.data) {
                    continue;
                }
                let mut options = file.options.clone();
                for (k, v) in [
                    ("type", Value::str("file")),
                    ("group", Value::Int(JS_DEFAULT)),
                    ("weight", Value::Int(0)),
                    ("cache", Value::Bool(true)),
                    ("preprocess", Value::Bool(true)),
                    ("attributes", Value::Array(PhpArray::new())),
                    ("version", Value::Null),
                ] {
                    if !options.contains_key(k) {
                        options.insert(k, v);
                    }
                }
                options.insert("license", definition.license.clone());
                let header = header_libraries.contains(library);
                options.insert(
                    "scope",
                    Value::str(if header { "header" } else { "footer" }),
                );
                if php_empty(options.get("cache")) || !php_empty(options.get("attributes")) {
                    options.insert("preprocess", Value::Bool(false));
                }
                options.insert("library", Value::str(library));
                options.insert("aggregate_target", default_aggregate_target(&definition));
                javascript.insert(file.data.clone(), js_asset(options));
            }
        }
        for (_, hooks) in &self.discovery.parser().hooks {
            hooks.js_alter(&mut javascript, assets, self);
        }
        let mut list: Vec<JsAsset> = javascript.into_values().collect();
        list.sort_by(|a, b| sort_assets(a.group, a.weight, b.group, b.weight));
        let mut out = JsAssets::default();
        for item in list {
            match item.scope {
                Scope::Header => out.header.push(JsItem::File(item)),
                Scope::Footer => out.footer.push(JsItem::File(item)),
            }
        }

        let mut settings = self.library_settings(assets)?;
        for (_, hooks) in &self.discovery.parser().hooks {
            hooks.js_settings_build(&mut settings, assets, self);
        }
        let settings_in_header = header_libraries.iter().any(|l| l == "core/drupalSettings");
        let process_settings = (!to_load.is_empty() || !asset_settings.is_empty())
            && (to_load.iter().any(|l| l == "core/drupalSettings")
                || self
                    .libraries_with_dependencies(&assets.already_loaded)?
                    .iter()
                    .any(|l| l == "core/drupalSettings"));
        if process_settings {
            let mut settings =
                nested_array::merge_deep_array(&[settings, asset_settings.clone()], true);
            for (_, hooks) in &self.discovery.parser().hooks {
                hooks.js_settings_alter(&mut settings, assets, self);
            }
            if let Some(Value::Array(state)) = settings.get_mut("ajaxPageState")
                && let Some(Value::String(libraries)) = state.get("libraries")
            {
                let compressed = rupal_component::url_helper::compress_query_parameter(libraries);
                state.insert("libraries", Value::str(&compressed));
            }
            let item = JsItem::Settings(settings);
            if settings_in_header {
                out.header.insert(0, item);
            } else {
                out.footer.insert(0, item);
            }
        }
        Ok(out)
    }

    /// The `ajaxPageState.libraries` value that `system_js_settings_alter()`
    /// sets, before compression: the minimal representative subset of the
    /// attached and already loaded libraries, sorted, joined with `,`.
    pub fn ajax_page_state_libraries(&self, assets: &AttachedAssets) -> Result<String, AssetError> {
        let mut all: Vec<String> = Vec::new();
        for l in assets.libraries.iter().chain(&assets.already_loaded) {
            if !all.contains(l) {
                all.push(l.clone());
            }
        }
        let mut minimal = self.minimal_representative_subset(&all)?;
        minimal.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        Ok(minimal.join(","))
    }
}

impl CssAsset {
    /// The asset of a PHP asset array (the optimizer's groups too).
    pub fn from_options(options: PhpArray) -> Self {
        css_asset(options)
    }
}

impl JsAsset {
    /// The asset of a PHP asset array (the optimizer's groups too).
    pub fn from_options(options: PhpArray) -> Self {
        js_asset(options)
    }
}

fn css_asset(options: PhpArray) -> CssAsset {
    CssAsset {
        data: value_string(options.get("data")),
        kind: asset_kind(options.get("type")),
        group: options
            .get("group")
            .map_or(Number::Int(0), Number::from_value),
        weight: options
            .get("weight")
            .map_or(Number::Int(0), Number::from_value),
        media: options.get("media").cloned().unwrap_or(Value::Null),
        preprocess: options.get("preprocess").cloned().unwrap_or(Value::Null),
        library: value_string(options.get("library")),
        options,
    }
}

fn js_asset(options: PhpArray) -> JsAsset {
    JsAsset {
        data: value_string(options.get("data")),
        kind: asset_kind(options.get("type")),
        group: options
            .get("group")
            .map_or(Number::Int(0), Number::from_value),
        weight: options
            .get("weight")
            .map_or(Number::Int(0), Number::from_value),
        scope: if options.get("scope").and_then(Value::as_str) == Some("header") {
            Scope::Header
        } else {
            Scope::Footer
        },
        preprocess: options.get("preprocess").cloned().unwrap_or(Value::Null),
        library: value_string(options.get("library")),
        options,
    }
}

fn asset_kind(v: Option<&Value>) -> AssetKind {
    match v.and_then(Value::as_str) {
        None | Some("file") => AssetKind::File,
        Some("external") => AssetKind::External,
        Some(other) => AssetKind::Other(other.to_owned()),
    }
}
