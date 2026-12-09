//! The session of one request: the attribute bag, the flash bag and the
//! metadata bag (`Drupal\Core\Session\MetadataBag`).
//!
//! Stored data (Rust format) is JSON with the keys of
//! PHP's `$_SESSION`:
//!
//! ```json
//! {"_sf2_meta": {"c": 1767225600, "u": 1767225600, "l": 2000000, "s": "<csrf seed>"},
//!  "_sf2_attributes": {"uid": 1}, "_symfony_flashes": {}}
//! ```

use rupal_component::crypt;
use rupal_keyvalue::{CsrfTokenSeed, TempStoreSession};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::sync::{Mutex, MutexGuard};

/// `MetadataBag` values (`_sf2_meta`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    /// Created (`c`).
    #[serde(rename = "c")]
    pub created: i64,
    /// Last update (`u`); changes at most every `session_write_interval`.
    #[serde(rename = "u")]
    pub updated: i64,
    /// Cookie lifetime (`l`).
    #[serde(rename = "l")]
    pub lifetime: i64,
    /// The CSRF token seed (`s`, `MetadataBag::CSRF_TOKEN_SEED`).
    #[serde(rename = "s", default, skip_serializing_if = "Option::is_none")]
    pub csrf_token_seed: Option<String>,
}

/// The stored session data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    /// `_sf2_meta`.
    #[serde(rename = "_sf2_meta")]
    pub meta: Metadata,
    /// `_sf2_attributes`: `$session->get()`/`set()`.
    #[serde(rename = "_sf2_attributes", default)]
    pub attributes: Map<String, Json>,
    /// `_symfony_flashes`: the flash bag (messenger).
    #[serde(rename = "_symfony_flashes", default)]
    pub flashes: Map<String, Json>,
}

#[derive(Debug, Default)]
pub(crate) struct State {
    /// The session ID, once there is one (from the cookie or new on save).
    pub(crate) id: Option<String>,
    /// The ID came from a valid cookie and data was read (PHP: the save
    /// handler is active).
    pub(crate) active: bool,
    /// The request sent a session cookie.
    pub(crate) had_cookie: bool,
    /// The bytes read from storage (`WriteSafeSessionHandler::$readSessions`).
    pub(crate) read_data: Option<Vec<u8>>,
    pub(crate) record: SessionRecord,
    /// Set by `regenerate()`: write even when the data did not change.
    pub(crate) regenerated: bool,
}

/// The session of the current request (`session`). Shared by reference
/// (`Arc<Session>`); the methods take `&self`.
#[derive(Debug, Default)]
pub struct Session {
    pub(crate) state: Mutex<State>,
}

impl Session {
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while the lock was held leaves plain data: keep using it.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The session ID, if the session has one.
    pub fn id(&self) -> Option<String> {
        self.lock().id.clone()
    }

    /// `$session->get($name)`.
    pub fn get(&self, name: &str) -> Option<Json> {
        self.lock().record.attributes.get(name).cloned()
    }

    /// `$session->set($name, $value)`.
    pub fn set(&self, name: &str, value: Json) {
        self.lock().record.attributes.insert(name.to_owned(), value);
    }

    /// `$session->has($name)`.
    pub fn has(&self, name: &str) -> bool {
        self.lock().record.attributes.contains_key(name)
    }

    /// `$session->remove($name)`: the old value.
    pub fn remove(&self, name: &str) -> Option<Json> {
        self.lock().record.attributes.remove(name)
    }

    /// `$session->clear()`: removes all attributes.
    pub fn clear(&self) {
        self.lock().record.attributes.clear();
    }

    /// `$session->get('uid', 0)`: the user ID that `user_login_finalize()`
    /// stored. PHP stores it as an integer or a numeric string.
    pub fn uid(&self) -> u64 {
        match self.get("uid") {
            Some(Json::Number(n)) => n.as_u64().unwrap_or(0),
            Some(Json::String(s)) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }

    /// Adds a flash message (`$flashBag->add($type, $message)`).
    pub fn add_flash(&self, kind: &str, message: Json) {
        let mut st = self.lock();
        let list = st
            .record
            .flashes
            .entry(kind.to_owned())
            .or_insert_with(|| Json::Array(Vec::new()));
        if let Json::Array(a) = list {
            a.push(message);
        }
    }

    /// The flash messages without removing them (`$flashBag->peekAll()`).
    pub fn flashes(&self) -> Map<String, Json> {
        self.lock().record.flashes.clone()
    }

    /// Takes all flash messages (`$flashBag->all()`).
    pub fn take_flashes(&self) -> Map<String, Json> {
        std::mem::take(&mut self.lock().record.flashes)
    }

    /// The metadata bag.
    pub fn metadata(&self) -> Metadata {
        self.lock().record.meta.clone()
    }

    /// `isSessionObsolete()`: no attributes and no flash messages (the
    /// metadata alone, with the CSRF seed, is not kept).
    pub fn is_obsolete(&self) -> bool {
        let st = self.lock();
        st.record.attributes.is_empty() && st.record.flashes.values().all(php_empty)
    }

    /// `MetadataBag::stampNew()`: new created/updated times, the lifetime and
    /// a new CSRF token seed.
    pub(crate) fn stamp_new(st: &mut State, now: i64, lifetime: i64) {
        st.record.meta = Metadata {
            created: now,
            updated: now,
            lifetime,
            csrf_token_seed: Some(crypt::random_bytes_base64(32)),
        };
    }
}

fn php_empty(v: &Json) -> bool {
    match v {
        Json::Null => true,
        Json::Bool(b) => !b,
        Json::Array(a) => a.is_empty(),
        Json::Object(o) => o.is_empty(),
        Json::String(s) => s.is_empty() || s == "0",
        Json::Number(n) => n.as_f64() == Some(0.0),
    }
}

impl TempStoreSession for Session {
    fn get(&self, key: &str) -> Option<String> {
        match Session::get(self, key)? {
            Json::String(s) => Some(s),
            other => Some(other.to_string()),
        }
    }

    fn set(&self, key: &str, value: String) {
        Session::set(self, key, Json::String(value));
    }
}

impl CsrfTokenSeed for Session {
    fn csrf_token_seed(&self) -> Option<String> {
        self.lock().record.meta.csrf_token_seed.clone()
    }

    fn set_csrf_token_seed(&self, seed: String) {
        self.lock().record.meta.csrf_token_seed = Some(seed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn record_format() {
        let r = SessionRecord {
            meta: Metadata {
                created: 1,
                updated: 2,
                lifetime: 3,
                csrf_token_seed: Some("x".into()),
            },
            attributes: json!({"uid": 1}).as_object().unwrap().clone(),
            flashes: Map::new(),
        };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"_sf2_meta":{"c":1,"u":2,"l":3,"s":"x"},"_sf2_attributes":{"uid":1},"_symfony_flashes":{}}"#
        );
    }

    #[test]
    fn obsolete_and_traits() {
        let s = Session::default();
        assert!(s.is_obsolete());
        s.set_csrf_token_seed("seed".into());
        assert!(
            s.is_obsolete(),
            "the metadata alone does not keep a session"
        );
        TempStoreSession::set(&s, "core.tempstore.private.owner", "abc".into());
        assert!(!s.is_obsolete());
        assert_eq!(
            TempStoreSession::get(&s, "core.tempstore.private.owner").as_deref(),
            Some("abc")
        );
        s.clear();
        s.add_flash("status", json!("Saved"));
        assert!(!s.is_obsolete());
        s.take_flashes();
        assert!(s.is_obsolete());
        s.set("uid", json!("5"));
        assert_eq!(s.uid(), 5);
    }
}
