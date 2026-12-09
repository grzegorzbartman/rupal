//! Sessions and authentication. Guide: `docs/guides/session-auth.md`.
//!
//! - [`configuration`]: `SessionConfiguration` (cookie name `SESS`/`SSESS` +
//!   SHA-256 of host and base path, cookie domain) and
//!   `session.storage.options`.
//! - [`handler`]: `SessionHandler` on the `sessions` table (PHP schema,
//!   `sid` = `Crypt::hashBase64(id)`).
//! - [`session`]: the per-request [`Session`] (attribute, flash and metadata
//!   bags); implements `rupal_keyvalue::TempStoreSession` and
//!   `rupal_keyvalue::CsrfTokenSeed`.
//! - [`manager`]: `SessionManager`: lazy start, strict IDs, write only on
//!   change and every `session_write_interval`, regenerate, destroy, GC.
//! - [`account`]: `AccountInterface`, `UserSession`, `AccountProxy`.
//! - [`auth`]: `UserAuthentication`, login checks with flood control,
//!   `user_from_session()` (cookie provider).
//!
//! Passwords are in the `rupal-password` crate (no database or async code;
//! the installer and the CLI use it without sessions).

pub mod account;
pub mod auth;
pub mod configuration;
pub mod handler;
pub mod manager;
pub mod messenger;
pub mod session;

pub use account::{AccountInterface, AccountProxy, UserSession};
pub use auth::{FloodConfig, LoginResult, UserAccount, UserAuthentication, UserLogin};
pub use configuration::{CookieOptions, RequestInfo, SessionConfiguration, SessionOptions};
pub use handler::SessionHandler;
pub use manager::{SessionCookie, SessionManager};
pub use session::{Metadata, Session, SessionRecord};

/// An error of sessions and authentication.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A database error.
    #[error(transparent)]
    Database(#[from] rupal_database::Error),
    /// A flood backend error.
    #[error(transparent)]
    KeyValue(#[from] rupal_keyvalue::Error),
    /// Session data could not be encoded.
    #[error("session data: {0}")]
    Json(serde_json::Error),
    /// A password could not be hashed.
    #[error(transparent)]
    Password(rupal_password::PasswordError),
    /// Config could not be read.
    #[error("config: {0}")]
    Config(String),
}

/// A result of this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;
