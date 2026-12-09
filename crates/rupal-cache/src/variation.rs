//! `VariationCache`: a cache that varies its items by cache contexts, with
//! cache redirects for contexts that are only known after the item was
//! built (`Drupal\Core\Cache\VariationCache`).
//!
//! The cache ID is `implode(':', $keys + context keys)`, for example
//! `entity_view:node:1:full:[languages:language_interface]=en:[theme]=olivero`.
//! A redirect is stored as JSON `{"__cache_redirect": {"contexts": [...]}}`
//! (PHP stores a `CacheRedirect` object; cache data is Rust-only).
//!
//! Not ported: the per-request redirect chain cache (an optimization).

use crate::context::{CacheContextError, CacheContextsManager};
use crate::storage::{CACHE_PERMANENT, CacheBackend, CacheData, CacheError, CacheItem};
use crate::{CacheableMetadata, MaxAge};
use rupal_kernel::TimeInterface;
use std::sync::Arc;

/// The JSON key of a stored cache redirect.
pub const REDIRECT_KEY: &str = "__cache_redirect";

/// An error of the variation cache.
#[derive(Debug, thiserror::Error)]
pub enum VariationCacheError {
    /// The cache backend failed.
    #[error(transparent)]
    Cache(#[from] CacheError),
    /// A cache context is not valid.
    #[error(transparent)]
    Context(#[from] CacheContextError),
    /// PHP `LogicException`: the final contexts lack initial contexts.
    #[error(
        "The complete set of cache contexts for a variation cache item must contain all of the initial cache contexts, missing: {0}."
    )]
    MissingContexts(String),
    /// PHP `LogicException`: a redirect that has nothing in common.
    #[error(
        "Trying to overwrite a cache redirect for \"{0}\" with one that has nothing in common."
    )]
    RedirectConflict(String),
}

/// `VariationCache` on one cache bin.
#[derive(Debug, Clone)]
pub struct VariationCache {
    backend: Arc<dyn CacheBackend>,
    contexts: Arc<CacheContextsManager>,
    time: Arc<dyn TimeInterface>,
}

fn redirect_contexts(data: &CacheData) -> Option<Vec<String>> {
    let contexts = data.as_object()?.get(REDIRECT_KEY)?.get("contexts")?;
    Some(
        contexts
            .as_array()?
            .iter()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect(),
    )
}

fn redirect_data(contexts: &[String]) -> CacheData {
    serde_json::json!({ REDIRECT_KEY: { "contexts": contexts } })
}

impl VariationCache {
    /// A variation cache on `backend`.
    pub fn new(
        backend: Arc<dyn CacheBackend>,
        contexts: Arc<CacheContextsManager>,
        time: Arc<dyn TimeInterface>,
    ) -> Self {
        Self {
            backend,
            contexts,
            time,
        }
    }

    /// The cache backend.
    pub fn backend(&self) -> &Arc<dyn CacheBackend> {
        &self.backend
    }

    /// `createCacheIdFast()`: the keys plus the context keys, joined by `:`.
    pub fn cache_id(
        &self,
        keys: &[String],
        contexts: &[String],
    ) -> Result<String, CacheContextError> {
        let mut parts = keys.to_vec();
        if !contexts.is_empty() {
            parts.extend(self.contexts.convert_tokens_to_keys(contexts)?.keys);
        }
        Ok(parts.join(":"))
    }

    /// `getRedirectChain()`: (cid, item) pairs; the last item is the result
    /// or `None`.
    async fn redirect_chain(
        &self,
        keys: &[String],
        initial: &CacheableMetadata,
    ) -> Result<Vec<(String, Option<CacheItem>)>, VariationCacheError> {
        let mut chain = Vec::new();
        let mut cid = self.cache_id(keys, &initial.contexts)?;
        loop {
            let item = self.backend.get(&cid, false).await?;
            let next = item.as_ref().and_then(|i| redirect_contexts(&i.data));
            chain.push((cid.clone(), item));
            match next {
                Some(contexts) => cid = self.cache_id(keys, &contexts)?,
                None => return Ok(chain),
            }
        }
    }

