//! `entity.memory_cache` per request: PHP's
//! `MemoryCache` that `EntityStorageBase::load()` reads before the database,
//! plus the per-request lists that PHP keeps in its entity field manager
//! (configurable field storages of an entity type, field names of a bundle).
//!
//! The cache is a `tokio::task_local!` scope like `DatabaseScope`:
//! `rupal-http` runs each request in a new scope,
//! so loads of concurrent requests never share state.
//! Outside a scope (CLI, tests) nothing is cached.
//!
//! Invalidation: `SqlContentEntityStorage::save()` and the delete helpers
//! call [`reset`] for the entity (`resetCache([$id])`); field storage and
//! field config writes call [`reset_field_definitions`].

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::base_field::FieldStorage;
use crate::sql::EntityValues;

tokio::task_local! {
    static SCOPE: Arc<EntityMemoryCache>;
}

/// The entity memory cache of one request.
#[derive(Debug, Default)]
pub struct EntityMemoryCache {
    inner: Mutex<Inner>,
    /// The persistent entity cache (bin `entity`, Rupal's prefixed cache
    /// IDs; [`crate::persistent_cache`]) of this request, if any.
    persistent: Option<Arc<dyn rupal_cache::CacheBackend>>,
}

#[derive(Debug, Default)]
struct Inner {
    /// (entity type, ID) → stored values of the default revision.
    values: HashMap<(String, i64), EntityValues>,
    /// Entity type → configurable field storages.
    storages: HashMap<String, Vec<FieldStorage>>,
    /// (entity type, bundle) → configurable field names.
    bundle_fields: HashMap<(String, String), Vec<String>>,
    /// (entity type, bundle) → the untranslatable fields
    /// (`sql::untranslatable_fields()`).
    untranslatable: HashMap<(String, String), Vec<String>>,
    /// (entity type, ID) → the langcodes of the default revision's other
    /// translations (`translation_langcodes()`), forgotten with the
    /// entity's values.
    langcodes: HashMap<(String, i64), Vec<String>>,
    /// Entity type → the field definition inputs (`sql::FieldInputs`) read
    /// with the persistent entity cache.
    field_inputs: HashMap<String, Arc<crate::sql::FieldInputs>>,
    /// A field definition write in this request: the persistent entity
    /// cache is not used for the rest of the request (the request's cache
    /// tag checksums still have the old `entity_field_info` count).
    persistent_off: bool,
    /// Persistent entity cache items read ahead (`persistent_cache::prefetch`):
    /// cache ID → data, taken once by the next read of the cache ID.
    prefetched: HashMap<String, serde_json::Value>,
}

impl EntityMemoryCache {
    /// A new, empty cache.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A new, empty cache whose misses read the persistent entity cache
    /// `backend` (`ContentEntityStorageBase::getFromPersistentCache()`;
    /// `rupal-http` gives the `entity` bin with Rupal's cache ID prefix,
    /// [`crate::persistent_cache`]).
    #[must_use]
    pub fn with_persistent_cache(backend: Arc<dyn rupal_cache::CacheBackend>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::default(),
            persistent: Some(backend),
        })
    }

    /// Runs `fut` with this cache as the request's entity memory cache.
    pub async fn scope<F: Future>(self: Arc<Self>, fut: F) -> F::Output {
        SCOPE.scope(self, fut).await
    }

    /// The cache of the current task; `None` outside a scope.
    #[must_use]
    pub fn current() -> Option<Arc<Self>> {
        SCOPE.try_with(Arc::clone).ok()
    }
}

/// The persistent entity cache of the current scope.
pub(crate) fn persistent() -> Option<Arc<dyn rupal_cache::CacheBackend>> {
    let backend = SCOPE.try_with(|c| c.persistent.clone()).ok().flatten()?;
    if with(|i| i.persistent_off).unwrap_or(false) {
        return None;
    }
    Some(backend)
}

fn with<R>(f: impl FnOnce(&mut Inner) -> R) -> Option<R> {
    SCOPE
        .try_with(|c| c.inner.lock().ok().map(|mut i| f(&mut i)))
        .ok()
        .flatten()
}

