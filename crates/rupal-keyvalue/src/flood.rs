//! Flood control (`Drupal\Core\Flood\DatabaseBackend`) on the `flood` table.
//!
//! PHP takes the default identifier from the request (client IP). Rupal has
//! no request stack here: the caller passes the identifier.

use crate::{Result, catch_missing_table, ensure_table_exists, schema};
use rupal_database::{Connection, Value, args};
use rupal_kernel::TimeInterface;
use std::sync::Arc;

const TABLE: &str = "flood";

/// The `flood` service on the database.
#[derive(Debug, Clone)]
pub struct DatabaseFlood {
    conn: Arc<Connection>,
    time: Arc<dyn TimeInterface>,
}

impl DatabaseFlood {
    /// A flood backend.
    pub fn new(conn: Arc<Connection>, time: Arc<dyn TimeInterface>) -> Self {
        Self { conn, time }
    }

    async fn do_insert(&self, name: &str, window: i64, identifier: &str) -> Result<()> {
        let now = self.time.request_time();
        let mut q = self.conn.insert(TABLE);
        q.set([
            ("event", Value::from(name)),
            ("identifier", Value::from(identifier)),
            ("timestamp", Value::Int(now)),
            ("expiration", Value::Int(now + window)),
        ]);
        self.conn.execute_insert(&q).await?;
        Ok(())
    }

    /// `register($name, $window, $identifier)`.
    pub async fn register(&self, name: &str, window: i64, identifier: &str) -> Result<()> {
        if let Err(e) = self.do_insert(name, window, identifier).await {
            if !ensure_table_exists(&self.conn, TABLE, &schema::flood()).await {
                return Err(e);
            }
            self.do_insert(name, window, identifier).await?;
        }
        Ok(())
    }

    /// `clear($name, $identifier)`.
    pub async fn clear(&self, name: &str, identifier: &str) -> Result<()> {
        let mut d = self.conn.delete(TABLE);
        d.condition("event", name, "=")
            .condition("identifier", identifier, "=");
        if let Err(e) = self.conn.execute_delete(&d).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }

    /// `clearByPrefix($name, $prefix)`: identifiers `<prefix>-*`.
    pub async fn clear_by_prefix(&self, name: &str, prefix: &str) -> Result<()> {
        let mut d = self.conn.delete(TABLE);
        d.condition("event", name, "=")
            .condition("identifier", format!("{prefix}-%"), "LIKE");
        if let Err(e) = self.conn.execute_delete(&d).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }

    /// `isAllowed($name, $threshold, $window, $identifier)`: `true` while
    /// fewer than `threshold` events are in the window.
    pub async fn is_allowed(
        &self,
        name: &str,
        threshold: i64,
        window: i64,
        identifier: &str,
    ) -> Result<bool> {
        let r = self
            .conn
            .fetch_field(
                "SELECT COUNT(*) FROM {flood} WHERE [event] = :event AND [identifier] = :identifier AND [timestamp] > :since",
                &args![
                    ":event" => name,
                    ":identifier" => identifier,
                    ":since" => self.time.request_time() - window,
                ],
            )
            .await;
        match r {
            Ok(v) => Ok(v.and_then(|v| v.as_i64()).unwrap_or(0) < threshold),
            Err(e) => {
                if !ensure_table_exists(&self.conn, TABLE, &schema::flood()).await {
                    return Err(e.into());
                }
                Ok(true)
            }
        }
    }

    /// `garbageCollection()`: deletes expired events.
    pub async fn garbage_collection(&self) -> Result<()> {
        let mut d = self.conn.delete(TABLE);
        d.condition("expiration", self.time.request_time(), "<");
        if let Err(e) = self.conn.execute_delete(&d).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }
}