    /// `get($keys, $initial_cacheability)`.
    pub async fn get(
        &self,
        keys: &[String],
        initial: &CacheableMetadata,
    ) -> Result<Option<CacheItem>, VariationCacheError> {
        let chain = self.redirect_chain(keys, initial).await?;
        Ok(chain.into_iter().last().and_then(|(_, item)| item))
    }

    /// `getMultiple($items)`: the items of several `(keys, initial
    /// cacheability)` pairs, one backend `getMultiple()` per step of the
    /// redirect chains (all first steps, then all second steps, ...), in the
    /// order of `items`. An item whose cache ID cannot be computed (a cache
    /// context of the request is unknown) is `None`.
    ///
    /// # Errors
    ///
    /// Backend errors.
    pub async fn get_multiple(
        &self,
        items: &[(Vec<String>, CacheableMetadata)],
    ) -> Result<Vec<Option<CacheItem>>, VariationCacheError> {
        let mut out: Vec<Option<CacheItem>> = vec![None; items.len()];
        let mut pending: Vec<(usize, String)> = items
            .iter()
            .enumerate()
            .filter_map(|(i, (keys, initial))| {
                self.cache_id(keys, &initial.contexts).ok().map(|c| (i, c))
            })
            .collect();
        while !pending.is_empty() {
            let mut cids: Vec<String> = Vec::new();
            for (_, c) in &pending {
                if !cids.contains(c) {
                    cids.push(c.clone());
                }
            }
            let found = self.backend.get_multiple(&mut cids, false).await?;
            let mut next = Vec::new();
            for (i, cid) in pending {
                let Some(item) = found.iter().find(|it| it.cid == cid) else {
                    continue;
                };
                match redirect_contexts(&item.data) {
                    Some(contexts) => {
                        if let Ok(c) = self.cache_id(&items[i].0, &contexts) {
                            next.push((i, c));
                        }
                    }
                    None => out[i] = Some(item.clone()),
                }
            }
            pending = next;
        }
        Ok(out)
    }

    /// `set($keys, $data, $cacheability, $initial_cacheability)`.
    pub async fn set(
        &self,
        keys: &[String],
        data: CacheData,
        cacheability: &CacheableMetadata,
        initial: &CacheableMetadata,
    ) -> Result<(), VariationCacheError> {
        let contexts = &cacheability.contexts;
        let missing: Vec<&str> = initial
            .contexts
            .iter()
            .filter(|c| !contexts.contains(c))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return Err(VariationCacheError::MissingContexts(missing.join(", ")));
        }
        if cacheability.max_age == MaxAge::UNCACHEABLE {
            return Ok(());
        }
        // createCacheId(): also merges the context cacheability.
        let context_keys = if contexts.is_empty() {
            None
        } else {
            Some(self.contexts.convert_tokens_to_keys(contexts)?)
        };
        let mut optimized = cacheability.clone();
        let mut parts = keys.to_vec();
        if let Some(ck) = context_keys {
            parts.extend(ck.keys);
            optimized = optimized.merge(&ck.cacheability);
        }
        let cid = parts.join(":");

