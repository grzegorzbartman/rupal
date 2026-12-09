//! Cache contexts: `CacheContextsManager`, `ContextCacheKeys` and the
//! `CacheContextInterface` of `Drupal\Core\Cache\Context`.
//!
//! A cache context gives a string value for the current request (for
//! example `[user.roles]=anonymous`). Each context is a [`CacheContext`]
//! registered under its ID (`user.roles`, not the service ID
//! `cache_context.user.roles`).

use crate::{CacheableMetadata, MaxAge};
use indexmap::IndexMap;
use std::sync::Arc;

/// `CacheContextInterface` and `CalculatedCacheContextInterface` in one trait:
/// `parameter` is `None` for a context token without `:`.
pub trait CacheContext: Send + Sync + std::fmt::Debug {
    /// `getContext($parameter)`: the value for the current request.
    fn context(&self, parameter: Option<&str>) -> String;

    /// `getCacheableMetadata($parameter)`. Default: no metadata (permanent).
    fn cacheable_metadata(&self, _parameter: Option<&str>) -> CacheableMetadata {
        CacheableMetadata::new()
    }
}

/// A context with a fixed value (tests, fixtures).
#[derive(Debug, Clone)]
pub struct FixedCacheContext {
    /// The value returned for any parameter.
    pub value: String,
    /// The metadata returned by `cacheable_metadata()`.
    pub metadata: CacheableMetadata,
}

impl FixedCacheContext {
    /// A permanent context with this value.
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            metadata: CacheableMetadata::new(),
        }
    }
}

impl CacheContext for FixedCacheContext {
    fn context(&self, _parameter: Option<&str>) -> String {
        self.value.clone()
    }

    fn cacheable_metadata(&self, _parameter: Option<&str>) -> CacheableMetadata {
        self.metadata.clone()
    }
}

/// An error of the cache contexts manager.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CacheContextError {
    /// `"%s" is not a valid cache context ID.` (PHP `LogicException`).
    #[error("\"{0}\" is not a valid cache context ID.")]
    InvalidContext(String),
}

/// `ContextCacheKeys`: the cache keys of a set of contexts plus the
/// cacheability of the contexts that were optimized away.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextCacheKeys {
    /// `getKeys()`: `[token]=value`, sorted by token.
    pub keys: Vec<String>,
    /// The merged cacheability (`ContextCacheKeys extends CacheableMetadata`).
    pub cacheability: CacheableMetadata,
}

/// `CacheContextsManager` (service `cache_contexts_manager`).
#[derive(Debug, Clone, Default)]
pub struct CacheContextsManager {
    contexts: IndexMap<String, Arc<dyn CacheContext>>,
}

/// `CacheContextsManager::parseTokens()` for one token: `(id, parameter)`.
pub fn parse_token(token: &str) -> (&str, Option<&str>) {
    match token.split_once(':') {
        Some((id, parameter)) => (id, Some(parameter)),
        None => (token, None),
    }
}

impl CacheContextsManager {
    /// A manager without contexts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers the context `id` (container parameter `cache_contexts`).
    pub fn register(&mut self, id: impl Into<String>, context: Arc<dyn CacheContext>) {
        self.contexts.insert(id.into(), context);
    }

    /// Builder form of [`Self::register`].
    #[must_use]
    pub fn with(mut self, id: impl Into<String>, context: Arc<dyn CacheContext>) -> Self {
        self.register(id, context);
        self
    }

