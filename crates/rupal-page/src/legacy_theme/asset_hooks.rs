//! The asset hooks of enabled core modules that change library definitions
//! of pages Rupal renders (the logged-in library set).

use rupal_asset::{AssetHooks, LibraryAlterContext};
use std::path::{Path, PathBuf};

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `Ckeditor5Hooks::libraryInfoAlter()` and `jsAlter()`
/// (`internal.drupal.ckeditor5.stylesheets` without theme stylesheets:
/// default_admin declares no `ckeditor5-stylesheets`). With the locale
/// module the hooks add the CKEditor 5 translation libraries and files.
#[derive(Debug, Clone, Default)]
pub struct Ckeditor5 {
    /// `Some` when the locale module is enabled: the docroot (the
    /// translation folders) and `LanguageMapper::getMappings()` values.
    locale: Option<std::sync::Arc<Ckeditor5Locale>>,
}

#[derive(Debug)]
struct Ckeditor5Locale {
    docroot: PathBuf,
    langcodes: Vec<String>,
}

impl Ckeditor5 {
    /// The hooks of a site; `locale` is whether the locale module is
    /// enabled.
    #[must_use]
    pub fn new(docroot: &Path, locale: bool) -> Self {
        Self {
            locale: locale.then(|| {
                std::sync::Arc::new(Ckeditor5Locale {
                    docroot: docroot.to_path_buf(),
                    langcodes: ckeditor5_langcodes(docroot),
                })
            }),
        }
    }
}

/// The `*.umd.js` translation files of a folder by langcode, in
/// `scandir()` order (sorted by bytes); an unreadable folder has none.
fn umd_translations(dir: &Path) -> Vec<(String, String)> {
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
        .into_iter()
        .filter_map(|f| Some((f.strip_suffix(".umd.js")?.to_owned(), f.clone())))
        .collect()
}

/// The CKEditor 5 langcodes of `core/assets/vendor/ckeditor5/translations`
/// (`LanguageMapper::getMappings()` before the `language.mappings` remap:
/// the remap changes keys, not these values). Cached per docroot like
/// PHP's `ckeditor5.langcodes` cache item.
#[must_use]
pub fn ckeditor5_langcodes(docroot: &Path) -> Vec<String> {
    type Cache = std::sync::Mutex<std::collections::HashMap<PathBuf, Vec<String>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(cache) = cache.lock()
        && let Some(found) = cache.get(docroot)
    {
        return found.clone();
    }
    let langcodes: Vec<String> =
        umd_translations(&docroot.join("core/assets/vendor/ckeditor5/translations"))
            .into_iter()
            .map(|(lc, _)| lc)
            .collect();
    if let Ok(mut cache) = cache.lock() {
        cache.insert(docroot.to_path_buf(), langcodes.clone());
    }
    langcodes
}

/// `LanguageMapper::getMapping($langcode)`: the CKEditor 5 langcode of a
/// Drupal langcode. `map` is `language.mappings:map` (browser langcode =>
/// Drupal langcode; `None` without the language module).
#[must_use]
pub fn ckeditor5_language_mapping(
    docroot: &Path,
    map: Option<&PhpArray>,
    langcode: &str,
) -> String {
    let mut langcodes: indexmap::IndexMap<String, String> = ckeditor5_langcodes(docroot)
        .into_iter()
        .map(|lc| (lc.clone(), lc))
        .collect();
    if let Some(map) = map {
        for lc in langcodes.values().cloned().collect::<Vec<_>>() {
            let drupal = match map.get(lc.as_str()) {
                Some(Value::String(b)) => String::from_utf8_lossy(b).into_owned(),
                Some(Value::Int(i)) => i.to_string(),
                _ => continue,
            };
            if !langcodes.contains_key(&drupal) {
                langcodes.shift_remove(&lc);
                langcodes.insert(drupal, lc);
            }
        }
    }
    langcodes
        .get(langcode)
        .cloned()
        .unwrap_or_else(|| "en".to_owned())
}