        let chain = self.redirect_chain(keys, initial).await?;
        if !chain.iter().any(|(c, _)| *c == cid) {
            let mut previous_step_contexts = initial.contexts.clone();
            let mut redirect_cid: Option<String> = None;
            for (chain_cid, result) in &chain {
                let Some(result_contexts) =
                    result.as_ref().and_then(|r| redirect_contexts(&r.data))
                else {
                    continue;
                };
                if result_contexts.iter().any(|c| !contexts.contains(c)) {
                    let common: Vec<String> = result_contexts
                        .iter()
                        .filter(|c| contexts.contains(c))
                        .cloned()
                        .collect();
                    if common.iter().all(|c| previous_step_contexts.contains(c)) {
                        return Err(VariationCacheError::RedirectConflict(chain_cid.clone()));
                    }
                    let mut target = chain_cid.clone();
                    if common != *contexts {
                        self.backend
                            .set(chain_cid, redirect_data(&common), CACHE_PERMANENT, &[])
                            .await?;
                        target = self.cache_id(keys, &common)?;
                    }
                    redirect_cid = Some(target);
                    break;
                }
                previous_step_contexts = result_contexts;
            }
            // Without a break, PHP uses the cid of the last chain step.
            let redirect_cid = match redirect_cid {
                Some(c) => c,
                None => chain.last().map(|(c, _)| c.clone()).unwrap_or_default(),
            };
            self.backend
                .set(&redirect_cid, redirect_data(contexts), CACHE_PERMANENT, &[])
                .await?;
        }
        let expire = match cacheability.max_age {
            MaxAge::Permanent => CACHE_PERMANENT,
            MaxAge::Seconds(s) => self.time.request_time() + i64::from(s),
        };
        self.backend
            .set(&cid, data, expire, &optimized.tags)
            .await?;
        Ok(())
    }

    /// `delete($keys, $initial_cacheability)`.
    pub async fn delete(
        &self,
        keys: &[String],
        initial: &CacheableMetadata,
    ) -> Result<(), VariationCacheError> {
        let chain = self.redirect_chain(keys, initial).await?;
        if let Some((cid, Some(_))) = chain.last() {
            self.backend.delete(cid).await?;
        }
        Ok(())
    }

    /// `invalidate($keys, $initial_cacheability)`.
    pub async fn invalidate(
        &self,
        keys: &[String],
        initial: &CacheableMetadata,
    ) -> Result<(), VariationCacheError> {
        let chain = self.redirect_chain(keys, initial).await?;
        if let Some((cid, Some(_))) = chain.last() {
            self.backend.invalidate(cid).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FixedCacheContext, MemoryBackend};
    use rupal_kernel::ManualTime;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn meta(contexts: &[&str]) -> CacheableMetadata {
        CacheableMetadata {
            contexts: s(contexts),
            ..CacheableMetadata::new()
        }
    }

    /// `getMultiple()` follows each item's redirect chain and returns the
    /// items in the order asked; a miss is `None`.
    #[tokio::test]
    async fn get_multiple_follows_redirects() {
        let time = Arc::new(ManualTime::new(1_000));
        let mut contexts = CacheContextsManager::new();
        contexts.register("theme", Arc::new(FixedCacheContext::new("olivero")));
        contexts.register("route", Arc::new(FixedCacheContext::new("r1")));
        let cache = VariationCache::new(
            Arc::new(MemoryBackend::new(time.clone())),
            Arc::new(contexts),
            time,
        );
        // "a" bubbles `route`: a redirect at the initial cid.
        cache
            .set(
                &s(&["a"]),
                serde_json::json!("A"),
                &meta(&["theme", "route"]),
                &meta(&["theme"]),
            )
            .await
            .unwrap();
        cache
            .set(
                &s(&["b"]),
                serde_json::json!("B"),
                &meta(&["theme"]),
                &meta(&["theme"]),
            )
            .await
            .unwrap();
        let got = cache
            .get_multiple(&[
                (s(&["b"]), meta(&["theme"])),
                (s(&["missing"]), meta(&["theme"])),
                (s(&["a"]), meta(&["theme"])),
            ])
            .await
            .unwrap();
        let data: Vec<Option<serde_json::Value>> =
            got.into_iter().map(|i| i.map(|i| i.data)).collect();
        assert_eq!(
            data,
            vec![
                Some(serde_json::json!("B")),
                None,
                Some(serde_json::json!("A"))
            ]
        );
        assert_eq!(
            cache
                .get(&s(&["a"]), &meta(&["theme"]))
                .await
                .unwrap()
                .map(|i| i.data),
            Some(serde_json::json!("A"))
        );
    }
}
