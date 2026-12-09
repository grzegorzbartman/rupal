//! The render cache: `RenderCache` + `PlaceholderingRenderCache` on the
//! [`VariationCache`] of rupal-cache.
//!
//! Cached data is the cacheable render array (`#markup`, `#attached`,
//! `#cache`) as JSON (cache data is Rust-only). Cache IDs are
//! the PHP ones: `implode(':', $keys + context keys)`.

use crate::metadata::cacheability_of;
use crate::php_json::{array_from_json, array_to_json};
use crate::placeholder::{
    AutoPlaceholderConditions, can_create_placeholder, create_placeholder,
    should_automatically_placeholder,
};
use crate::{Element, RenderError, RenderString};
use rupal_cache::{
    CacheBackend, CacheContextsManager, CacheItem, CacheableMetadata, VariationCache,
    VariationCacheError, merge_contexts,
};
use rupal_kernel::TimeInterface;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// One element of [`RenderCache::get_multiple`]: its key in the
/// placeholders, its cache keys, its initial cacheability.
type BinItem = (ArrayKey, Vec<String>, CacheableMetadata);

/// One element of [`RenderCache::preload`]: its cache keys and its initial
/// cacheability (with the required cache contexts).
type PreloadItem = (Vec<String>, CacheableMetadata);

/// The default render cache bin.
pub const DEFAULT_BIN: &str = "render";

/// `render_cache` (`PlaceholderingRenderCache`).
#[derive(Debug)]
pub struct RenderCache {
    bins: HashMap<String, VariationCache>,
    contexts: Arc<CacheContextsManager>,
    method_cacheable: bool,
    placeholder_results: Mutex<HashMap<String, Element>>,
    /// [`RenderCache::preload`]ed lookups (hit or miss) by
    /// [`RenderCache::preload_key`]; each is used once.
    preloaded: Mutex<HashMap<String, Option<CacheItem>>>,
}

impl RenderCache {
    /// A render cache with one bin (`render`) on `backend`.
    pub fn new(
        backend: Arc<dyn CacheBackend>,
        contexts: Arc<CacheContextsManager>,
        time: Arc<dyn TimeInterface>,
    ) -> Self {
        let mut bins = HashMap::new();
        bins.insert(
            DEFAULT_BIN.to_owned(),
            VariationCache::new(backend, contexts.clone(), time),
        );
        Self {
            bins,
            contexts,
            method_cacheable: true,
            placeholder_results: Mutex::new(HashMap::new()),
            preloaded: Mutex::new(HashMap::new()),
        }
    }

    /// Adds a bin for `#cache['bin']`.
    pub fn add_bin(&mut self, name: &str, cache: VariationCache) {
        self.bins.insert(name.to_owned(), cache);
    }

    /// Sets `Request::isMethodCacheable()` (GET/HEAD: true).
    pub fn set_method_cacheable(&mut self, cacheable: bool) {
        self.method_cacheable = cacheable;
    }

    /// [`RenderCache::set_method_cacheable`] for a builder chain.
    #[must_use]
    pub fn with_method_cacheable(mut self, cacheable: bool) -> Self {
        self.method_cacheable = cacheable;
        self
    }

    /// The variation cache of a bin.
    pub fn bin(&self, name: &str) -> Option<&VariationCache> {
        self.bins.get(name)
    }

    fn bin_of(&self, el: &Element) -> Option<&VariationCache> {
        let name = el
            .cache
            .as_ref()
            .and_then(|c| c.bin.as_deref())
            .unwrap_or(DEFAULT_BIN);
        self.bins.get(name)
    }

    /// `isElementCacheable()`.
    fn is_cacheable(el: &Element) -> bool {
        let Some(c) = &el.cache else { return false };
        c.max_age != Some(rupal_cache::MaxAge::UNCACHEABLE) && c.keys.is_some()
    }

    /// `getCacheableRenderArray()` (`#cache_properties` is not ported).
    pub fn cacheable_render_array(el: &Element) -> Element {
        let meta = cacheability_of(el);
        let mut data = Element {
            markup: Some(RenderString::markup(
                el.markup
                    .as_ref()
                    .map(RenderString::as_str)
                    .unwrap_or_default(),
            )),
            attached: Some(el.attached.clone().unwrap_or_default()),
            ..Element::default()
        };
        let c = data.cache_mut();
        c.contexts = Some(meta.contexts);
        c.tags = Some(meta.tags);
        c.max_age = Some(meta.max_age);
        data
    }

