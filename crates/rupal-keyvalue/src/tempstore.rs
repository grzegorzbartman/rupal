//! `Drupal\Core\TempStore`: `tempstore.private` and `tempstore.shared` on
//! `key_value_expire` (collections `tempstore.private.<name>` and
//! `tempstore.shared.<name>`).
//!
//! Each item is `{"owner": ..., "data": ..., "updated": <request time>}`
//! (PHP: a serialized `stdClass` with the same properties). Items expire
//! after `$settings['tempstore_expire']` seconds (default 604800). Writes and
//! deletes hold a lock named by the key (PHP: same names, so PHP and Rupal
//! processes exclude each other on the same `semaphore` table).
//!
//! The owner is the user ID (a JSON number), or for anonymous users a random
//! value in the session (`core.tempstore.private.owner`,
//! `core.tempstore.shared.owner`). Owners compare with PHP `==`.
//! Sessions are not ported yet: the session is read and written through
//! [`TempStoreSession`].

use crate::keyvalue::KeyValueStoreExpirable;
use crate::lock::LockBackend;
use crate::{Error, Result};
use rupal_kernel::TimeInterface;
use serde_json::{Value as Json, json};
use std::sync::Arc;

/// Default of `$settings['tempstore_expire']`: one week.
pub const DEFAULT_EXPIRE: i64 = 604_800;

/// The session key of the anonymous owner of private temp stores.
pub const PRIVATE_OWNER_KEY: &str = "core.tempstore.private.owner";
/// The session key of the anonymous owner of shared temp stores.
pub const SHARED_OWNER_KEY: &str = "core.tempstore.shared.owner";

/// The session values that TempStore reads and writes.
pub trait TempStoreSession: Send + Sync {
    /// `$session->get($key)`.
    fn get(&self, key: &str) -> Option<String>;
    /// `$session->set($key, $value)`.
    fn set(&self, key: &str, value: String);
}

/// The current user (`current_user`): `0` is anonymous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentUser {
    /// The user ID.
    pub uid: u64,
}

impl CurrentUser {
    /// `isAnonymous()`.
    pub fn is_anonymous(self) -> bool {
        self.uid == 0
    }
}

/// The key/value expirable factory (`keyvalue.expirable`): one store for
/// each collection.
pub trait KeyValueExpirableFactory: Send + Sync + std::fmt::Debug {
    /// `get($collection)`.
    fn get(&self, collection: &str) -> Arc<dyn KeyValueStoreExpirable>;
}

/// `KeyValueDatabaseExpirableFactory` (`keyvalue.expirable.database`).
#[derive(Debug, Clone)]
pub struct DatabaseExpirableFactory {
    conn: Arc<rupal_database::Connection>,
    time: Arc<dyn TimeInterface>,
}

impl DatabaseExpirableFactory {
    /// The factory on `conn`.
    pub fn new(conn: Arc<rupal_database::Connection>, time: Arc<dyn TimeInterface>) -> Self {
        Self { conn, time }
    }
}

impl KeyValueExpirableFactory for DatabaseExpirableFactory {
    fn get(&self, collection: &str) -> Arc<dyn KeyValueStoreExpirable> {
        Arc::new(crate::DatabaseStorageExpirable::new(
            self.conn.clone(),
            collection,
            self.time.clone(),
        ))
    }
}

/// `Drupal\Core\TempStore\Lock`: the owner and time of an item.
#[derive(Debug, Clone, PartialEq)]
pub struct TempStoreLock {
    /// `getOwnerId()`.
    pub owner_id: Json,
    /// `getUpdated()`.
    pub updated: Json,
}

/// The parts that both stores use.
#[derive(Debug, Clone)]
struct Common {
    storage: Arc<dyn KeyValueStoreExpirable>,
    lock: Arc<dyn LockBackend>,
    time: Arc<dyn TimeInterface>,
    expire: i64,
}

impl Common {
    fn item(&self, owner: &Json, data: Json) -> Json {
        json!({"owner": owner, "data": data, "updated": self.time.request_time()})
    }

