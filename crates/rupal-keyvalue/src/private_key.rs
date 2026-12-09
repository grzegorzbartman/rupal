//! `Drupal\Core\PrivateKey` (`private_key`) and
//! `Drupal\Core\Access\CsrfTokenGenerator` (`csrf_token`).
//!
//! The private key is the State value `system.private_key` (made on first
//! use: 55 random bytes, URL-safe base64). A PHP site's key is a PHP
//! `serialize()`d string in `key_value`; Rupal reads it, so CSRF tokens stay valid across PHP and Rupal for the same session
//! seed and hash salt.
//!
//! CSRF tokens: `Crypt::hmacBase64($value, $seed . $private_key . $hash_salt)`,
//! where `$seed` is the session's CSRF token seed (`MetadataBag`, key `s`).
//! Sessions are not ported yet: the seed is read and written through
//! [`CsrfTokenSeed`].

use crate::Result;
use crate::state::State;
use rupal_component::crypt;
use serde_json::Value as Json;
use std::sync::Arc;

/// The State key of the private key.
pub const PRIVATE_KEY_STATE: &str = "system.private_key";

/// `PrivateKey`.
#[derive(Debug, Clone)]
pub struct PrivateKey {
    state: Arc<State>,
}

impl PrivateKey {
    /// The private key in `state`.
    pub fn new(state: Arc<State>) -> Self {
        Self { state }
    }

    /// `get()`: the key; makes and stores a new key when State has none
    /// (or an empty one, PHP `!$key`).
    pub async fn get(&self) -> Result<String> {
        if let Some(Json::String(key)) = self.state.get(PRIVATE_KEY_STATE).await?
            && !key.is_empty()
            && key != "0"
        {
            return Ok(key);
        }
        let key = Self::create();
        self.set(&key).await?;
        Ok(key)
    }

    /// `set($key)`.
    pub async fn set(&self, key: &str) -> Result<()> {
        self.state
            .set(PRIVATE_KEY_STATE, Json::String(key.to_owned()))
            .await
    }

    /// `create()`: `Crypt::randomBytesBase64(55)` (74 characters).
    pub fn create() -> String {
        crypt::random_bytes_base64(55)
    }
}

/// The CSRF token seed of the current session (`MetadataBag::getCsrfTokenSeed()`
/// and `setCsrfTokenSeed()`).
pub trait CsrfTokenSeed: Send + Sync {
    /// The seed, if the session has one.
    fn csrf_token_seed(&self) -> Option<String>;
    /// Stores a new seed in the session.
    fn set_csrf_token_seed(&self, seed: String);
}

/// `CsrfTokenGenerator` (`csrf_token`).
#[derive(Debug, Clone)]
pub struct CsrfTokenGenerator {
    private_key: Arc<PrivateKey>,
    hash_salt: String,
}

impl CsrfTokenGenerator {
    /// A generator with the site's private key and `$settings['hash_salt']`.
    pub fn new(private_key: Arc<PrivateKey>, hash_salt: impl Into<String>) -> Self {
        Self {
            private_key,
            hash_salt: hash_salt.into(),
        }
    }

    /// `get($value)`: the token for `value` in this session. Makes the
    /// session seed (`Crypt::randomBytesBase64()`) when there is none.
    pub async fn get(&self, session: &dyn CsrfTokenSeed, value: &str) -> Result<String> {
        let seed = match session.csrf_token_seed().filter(|s| !php_empty(s)) {
            Some(seed) => seed,
            None => {
                let seed = crypt::random_bytes_base64(32);
                session.set_csrf_token_seed(seed.clone());
                seed
            }
        };
        self.compute_token(&seed, value).await
    }

    /// `validate($token, $value)`: `false` without a session seed.
    pub async fn validate(
        &self,
        session: &dyn CsrfTokenSeed,
        token: &str,
        value: &str,
    ) -> Result<bool> {
        let Some(seed) = session.csrf_token_seed().filter(|s| !php_empty(s)) else {
            return Ok(false);
        };
        let expected = self.compute_token(&seed, value).await?;
        Ok(constant_time_eq(expected.as_bytes(), token.as_bytes()))
    }

    /// `computeToken($seed, $value)`.
    pub async fn compute_token(&self, seed: &str, value: &str) -> Result<String> {
        let key = format!("{seed}{}{}", self.private_key.get().await?, self.hash_salt);
        Ok(crypt::hmac_base64(value.as_bytes(), key.as_bytes()))
    }
}

/// PHP `empty()` for a string.
fn php_empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// `hash_equals()`: compares without an early exit.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyvalue::MemoryStorage;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Session(Mutex<Option<String>>);

    impl CsrfTokenSeed for Session {
        fn csrf_token_seed(&self) -> Option<String> {
            self.0.lock().ok()?.clone()
        }
        fn set_csrf_token_seed(&self, seed: String) {
            if let Ok(mut s) = self.0.lock() {
                *s = Some(seed);
            }
        }
    }

    #[tokio::test]
    async fn private_key_is_made_once() {
        let state = Arc::new(State::new(Arc::new(MemoryStorage::new(State::COLLECTION))));
        let key = PrivateKey::new(state.clone());
        let first = key.get().await.unwrap();
        assert_eq!(first.len(), 74);
        assert_eq!(key.get().await.unwrap(), first);
        state.reset_cache();
        assert_eq!(PrivateKey::new(state).get().await.unwrap(), first);
    }

    #[tokio::test]
    async fn tokens_need_a_seed() {
        let state = Arc::new(State::new(Arc::new(MemoryStorage::new(State::COLLECTION))));
        let csrf = CsrfTokenGenerator::new(Arc::new(PrivateKey::new(state)), "salt");
        let session = Session::default();
        assert!(!csrf.validate(&session, "x", "v").await.unwrap());
        let token = csrf.get(&session, "v").await.unwrap();
        assert!(session.csrf_token_seed().is_some());
        assert!(csrf.validate(&session, &token, "v").await.unwrap());
        assert!(!csrf.validate(&session, &token, "w").await.unwrap());
        assert_eq!(csrf.get(&session, "v").await.unwrap(), token);
    }
}
