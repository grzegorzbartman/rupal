//! Transactions with nested savepoints (Drupal: `TransactionManagerBase`).
//!
//! The first `start_transaction()` takes a connection from the pool and runs
//! `BEGIN` (Drupal: root transaction `drupal_transaction`). Each nested one
//! runs `SAVEPOINT savepoint_N`. `commit()` of a nested transaction runs
//! `RELEASE SAVEPOINT`, `rollback()` runs `ROLLBACK TO SAVEPOINT`.
//!
//! The transaction state belongs to a [`TxScope`]: the state of one
//! [`Connection`] in one [`crate::DatabaseScope`] (one request). While a transaction is open, all statements of that request
//! run on the pinned connection, like PHP Drupal, where one request has one
//! PDO connection. Other requests (other scopes) keep using the pool.
//!
//! A [`Transaction`] that is dropped without `commit()` or `rollback()` is
//! committed (released) before the next statement of its scope, or when the
//! scope ends, like PHP 12 commits a transaction object in its destructor
//! (deprecated in drupal:11.5.0) and in `Database::commitAllOnShutdown()`.
//! A scope that is dropped (a cancelled request future) with an open
//! transaction closes the pinned connection: the server rolls back.

use std::sync::{Arc, Mutex as StdMutex};

use super::Connection;
use super::backend::TxConn;
use crate::{Error, Result};

#[derive(Debug, Default)]
pub(crate) struct TxState {
    pub(crate) conn: Option<TxConn>,
    /// Open levels: root name, then savepoint names.
    pub(crate) stack: Vec<String>,
    savepoint_counter: usize,
}

impl TxState {
    /// Runs internal SQL (`BEGIN`, `SAVEPOINT`, ...) on the pinned connection.
    async fn raw(&mut self, sql: &str) -> Result<()> {
        match self.conn.as_mut() {
            Some(c) => {
                crate::scope::count_query(sql, &[]);
                c.execute(sql, &[]).await.map(|_| ())
            }
            None => Err(Error::Transaction(format!("{sql}: no open transaction"))),
        }
    }
}

impl Drop for TxState {
    fn drop(&mut self) {
        // Never give a connection with an open transaction back to the pool.
        if let Some(c) = self.conn.as_mut() {
            c.close_on_drop();
        }
    }
}

/// The transaction state of one connection in one scope.
#[derive(Debug, Default)]
pub(crate) struct TxScope {
    pub(crate) tx: tokio::sync::Mutex<TxState>,
    /// Depths of transaction objects that were dropped without commit or
    /// rollback; released before the next statement.
    pending: StdMutex<Vec<usize>>,
}

impl TxScope {
    /// Releases the levels of dropped transaction objects.
    pub(crate) async fn flush_pending(&self, state: &mut TxState) -> Result<()> {
        let pending: Vec<usize> = match self.pending.lock() {
            Ok(mut p) => std::mem::take(&mut *p),
            Err(_) => return Err(Error::Transaction("pending list poisoned".into())),
        };
        for depth in pending {
            release_to(state, depth).await?;
        }
        Ok(())
    }

    /// The end of a request: releases dropped transaction objects, then
    /// commits what is still open (PHP: `Database::commitAllOnShutdown()`).
    pub(crate) async fn finish(&self) -> Result<()> {
        let mut state = self.tx.lock().await;
        self.flush_pending(&mut state).await?;
        release_to(&mut state, 1).await
    }

    fn push_pending(&self, depth: usize) {
        if let Ok(mut p) = self.pending.lock() {
            p.push(depth);
        }
    }
}

/// An open transaction or savepoint.
#[derive(Debug)]
#[must_use = "a transaction is committed when it is dropped; call commit() or rollback()"]
pub struct Transaction {
    depth: usize,
    name: String,
    done: bool,
    scope: Arc<TxScope>,
}

impl Transaction {
    /// The name (`drupal_transaction` or `savepoint_N`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The nesting depth (1 for the root transaction).
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Commits the transaction or releases the savepoint
    /// (Drupal: `commitOrRelease()`). The transaction belongs to the scope
    /// that started it; `_conn` is kept for the Drupal call shape.
    pub async fn commit(mut self, _conn: &Connection) -> Result<()> {
        self.done = true;
        let mut state = self.scope.tx.lock().await;
        self.scope.flush_pending(&mut state).await?;
        release_to(&mut state, self.depth).await
    }

    /// Rolls back to the start of this transaction or savepoint.
    pub async fn rollback(mut self, _conn: &Connection) -> Result<()> {
        self.done = true;
        let mut state = self.scope.tx.lock().await;
        self.scope.flush_pending(&mut state).await?;
        if state.stack.len() < self.depth {
            return Err(Error::Transaction(format!(
                "transaction {} is no longer active",
                self.name
            )));
        }
        // Inner levels are rolled back together with this one.
        state.stack.truncate(self.depth);
        if self.depth == 1 {
            state.raw("ROLLBACK").await?;
            state.stack.clear();
            state.conn = None;
        } else {
            let sql = format!("ROLLBACK TO SAVEPOINT {}", self.name);
            state.raw(&sql).await?;
            state.stack.pop();
        }
        Ok(())
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if !self.done {
            self.scope.push_pending(self.depth);
        }
    }
}

/// Releases (or commits) the level `depth` and all levels inside it.
async fn release_to(state: &mut TxState, depth: usize) -> Result<()> {
    if depth == 0 || state.stack.len() < depth {
        // Already closed by an outer commit or rollback.
        return Ok(());
    }
    if depth == 1 {
        state.raw("COMMIT").await?;
        state.stack.clear();
        state.conn = None;
        return Ok(());
    }
    let name = state.stack[depth - 1].clone();
    state.raw(&format!("RELEASE SAVEPOINT {name}")).await?;
    state.stack.truncate(depth - 1);
    Ok(())
}

impl Connection {
    /// `startTransaction($name)`: `BEGIN` or `SAVEPOINT savepoint_N`, in the
    /// transaction state of the current [`crate::DatabaseScope`].
    pub async fn start_transaction(&self, name: Option<&str>) -> Result<Transaction> {
        let scope = self.tx_scope_or_create();
        let mut state = scope.tx.lock().await;
        scope.flush_pending(&mut state).await?;
        let (depth, name) = if state.conn.is_none() {
            let c = self.backend().acquire().await?;
            state.conn = Some(c);
            state.savepoint_counter = 0;
            if let Err(e) = state.raw("BEGIN").await {
                // The connection state is unknown: close it.
                if let Some(mut c) = state.conn.take() {
                    c.close_on_drop();
                }
                return Err(e);
            }
            let name = name.unwrap_or("drupal_transaction").to_owned();
            state.stack.push(name.clone());
            (1, name)
        } else {
            state.savepoint_counter += 1;
            let name = name
                .map(str::to_owned)
                .unwrap_or_else(|| format!("savepoint_{}", state.savepoint_counter));
            if state.stack.contains(&name) {
                return Err(Error::Transaction(format!("{name} is already in use.")));
            }
            state.raw(&format!("SAVEPOINT {name}")).await?;
            state.stack.push(name.clone());
            (state.stack.len(), name)
        };
        drop(state);
        Ok(Transaction {
            depth,
            name,
            done: false,
            scope,
        })
    }

    /// The current transaction depth of this scope (0 outside a transaction).
    pub async fn transaction_depth(&self) -> usize {
        match self.tx_scope() {
            Some(scope) => scope.tx.lock().await.stack.len(),
            None => 0,
        }
    }
}
