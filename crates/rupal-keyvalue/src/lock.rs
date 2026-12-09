//! `DatabaseLockBackend` on the `semaphore` table.
//!
//! PHP releases all locks of a request in a shutdown function. Rupal has no
//! shutdown functions: call [`DatabaseLockBackend::release_all`] at the end
//! of the request (or keep one backend per process and release explicitly).

use crate::{Error, Result, as_f64, catch_missing_table, ensure_table_exists, hash_base64, schema};
use rand::Rng;
use rupal_database::{Connection, Value, args};
use rupal_kernel::TimeInterface;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const TABLE: &str = "semaphore";

/// `DatabaseLockBackend` (service `lock`).
#[derive(Debug)]
pub struct DatabaseLockBackend {
    conn: Arc<Connection>,
    time: Arc<dyn TimeInterface>,
    lock_id: String,
    locks: Mutex<HashSet<String>>,
}

/// `uniqid((string) mt_rand(), TRUE)`: a random prefix, the time in hex
/// (8 + 5 digits) and a random fraction.
fn uniqid(now: f64) -> String {
    let mut rng = rand::thread_rng();
    let secs = now.trunc() as u64;
    let usec = ((now.fract()) * 1_000_000.0) as u64;
    format!(
        "{}{:08x}{:05x}.{:08}",
        rng.gen_range(0..2_147_483_647u32),
        secs,
        usec,
        rng.gen_range(0..100_000_000u32)
    )
}

/// `DatabaseLockBackend::normalizeName()`.
pub fn normalize_name(name: &str) -> String {
    let ascii = name.is_ascii();
    if name.len() <= 255 && ascii {
        return name.to_owned();
    }
    let hash = hash_base64(name.as_bytes());
    if !ascii {
        return hash;
    }
    format!("{}{hash}", &name[..255 - hash.len()])
}

impl DatabaseLockBackend {
    /// A lock backend with a new lock ID.
    pub fn new(conn: Arc<Connection>, time: Arc<dyn TimeInterface>) -> Self {
        let lock_id = uniqid(time.current_micro_time());
        Self {
            conn,
            time,
            lock_id,
            locks: Mutex::new(HashSet::new()),
        }
    }

    /// `lock.persistent` (`PersistentDatabaseLockBackend`): the lock ID
    /// `persistent`, so a lock outlives the request (the configuration
    /// importer holds `config_importer` across its batch requests).
    pub fn persistent(conn: Arc<Connection>, time: Arc<dyn TimeInterface>) -> Self {
        Self {
            conn,
            time,
            lock_id: "persistent".to_owned(),
            locks: Mutex::new(HashSet::new()),
        }
    }

    fn locks(&self) -> MutexGuard<'_, HashSet<String>> {
        self.locks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `getLockId()`.
    pub fn lock_id(&self) -> &str {
        &self.lock_id
    }

    /// `acquire($name, $timeout)`: `true` when this backend holds the lock.
    pub async fn acquire(&self, name: &str, timeout: f64) -> Result<bool> {
        let name = normalize_name(name);
        let expire = self.time.current_micro_time() + timeout.max(0.001);
        if self.locks().contains(&name) {
            // Extend the lock that this request holds.
            let mut q = self.conn.update(TABLE);
            q.fields([("expire", expire)])
                .condition("name", name.as_str(), "=")
                .condition("value", self.lock_id.as_str(), "=");
            let ok = self.conn.execute_update(&q).await? > 0;
            if !ok {
                self.locks().remove(&name);
            }
            return Ok(ok);
        }
        let mut retry = false;
        loop {
            let mut q = self.conn.insert(TABLE);
            q.set([
                ("name", Value::from(name.as_str())),
                ("value", Value::from(self.lock_id.as_str())),
                ("expire", Value::Float(expire)),
            ]);
            match self.conn.execute_insert(&q).await {
                Ok(_) => {
                    self.locks().insert(name.clone());
                    retry = false;
                }
                Err(rupal_database::Error::IntegrityConstraintViolation(_)) => {
                    // The lock exists: try once more if it expired.
                    retry = if retry {
                        false
                    } else {
                        self.lock_may_be_available(&name).await?
                    };
                }
                Err(e) => {
                    if ensure_table_exists(&self.conn, TABLE, &schema::semaphore()).await {
                        retry = !retry;
                    } else {
                        return Err(e.into());
                    }
                }
            }
            if !retry {
                break;
            }
        }
        Ok(self.locks().contains(&name))
    }