    fn placeholder_key(el: &Element) -> String {
        create_placeholder(el)
            .markup
            .map(RenderString::into_string)
            .unwrap_or_default()
    }

    /// `RenderCache::get()` without the placeholdering: the cached render
    /// array, or `None` (not cacheable, miss, a cache context that this
    /// request cannot compute, or a `CACHE_MISS_IF_UNCACHEABLE_HTTP_METHOD`
    /// item on POST).
    async fn get_raw(&self, el: &Element) -> Result<Option<PhpArray>, RenderError> {
        if !Self::is_cacheable(el) {
            return Ok(None);
        }
        let Some(bin) = self.bin_of(el) else {
            return Ok(None);
        };
        let keys = el.cache_keys().unwrap_or_default();
        let initial = cacheability_of(el);
        let preloaded = self
            .preloaded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&Self::preload_key(
                Self::bin_name(el),
                keys,
                &initial.contexts,
            ));
        let lookup = match preloaded {
            Some(item) => Ok(item),
            None => bin.get(keys, &initial).await,
        };
        let item = match lookup {
            Ok(Some(item)) => item,
            Ok(None) => return Ok(None),
            // A context Rupal does not compute: the element is not cached
            // (it renders as if the cache missed).
            Err(VariationCacheError::Context(_)) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !self.method_cacheable
            && item
                .tags
                .iter()
                .any(|t| t.starts_with("CACHE_MISS_IF_UNCACHEABLE_HTTP_METHOD:"))
        {
            return Ok(None);
        }
        Ok(array_from_json(&item.data))
    }

    fn bin_name(el: &Element) -> &str {
        el.cache
            .as_ref()
            .and_then(|c| c.bin.as_deref())
            .unwrap_or(DEFAULT_BIN)
    }

    fn preload_key(bin: &str, keys: &[String], contexts: &[String]) -> String {
        format!("{bin}\u{0}{}\u{0}{}", keys.join(":"), contexts.join(","))
    }

    /// Reads the render cache items of several render arrays that the
    /// renderer will look up one by one later in this request (the rows of
    /// a view: [`RenderCache::get`] of each row), with one variation cache
    /// `getMultiple()` per bin instead of one lookup (two with a cache
    /// redirect) per array. `required_contexts` are the renderer's
    /// `required_cache_contexts`, which it adds to each cacheable element
    /// before its lookup. A later [`RenderCache::get`] of an element with
    /// the same bin, keys and contexts uses the preloaded result once; a
    /// lookup that differs reads the cache as before. Errors are ignored:
    /// the lookups then happen one by one.
    pub async fn preload(&self, elements: &[PhpArray], required_contexts: &[String]) {
        let mut by_bin: Vec<(String, Vec<PreloadItem>)> = Vec::new();
        for array in elements {
            let Ok(el) = Element::from_php(array) else {
                continue;
            };
            if !Self::is_cacheable(&el)
                || (el.create_placeholder == Some(true) && self.method_cacheable)
            {
                continue;
            }
            let mut initial = cacheability_of(&el);
            initial.contexts = merge_contexts([initial.contexts.as_slice(), required_contexts]);
            let keys = el.cache_keys().unwrap_or_default().to_vec();
            let bin = Self::bin_name(&el).to_owned();
            match by_bin.iter_mut().find(|(b, _)| *b == bin) {
                Some((_, list)) => list.push((keys, initial)),
                None => by_bin.push((bin, vec![(keys, initial)])),
            }
        }
        for (bin, items) in by_bin {
            let Some(cache) = self.bins.get(&bin) else {
                continue;
            };
            let Ok(found) = cache.get_multiple(&items).await else {
                continue;
            };
            let mut preloaded = self.preloaded.lock().unwrap_or_else(|e| e.into_inner());
            for ((keys, initial), item) in items.iter().zip(found) {
                preloaded.insert(Self::preload_key(&bin, keys, &initial.contexts), item);
            }
        }
    }

