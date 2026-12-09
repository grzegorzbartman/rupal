//! `Drupal\Core\Session\SessionManager` (with Symfony's `NativeSessionStorage`,
//! `MetadataBag` and Drupal's `WriteSafeSessionHandler`) for one request:
//!
//! 1. [`SessionManager::start`]: with a session cookie, the data is read; a
//!    cookie with an unknown ID or with data that is not Rupal data starts an
//!    empty session that gets a new ID (PHP `session.use_strict_mode`).
//!    Without a cookie, the session starts lazily: no cookie and no row until
//!    something is stored.
//! 2. The request reads and writes the [`Session`].
//! 3. [`SessionManager::save`]: no attributes and no flash messages: the row
//!    is deleted and the cookie removed (anonymous users get no cookie, so
//!    page caches work). Otherwise the row is written, but only when the data
//!    changed; the metadata time `u` changes only every
//!    `$settings['session_write_interval']` seconds (default 180), so an
//!    unchanged session is written at most that often.
//!
//! Session IDs are `Crypt::randomBytesBase64(32)` (43 characters, 256 bits).

use crate::configuration::{CookieOptions, RequestInfo, SessionConfiguration};
use crate::handler::SessionHandler;
use crate::session::{Session, SessionRecord, State};
use crate::{Error, Result};
use rupal_component::crypt;
use rupal_kernel::TimeInterface;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

/// Default of `$settings['session_write_interval']`.
pub const DEFAULT_WRITE_INTERVAL: i64 = 180;

/// The session cookie to send with the response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCookie {
    /// Nothing to send.
    Keep,
    /// A new session ID.
    Set {
        /// The session ID.
        id: String,
        /// Name, domain, flags.
        options: CookieOptions,
    },
    /// Remove the cookie (logout, or a session that became empty).
    Delete {
        /// Name, domain, flags.
        options: CookieOptions,
    },
}

impl SessionCookie {
    /// The `Set-Cookie` header value like PHP's session extension writes it
    /// (`expires`, `Max-Age`, `path=/`, `domain`, `secure`, `HttpOnly`,
    /// `SameSite`). `now` is the current Unix time.
    pub fn header_value(&self, now: i64) -> Option<String> {
        let (name, value, options, expires) = match self {
            Self::Keep => return None,
            Self::Set { id, options } => (
                &options.name,
                id.as_str(),
                options,
                (options.cookie_lifetime > 0).then(|| now + options.cookie_lifetime),
            ),
            // PHP: setcookie($name, '', REQUEST_TIME - 3600, ...).
            Self::Delete { options } => (&options.name, "", options, Some(now - 3600)),
        };
        let mut h = format!("{name}={value}");
        if let Some(t) = expires {
            let at = UNIX_EPOCH + Duration::from_secs(u64::try_from(t.max(0)).unwrap_or(0));
            h.push_str(&format!("; expires={}", httpdate::fmt_http_date(at)));
            h.push_str(&format!("; Max-Age={}", (t - now).max(0)));
        }
        h.push_str("; path=/");
        if !options.cookie_domain.is_empty() {
            h.push_str(&format!("; domain={}", options.cookie_domain));
        }
        if options.cookie_secure {
            h.push_str("; secure");
        }
        h.push_str("; HttpOnly");
        if let Some(s) = &options.cookie_samesite {
            h.push_str(&format!("; SameSite={s}"));
        }
        Some(h)
    }
}

/// `session_manager`.
#[derive(Debug, Clone)]
pub struct SessionManager {
    handler: SessionHandler,
    configuration: SessionConfiguration,
    time: Arc<dyn TimeInterface>,
    write_interval: i64,
}

/// A session ID that Rupal could have made: URL-safe base64 or PHP's
/// `[a-zA-Z0-9,-]`, 22 to 256 characters.
pub fn is_valid_session_id(id: &str) -> bool {
    (22..=256).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b',')
}

impl SessionManager {
    /// A manager. `write_interval` is `$settings['session_write_interval']`
    /// (`None`: 180).
    pub fn new(
        handler: SessionHandler,
        configuration: SessionConfiguration,
        time: Arc<dyn TimeInterface>,
        write_interval: Option<i64>,
    ) -> Self {
        Self {
            handler,
            configuration,
            time,
            write_interval: write_interval.unwrap_or(DEFAULT_WRITE_INTERVAL),
        }
    }

    /// The session configuration.
    pub fn configuration(&self) -> &SessionConfiguration {
        &self.configuration
    }

    /// The storage.
    pub fn handler(&self) -> &SessionHandler {
        &self.handler
    }