    /// `lockMayBeAvailable($name)`: `true` when nobody holds the lock; an
    /// expired lock is deleted.
    pub async fn lock_may_be_available(&self, name: &str) -> Result<bool> {
        let name = normalize_name(name);
        let rows = match self
            .conn
            .fetch_all(
                "SELECT [expire], [value] FROM {semaphore} WHERE [name] = :name",
                &args![":name" => name.as_str()],
            )
            .await
        {
            Ok(rows) => rows,
            Err(e) => {
                catch_missing_table(&self.conn, TABLE, e).await?;
                Vec::new()
            }
        };
        let Some(lock) = rows.first() else {
            return Ok(true);
        };
        let expire = as_f64(lock.get("expire")).unwrap_or(0.0);
        let value = lock.get_str("value").unwrap_or_default().to_owned();
        if self.time.current_micro_time() > expire {
            let mut q = self.conn.delete(TABLE);
            q.condition("name", name.as_str(), "=")
                .condition("value", value.as_str(), "=")
                .condition("expire", 0.0001 + expire, "<=");
            return Ok(self.conn.execute_delete(&q).await? > 0);
        }
        Ok(false)
    }

    /// `wait($name, $delay)`: waits up to `delay` seconds; `false` when the
    /// lock may be available, `true` when the wait timed out.
    pub async fn wait(&self, name: &str, delay: u64) -> Result<bool> {
        let mut delay = i64::try_from(delay)
            .map_err(|_| Error::InvalidArgument("delay".into()))?
            .saturating_mul(1_000_000);
        let mut sleep: i64 = 25_000;
        while delay > 0 {
            tokio::time::sleep(Duration::from_micros(u64::try_from(sleep).unwrap_or(0))).await;
            delay -= sleep;
            sleep = (sleep + 25_000).min(500_000).min(delay);
            if self.lock_may_be_available(name).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `release($name)`.
    pub async fn release(&self, name: &str) -> Result<()> {
        let name = normalize_name(name);
        self.locks().remove(&name);
        let mut q = self.conn.delete(TABLE);
        q.condition("name", name.as_str(), "=")
            .condition("value", self.lock_id.as_str(), "=");
        if let Err(e) = self.conn.execute_delete(&q).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }

    /// `releaseAll($lock_id)`: releases all locks of this backend (or of
    /// another lock ID).
    pub async fn release_all(&self, lock_id: Option<&str>) -> Result<()> {
        {
            let mut locks = self.locks();
            if locks.is_empty() {
                return Ok(());
            }
            locks.clear();
        }
        let id = lock_id.filter(|s| !s.is_empty()).unwrap_or(&self.lock_id);
        let mut q = self.conn.delete(TABLE);
        q.condition("value", id, "=");
        if let Err(e) = self.conn.execute_delete(&q).await {
            catch_missing_table(&self.conn, TABLE, e).await?;
        }
        Ok(())
    }
}

/// `LockBackendInterface`, for services that take any lock backend
/// (TempStore). [`DatabaseLockBackend`] implements it.
#[async_trait::async_trait]
pub trait LockBackend: Send + Sync + std::fmt::Debug {
    /// `acquire($name, $timeout)`.
    async fn acquire(&self, name: &str, timeout: f64) -> Result<bool>;
    /// `lockMayBeAvailable($name)`.
    async fn lock_may_be_available(&self, name: &str) -> Result<bool>;
    /// `wait($name, $delay)`: `true` when the wait timed out.
    async fn wait(&self, name: &str, delay: u64) -> Result<bool>;
    /// `release($name)`.
    async fn release(&self, name: &str) -> Result<()>;
    /// `releaseAll($lock_id)`.
    async fn release_all(&self, lock_id: Option<&str>) -> Result<()>;
    /// `getLockId()`.
    fn lock_id(&self) -> &str;
}

#[async_trait::async_trait]
impl LockBackend for DatabaseLockBackend {
    async fn acquire(&self, name: &str, timeout: f64) -> Result<bool> {
        DatabaseLockBackend::acquire(self, name, timeout).await
    }
    async fn lock_may_be_available(&self, name: &str) -> Result<bool> {
        DatabaseLockBackend::lock_may_be_available(self, name).await
    }
    async fn wait(&self, name: &str, delay: u64) -> Result<bool> {
        DatabaseLockBackend::wait(self, name, delay).await
    }
    async fn release(&self, name: &str) -> Result<()> {
        DatabaseLockBackend::release(self, name).await
    }
    async fn release_all(&self, lock_id: Option<&str>) -> Result<()> {
        DatabaseLockBackend::release_all(self, lock_id).await
    }
    fn lock_id(&self) -> &str {
        DatabaseLockBackend::lock_id(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_normalized_like_php() {
        assert_eq!(normalize_name("a"), "a");
        // Values from the PHP fixture (semaphore rows).
        assert_eq!(
            normalize_name("lock-ü"),
            "Jqzniaj3uPtRqR2UbHxBsqHWZgYJkhNwF_38i7T_xQc"
        );
        let long = normalize_name(&"long-lock-name-".repeat(20));
        assert_eq!(long.len(), 255);
        assert!(long.ends_with("pHQnOMSIXGpNVV3seMGqyKNPFiccPk2nwX9uIdIlwak"));
    }

    #[test]
    fn lock_ids_look_like_uniqid() {
        let id = uniqid(1_767_225_600.5);
        let (head, tail) = id.split_once('.').unwrap();
        assert!(head.ends_with("6955b9007a120"));
        assert_eq!(tail.len(), 8);
    }
}