/// The cached values of an entity.
#[must_use]
pub fn get(entity_type: &str, id: i64) -> Option<EntityValues> {
    with(|i| i.values.get(&(entity_type.to_owned(), id)).cloned()).flatten()
}

/// The first item's `property` of `field` of an entity in the request's
/// memory cache (the default revision's default translation), outside a
/// workspace (whose memory cache holds the tracked revision). Callers
/// that read one column of the entity's tables use it to skip their
/// statement when the request already loaded the entity.
#[must_use]
pub fn field_value(
    entity_type: &str,
    id: i64,
    field: &str,
    property: &str,
) -> Option<rupal_database::Value> {
    if crate::workspaces::active().is_some() {
        return None;
    }
    with(|i| {
        let values = i.values.get(&(entity_type.to_owned(), id))?;
        let (_, items) = values.iter().find(|(n, _)| n == field)?;
        let (_, v) = items.first()?.iter().find(|(p, _)| p == property)?;
        Some(v.clone())
    })
    .flatten()
}

/// The langcodes of the other translations of an entity's default
/// revision, if the request knows them (outside a workspace).
#[must_use]
pub fn translation_langcodes(entity_type: &str, id: i64) -> Option<Vec<String>> {
    if crate::workspaces::active().is_some() {
        return None;
    }
    langcodes(entity_type, id)
}

/// Caches the loaded values of an entity (`setStaticCache()`).
pub fn set(entity_type: &str, id: i64, values: &EntityValues) {
    with(|i| {
        i.values
            .insert((entity_type.to_owned(), id), values.clone());
    });
}

/// `resetCache($ids)`: forgets the entities (all of the type for `None`).
pub fn reset(entity_type: &str, ids: Option<&[i64]>) {
    with(|i| match ids {
        Some(ids) => {
            for id in ids {
                i.values.remove(&(entity_type.to_owned(), *id));
                i.langcodes.remove(&(entity_type.to_owned(), *id));
                i.prefetched
                    .remove(&crate::persistent_cache::cid(entity_type, *id));
            }
        }
        None => {
            i.values.retain(|(t, _), _| t != entity_type);
            i.langcodes.retain(|(t, _), _| t != entity_type);
            let prefix = crate::persistent_cache::cid(entity_type, 0);
            let prefix = prefix.trim_end_matches('0');
            i.prefetched.retain(|c, _| !c.starts_with(prefix));
        }
    });
}

/// `ContentEntityStorageBase::resetCache($ids)`: forgets the entities in
/// the memory cache and deletes their persistent cache items in
/// `cache_entity`: Rupal's (`rupal:values:<entity type>:<id>`,
/// [`crate::persistent_cache`]) and PHP's (`values:<entity type>:<id>`;
/// every core content entity type has `persistent_cache` TRUE). Rupal never
/// writes PHP's cache ID: PHP reads a row it cannot unserialize as `FALSE`
/// and fails with a `TypeError` in `EntityStorageBase` (probe). A missing bin is not an error (PHP
/// `DatabaseBackend::catchException()`).
pub async fn reset_cache(conn: &rupal_database::Connection, entity_type: &str, ids: &[i64]) {
    reset(entity_type, Some(ids));
    crate::persistent_cache::delete(conn, entity_type, ids).await;
}

/// `resetCache()` without IDs: forgets all entities of the type in the
/// memory cache and deletes Rupal's persistent cache items of the type
/// (PHP's `deleteAll()` of the bin; PHP's rows stay, as after PHP's own
/// direct table updates such as `TermStorage::resetWeights()`).
pub async fn reset_cache_all(conn: &rupal_database::Connection, entity_type: &str) {
    reset(entity_type, None);
    crate::persistent_cache::delete_all(conn, entity_type).await;
}

/// Forgets the cached field storages and bundle field lists (a field
/// storage or field config was written in this request).
pub fn reset_field_definitions() {
    with(|i| {
        i.storages.clear();
        i.bundle_fields.clear();
        i.untranslatable.clear();
        i.values.clear();
        i.langcodes.clear();
        i.field_inputs.clear();
        i.prefetched.clear();
        i.persistent_off = true;
    });
}

