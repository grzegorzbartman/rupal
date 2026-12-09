//! `LibraryDiscoveryParser::buildByExtension()`.

use std::path::PathBuf;
use std::sync::Arc;

use rupal_component::nested_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::components::{Component, components_libraries};
use crate::error::AssetError;
use crate::extension::{ExtensionKind, ExtensionList};
use crate::hooks::{AssetHooks, LibraryAlterContext};
use crate::library::Number;
use crate::theme::ActiveTheme;
use crate::{CSS_AGGREGATE_DEFAULT, CSS_AGGREGATE_THEME, JS_LIBRARY, css_category_weight};

/// Site settings that library discovery reads.
#[derive(Debug, Clone)]
pub struct DiscoveryConfig {
    /// The Drupal root (the folder that holds `core/`).
    pub app_root: PathBuf,
    /// `\Drupal::VERSION`; replaces `version: VERSION`.
    pub drupal_version: String,
    /// Registered stream wrapper schemes (`public`, `temporary`, `assets`, ...).
    pub stream_wrapper_schemes: Vec<String>,
    /// The site path, for example `sites/default` (for `/libraries/` files).
    pub site_path: String,
    /// The install profile's path, if any (for `/libraries/` files).
    pub install_profile_path: Option<String>,
}

impl DiscoveryConfig {
    /// A configuration with the default stream wrappers of a standard site.
    pub fn new(app_root: impl Into<PathBuf>, drupal_version: &str) -> Self {
        Self {
            app_root: app_root.into(),
            drupal_version: drupal_version.to_owned(),
            stream_wrapper_schemes: ["public", "private", "temporary", "assets"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            site_path: "sites/default".to_owned(),
            install_profile_path: None,
        }
    }
}

/// The parser: reads, alters, overrides and normalizes the libraries of one
/// extension.
#[derive(Debug)]
pub struct LibraryDiscoveryParser {
    pub(crate) config: DiscoveryConfig,
    pub(crate) extensions: ExtensionList,
    pub(crate) theme: ActiveTheme,
    pub(crate) hooks: Vec<(String, Arc<dyn AssetHooks>)>,
    pub(crate) components: Vec<Component>,
}

fn key_string(k: &ArrayKey) -> String {
    match k {
        ArrayKey::Int(i) => i.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

fn isset(a: &PhpArray, key: &str) -> bool {
    a.get(key).is_some_and(|v| !matches!(v, Value::Null))
}

/// PHP `count(explode('://', $string)) === 2`.
fn is_valid_uri(s: &str) -> bool {
    s.matches("://").count() == 1
}

/// `StreamWrapperManager::getScheme()`: `/^([\w\-]+):\/\/|^(data):/`.
fn get_scheme(uri: &str) -> Option<&str> {
    let end = uri
        .bytes()
        .position(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        .unwrap_or(uri.len());
    if end > 0 && uri[end..].starts_with("://") {
        return Some(&uri[..end]);
    }
    if uri.starts_with("data:") {
        return Some("data");
    }
    None
}

impl LibraryDiscoveryParser {
    /// Makes a parser. `hooks` are `(module or theme name, implementation)`
    /// in invocation order (modules, then the active theme).
    pub fn new(
        config: DiscoveryConfig,
        extensions: ExtensionList,
        theme: ActiveTheme,
        hooks: Vec<(String, Arc<dyn AssetHooks>)>,
        components: Vec<Component>,
    ) -> Self {
        Self {
            config,
            extensions,
            theme,
            hooks,
            components,
        }
    }

    /// The active theme.
    pub fn active_theme(&self) -> &ActiveTheme {
        &self.theme
    }

    /// The extensions.
    pub fn extensions(&self) -> &ExtensionList {
        &self.extensions
    }

    /// The configuration.
    pub fn config(&self) -> &DiscoveryConfig {
        &self.config
    }

    /// `buildByExtension($extension)`: all library definitions of an
    /// extension, overrides marked (`override` key), not yet extended.
    pub fn build_by_extension(&self, extension: &str) -> Result<PhpArray, AssetError> {
        let kind = self.extensions.kind(extension);
        let path = self.extensions.path(extension).to_owned();
        let libraries = self.parse_library_info(extension, &path)?;
        let mut libraries = self.apply_libraries_override(libraries, extension)?;
        for (id, library) in libraries.iter_mut() {
            let id = key_string(id);
            self.process_library(extension, kind, &path, &id, library)?;
        }
        Ok(libraries)
    }

    fn process_library(
        &self,
        extension: &str,
        kind: ExtensionKind,
        path: &str,
        id: &str,
        library: &mut Value,
    ) -> Result<(), AssetError> {
        let invalid = |message: &str| AssetError::InvalidDefinition {
            library: id.to_owned(),
            extension: extension.to_owned(),
            message: message.to_owned(),
        };
        let Value::Array(lib) = library else {
            return Err(invalid("the definition is not an array"));
        };
        if !["js", "css", "drupalSettings", "dependencies"]
            .iter()
            .any(|k| isset(lib, k))
        {
            return Err(AssetError::IncompleteLibraryDefinition {
                library: id.to_owned(),
                extension: extension.to_owned(),
            });
        }
        for k in ["dependencies", "js", "css", "fonts"] {
            if !lib.contains_key(k) {
                lib.insert(k, Value::Array(PhpArray::new()));
            }
        }
        if isset(lib, "header") && !matches!(lib.get("header"), Some(Value::Bool(_))) {
            return Err(AssetError::InvalidHeader {
                library: id.to_owned(),
                extension: extension.to_owned(),
            });
        }
        if let Some(Value::String(v)) = lib.get("version") {
            if v.as_slice() == b"VERSION" {
                lib.insert("version", Value::str(&self.config.drupal_version));
            } else if v.first() == Some(&b'v') {
                let rest = v[1..].to_vec();
                lib.insert("version", Value::String(rest));
            }
        }
        if isset(lib, "remote") && !isset(lib, "license") {
            return Err(AssetError::MissingLicense {
                library: id.to_owned(),
                extension: extension.to_owned(),
            });
        }
        if !isset(lib, "license") {
            let mut license = PhpArray::new();
            license.insert("name", Value::str("GPL-2.0-or-later"));
            license.insert("url", Value::str("https://www.drupal.org/licensing/faq"));
            license.insert("gpl-compatible", Value::Bool(true));
            lib.insert("license", Value::Array(license));
        }
        for t in ["css", "js"] {
            let target = lib.entry("aggregate_target").clone();
            let mut target = match target {
                Value::Array(a) => a,
                Value::Null => PhpArray::new(),
                // PHP throws on a string offset write; keep the value.
                other => {
                    lib.insert("aggregate_target", other);
                    continue;
                }
            };
            if !isset(&target, t) {
                target.insert(t, Value::Bool(false));
            }
            lib.insert("aggregate_target", Value::Array(target));
        }

        let version = match lib.get("version") {
            Some(v) if !matches!(v, Value::Null) => v.clone(),
            _ => Value::Int(-1),
        };

        // Flatten the SMACSS categories.
        if let Some(Value::Array(css)) = lib.get("css")
            && !css.is_empty()
        {
            // PHP checks these with assert() (on in development sites, as
            // in the reference site); Rupal always checks them.
            match validate_css_library(css) {
                0 => {}
                code => return Err(AssetError::InvalidCssDefinition(code)),
            }
            let mut flat = css.clone();
            for (category, files) in css.iter() {
                let category_name = key_string(category);
                let weight = css_category_weight(&category_name).ok_or_else(|| {
                    AssetError::InvalidCssCategory {
                        category: category_name.clone(),
                    }
                })?;
                let Value::Array(files) = files else {
                    return Err(invalid("CSS must be nested under a category"));
                };
                for (source, options) in files.iter() {
                    let mut options = match options {
                        Value::Array(a) => a.clone(),
                        _ => PhpArray::new(),
                    };
                    if !isset(&options, "weight") {
                        options.insert("weight", Value::Int(0));
                    }
                    let w = options
                        .get("weight")
                        .map_or(Number::Int(0), Number::from_value);
                    options.insert("weight", w.plus(weight).to_value());
                    options.insert("category", Value::str(&category_name));
                    flat.insert(source.clone(), Value::Array(options));
                }
                flat.remove(category.clone());
            }
            lib.insert("css", Value::Array(flat));
        }

        for t in ["js", "css", "fonts"] {
            let Some(Value::Array(files)) = lib.get(t).cloned() else {
                continue;
            };
            let mut out = files.clone();
            for (source_key, options) in files.into_iter() {
                out.remove(source_key.clone());
                let source = key_string(&source_key);
                let mut options = match options {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                if t == "js"
                    && isset(&options, "weight")
                    && options
                        .get("weight")
                        .map(Number::from_value)
                        .is_some_and(|w| w.php_cmp(Number::Int(0)).is_gt())
                {
                    return Err(AssetError::PositiveJsWeight {
                        extension: extension.to_owned(),
                        library: id.to_owned(),
                        source_file: source,
                    });
                }
                if t == "js" {
                    options.insert("group", Value::Int(JS_LIBRARY));
                } else if t == "css" {
                    let group = if kind == ExtensionKind::Theme || id.starts_with("components.") {
                        CSS_AGGREGATE_THEME
                    } else {
                        CSS_AGGREGATE_DEFAULT
                    };
                    options.insert("group", Value::Int(group));
                }
                if !isset(&options, "type") {
                    options.insert("type", Value::str("file"));
                }
                let data = self.asset_data(&source, path, &mut options);
                options.insert("data", Value::str(&data));
                options.insert("version", version.clone());
                if t == "js" && options.get("type").and_then(Value::as_str) == Some("file") {
                    let minified = match options.get("minified") {
                        Some(v) if !matches!(v, Value::Null) => v.clone(),
                        _ => Value::Bool(false),
                    };
                    options.insert("minified", minified);
                }
                out.push(Value::Array(options));
            }
            lib.insert(t, Value::Array(out));
        }
        Ok(())
    }

    /// The `data` of an asset: external URLs, `/`-absolute paths,
    /// stream wrapper URIs or paths relative to the extension.
    fn asset_data(&self, source: &str, path: &str, options: &mut PhpArray) -> String {
        if options.get("type").and_then(Value::as_str) == Some("external") {
            return source.to_owned();
        }
        let bytes = source.as_bytes();
        if bytes.first() == Some(&b'/') {
            if bytes.get(1) != Some(&b'/') {
                let mut s = source[1..].to_owned();
                if let Some(rest) = s.strip_prefix("libraries/")
                    && let Some(found) = self.find_library_file(rest)
                {
                    s = found;
                }
                return s;
            }
            options.insert("type", Value::str("external"));
            return source.to_owned();
        }
        if get_scheme(source)
            .is_some_and(|s| self.config.stream_wrapper_schemes.iter().any(|w| w == s))
        {
            return source.to_owned();
        }
        if is_valid_uri(source) {
            options.insert("type", Value::str("external"));
            return source.to_owned();
        }
        format!("{path}/{source}")
    }

    /// `LibrariesDirectoryFileFinder::find()`.
    fn find_library_file(&self, path: &str) -> Option<String> {
        let mut dirs = vec![
            format!("{}/libraries/", self.config.site_path),
            "libraries/".to_owned(),
        ];
        if let Some(profile) = &self.config.install_profile_path {
            dirs.push(format!("{profile}/libraries/"));
        }
        dirs.into_iter()
            .map(|d| format!("{d}{path}"))
            .find(|p| self.config.app_root.join(p).exists())
    }

    /// `parseLibraryInfo()`: YAML, component libraries (core), build and
    /// alter hooks.
    fn parse_library_info(&self, extension: &str, path: &str) -> Result<PhpArray, AssetError> {
        let file = format!("{path}/{extension}.libraries.yml");
        let full = self.config.app_root.join(file.trim_start_matches('/'));
        let mut libraries = match std::fs::read(&full) {
            Ok(raw) => match rupal_yaml::decode(&raw) {
                Ok(Value::Array(a)) => a,
                Ok(_) => PhpArray::new(),
                Err(e) => {
                    return Err(AssetError::InvalidLibraryFile {
                        file,
                        message: e.to_string(),
                    });
                }
            },
            Err(_) => PhpArray::new(),
        };
        if extension == "core" {
            let additional = components_libraries(&self.components);
            libraries = crate::theme::array_merge(&additional, &libraries);
        }
        for (module, hooks) in &self.hooks {
            if module == extension
                && let Some(built) = hooks.library_info_build(extension)
            {
                libraries = nested_array::merge_deep(&[libraries, built]);
            }
        }
        let ctx = LibraryAlterContext {
            extensions: &self.extensions,
            drupal_version: &self.config.drupal_version,
        };
        for (_, hooks) in &self.hooks {
            hooks.library_info_alter(&mut libraries, extension, &ctx);
        }
        Ok(libraries)
    }

    /// `applyLibrariesOverride()`.
    fn apply_libraries_override(
        &self,
        mut libraries: PhpArray,
        extension: &str,
    ) -> Result<PhpArray, AssetError> {
        for (theme_path, overrides) in &self.theme.libraries_override {
            let mut overrides = overrides.clone();
            let snapshot = libraries.clone();
            for (name_key, library) in snapshot.iter() {
                let library_name = key_string(name_key);
                apply_moved_overrides(library, &library_name, extension, &mut overrides);
                let full = format!("{extension}/{library_name}");
                let Some(definition) = overrides.get(full.as_str()) else {
                    continue;
                };
                match definition {
                    Value::Null => {}
                    Value::String(_) | Value::Bool(false) => {
                        let value = if nested_array::php_truthy(definition) {
                            definition.clone()
                        } else {
                            Value::Bool(false)
                        };
                        if let Some(Value::Array(lib)) = libraries.get_mut(name_key.clone()) {
                            lib.insert("override", value);
                        } else {
                            let mut lib = PhpArray::new();
                            lib.insert("override", value);
                            libraries.insert(name_key.clone(), Value::Array(lib));
                        }
                    }
                    Value::Array(def) => {
                        for (sub_key, value) in def.iter() {
                            let sub = key_string(sub_key);
                            let Value::Array(value) = value else {
                                return Err(AssetError::InvalidLibrariesOverride(format!(
                                    "Library asset {full}/{sub} is not correctly specified. It should be in the form \"extension/library_name/sub_key/path/to/asset.js\"."
                                )));
                            };
                            if sub == "drupalSettings" {
                                return Err(AssetError::InvalidLibrariesOverride(format!(
                                    "drupalSettings may not be overridden in libraries-override. Trying to override {full}/{sub}. Use hook_library_info_alter() instead."
                                )));
                            }
                            let lib = libraries.entry(name_key.clone());
                            if sub == "css" {
                                for (category, overrides) in value.iter() {
                                    if let Value::Array(o) = overrides {
                                        set_override_value(
                                            lib,
                                            &[sub_key.clone(), category.clone()],
                                            o,
                                            theme_path,
                                        );
                                    }
                                }
                            } else {
                                set_override_value(
                                    lib,
                                    std::slice::from_ref(sub_key),
                                    value,
                                    theme_path,
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(libraries)
    }
}

/// `applyLibrariesMovedOverrides()`: overrides of files that moved to
/// another library also apply to the new library.
fn apply_moved_overrides(
    library: &Value,
    library_name: &str,
    extension: &str,
    overrides: &mut PhpArray,
) {
    let Some(Value::Array(moved)) = library.get("moved_files") else {
        return;
    };
    let target_id = format!("{extension}/{library_name}");
    for (old_name, moved_files) in moved.iter() {
        let old = key_string(old_name);
        let Some(Value::Array(old_override)) = overrides.get(old.as_str()).cloned() else {
            continue;
        };
        if let (Some(Value::Array(css)), Some(Value::Array(moved_css))) =
            (old_override.get("css"), moved_files.get("css"))
        {
            for (key, files) in css.iter() {
                let Value::Array(files) = files else { continue };
                for (original, target) in files.iter() {
                    let Some(Value::Array(new)) = moved_css
                        .get(key.clone())
                        .and_then(|m| m.as_array())
                        .and_then(|m| m.get(original.clone()))
                    else {
                        continue;
                    };
                    let Some((new_key, new_file)) = new.iter().next() else {
                        continue;
                    };
                    let Some(new_file) = new_file.as_str() else {
                        continue;
                    };
                    let mut v = Value::Array(overrides.clone());
                    let parents = [
                        ArrayKey::str(&target_id),
                        ArrayKey::str("css"),
                        new_key.clone(),
                        ArrayKey::str(new_file),
                    ];
                    if nested_array::set_value(&mut v, &parents, target.clone(), true).is_ok()
                        && let Value::Array(a) = v
                    {
                        *overrides = a;
                    }
                }
            }
        }
        if let (Some(Value::Array(js)), Some(Value::Array(moved_js))) =
            (old_override.get("js"), moved_files.get("js"))
        {
            for (original, target) in js.iter() {
                let Some(new_file) = moved_js.get(original.clone()).and_then(Value::as_str) else {
                    continue;
                };
                let mut v = Value::Array(overrides.clone());
                let parents = [
                    ArrayKey::str(&target_id),
                    ArrayKey::str("js"),
                    ArrayKey::str(new_file),
                ];
                if nested_array::set_value(&mut v, &parents, target.clone(), true).is_ok()
                    && let Value::Array(a) = v
                {
                    *overrides = a;
                }
            }
        }
    }
}

/// `setOverrideValue()`: replaces or removes one asset of a library.
fn set_override_value(
    library: &mut Value,
    sub_key: &[ArrayKey],
    overrides: &PhpArray,
    theme_path: &str,
) {
    for (original, replacement) in overrides.iter() {
        let mut parents = sub_key.to_vec();
        parents.push(original.clone());
        if !nested_array::key_exists(library, &parents) {
            continue;
        }
        let attributes = nested_array::get_value(library, &parents)
            .cloned()
            .unwrap_or(Value::Null);
        nested_array::unset_value(library, &parents);
        if nested_array::php_truthy(replacement) {
            let replacement = match replacement {
                Value::String(s) => String::from_utf8_lossy(s).into_owned(),
                Value::Int(i) => i.to_string(),
                Value::Float(f) => f.to_string(),
                _ => "1".to_owned(),
            };
            let replacement = resolve_theme_asset_path(theme_path, &replacement);
            let mut new_parents = sub_key.to_vec();
            new_parents.push(ArrayKey::php(replacement.as_bytes()));
            // A non-array parent cannot occur: the parents were just read.
            let _ = nested_array::set_value(library, &new_parents, attributes, false);
        }
    }
}

/// `LibraryDiscoveryParser::validateCssLibrary()`: 0 valid, 1 improper
/// nesting, 2 files given as a list, 3 missing options for a file.
pub fn validate_css_library(css: &PhpArray) -> u8 {
    for (_, files) in css.iter() {
        let Value::Array(files) = files else {
            return 2;
        };
        for (_, options) in files.iter() {
            match options {
                Value::Null => return 3,
                Value::Array(_) => {}
                _ => return 1,
            }
        }
    }
    0
}

/// `resolveThemeAssetPath()`.
fn resolve_theme_asset_path(theme_path: &str, asset: &str) -> String {
    if !asset.starts_with('/') && !is_valid_uri(asset) {
        format!("/{theme_path}/{asset}")
    } else {
        asset.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_and_uri() {
        assert_eq!(get_scheme("public://a.css"), Some("public"));
        assert_eq!(get_scheme("data:foo"), Some("data"));
        assert_eq!(get_scheme("css/a.css"), None);
        assert!(is_valid_uri("https://example.com/a.js"));
        assert!(!is_valid_uri("a://b://c"));
        assert_eq!(
            resolve_theme_asset_path("core/themes/x", "css/a.css"),
            "/core/themes/x/css/a.css"
        );
        assert_eq!(
            resolve_theme_asset_path("core/themes/x", "/a.css"),
            "/a.css"
        );
    }
}