    /// `acquire()`, else `wait()` and `acquire()` again, else the PHP
    /// `TempStoreException`.
    async fn lock(&self, key: &str, what: &str) -> Result<()> {
        if self.lock.acquire(key, 30.0).await? {
            return Ok(());
        }
        self.lock.wait(key, 30).await?;
        if self.lock.acquire(key, 30.0).await? {
            return Ok(());
        }
        Err(Error::TempStore(what.to_owned()))
    }

    async fn object(&self, key: &str) -> Result<Option<serde_json::Map<String, Json>>> {
        Ok(match self.storage.get(key).await? {
            Some(Json::Object(o)) => Some(o),
            _ => None,
        })
    }

    async fn set(&self, key: &str, owner: &Json, value: Json, update_msg: String) -> Result<()> {
        self.lock(key, &update_msg).await?;
        let item = self.item(owner, value);
        let result = self.storage.set_with_expire(key, &item, self.expire).await;
        self.lock.release(key).await?;
        result
    }

    async fn delete(&self, key: &str, msg: String) -> Result<()> {
        self.lock(key, &msg).await?;
        let result = self.storage.delete(key).await;
        self.lock.release(key).await?;
        result
    }

    async fn metadata(&self, key: &str) -> Result<Option<TempStoreLock>> {
        Ok(self.object(key).await?.map(|o| TempStoreLock {
            owner_id: o.get("owner").cloned().unwrap_or(Json::Null),
            updated: o.get("updated").cloned().unwrap_or(Json::Null),
        }))
    }
}

/// `SharedTempStore`: items that any user can read; one owner may lock them.
#[derive(Clone)]
pub struct SharedTempStore {
    common: Common,
    owner: Json,
    user: CurrentUser,
    session: Arc<dyn TempStoreSession>,
}

impl std::fmt::Debug for SharedTempStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedTempStore")
            .field("collection", &self.common.storage.collection())
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

impl SharedTempStore {
    /// `get($key)`.
    pub async fn get(&self, key: &str) -> Result<Option<Json>> {
        Ok(self
            .common
            .object(key)
            .await?
            .and_then(|mut o| o.remove("data")))
    }

    /// `getIfOwner($key)`.
    pub async fn get_if_owner(&self, key: &str) -> Result<Option<Json>> {
        Ok(match self.common.object(key).await? {
            Some(mut o) if php_loose_eq(o.get("owner").unwrap_or(&Json::Null), &self.owner) => {
                o.remove("data")
            }
            _ => None,
        })
    }

    /// `setIfNotExists($key, $value)`: `true` when the item was stored.
    pub async fn set_if_not_exists(&self, key: &str, value: Json) -> Result<bool> {
        let item = self.common.item(&self.owner, value);
        self.ensure_anonymous_session();
        self.common
            .storage
            .set_with_expire_if_not_exists(key, &item, self.common.expire)
            .await
    }

    /// `setIfOwner($key, $value)`: stores when the item is new or ours.
    pub async fn set_if_owner(&self, key: &str, value: Json) -> Result<bool> {
        if self.set_if_not_exists(key, value.clone()).await? {
            return Ok(true);
        }
        if let Some(o) = self.common.object(key).await?
            && php_loose_eq(o.get("owner").unwrap_or(&Json::Null), &self.owner)
        {
            self.set(key, value).await?;
            return Ok(true);
        }
        Ok(false)
    }

    /// `set($key, $value)`.
    pub async fn set(&self, key: &str, value: Json) -> Result<()> {
        let msg = format!(
            "Couldn't acquire lock to update item '{key}' in '{}' temporary storage.",
            self.common.storage.collection()
        );
        self.ensure_anonymous_session();
        self.common.set(key, &self.owner, value, msg).await
    }

    /// `getMetadata($key)`.
    pub async fn get_metadata(&self, key: &str) -> Result<Option<TempStoreLock>> {
        self.common.metadata(key).await
    }

    /// `delete($key)`.
    pub async fn delete(&self, key: &str) -> Result<()> {
        let msg = format!(
            "Couldn't acquire lock to delete item '{key}' from {} temporary storage.",
            self.common.storage.collection()
        );
        self.common.delete(key, msg).await
    }

