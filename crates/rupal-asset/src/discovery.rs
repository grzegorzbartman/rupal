//! `LibraryDiscoveryCollector` (service `library.discovery`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use indexmap::IndexMap;
use rupal_component::nested_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::error::AssetError;
use crate::library::Library;
use crate::parser::LibraryDiscoveryParser;

/// The libraries of one extension, in definition order.
pub type ExtensionLibraries = IndexMap<String, Arc<Library>>;

/// `library.discovery`: the libraries of each extension for one active
/// theme, built on first use and kept.
#[derive(Debug)]
pub struct LibraryDiscovery {
    parser: LibraryDiscoveryParser,
    cache: Mutex<HashMap<String, Arc<ExtensionLibraries>>>,
    /// The query arguments of the aggregate URLs per library set (see
    /// [`LibraryDiscovery::aggregate_query_args`]).
    aggregate_args: Mutex<HashMap<String, PhpArray>>,
}

fn key_string(k: &ArrayKey) -> String {
    match k {
        ArrayKey::Int(i) => i.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

impl LibraryDiscovery {
    /// Wraps a parser.
    pub fn new(parser: LibraryDiscoveryParser) -> Self {
        Self {
            parser,
            cache: Mutex::new(HashMap::new()),
            aggregate_args: Mutex::new(HashMap::new()),
        }
    }

    /// The parser (configuration, extensions, active theme).
    pub fn parser(&self) -> &LibraryDiscoveryParser {
        &self.parser
    }

    /// `getLibrariesByExtension($extension)`.
    pub fn libraries_by_extension(
        &self,
        extension: &str,
    ) -> Result<Arc<ExtensionLibraries>, AssetError> {
        self.get(extension, &mut Vec::new())
    }

    /// `getLibraryByName($extension, $name)`: `None` for an unknown library.
    pub fn library_by_name(
        &self,
        extension: &str,
        name: &str,
    ) -> Result<Option<Arc<Library>>, AssetError> {
        Ok(self.libraries_by_extension(extension)?.get(name).cloned())
    }

    /// `getLibraryByName()` for an `extension/name` ID.
    pub fn library(&self, id: &str) -> Result<Option<Arc<Library>>, AssetError> {
        let (extension, name) = id.split_once('/').unwrap_or((id, ""));
        self.library_by_name(extension, name)
    }

    /// Drops all built libraries (`reset()`) and the cached aggregate
    /// query arguments (both are tagged `library_info` in PHP).
    pub fn reset(&self) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.aggregate_args
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Drops the cached aggregate query arguments only (PHP's
    /// `NullBackend` asset cache keeps none).
    pub fn clear_aggregate_query_args(&self) {
        self.aggregate_args
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// The query arguments (`language`, `theme`, `include`, `exclude`) of
    /// the aggregate URLs for the library set `key`, computed by `compute`
    /// on first use and kept.
    ///
    /// PHP caches the whole optimized asset list of `getCssAssets()` and
    /// `getJsAssets()` in `cache.data` (`css:<theme>:...<hash of the
    /// libraries to load>`, tag `library_info`). The aggregate URLs in it
    /// carry the `exclude` set of the request that filled the item, so a
    /// later AJAX request with the same libraries to load but other
    /// already loaded libraries gets the first request's `exclude`.
    /// Everything else of
    /// the list follows from the libraries to load; only these arguments
    /// depend on the request.
    ///
    /// # Errors
    ///
    /// The error of `compute`.
    pub fn aggregate_query_args(
        &self,
        key: &str,
        compute: impl FnOnce() -> Result<PhpArray, AssetError>,
    ) -> Result<PhpArray, AssetError> {
        if let Some(found) = self
            .aggregate_args
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
        {
            return Ok(found.clone());
        }
        let args = compute()?;
        Ok(self
            .aggregate_args
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.to_owned())
            .or_insert(args)
            .clone())
    }

    fn get(
        &self,
        extension: &str,
        stack: &mut Vec<String>,
    ) -> Result<Arc<ExtensionLibraries>, AssetError> {
        if let Some(found) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(extension)
        {
            return Ok(found.clone());
        }
        if stack.iter().any(|e| e == extension) {
            return Err(AssetError::Recursion(extension.to_owned()));
        }
        stack.push(extension.to_owned());
        let built = self.library_definitions(extension, stack);
        stack.pop();
        let built = Arc::new(built?);
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(extension.to_owned(), built.clone());
        Ok(built)
    }

    /// `getLibraryDefinitions()`: whole-library overrides and removals,
    /// then `libraries-extend`.
    fn library_definitions(
        &self,
        extension: &str,
        stack: &mut Vec<String>,
    ) -> Result<ExtensionLibraries, AssetError> {
        let libraries = self.parser.build_by_extension(extension)?;
        let mut out: ExtensionLibraries = IndexMap::new();
        for (name_key, definition) in libraries {
            let name = key_string(&name_key);
            let Value::Array(definition) = definition else {
                continue;
            };
            match definition.get("override") {
                Some(Value::Bool(false)) => continue,
                Some(Value::Null) | None => {
                    let extended =
                        self.apply_libraries_extend(extension, &name, definition, stack)?;
                    out.insert(name, Arc::new(Library::from_definition(extended)));
                }
                Some(other) => {
                    let target = match other {
                        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
                        _ => String::new(),
                    };
                    // explode('/', $override): the first two parts.
                    let mut parts = target.split('/');
                    let rep_ext = parts.next().unwrap_or_default();
                    let rep_name = parts.next().unwrap_or_default();
                    let replacement = self.get(rep_ext, stack)?;
                    match replacement.get(rep_name) {
                        Some(lib) => {
                            out.insert(name, lib.clone());
                        }
                        None => {
                            return Err(AssetError::InvalidLibrariesOverride(format!(
                                "The specified library {target} does not exist."
                            )));
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// `applyLibrariesExtend()`.
    fn apply_libraries_extend(
        &self,
        extension: &str,
        library_name: &str,
        mut definition: PhpArray,
        stack: &mut Vec<String>,
    ) -> Result<PhpArray, AssetError> {
        let key = format!("{extension}/{library_name}");
        let Some(Value::Array(extends)) = self.parser.theme.libraries_extend.get(key.as_str())
        else {
            return Ok(definition);
        };
        for (_, extend) in extends.iter() {
            let Value::String(s) = extend else {
                return Err(AssetError::InvalidLibrariesExtend(
                    "The libraries-extend specification for each library must be a list of strings.".to_owned(),
                ));
            };
            let extend_name = String::from_utf8_lossy(s).into_owned();
            let (new_ext, new_name) = extend_name
                .split_once('/')
                .unwrap_or((extend_name.as_str(), ""));
            let new_libraries = self.get(new_ext, stack)?;
            match new_libraries.get(new_name) {
                Some(lib) => {
                    definition = nested_array::merge_deep(&[definition, lib.definition.clone()]);
                }
                None => {
                    return Err(AssetError::InvalidLibrariesExtend(format!(
                        "The specified library \"{extend_name}\" does not exist."
                    )));
                }
            }
        }
        Ok(definition)
    }
}
