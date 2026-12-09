//! The config reads of one request ([`ConfigMemo::scope`]): PHP's
//! `ConfigFactory` keeps every config object it loaded for the request
//! (`$this->cache`), and `CachedStorage` keeps the `listAll()` results
//! (`$this->findByPrefixCache`). Rupal's code paths read the same object
//! several times per page (the page config, access checks, blocks,
//! automated cron); inside the scope a `cache_config` read and a
//! `listAll()` of the `config` table run once per request.
//!
//! A config write anywhere in the process ([`crate::write_generation`])
//! empties the memo: the next read goes to the storage again.
//! Outside a scope (CLI, tests, the installer) nothing is kept.

use std::collections::HashMap;
use std::sync::Mutex;

use rupal_php_compat::Value;

tokio::task_local! {
    static MEMO: ConfigMemo;
}

/// The config reads of one request.
#[derive(Debug, Default)]
pub struct ConfigMemo {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// The [`crate::write_generation`] the entries belong to.
    generation: u64,
    /// (collection, name) → the value of a cached read (`None`: missing or
    /// empty, as `CachedStorage::read()` answers it).
    objects: HashMap<(String, String), Option<Value>>,
    /// (collection, prefix) → `listAll()` of the `config` table.
    lists: Vec<((String, String), Vec<String>)>,
}

impl ConfigMemo {
    /// Runs `fut` (a request) with a new, empty memo.
    pub async fn scope<F: std::future::Future>(fut: F) -> F::Output {
        MEMO.scope(ConfigMemo::default(), fut).await
    }
}

fn with<R>(f: impl FnOnce(&mut Inner) -> R) -> Option<R> {
    MEMO.try_with(|m| {
        let mut inner = m.inner.lock().unwrap_or_else(|e| e.into_inner());
        let generation = crate::write_generation();
        if inner.generation != generation {
            inner.objects.clear();
            inner.lists.clear();
            inner.generation = generation;
        }
        f(&mut inner)
    })
    .ok()
}

/// The memo's answer for a cached read: `Some(None)` for a known missing
/// object, `None` when the request did not read it yet.
/// A name that a `listAll()` of the request did not list does not exist
/// (the list reads the `config` table, the truth behind `cache_config`).
pub(crate) fn object(collection: &str, name: &str) -> Option<Option<Value>> {
    with(|i| {
        if let Some(v) = i.objects.get(&(collection.to_owned(), name.to_owned())) {
            return Some(v.clone());
        }
        i.lists
            .iter()
            .any(|((c, p), names)| {
                c == collection && name.starts_with(p.as_str()) && !names.iter().any(|n| n == name)
            })
            .then_some(None)
    })
    .flatten()
}

/// Keeps the result of cached reads.
pub(crate) fn set_objects(collection: &str, found: &[(String, Option<Value>)]) {
    with(|i| {
        for (name, value) in found {
            i.objects
                .insert((collection.to_owned(), name.clone()), value.clone());
        }
    });
}

/// `listAll($prefix)` from an earlier list of the request whose prefix
/// starts `prefix`.
pub(crate) fn list(collection: &str, prefix: &str) -> Option<Vec<String>> {
    with(|i| {
        i.lists
            .iter()
            .find(|((c, p), _)| c == collection && prefix.starts_with(p.as_str()))
            .map(|(_, names)| {
                names
                    .iter()
                    .filter(|n| n.starts_with(prefix))
                    .cloned()
                    .collect()
            })
    })
    .flatten()
}

/// Keeps a `listAll()` result of each of `prefixes` (taken from `names`,
/// the result of all of them, in its order).
pub(crate) fn set_lists(collection: &str, prefixes: &[&str], names: &[String]) {
    with(|i| {
        for prefix in prefixes {
            let of: Vec<String> = names
                .iter()
                .filter(|n| n.starts_with(prefix))
                .cloned()
                .collect();
            i.lists
                .retain(|((c, p), _)| !(c == collection && p == prefix));
            i.lists
                .push(((collection.to_owned(), (*prefix).to_owned()), of));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn kept_in_the_scope_until_a_write() {
        set_objects("", &[("a".to_owned(), Some(Value::Int(1)))]);
        assert_eq!(object("", "a"), None, "no scope: nothing kept");
        ConfigMemo::scope(async {
            set_objects(
                "",
                &[
                    ("a".to_owned(), Some(Value::Int(1))),
                    ("b".to_owned(), None),
                ],
            );
            assert_eq!(object("", "a"), Some(Some(Value::Int(1))));
            assert_eq!(object("", "b"), Some(None));
            assert_eq!(object("x", "a"), None);
            set_lists(
                "",
                &["node.type.", "image.style."],
                &["image.style.large".to_owned(), "node.type.page".to_owned()],
            );
            assert_eq!(
                list("", "node.type."),
                Some(vec!["node.type.page".to_owned()])
            );
            assert_eq!(
                list("", "node.type.pa"),
                Some(vec!["node.type.page".to_owned()])
            );
            assert_eq!(list("", "node."), None);
            // A name under a listed prefix that the list does not have.
            assert_eq!(object("", "node.type.article"), Some(None));
            assert_eq!(object("", "node.settings"), None);
            // A write empties the memo.
            crate::database::wrote_for_tests();
            assert_eq!(object("", "a"), None);
            assert_eq!(list("", "node.type."), None);
        })
        .await;
    }
}