    /// `deleteIfOwner($key)`: `true` when the item is gone (also when it
    /// did not exist).
    pub async fn delete_if_owner(&self, key: &str) -> Result<bool> {
        match self.common.object(key).await? {
            None => Ok(true),
            Some(o) if php_loose_eq(o.get("owner").unwrap_or(&Json::Null), &self.owner) => {
                self.delete(key).await?;
                Ok(true)
            }
            Some(_) => Ok(false),
        }
    }

    fn ensure_anonymous_session(&self) {
        if self.user.is_anonymous() {
            self.session.set(SHARED_OWNER_KEY, php_string(&self.owner));
        }
    }
}

/// `PrivateTempStore`: items of one user (keys are prefixed with the owner).
#[derive(Clone)]
pub struct PrivateTempStore {
    common: Common,
    user: CurrentUser,
    session: Arc<dyn TempStoreSession>,
}

impl std::fmt::Debug for PrivateTempStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrivateTempStore")
            .field("collection", &self.common.storage.collection())
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl PrivateTempStore {
    /// `getOwner()`: the user ID, or the anonymous owner of the session
    /// (`null` when the session has none yet).
    pub fn owner(&self) -> Json {
        if self.user.is_anonymous() {
            return self
                .session
                .get(PRIVATE_OWNER_KEY)
                .map_or(Json::Null, Json::String);
        }
        json!(self.user.uid)
    }

    fn create_key(&self, key: &str) -> String {
        format!("{}:{key}", php_string(&self.owner()))
    }

    /// `get($key)`: the item of the current owner.
    pub async fn get(&self, key: &str) -> Result<Option<Json>> {
        let key = self.create_key(key);
        Ok(match self.common.object(&key).await? {
            Some(mut o) if php_loose_eq(o.get("owner").unwrap_or(&Json::Null), &self.owner()) => {
                o.remove("data")
            }
            _ => None,
        })
    }

    /// `set($key, $value)`. Gives an anonymous session an owner
    /// (`Crypt::randomBytesBase64()`) first.
    pub async fn set(&self, key: &str, value: Json) -> Result<()> {
        if self.user.is_anonymous() && self.session.get(PRIVATE_OWNER_KEY).is_none() {
            self.session.set(
                PRIVATE_OWNER_KEY,
                rupal_component::crypt::random_bytes_base64(32),
            );
        }
        let key = self.create_key(key);
        let msg = format!(
            "Couldn't acquire lock to update item '{key}' in '{}' temporary storage.",
            self.common.storage.collection()
        );
        self.common.set(&key, &self.owner(), value, msg).await
    }

    /// `getMetadata($key)`.
    pub async fn get_metadata(&self, key: &str) -> Result<Option<TempStoreLock>> {
        self.common.metadata(&self.create_key(key)).await
    }

    /// `delete($key)`: `false` when the item belongs to another owner.
    pub async fn delete(&self, key: &str) -> Result<bool> {
        let key = self.create_key(key);
        match self.common.object(&key).await? {
            None => return Ok(true),
            Some(o) if !php_loose_eq(o.get("owner").unwrap_or(&Json::Null), &self.owner()) => {
                return Ok(false);
            }
            Some(_) => {}
        }
        let msg = format!(
            "Couldn't acquire lock to delete item '{key}' from '{}' temporary storage.",
            self.common.storage.collection()
        );
        self.common.delete(&key, msg).await?;
        Ok(true)
    }
}

/// `SharedTempStoreFactory` (`tempstore.shared`) and
/// `PrivateTempStoreFactory` (`tempstore.private`).
#[derive(Debug, Clone)]
pub struct TempStoreFactory {
    storage: Arc<dyn KeyValueExpirableFactory>,
    lock: Arc<dyn LockBackend>,
    time: Arc<dyn TimeInterface>,
    expire: i64,
}

impl TempStoreFactory {
    /// A factory; `expire` is `$settings['tempstore_expire']`
    /// ([`DEFAULT_EXPIRE`] when unset).
    pub fn new(
        storage: Arc<dyn KeyValueExpirableFactory>,
        lock: Arc<dyn LockBackend>,
        time: Arc<dyn TimeInterface>,
        expire: Option<i64>,
    ) -> Self {
        Self {
            storage,
            lock,
            time,
            expire: expire.unwrap_or(DEFAULT_EXPIRE),
        }
    }