pub(crate) fn set_prefetched(items: Vec<(String, serde_json::Value)>) {
    with(|i| i.prefetched.extend(items));
}

pub(crate) fn take_prefetched(cid: &str) -> Option<serde_json::Value> {
    with(|i| i.prefetched.remove(cid)).flatten()
}

pub(crate) fn field_inputs(entity_type: &str) -> Option<Arc<crate::sql::FieldInputs>> {
    with(|i| i.field_inputs.get(entity_type).cloned()).flatten()
}

pub(crate) fn set_field_inputs(entity_type: &str, inputs: crate::sql::FieldInputs) {
    with(|i| {
        i.field_inputs
            .insert(entity_type.to_owned(), Arc::new(inputs));
    });
}

pub(crate) fn storages(entity_type: &str) -> Option<Vec<FieldStorage>> {
    with(|i| i.storages.get(entity_type).cloned()).flatten()
}

pub(crate) fn set_storages(entity_type: &str, storages: &[FieldStorage]) {
    with(|i| {
        i.storages.insert(entity_type.to_owned(), storages.to_vec());
    });
}

pub(crate) fn bundle_fields(entity_type: &str, bundle: &str) -> Option<Vec<String>> {
    with(|i| {
        i.bundle_fields
            .get(&(entity_type.to_owned(), bundle.to_owned()))
            .cloned()
    })
    .flatten()
}

pub(crate) fn set_bundle_fields(entity_type: &str, bundle: &str, names: &[String]) {
    with(|i| {
        i.bundle_fields
            .insert((entity_type.to_owned(), bundle.to_owned()), names.to_vec());
    });
}

pub(crate) fn untranslatable(entity_type: &str, bundle: &str) -> Option<Vec<String>> {
    with(|i| {
        i.untranslatable
            .get(&(entity_type.to_owned(), bundle.to_owned()))
            .cloned()
    })
    .flatten()
}

pub(crate) fn set_untranslatable(entity_type: &str, bundle: &str, names: &[String]) {
    with(|i| {
        i.untranslatable
            .insert((entity_type.to_owned(), bundle.to_owned()), names.to_vec());
    });
}

pub(crate) fn langcodes(entity_type: &str, id: i64) -> Option<Vec<String>> {
    with(|i| i.langcodes.get(&(entity_type.to_owned(), id)).cloned()).flatten()
}

pub(crate) fn set_langcodes(entity_type: &str, id: i64, langcodes: &[String]) {
    with(|i| {
        i.langcodes
            .insert((entity_type.to_owned(), id), langcodes.to_vec());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn scoped_per_task_and_reset() {
        set("node", 1, &Vec::new());
        assert!(get("node", 1).is_none(), "no scope: nothing cached");
        let a = EntityMemoryCache::new();
        a.scope(async {
            set("node", 1, &vec![("nid".to_owned(), Vec::new())]);
            assert!(get("node", 1).is_some());
            let b = EntityMemoryCache::new();
            b.scope(async { assert!(get("node", 1).is_none()) }).await;
            reset("node", Some(&[1]));
            assert!(get("node", 1).is_none());
        })
        .await;
    }

    #[tokio::test]
    async fn translations_and_untranslatable_fields() {
        set_langcodes("node", 1, &["de".to_owned()]);
        assert!(langcodes("node", 1).is_none(), "no scope: nothing cached");
        EntityMemoryCache::new()
            .scope(async {
                set_langcodes("node", 1, &["de".to_owned()]);
                set_langcodes("node", 2, &[]);
                set_untranslatable("node", "article", &["nid".to_owned()]);
                assert_eq!(langcodes("node", 1), Some(vec!["de".to_owned()]));
                assert_eq!(
                    untranslatable("node", "article"),
                    Some(vec!["nid".to_owned()])
                );
                // resetCache([$id]) forgets the entity's translations.
                reset("node", Some(&[1]));
                assert!(langcodes("node", 1).is_none());
                assert_eq!(langcodes("node", 2), Some(Vec::new()));
                // A field config write forgets the field lists.
                reset_field_definitions();
                assert!(untranslatable("node", "article").is_none());
                assert!(langcodes("node", 2).is_none());
            })
            .await;
    }
}
