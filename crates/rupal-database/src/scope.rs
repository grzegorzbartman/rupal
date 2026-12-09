//! Per-request database scope: transaction state and a query counter.
//!
//! PHP Drupal has one database connection per request (one PHP process), so
//! the transaction of one request never contains the queries of another.
//! Rupal shares one [`Connection`](crate::Connection) (one pool) between all
//! requests of `rupal serve`. Each request runs its future inside a
//! [`DatabaseScope`] (a `tokio::task_local!`); the scope owns the transaction
//! state of each connection that the request uses. A transaction pins one
//! pool connection for the scope that opened it; statements of other scopes
//! use the pool.
//!
//! Code that runs outside any scope (CLI commands, tests, the installer)
//! uses the connection's own default state, shared by all such code.
//!
//! The end of a scope (`run()` returns) releases transaction objects that
//! were dropped without commit and commits what is still open, like PHP 12
//! (`Transaction::__destruct()`, `Database::commitAllOnShutdown()`). A scope
//! whose future is dropped (a cancelled request) closes its pinned
//! connections, so the server rolls their transactions back.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use crate::connection::TxScope;

tokio::task_local! {
    static SCOPE: Arc<DatabaseScope>;
}

/// The database state of one request.
#[derive(Debug, Default)]
pub struct DatabaseScope {
    /// Connection ID → transaction state of that connection in this scope.
    states: StdMutex<Vec<(u64, Arc<TxScope>)>>,
    queries: AtomicU64,
    /// The statements of this scope, when [`DatabaseScope::with_statement_log`]
    /// asked for them.
    log: Option<StdMutex<Vec<String>>>,
}

impl DatabaseScope {
    /// A new, empty scope.
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// A new scope that also records the SQL text of each statement
    /// (measurements: `RUPAL_QUERY_LOG=sql` of `rupal serve`).
    pub fn with_statement_log() -> Arc<Self> {
        Arc::new(Self {
            log: Some(StdMutex::new(Vec::new())),
            ..Self::default()
        })
    }

    /// The recorded statements (empty without a statement log).
    pub fn statements(&self) -> Vec<String> {
        self.log
            .as_ref()
            .and_then(|l| l.lock().ok().map(|l| l.clone()))
            .unwrap_or_default()
    }

    /// Runs `fut` in this scope, then ends the scope (commits transaction
    /// objects that were dropped without commit, like PHP).
    pub async fn run<F: Future>(self: Arc<Self>, fut: F) -> F::Output {
        let out = SCOPE.scope(Arc::clone(&self), fut).await;
        self.finish().await;
        out
    }

    /// The scope of the current task; `None` outside a scope.
    pub fn current() -> Option<Arc<Self>> {
        SCOPE.try_with(Arc::clone).ok()
    }

    /// Runs `fut` in this scope again without ending it: work of the
    /// request that runs after its handler returned (the streamed body of
    /// a BigPipe response).
    pub async fn enter<F: Future>(self: Arc<Self>, fut: F) -> F::Output {
        SCOPE.scope(self, fut).await
    }

    /// The number of statements that ran in this scope (all connections),
    /// including `BEGIN`, `SAVEPOINT`, `COMMIT` and `ROLLBACK`.
    pub fn query_count(&self) -> u64 {
        self.queries.load(Ordering::Relaxed)
    }

    /// Statements counted in the current task's scope; `None` outside a
    /// scope.
    pub fn current_query_count() -> Option<u64> {
        SCOPE.try_with(|s| s.query_count()).ok()
    }

    async fn finish(&self) {
        let states: Vec<Arc<TxScope>> = match self.states.lock() {
            Ok(mut s) => s.drain(..).map(|(_, t)| t).collect(),
            Err(_) => return,
        };
        for state in states {
            // A failed COMMIT leaves the connection pinned in `state`; its
            // drop closes the connection (the server rolls back).
            let _ = state.finish().await;
        }
    }

    fn get(&self, conn_id: u64) -> Option<Arc<TxScope>> {
        let states = self.states.lock().ok()?;
        states
            .iter()
            .find(|(id, _)| *id == conn_id)
            .map(|(_, s)| Arc::clone(s))
    }

    fn get_or_create(&self, conn_id: u64) -> Option<Arc<TxScope>> {
        let mut states = self.states.lock().ok()?;
        if let Some((_, s)) = states.iter().find(|(id, _)| *id == conn_id) {
            return Some(Arc::clone(s));
        }
        let s = Arc::new(TxScope::default());
        states.push((conn_id, Arc::clone(&s)));
        Some(s)
    }
}

/// Where the transaction state of a connection lives for the current task.
pub(crate) enum ScopeLookup {
    /// Inside a [`DatabaseScope`]: its state for the connection, if this
    /// scope has opened a transaction on it.
    Scoped(Option<Arc<TxScope>>),
    /// Outside any scope: the connection's default state.
    Unscoped,
}

/// The scope state of a connection (`create`: make it when missing).
pub(crate) fn lookup(conn_id: u64, create: bool) -> ScopeLookup {
    SCOPE
        .try_with(|s| {
            ScopeLookup::Scoped(if create {
                s.get_or_create(conn_id)
            } else {
                s.get(conn_id)
            })
        })
        .unwrap_or(ScopeLookup::Unscoped)
}

/// Counts one statement in the current scope (if any).
pub(crate) fn count_query(sql: &str, values: &[crate::Value]) {
    let _ = SCOPE.try_with(|s| {
        s.queries.fetch_add(1, Ordering::Relaxed);
        if let Some(log) = &s.log
            && let Ok(mut log) = log.lock()
        {
            let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
            log.push(if values.is_empty() {
                sql
            } else {
                format!("{sql} {values:?}")
            });
        }
    });
}
