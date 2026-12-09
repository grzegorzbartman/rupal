//! `Drupal\Core\Config\FileStorage`: one YAML file for each config object.

use crate::{ConfigError, Result};
use rupal_php_compat::Value;
use std::path::{Path, PathBuf};

/// Config storage in a directory (for example the sync directory).
#[derive(Debug, Clone)]
pub struct FileStorage {
    directory: PathBuf,
}

fn io(path: &Path, source: std::io::Error) -> ConfigError {
    ConfigError::Io {
        path: path.display().to_string(),
        source,
    }
}

impl FileStorage {
    /// Storage in `directory`.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    /// The directory of a collection (`language.fr` is `language/fr`).
    pub fn collection_directory(&self, collection: &str) -> PathBuf {
        if collection.is_empty() {
            self.directory.clone()
        } else {
            self.directory.join(collection.replace('.', "/"))
        }
    }

    /// The file of a config object.
    pub fn file_path(&self, collection: &str, name: &str) -> PathBuf {
        self.collection_directory(collection)
            .join(format!("{name}.yml"))
    }

    /// Reads a config object. `None` if the file does not exist.
    pub fn read(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        let path = self.file_path(collection, name);
        let raw = match std::fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(&path, e)),
        };
        rupal_yaml::decode(&raw)
            .map(Some)
            .map_err(|e| ConfigError::Decode {
                name: name.to_string(),
                reason: e.to_string(),
            })
    }

    /// Writes a config object as YAML.
    pub fn write(&self, collection: &str, name: &str, data: &Value) -> Result<()> {
        let dir = self.collection_directory(collection);
        std::fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
        let yaml = rupal_yaml::encode(data).map_err(|e| ConfigError::Encode {
            name: name.to_string(),
            reason: e.to_string(),
        })?;
        let path = self.file_path(collection, name);
        std::fs::write(&path, yaml).map_err(|e| io(&path, e))
    }

    /// Deletes a config object.
    pub fn delete(&self, collection: &str, name: &str) -> Result<bool> {
        let path = self.file_path(collection, name);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io(&path, e)),
        }
    }

    /// Names that start with `prefix` (PHP `listAll()`; sorted by name).
    pub fn list_all(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        let dir = self.collection_directory(collection);
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io(&dir, e)),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| io(&dir, e))?;
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.starts_with('.') || !entry.path().is_file() {
                continue;
            }
            if let Some(name) = file.strip_suffix(".yml")
                && name.starts_with(prefix)
            {
                names.push(name.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    /// All collections: subdirectories that contain `.yml` files, as dotted names, sorted.
    pub fn all_collection_names(&self) -> Result<Vec<String>> {
        fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                if !entry.path().is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let full = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                walk(&entry.path(), &full, out)?;
                let has_yml = std::fs::read_dir(entry.path())?.any(|f| {
                    f.ok().is_some_and(|f| {
                        let n = f.file_name().to_string_lossy().into_owned();
                        !n.starts_with('.') && n.ends_with(".yml")
                    })
                });
                if has_yml {
                    out.push(full);
                }
            }
            Ok(())
        }
        let mut out = Vec::new();
        if self.directory.is_dir() {
            walk(&self.directory, "", &mut out).map_err(|e| io(&self.directory, e))?;
        }
        out.sort();
        Ok(out)
    }
}
