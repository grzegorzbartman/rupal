//! `Cache::mergeTags()`, `Cache::mergeContexts()`, `Cache::buildTags()` and
//! `CacheableMetadata` with the same merge rules as PHP.

use crate::MaxAge;
use serde::{Deserialize, Serialize};

/// Merges lists and removes duplicates. Keeps the first position of each value
/// (PHP `array_values(array_unique(array_merge(...)))`).
fn merge_unique<'a>(lists: impl IntoIterator<Item = &'a [String]>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for list in lists {
        for item in list {
            if !out.iter().any(|x| x == item) {
                out.push(item.clone());
            }
        }
    }
    out
}

/// `Cache::mergeTags(...$cache_tags)`.
pub fn merge_tags<'a>(lists: impl IntoIterator<Item = &'a [String]>) -> Vec<String> {
    merge_unique(lists)
}

/// `Cache::mergeContexts(...$cache_contexts)`. Token validation comes with the
/// cache contexts manager.
pub fn merge_contexts<'a>(lists: impl IntoIterator<Item = &'a [String]>) -> Vec<String> {
    merge_unique(lists)
}

/// `Cache::buildTags($prefix, $suffixes, $glue)`.
pub fn build_tags(prefix: &str, suffixes: &[impl ToString], glue: &str) -> Vec<String> {
    suffixes
        .iter()
        .map(|s| format!("{prefix}{glue}{}", s.to_string()))
        .collect()
}

/// An object with cacheability metadata (`CacheableDependencyInterface`).
pub trait CacheableDependency {
    /// Cache contexts.
    fn cache_contexts(&self) -> &[String];
    /// Cache tags.
    fn cache_tags(&self) -> &[String];
    /// Max-age.
    fn cache_max_age(&self) -> MaxAge;
}

/// `CacheableMetadata`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheableMetadata {
    /// Cache tags.
    pub tags: Vec<String>,
    /// Cache contexts.
    pub contexts: Vec<String>,
    /// Max-age.
    pub max_age: MaxAge,
}

impl CacheableMetadata {
    /// Empty metadata: no tags, no contexts, permanent.
    pub fn new() -> Self {
        Self::default()
    }

    /// `CacheableMetadata::createFromObject()` for an object with metadata.
    pub fn from_dependency(dep: &impl CacheableDependency) -> Self {
        Self {
            tags: dep.cache_tags().to_vec(),
            contexts: dep.cache_contexts().to_vec(),
            max_age: dep.cache_max_age(),
        }
    }

    /// `CacheableMetadata::merge()`. Same shortcuts as PHP: when one side has
    /// no tags (or contexts), the other side is used without de-duplication.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let pick = |a: &Vec<String>, b: &Vec<String>| {
            if a.is_empty() {
                b.clone()
            } else if b.is_empty() {
                a.clone()
            } else {
                merge_unique([a.as_slice(), b.as_slice()])
            }
        };
        Self {
            contexts: pick(&self.contexts, &other.contexts),
            tags: pick(&self.tags, &other.tags),
            max_age: self.max_age.merge(other.max_age),
        }
    }

    /// `addCacheTags()`: no change for an empty list.
    pub fn add_tags(&mut self, tags: &[String]) -> &mut Self {
        if !tags.is_empty() {
            self.tags = merge_tags([self.tags.as_slice(), tags]);
        }
        self
    }

    /// `addCacheContexts()`: no change for an empty list.
    pub fn add_contexts(&mut self, contexts: &[String]) -> &mut Self {
        if !contexts.is_empty() {
            self.contexts = merge_contexts([self.contexts.as_slice(), contexts]);
        }
        self
    }

    /// `mergeCacheMaxAge()`.
    pub fn merge_max_age(&mut self, max_age: MaxAge) -> &mut Self {
        self.max_age = self.max_age.merge(max_age);
        self
    }

    /// `addCacheableDependency()`.
    pub fn add_dependency(&mut self, dep: &impl CacheableDependency) -> &mut Self {
        self.add_contexts(dep.cache_contexts());
        self.add_tags(dep.cache_tags());
        self.merge_max_age(dep.cache_max_age())
    }
}

impl CacheableDependency for CacheableMetadata {
    fn cache_contexts(&self) -> &[String] {
        &self.contexts
    }
    fn cache_tags(&self) -> &[String] {
        &self.tags
    }
    fn cache_max_age(&self) -> MaxAge {
        self.max_age
    }
}