/// Whether a library value depends on `core/ckeditor5.translations`.
fn depends_on_translations(library: &PhpArray) -> bool {
    matches!(library.get("dependencies"), Some(Value::Array(d))
        if d.iter().any(|(_, v)| matches!(v, Value::String(s) if s.as_slice() == b"core/ckeditor5.translations")))
}

fn set(libraries: &mut PhpArray, parents: &[&str], value: Value) {
    let mut v = Value::Array(std::mem::take(libraries));
    let keys: Vec<ArrayKey> = parents.iter().map(|p| ArrayKey::str(p)).collect();
    // A path through a non-array value is left as it is.
    let _ = rupal_component::nested_array::set_value(&mut v, &keys, value, true);
    if let Value::Array(a) = v {
        *libraries = a;
    }
}

impl AssetHooks for Ckeditor5 {
    /// `Ckeditor5Hooks::jsAlter()`: with the locale module, when the
    /// page has `core/ckeditor5.translations`, the translation files of
    /// other languages are removed; the placeholder file `translation.js`
    /// is always removed. The current language's
    /// CKEditor 5 langcode is the one of the attached
    /// `core/ckeditor5.translations.<langcode>` library (the editor's
    /// `getLibraries()` attaches it for the interface language; `en`
    /// without one).
    fn js_alter(
        &self,
        js: &mut indexmap::IndexMap<String, rupal_asset::JsAsset>,
        assets: &rupal_asset::AttachedAssets,
        resolver: &rupal_asset::AssetResolver<'_>,
    ) {
        const PLACEHOLDER: &str = "core/assets/vendor/ckeditor5/translation.js";
        if self.locale.is_some() {
            let mut all = resolver
                .libraries_with_dependencies(&assets.libraries)
                .unwrap_or_default();
            all.extend(
                resolver
                    .libraries_with_dependencies(&assets.already_loaded)
                    .unwrap_or_default(),
            );
            if all.iter().any(|l| l == "core/ckeditor5.translations") {
                let language = all
                    .iter()
                    .find_map(|l| l.strip_prefix("core/ckeditor5.translations."))
                    .unwrap_or("en")
                    .to_owned();
                js.retain(|_, item| match item.options.get("ckeditor5_langcode") {
                    Some(Value::String(lc)) if !lc.is_empty() => {
                        lc.as_slice() == language.as_bytes()
                    }
                    _ => true,
                });
            }
        }
        js.shift_remove(PLACEHOLDER);
    }