    /// `get($elements)`.
    pub async fn get(
        &self,
        el: &Element,
        conditions: &AutoPlaceholderConditions,
    ) -> Result<Option<Element>, RenderError> {
        if el.create_placeholder == Some(false) {
            let key = Self::placeholder_key(el);
            let hit = self
                .placeholder_results
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&key)
                .cloned();
            if hit.is_some() {
                return Ok(hit);
            }
        }
        let Some(array) = self.get_raw(el).await? else {
            return Ok(None);
        };
        let cached = Element::from_php(&array)?;
        if can_create_placeholder(el)
            && should_automatically_placeholder(&cached, conditions, &self.contexts)?
        {
            return Ok(Some(self.create_placeholder_and_remember(cached, el)));
        }
        Ok(Some(cached))
    }

    /// `RenderCache::getMultiple($multiple_elements)` (what `CachedStrategy`
    /// asks): the cached render arrays of the render arrays in `multiple`
    /// that are in the cache, under the same keys, in `multiple`'s order.
    ///
    /// # Errors
    ///
    /// Cache backend errors; a render array that is not an element.
    pub async fn get_multiple(&self, multiple: &PhpArray) -> Result<PhpArray, RenderError> {
        // The cacheable elements, grouped by bin (PHP: `$bin_map`).
        let mut by_bin: Vec<(&str, Vec<BinItem>)> = Vec::new();
        for (key, value) in multiple.iter() {
            let Some(array) = value.as_array() else {
                continue;
            };
            let el = Element::from_php(array)?;
            if !Self::is_cacheable(&el) {
                continue;
            }
            let bin = el
                .cache
                .as_ref()
                .and_then(|c| c.bin.as_deref())
                .unwrap_or(DEFAULT_BIN);
            let Some((name, _)) = self.bins.get_key_value(bin) else {
                continue;
            };
            let entry = (
                key.clone(),
                el.cache_keys().unwrap_or_default().to_vec(),
                cacheability_of(&el),
            );
            match by_bin.iter_mut().find(|(b, _)| *b == name.as_str()) {
                Some((_, list)) => list.push(entry),
                None => by_bin.push((name.as_str(), vec![entry])),
            }
        }
        let mut hits: Vec<(ArrayKey, PhpArray)> = Vec::new();
        for (bin, list) in by_bin {
            let Some(cache) = self.bins.get(bin) else {
                continue;
            };
            let items: Vec<(Vec<String>, CacheableMetadata)> = list
                .iter()
                .map(|(_, k, m)| (k.clone(), m.clone()))
                .collect();
            let found = cache.get_multiple(&items).await?;
            for ((key, _, _), item) in list.into_iter().zip(found) {
                let Some(item) = item else { continue };
                if !self.method_cacheable
                    && item
                        .tags
                        .iter()
                        .any(|t| t.starts_with("CACHE_MISS_IF_UNCACHEABLE_HTTP_METHOD:"))
                {
                    continue;
                }
                if let Some(array) = array_from_json(&item.data) {
                    hits.push((key, array));
                }
            }
        }
        // In the order of `multiple`.
        let mut out = PhpArray::new();
        for (key, _) in multiple.iter() {
            if let Some((_, array)) = hits.iter().find(|(k, _)| k == key) {
                out.insert(key.clone(), Value::Array(array.clone()));
            }
        }
        Ok(out)
    }

    fn create_placeholder_and_remember(
        &self,
        rendered: Element,
        pre_bubbling: &Element,
    ) -> Element {
        let placeholder = create_placeholder(pre_bubbling);
        let key = placeholder
            .markup
            .as_ref()
            .map(RenderString::as_str)
            .unwrap_or_default()
            .to_owned();
        self.placeholder_results
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, rendered);
        placeholder
    }

    /// `set(&$elements, $pre_bubbling_elements)`. May replace the element
    /// with a placeholder (`PlaceholderingRenderCache`).
    pub async fn set(
        &self,
        el: &mut Element,
        pre_bubbling: &Element,
        conditions: &AutoPlaceholderConditions,
    ) -> Result<(), RenderError> {
        if !self.method_cacheable {
            return Ok(());
        }
        if Self::is_cacheable(el)
            && let Some(bin) = self.bin_of(el)
        {
            let data = Self::cacheable_render_array(el);
            let mut cacheability = cacheability_of(&data);
            cacheability.add_tags(&["rendered".to_owned()]);
            let keys = el.cache_keys().unwrap_or_default().to_vec();
            match bin
                .set(
                    &keys,
                    array_to_json(&data.to_php()),
                    &cacheability,
                    &cacheability_of(pre_bubbling),
                )
                .await
            {
                // A context Rupal does not compute: not cached.
                Ok(()) | Err(VariationCacheError::Context(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        if can_create_placeholder(pre_bubbling)
            && should_automatically_placeholder(el, conditions, &self.contexts)?
        {
            let rendered = Self::cacheable_render_array(el);
            *el = self.create_placeholder_and_remember(rendered, pre_bubbling);
        }
        Ok(())
    }

    /// The initial cacheability of an element (for tests and debugging).
    pub fn initial_cacheability(el: &Element) -> CacheableMetadata {
        cacheability_of(el)
    }
}