    fn common(&self, collection: String) -> Common {
        Common {
            storage: self.storage.get(&collection),
            lock: self.lock.clone(),
            time: self.time.clone(),
            expire: self.expire,
        }
    }

    /// `PrivateTempStoreFactory::get($collection)` for the current user.
    pub fn private(
        &self,
        collection: &str,
        user: CurrentUser,
        session: Arc<dyn TempStoreSession>,
    ) -> PrivateTempStore {
        PrivateTempStore {
            common: self.common(format!("tempstore.private.{collection}")),
            user,
            session,
        }
    }

    /// `SharedTempStoreFactory::get($collection, $owner)`. Without an owner:
    /// the user ID, or for anonymous users the session's owner (a new random
    /// one when the session has none).
    pub fn shared(
        &self,
        collection: &str,
        owner: Option<Json>,
        user: CurrentUser,
        session: Arc<dyn TempStoreSession>,
    ) -> SharedTempStore {
        let owner = owner.unwrap_or_else(|| {
            if user.is_anonymous() {
                Json::String(
                    session
                        .get(SHARED_OWNER_KEY)
                        .unwrap_or_else(|| rupal_component::crypt::random_bytes_base64(32)),
                )
            } else {
                json!(user.uid)
            }
        });
        SharedTempStore {
            common: self.common(format!("tempstore.shared.{collection}")),
            owner,
            user,
            session,
        }
    }
}

/// PHP string conversion of an owner (`null` → `""`).
fn php_string(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::Bool(true) => "1".to_owned(),
        Json::Bool(false) => String::new(),
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A PHP 8 numeric string (leading and trailing whitespace allowed).
fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let digits_ok = {
        let (a, b) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        (!a.is_empty() || !b.is_empty())
            && a.bytes().all(|c| c.is_ascii_digit())
            && b.bytes().all(|c| c.is_ascii_digit())
    };
    let exp_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && e.bytes().all(|c| c.is_ascii_digit())
    });
    if digits_ok && exp_ok {
        t.parse().ok()
    } else {
        None
    }
}

/// PHP 8 `==` for owner values (null, bool, numbers, strings).
pub fn php_loose_eq(a: &Json, b: &Json) -> bool {
    use Json::{Bool, Null, Number, String as S};
    match (a, b) {
        (Null, Null) => true,
        (Null, S(s)) | (S(s), Null) => s.is_empty(),
        (Null, Number(n)) | (Number(n), Null) => n.as_f64() == Some(0.0),
        (Bool(x), other) | (other, Bool(x)) => *x == php_truthy(other),
        (Number(x), Number(y)) => x.as_f64() == y.as_f64(),
        (Number(n), S(s)) | (S(s), Number(n)) => match php_numeric(s) {
            Some(f) => n.as_f64() == Some(f),
            None => n.to_string() == *s,
        },
        (S(x), S(y)) => match (php_numeric(x), php_numeric(y)) {
            (Some(p), Some(q)) => p == q,
            _ => x == y,
        },
        _ => a == b,
    }
}

fn php_truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Number(n) => n.as_f64() != Some(0.0),
        Json::String(s) => !(s.is_empty() || s == "0"),
        Json::Array(a) => !a.is_empty(),
        Json::Object(o) => !o.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_equality_is_php_8() {
        assert!(php_loose_eq(&json!(1), &json!("1")));
        assert!(php_loose_eq(&json!("1e1"), &json!("10")));
        assert!(php_loose_eq(&json!(" 1"), &json!(1)));
        assert!(!php_loose_eq(&json!("abc"), &json!(0)));
        assert!(php_loose_eq(&json!(null), &json!("")));
        assert!(!php_loose_eq(&json!("x"), &json!("y")));
        assert!(php_loose_eq(&json!("x"), &json!("x")));
        assert!(!php_loose_eq(&json!(2), &json!(1)));
    }
}