    fn library_info_alter(
        &self,
        libraries: &mut PhpArray,
        extension: &str,
        ctx: &LibraryAlterContext<'_>,
    ) {
        if extension == "filter" {
            let mut deps = match libraries
                .get("drupal.filter.admin")
                .and_then(Value::as_array)
                .and_then(|l| l.get("dependencies"))
            {
                Some(Value::Array(d)) => d.clone(),
                _ => PhpArray::new(),
            };
            deps.push(Value::str(
                "ckeditor5/internal.drupal.ckeditor5.filter.admin",
            ));
            set(
                libraries,
                &["drupal.filter.admin", "dependencies"],
                Value::Array(deps),
            );
        }
        if extension == "ckeditor5" {
            let mut theme = PhpArray::new();
            theme.insert("theme", Value::Array(PhpArray::new()));
            let mut lib = PhpArray::new();
            lib.insert("css", Value::Array(theme));
            libraries.insert("internal.drupal.ckeditor5.stylesheets", Value::Array(lib));
        }
        if extension == "core" {
            set(
                libraries,
                &[
                    "drupal.dialog",
                    "css",
                    "component",
                    "modules/ckeditor5/css/ckeditor5.dialog.fix.css",
                ],
                Value::Array(PhpArray::new()),
            );
            set(
                libraries,
                &[
                    "drupal.dialog",
                    "js",
                    "modules/ckeditor5/js/ckeditor5.dialog.fix.js",
                ],
                Value::Array(PhpArray::new()),
            );
        }
        // Only add translation processing if the locale module is enabled.
        let Some(locale) = &self.locale else {
            return;
        };
        if extension == "core" {
            // A library for each CKEditor 5 translation file.
            let base = match libraries.get("ckeditor5") {
                Some(Value::Array(b)) => b.clone(),
                _ => PhpArray::new(),
            };
            for langcode in &locale.langcodes {
                let mut lib = PhpArray::new();
                for key in ["remote", "version", "license"] {
                    lib.insert(key, base.get(key).cloned().unwrap_or(Value::Null));
                }
                let mut deps = PhpArray::new();
                deps.push(Value::str("core/ckeditor5"));
                deps.push(Value::str("core/ckeditor5.translations"));
                lib.insert("dependencies", Value::Array(deps));
                libraries.insert(
                    format!("ckeditor5.translations.{langcode}").as_str(),
                    Value::Array(lib),
                );
            }
        }
        let path = if extension == "core" {
            "core".to_owned()
        } else {
            ctx.extensions.path(extension).to_owned()
        };
        for (_, library) in libraries.iter_mut() {
            let Value::Array(library) = library else {
                continue;
            };
            if !depends_on_translations(library) {
                continue;
            }
            let Some(Value::Array(js)) = library.get("js") else {
                continue;
            };
            if js.is_empty() {
                continue;
            }
            let mut js = js.clone();
            let files: Vec<(String, Value)> =
                js.iter().map(|(k, v)| (key_text(k), v.clone())).collect();
            for (file, options) in files {
                // Only translations of libraries with a relative path.
                if let Value::Array(o) = &options
                    && matches!(o.get("type"), Some(Value::String(t)) if t.as_slice() == b"external")
                {
                    continue;
                }
                let dirname = match file.rfind('/') {
                    Some(i) => file[..i].to_owned(),
                    None => ".".to_owned(),
                };
                if dirname.starts_with("//") {
                    continue;
                }
                let dir = locale
                    .docroot
                    .join(&path)
                    .join(&dirname)
                    .join("translations");
                for (langcode, name) in umd_translations(&dir) {
                    // Only languages that Drupal can understand.
                    if !locale.langcodes.contains(&langcode) {
                        continue;
                    }
                    let mut o = PhpArray::new();
                    o.insert("ckeditor5_langcode", Value::str(&langcode));
                    o.insert("minified", Value::Bool(true));
                    o.insert("preprocess", Value::Bool(true));
                    js.insert(
                        format!("{dirname}/translations/{name}").as_str(),
                        Value::Array(o),
                    );
                }
            }
            library.insert("js", Value::Array(js));
        }
    }
}

fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// `LocaleThemeAlterHooks`: `core/drupal` depends
/// on `locale/translations`; `jsAlter()` replaces the placeholder file of
/// that library with the JavaScript translation file of the language or
/// removes it. Rupal writes no translation files, so the placeholder is
/// always removed (PHP has no file either while no imported string is a
/// JavaScript string).
#[derive(Debug, Clone, Copy, Default)]
pub struct Locale;

impl AssetHooks for Locale {
    fn js_alter(
        &self,
        js: &mut indexmap::IndexMap<String, rupal_asset::JsAsset>,
        _assets: &rupal_asset::AttachedAssets,
        _resolver: &rupal_asset::AssetResolver<'_>,
    ) {
        js.shift_remove("core/modules/locale/locale.translation.js");
    }

    fn library_info_alter(
        &self,
        libraries: &mut PhpArray,
        extension: &str,
        _ctx: &LibraryAlterContext<'_>,
    ) {
        if extension != "core" {
            return;
        }
        let Some(Value::Array(drupal)) = libraries.get("drupal") else {
            return;
        };
        let mut deps = match drupal.get("dependencies") {
            Some(Value::Array(d)) => d.clone(),
            _ => PhpArray::new(),
        };
        deps.push(Value::str("locale/translations"));
        set(libraries, &["drupal", "dependencies"], Value::Array(deps));
    }
}