    /// `getAll()`: the context IDs.
    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.contexts.keys().map(String::as_str)
    }

    fn service(&self, id: &str) -> Result<&Arc<dyn CacheContext>, CacheContextError> {
        self.contexts
            .get(id)
            .ok_or_else(|| CacheContextError::InvalidContext(id.to_owned()))
    }

    /// `validateTokens()`.
    pub fn validate_tokens(&self, tokens: &[String]) -> Result<(), CacheContextError> {
        for token in tokens {
            let (id, _) = parse_token(token);
            self.service(id)?;
        }
        Ok(())
    }

    /// `optimizeTokens()`: removes a token when an ancestor token is in the
    /// list (`user.roles` when `user` is there), unless the token has
    /// max-age 0.
    pub fn optimize_tokens(&self, tokens: &[String]) -> Result<Vec<String>, CacheContextError> {
        if tokens.len() <= 1 {
            return Ok(tokens.to_vec());
        }
        let mut out = Vec::new();
        for token in tokens {
            let has_period = token.contains('.');
            let has_colon = token.contains(':');
            if !has_period && !has_colon {
                out.push(token.clone());
                continue;
            }
            let mut ancestor = if has_colon {
                token.replace(':', ".")
            } else {
                token.clone()
            };
            let mut found = false;
            loop {
                // substr($ancestor, 0, strrpos($ancestor, '.')); strrpos()
                // false gives "" (substr with length 0).
                let cut = ancestor.rfind('.').unwrap_or(0);
                ancestor.truncate(cut);
                if tokens.contains(&ancestor) {
                    found = true;
                    break;
                }
                if !ancestor.contains('.') {
                    break;
                }
            }
            if found {
                let (id, parameter) = if has_colon {
                    parse_token(token)
                } else {
                    (token.as_str(), None)
                };
                let max_age = self.service(id)?.cacheable_metadata(parameter).max_age;
                if max_age == MaxAge::UNCACHEABLE {
                    out.push(token.clone());
                }
            } else {
                out.push(token.clone());
            }
        }
        Ok(out)
    }

    /// `convertTokensToKeys()`.
    pub fn convert_tokens_to_keys(
        &self,
        tokens: &[String],
    ) -> Result<ContextCacheKeys, CacheContextError> {
        self.validate_tokens(tokens)?;
        let mut cacheability = CacheableMetadata::new();
        let mut optimized = self.optimize_tokens(tokens)?;
        for token in tokens.iter().filter(|t| !optimized.contains(t)) {
            let (id, parameter) = parse_token(token);
            cacheability = cacheability.merge(&self.service(id)?.cacheable_metadata(parameter));
        }
        // sort(): context tokens are not numeric strings, so this is a byte
        // order sort.
        optimized.sort();
        let mut keys = Vec::with_capacity(optimized.len());
        let mut seen: Vec<&String> = Vec::new();
        for token in &optimized {
            // array_combine() keeps the last of duplicate tokens: one key each.
            if seen.contains(&token) {
                continue;
            }
            seen.push(token);
            let (id, parameter) = parse_token(token);
            let value = self.service(id)?.context(parameter);
            keys.push(format!("[{token}]={value}"));
        }
        Ok(ContextCacheKeys { keys, cacheability })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn manager() -> CacheContextsManager {
        let mut m = CacheContextsManager::new();
        for (id, v) in [
            ("user", "0"),
            ("user.roles", "anonymous"),
            ("user.permissions", "hash"),
            ("url", "u"),
            ("url.query_args", ""),
            ("languages", "en"),
        ] {
            m.register(id, Arc::new(FixedCacheContext::new(v)));
        }
        m
    }

    #[test]
    fn optimize_like_php() {
        // PHP: optimizeTokens(['user', 'user.permissions',
        // 'user.roles:authenticated', 'url', 'url.query_args']) == ['user', 'url'].
        let m = manager();
        let tokens = s(&[
            "user",
            "user.permissions",
            "user.roles:authenticated",
            "url",
            "url.query_args",
        ]);
        assert_eq!(m.optimize_tokens(&tokens).unwrap(), s(&["user", "url"]));
    }

    #[test]
    fn keys_are_sorted() {
        let m = manager();
        let keys = m
            .convert_tokens_to_keys(&s(&["user.roles", "languages:language_interface", "url"]))
            .unwrap();
        assert_eq!(
            keys.keys,
            s(&[
                "[languages:language_interface]=en",
                "[url]=u",
                "[user.roles]=anonymous"
            ])
        );
        assert!(m.convert_tokens_to_keys(&s(&["nope"])).is_err());
    }
}