    /// `start()`: `cookie` returns the value of a request cookie by name.
    pub async fn start(
        &self,
        request: &RequestInfo,
        cookie: impl Fn(&str) -> Option<String>,
    ) -> Result<Arc<Session>> {
        let now = self.time.current_time();
        let lifetime = self.configuration.session_options().cookie_lifetime;
        let mut st = State::default();
        let name = self.configuration.name(request);
        if let Some(id) = cookie(&name) {
            st.had_cookie = true;
            if is_valid_session_id(&id) {
                let data = self.handler.read(&id).await;
                if let Ok(record) = serde_json::from_slice::<SessionRecord>(&data) {
                    st.id = Some(id);
                    st.active = true;
                    st.read_data = Some(data);
                    st.record = record;
                }
            }
        }
        // MetadataBag::initialize().
        if st.active {
            if now - st.record.meta.updated >= self.write_interval {
                st.record.meta.updated = now;
            }
        } else {
            st.record.meta.created = now;
            st.record.meta.updated = now;
            st.record.meta.lifetime = lifetime;
        }
        self.maybe_gc().await;
        Ok(Arc::new(Session {
            state: std::sync::Mutex::new(st),
        }))
    }

    /// PHP runs the session GC on `session_start()` with the probability
    /// `gc_probability / gc_divisor`.
    async fn maybe_gc(&self) {
        let o = self.configuration.session_options();
        if o.gc_probability > 0
            && o.gc_divisor > 0
            && rand::random::<u32>() % o.gc_divisor < o.gc_probability
        {
            self.handler.gc(o.gc_maxlifetime).await;
        }
    }

    /// `save()` at the end of the request. Returns the cookie to send.
    pub async fn save(
        &self,
        session: &Session,
        request: &RequestInfo,
        client_ip: &str,
    ) -> Result<SessionCookie> {
        let options = self.configuration.options(request);
        if session.is_obsolete() {
            let (id, active, had_cookie) = {
                let mut st = session.lock();
                let r = (st.id.take(), st.active, st.had_cookie);
                st.active = false;
                st.read_data = None;
                r
            };
            if let (Some(id), true) = (id, active) {
                self.handler.destroy(&id).await;
            }
            return Ok(if had_cookie {
                SessionCookie::Delete { options }
            } else {
                SessionCookie::Keep
            });
        }
        let uid = session.uid();
        let (id, data, new_id) = {
            let mut st = session.lock();
            let new_id = st.id.is_none();
            let id = st
                .id
                .get_or_insert_with(|| crypt::random_bytes_base64(32))
                .clone();
            let data = serde_json::to_vec(&st.record).map_err(Error::Json)?;
            // WriteSafeSessionHandler: only write changed data.
            let unchanged = !st.regenerated && st.read_data.as_deref() == Some(data.as_slice());
            st.regenerated = false;
            st.active = true;
            (id, (!unchanged).then_some(data), new_id)
        };
        if let Some(data) = data {
            self.handler.write(&id, uid, client_ip, &data).await?;
            session.lock().read_data = Some(data);
        }
        Ok(if new_id {
            SessionCookie::Set { id, options }
        } else {
            SessionCookie::Keep
        })
    }

    /// `regenerate()` (on login and logout): the old row is deleted and the
    /// session gets a new ID on save; the metadata is stamped new (new CSRF
    /// token seed).
    pub async fn regenerate(&self, session: &Session) {
        let old = {
            let mut st = session.lock();
            let old = st.id.take();
            st.active = false;
            st.read_data = None;
            st.regenerated = true;
            Session::stamp_new(
                &mut st,
                self.time.current_time(),
                self.configuration.session_options().cookie_lifetime,
            );
            old
        };
        if let Some(id) = old {
            self.handler.destroy(&id).await;
        }
    }

    /// `destroy()` (logout): deletes the row and all data; the cookie is
    /// removed when the request had one.
    pub async fn destroy(&self, session: &Session, request: &RequestInfo) -> SessionCookie {
        let (id, had_cookie) = {
            let mut st = session.lock();
            let r = (st.id.take(), st.had_cookie);
            st.record = SessionRecord::default();
            st.active = false;
            st.read_data = None;
            r
        };
        if let Some(id) = id {
            self.handler.destroy(&id).await;
        }
        if had_cookie {
            SessionCookie::Delete {
                options: self.configuration.options(request),
            }
        } else {
            SessionCookie::Keep
        }
    }

    /// `UserSessionRepository::deleteAll($uid)`: ends all sessions of a user
    /// (password change, block). Errors (no table yet) are ignored, like PHP.
    pub async fn delete_all(&self, uid: u64) {
        let mut d = self.handler.connection().delete("sessions");
        d.condition("uid", i64::try_from(uid).unwrap_or(i64::MAX), "=");
        let _ = self.handler.connection().execute_delete(&d).await;
    }
}
