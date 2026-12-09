//! The `state` service (`Drupal\Core\State\State`) on the key/value
//! collection `state`.
//!
//! PHP State is a `CacheCollector`: it keeps the values that a request read
//! in the cache item `state` (bin `bootstrap`) and protects writes with a
//! lock. Rupal keeps a static cache per `State` value only; the persistent
//! cache collector is a gap.

use crate::{KeyValueStore, Result};
use serde_json::Value as Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The `state` service.
#[derive(Debug)]
pub struct State {
    store: Arc<dyn KeyValueStore>,
    cache: Mutex<HashMap<String, Option<Json>>>,
}

impl State {
    /// The collection name of state values.
    pub const COLLECTION: &'static str = "state";

    /// State on a key/value store of the collection `state`
    /// (`DatabaseStorage::new(conn, State::COLLECTION)`).
    pub fn new(store: Arc<dyn KeyValueStore>) -> Self {
        Self {
            store,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn cache(&self) -> MutexGuard<'_, HashMap<String, Option<Json>>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `get($key, $default)`: a stored `null` gives the default too (`??`).
    pub async fn get(&self, key: &str) -> Result<Option<Json>> {
        let cached = self.cache().get(key).cloned();
        let value = match cached {
            Some(v) => v,
            None => {
                let v = self.store.get(key).await?;
                self.cache().insert(key.to_owned(), v.clone());
                v
            }
        };
        Ok(value.filter(|v| !v.is_null()))
    }

    /// `get($key, $default)` with a default.
    pub async fn get_or(&self, key: &str, default: Json) -> Result<Json> {
        Ok(self.get(key).await?.unwrap_or(default))
    }

    /// `getMultiple($keys)`: every key, `None` for a missing value.
    /// The keys that are not in the static cache are read with one
    /// statement (`KeyValueStore::get_multiple()`, PHP's
    /// `CacheCollector::getMultiple()` → `keyValueStore->getMultiple()`).
    pub async fn get_multiple(&self, keys: &[String]) -> Result<Vec<(String, Option<Json>)>> {
        let missing: Vec<String> = {
            let cache = self.cache();
            let mut m: Vec<String> = Vec::new();
            for k in keys {
                if !cache.contains_key(k) && !m.contains(k) {
                    m.push(k.clone());
                }
            }
            m
        };
        if !missing.is_empty() {
            let found = self.store.get_multiple(&missing).await?;
            let mut cache = self.cache();
            for k in missing {
                let v = found.iter().find(|(f, _)| *f == k).map(|(_, v)| v.clone());
                cache.insert(k, v);
            }
        }
        let cache = self.cache();
        Ok(keys
            .iter()
            .map(|k| {
                let v = cache.get(k).cloned().flatten().filter(|v| !v.is_null());
                (k.clone(), v)
            })
            .collect())
    }

    /// `set($key, $value)`.
    pub async fn set(&self, key: &str, value: Json) -> Result<()> {
        self.set_multiple(vec![(key.to_owned(), value)]).await
    }

    /// `setMultiple($data)`.
    pub async fn set_multiple(&self, data: Vec<(String, Json)>) -> Result<()> {
        self.store.set_multiple(&data).await?;
        let mut cache = self.cache();
        for (k, v) in data {
            cache.insert(k, Some(v));
        }
        Ok(())
    }

    /// `delete($key)`.
    pub async fn delete(&self, key: &str) -> Result<()> {
        self.delete_multiple(&[key.to_owned()]).await
    }

    /// `deleteMultiple($keys)`.
    pub async fn delete_multiple(&self, keys: &[String]) -> Result<()> {
        self.store.delete_multiple(keys).await?;
        let mut cache = self.cache();
        for k in keys {
            cache.remove(k);
        }
        Ok(())
    }

    /// `resetCache()`.
    pub fn reset_cache(&self) {
        self.cache().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryStorage;
    use serde_json::json;

    #[tokio::test]
    async fn state_reads_through_its_cache() {
        let store = Arc::new(MemoryStorage::new(State::COLLECTION));
        let state = State::new(store.clone());
        assert_eq!(state.get("system.cron_last").await.unwrap(), None);
        // The miss is cached: a write behind the cache is not seen.
        store.set("system.cron_last", &json!(5)).await.unwrap();
        assert_eq!(state.get("system.cron_last").await.unwrap(), None);
        state.reset_cache();
        assert_eq!(state.get("system.cron_last").await.unwrap(), Some(json!(5)));
        state.set("k", json!(null)).await.unwrap();
        assert_eq!(state.get_or("k", json!("d")).await.unwrap(), json!("d"));
        state.delete("system.cron_last").await.unwrap();
        assert_eq!(store.get("system.cron_last").await.unwrap(), None);
    }
}
