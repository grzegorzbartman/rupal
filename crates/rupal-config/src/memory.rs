//! `Drupal\Core\Config\MemoryStorage` and the storage trait of the sync side
//! (file storage, memory storage, archives).

use crate::{FileStorage, Result};
use rupal_php_compat::Value;
use std::collections::BTreeMap;

/// A config storage that the sync side of export and import uses
/// ([`FileStorage`], [`MemoryStorage`]). Collections are named like
/// `language.fr`; the default collection is `""`.
pub trait SyncStorage {
    /// Reads a config object.
    fn read(&self, collection: &str, name: &str) -> Result<Option<Value>>;
    /// Writes a config object.
    fn write(&mut self, collection: &str, name: &str, data: &Value) -> Result<()>;
    /// Deletes a config object.
    fn delete(&mut self, collection: &str, name: &str) -> Result<bool>;
    /// Names that start with `prefix`, sorted.
    fn list_all(&self, collection: &str, prefix: &str) -> Result<Vec<String>>;
    /// The collections other than the default one, sorted.
    fn all_collection_names(&self) -> Result<Vec<String>>;
}

impl SyncStorage for FileStorage {
    fn read(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        FileStorage::read(self, collection, name)
    }
    fn write(&mut self, collection: &str, name: &str, data: &Value) -> Result<()> {
        FileStorage::write(self, collection, name, data)
    }
    fn delete(&mut self, collection: &str, name: &str) -> Result<bool> {
        FileStorage::delete(self, collection, name)
    }
    fn list_all(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        FileStorage::list_all(self, collection, prefix)
    }
    fn all_collection_names(&self) -> Result<Vec<String>> {
        FileStorage::all_collection_names(self)
    }
}

/// Config in memory (collection → name → data).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryStorage {
    collections: BTreeMap<String, BTreeMap<String, Value>>,
}

impl MemoryStorage {
    /// An empty storage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of config objects in all collections.
    pub fn len(&self) -> usize {
        self.collections.values().map(BTreeMap::len).sum()
    }

    /// True when there is no config object.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl SyncStorage for MemoryStorage {
    fn read(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        Ok(self
            .collections
            .get(collection)
            .and_then(|c| c.get(name))
            .cloned())
    }
    fn write(&mut self, collection: &str, name: &str, data: &Value) -> Result<()> {
        self.collections
            .entry(collection.to_string())
            .or_default()
            .insert(name.to_string(), data.clone());
        Ok(())
    }
    fn delete(&mut self, collection: &str, name: &str) -> Result<bool> {
        let Some(c) = self.collections.get_mut(collection) else {
            return Ok(false);
        };
        let removed = c.remove(name).is_some();
        if c.is_empty() {
            self.collections.remove(collection);
        }
        Ok(removed)
    }
    fn list_all(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        Ok(self
            .collections
            .get(collection)
            .map(|c| {
                c.keys()
                    .filter(|n| n.starts_with(prefix))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default())
    }
    fn all_collection_names(&self) -> Result<Vec<String>> {
        Ok(self
            .collections
            .iter()
            .filter(|(name, c)| !name.is_empty() && !c.is_empty())
            .map(|(name, _)| name.clone())
            .collect())
    }
}
