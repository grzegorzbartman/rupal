//! `DatabaseQueue` on the `queue` table (reliable, delayable, with garbage
//! collection). Item data is JSON (Rust format).

use crate::{Error, Result, catch_missing_table, decode, encode, ensure_table_exists, schema};
use rupal_database::{Connection, Value, args};
use rupal_kernel::TimeInterface;
use serde_json::Value as Json;
use std::sync::Arc;

const TABLE: &str = "queue";

/// A claimed queue item (`$item` of `claimItem()`).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    /// `item_id`.
    pub item_id: i64,
    /// The data.
    pub data: Json,
    /// `created` timestamp.
    pub created: i64,
}

/// `DatabaseQueue`: one named queue.
#[derive(Debug, Clone)]
pub struct DatabaseQueue {
    conn: Arc<Connection>,
    name: String,
    time: Arc<dyn TimeInterface>,
}

impl DatabaseQueue {
    /// The queue `name`.
    pub fn new(conn: Arc<Connection>, name: &str, time: Arc<dyn TimeInterface>) -> Self {
        Self {
            conn,
            name: name.to_owned(),
            time,
        }
    }

    /// The queue name.
    pub fn name(&self) -> &str {
        &self.name
    }

    async fn do_create_item(&self, data: &Json) -> Result<i64> {
        let mut q = self.conn.insert(TABLE);
        q.set([
            ("name", Value::from(self.name.as_str())),
            ("data", encode(data)?),
            ("created", Value::Int(self.time.current_time())),
        ]);
        self.conn
            .execute_insert(&q)
            .await?
            .ok_or(Error::NoInsertId(TABLE))
    }

    /// `createItem($data)`: the new item ID.
    pub async fn create_item(&self, data: &Json) -> Result<i64> {
        match self.do_create_item(data).await {
            Ok(id) => Ok(id),
            Err(e) => {
                if !ensure_table_exists(&self.conn, TABLE, &schema::queue()).await {
                    return Err(e);
                }
                self.do_create_item(data).await
            }
        }
    }

    /// `numberOfItems()`.
    pub async fn number_of_items(&self) -> Result<i64> {
        match self
            .conn
            .fetch_field(
                "SELECT COUNT([item_id]) FROM {queue} WHERE [name] = :name",
                &args![":name" => self.name.as_str()],
            )
            .await
        {
            Ok(v) => Ok(v.and_then(|v| v.as_i64()).unwrap_or(0)),
            Err(e) => {
                catch_missing_table(&self.conn, TABLE, e).await?;
                Ok(0)
            }
        }
    }

    /// `claimItem($lease_time)`: the oldest unclaimed item, leased for
    /// `lease_time` seconds.
    pub async fn claim_item(&self, lease_time: i64) -> Result<Option<QueueItem>> {
        loop {
            let mut q = self.conn.select(TABLE, Some("q"));
            q.fields("q", &["data", "created", "item_id"])
                .condition("q.expire", 0, "=")
                .condition("q.name", self.name.as_str(), "=")
                .order_by("q.created", "ASC")
                .order_by("q.item_id", "ASC")
                .range(0, 1);
            let rows = match self.conn.execute_select(&q).await {
                Ok(rows) => rows,
                Err(e) => {
                    catch_missing_table(&self.conn, TABLE, e).await?;
                    Vec::new()
                }
            };
            let Some(row) = rows.first() else {
                return Ok(None);
            };
            let item_id = row.get_i64("item_id").unwrap_or(0);
            let mut u = self.conn.update(TABLE);
            u.fields([("expire", self.time.current_time() + lease_time)])
                .condition("item_id", item_id, "=")
                .condition("expire", 0, "=");
            // Another process can claim the item first: try the next one.
            if self.conn.execute_update(&u).await? > 0 {
                return Ok(Some(QueueItem {
                    item_id,
                    data: decode(row.get("data"))?,
                    created: row.get_i64("created").unwrap_or(0),
                }));
            }
        }
    }

    async fn set_expire(&self, item_id: i64, expire: i64) -> Result<bool> {
        let mut u = self.conn.update(TABLE);
        u.fields([("expire", expire)])
            .condition("item_id", item_id, "=");
        match self.conn.execute_update(&u).await {
            Ok(n) => Ok(n > 0),
            Err(e) => {
                catch_missing_table(&self.conn, TABLE, e).await?;
                Ok(true)
            }
        }
    }

    /// `releaseItem($item)`.
    pub async fn release_item(&self, item_id: i64) -> Result<bool> {
        self.set_expire(item_id, 0).await
    }

    /// `delayItem($item, $delay)`.
    pub async fn delay_item(&self, item_id: i64, delay: i64) -> Result<bool> {
        if delay < 0 {
            return Err(Error::InvalidArgument("$delay must be non-negative".into()));
        }
        self.set_expire(item_id, self.time.current_time() + delay)
            .await
    }

    /// `deleteItem($item)`.
    pub async fn delete_item(&self, item_id: i64) -> Result<()> {
        let mut d = self.conn.delete(TABLE);
        d.condition("item_id", item_id, "=");
        if let Err(e) = self.conn.execute_delete(&d).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }

    /// `createQueue()`: nothing to do (the table is shared).
    pub async fn create_queue(&self) -> Result<()> {
        Ok(())
    }

    /// `deleteQueue()`: deletes all items of this queue.
    pub async fn delete_queue(&self) -> Result<()> {
        let mut d = self.conn.delete(TABLE);
        d.condition("name", self.name.as_str(), "=");
        if let Err(e) = self.conn.execute_delete(&d).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }

    /// `garbageCollection()`: deletes batch items older than 10 days and
    /// releases expired leases (all queues).
    pub async fn garbage_collection(&self) -> Result<()> {
        let now = self.time.request_time();
        let mut d = self.conn.delete(TABLE);
        d.condition("created", now - 864_000, "<")
            .condition("name", "drupal_batch:%", "LIKE");
        let mut u = self.conn.update(TABLE);
        u.fields([("expire", 0)])
            .condition("expire", 0, "<>")
            .condition("expire", now, "<");
        let r = match self.conn.execute_delete(&d).await {
            Ok(_) => self.conn.execute_update(&u).await.map(|_| ()),
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }
}
