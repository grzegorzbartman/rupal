//! The config changes of one request ([`ConfigChanges::scope`]): PHP's
//! `ConfigEvents::SAVE`/`DELETE` subscribers and entity `postSave()` hooks
//! that call `router.builder`'s `setRebuildNeeded()` (a view with a new
//! page display, a new bundle, a changed default theme, ...). Rupal records
//! the writes of the watched names in the `config` table (default
//! collection) with their old and new values; the HTTP layer looks at them
//! when the request ends and rebuilds the router like
//! `RouteBuilder::rebuildIfNeeded()` at kernel terminate.
//!
//! Only writes through [`crate::DatabaseStorage`] inside a scope are
//! recorded; a watched write reads the old value first (one primary-key
//! read). Outside a scope (CLI, tests, the installer) nothing is recorded.

use std::sync::{Arc, Mutex};

use rupal_php_compat::Value;

tokio::task_local! {
    static CHANGES: Arc<ConfigChanges>;
}

/// Which config names a scope records (a prefix check).
#[derive(Clone)]
pub struct ChangeFilter(Arc<dyn Fn(&str) -> bool + Send + Sync>);

impl ChangeFilter {
    /// A filter that records the names `f` accepts.
    pub fn new(f: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
}

impl std::fmt::Debug for ChangeFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChangeFilter")
    }
}

/// One write or delete of a config object.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigChange {
    /// The config name (`views.view.content`).
    pub name: String,
    /// The stored value before the write (`None`: a new object).
    pub old: Option<Value>,
    /// The value written (`None`: deleted).
    pub new: Option<Value>,
}

/// The recorded config changes of one request.
pub struct ConfigChanges {
    filter: ChangeFilter,
    changes: Mutex<Vec<ConfigChange>>,
}

impl std::fmt::Debug for ConfigChanges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigChanges")
            .field("changes", &self.lock().len())
            .finish_non_exhaustive()
    }
}

impl ConfigChanges {
    /// A recorder of the names that `filter` accepts.
    #[must_use]
    pub fn new(filter: ChangeFilter) -> Arc<Self> {
        Arc::new(Self {
            filter,
            changes: Mutex::new(Vec::new()),
        })
    }

    /// Runs `fut` (a request) with this recorder.
    pub async fn scope<F: std::future::Future>(self: &Arc<Self>, fut: F) -> F::Output {
        CHANGES.scope(Arc::clone(self), fut).await
    }

    /// The changes recorded so far, in write order; the recorder is empty
    /// afterwards.
    pub fn take(&self) -> Vec<ConfigChange> {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<ConfigChange>> {
        self.changes.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Forgets the changes of the current scope (after a full router rebuild in
/// the request: a module install swaps the site).
pub fn clear_current() {
    let _ = CHANGES.try_with(|c| c.lock().clear());
}

/// True when the current scope records `name`.
pub(crate) fn watched(name: &str) -> bool {
    CHANGES.try_with(|c| (c.filter.0)(name)).unwrap_or(false)
}

/// Records a change in the current scope.
pub(crate) fn record(name: &str, old: Option<Value>, new: Option<Value>) {
    let _ = CHANGES.try_with(|c| {
        c.lock().push(ConfigChange {
            name: name.to_owned(),
            old,
            new,
        });
    });
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[tokio::test]
    async fn records_only_watched_names_inside_a_scope() {
        record("views.view.a", None, Some(Value::Bool(true)));
        assert!(!watched("views.view.a"));
        let changes = ConfigChanges::new(ChangeFilter::new(|n: &str| n.starts_with("views.view.")));
        changes
            .scope(async {
                assert!(watched("views.view.a"));
                assert!(!watched("system.site"));
                record("views.view.a", None, Some(Value::Bool(true)));
            })
            .await;
        let got = changes.take();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "views.view.a");
        assert!(changes.take().is_empty());
    }
}
