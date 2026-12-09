//! User authentication: `Drupal\user\UserAuthentication`, the login checks of
//! `UserLoginForm` with `user.flood_control`, and the `cookie` authentication
//! provider (`Drupal\user\Authentication\Provider\Cookie::getUserFromSession`).
//!
//! Users are read from `users_field_data` and `user__roles` directly (the
//! user entity storage is not ported yet).

use crate::account::{AUTHENTICATED_ROLE, UserSession};
use crate::session::Session;
use crate::{Error, Result};
use rupal_database::{Connection, Driver, Row, Value, args, escape_like};
use rupal_keyvalue::DatabaseFlood;
use rupal_password::PasswordInterface;
use rupal_php_compat::{ArrayKey, Value as Php};
use std::sync::Arc;

/// A user row (default translation of `users_field_data`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAccount {
    /// `uid`.
    pub uid: u64,
    /// `name`.
    pub name: String,
    /// `pass` (`None`: no password).
    pub pass: Option<String>,
    /// `status`: active.
    pub status: bool,
    /// `mail`.
    pub mail: String,
    /// `timezone`.
    pub timezone: String,
    /// `preferred_langcode`.
    pub preferred_langcode: String,
    /// `preferred_admin_langcode`.
    pub preferred_admin_langcode: String,
}

fn text(row: &Row, col: &str) -> String {
    row.get(col)
        .and_then(Value::to_php_string)
        .unwrap_or_default()
}

impl UserAccount {
    fn from_row(row: &Row) -> Option<Self> {
        Some(Self {
            uid: u64::try_from(row.get("uid").and_then(Value::as_i64)?).ok()?,
            name: text(row, "name"),
            pass: row
                .get("pass")
                .filter(|v| !v.is_null())
                .and_then(Value::to_php_string),
            status: row.get("status").and_then(Value::as_i64) == Some(1),
            mail: text(row, "mail"),
            timezone: text(row, "timezone"),
            preferred_langcode: text(row, "preferred_langcode"),
            preferred_admin_langcode: text(row, "preferred_admin_langcode"),
        })
    }
}

/// Loads the roles of a user: `authenticated` and the `user__roles` rows.
async fn load_roles(conn: &Connection, uid: u64) -> Result<Vec<String>> {
    let rows = conn
        .fetch_all(
            "SELECT [roles_target_id] FROM {user__roles} WHERE [entity_id] = :uid ORDER BY [delta]",
            &args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await?;
    let mut roles = vec![AUTHENTICATED_ROLE.to_owned()];
    roles.extend(rows.iter().map(|r| text(r, "roles_target_id")));
    Ok(roles)
}

/// `Drupal\user\UserAuthentication` (`user.auth`).
#[derive(Debug, Clone)]
pub struct UserAuthentication {
    conn: Arc<Connection>,
    password: Arc<dyn PasswordInterface>,
}

impl UserAuthentication {
    /// Users in `conn`, passwords checked by `password` (the `password`
    /// service: `PhpPassword`, or `PhpassHashedPassword` with the phpass module).
    pub fn new(conn: Arc<Connection>, password: Arc<dyn PasswordInterface>) -> Self {
        Self { conn, password }
    }

    /// `lookupAccount($identifier)`: the user with this name. The user name
    /// field is case-insensitive: the entity query turns `=` into `LIKE`
    /// with the value escaped (`ILIKE` on PostgreSQL), like
    /// `Entity\Query\Sql\Condition::translateCondition()`.
    pub async fn lookup_account(&self, name: &str) -> Result<Option<UserAccount>> {
        if name.is_empty() || name == "0" {
            return Ok(None);
        }
        let cond = match self.conn.driver() {
            Driver::PgSql => "[name] ILIKE :name",
            Driver::MySql => "[name] LIKE :name",
            Driver::Sqlite => "[name] LIKE :name ESCAPE '\\'",
        };
        let sql = format!("SELECT [uid] FROM {{users_field_data}} WHERE {cond} ORDER BY [uid]");
        let uids = self
            .conn
            .fetch_all(&sql, &args![":name" => escape_like(name)])
            .await?;
        let Some(uid) = uids
            .first()
            .and_then(|r| r.get("uid"))
            .and_then(Value::as_i64)
        else {
            return Ok(None);
        };
        self.load(u64::try_from(uid).unwrap_or(0)).await
    }

    /// Loads a user (default translation).
    pub async fn load(&self, uid: u64) -> Result<Option<UserAccount>> {
        let rows = self
            .conn
            .fetch_all(
                "SELECT * FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
                &args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
            )
            .await?;
        Ok(rows.first().and_then(UserAccount::from_row))
    }

    /// `authenticateAccount($account, $password)`: checks the password; when
    /// the hash needs a rehash (other algorithm or cost, legacy phpass), the
    /// new hash is stored (PHP: `$account->setPassword(); $account->save()`).
    pub async fn authenticate_account(
        &self,
        account: &UserAccount,
        password: &[u8],
    ) -> Result<bool> {
        let hash = account.pass.as_deref().unwrap_or_default();
        if !self.password.check(password, hash) {
            return Ok(false);
        }
        if self.password.needs_rehash(hash) {
            let new = self.password.hash(password).map_err(Error::Password)?;
            let mut u = self.conn.update("users_field_data");
            u.fields([("pass", Value::from(new))]);
            u.condition("uid", i64::try_from(account.uid).unwrap_or(i64::MAX), "=");
            self.conn.execute_update(&u).await?;
            // `$account->save()`: the persistent entity cache items of the
            // account, Rupal's and PHP's (`rupal_entity::persistent_cache`;
            // this crate cannot depend on rupal-entity).
            let uid = i64::try_from(account.uid).unwrap_or(i64::MAX);
            let _ = self
                .conn
                .query(
                    "DELETE FROM {cache_entity} WHERE [cid] IN (:rupal, :php)",
                    &rupal_database::args![
                        ":rupal" => format!("rupal:values:user:{uid}"),
                        ":php" => format!("values:user:{uid}")
                    ],
                )
                .await;
        }
        Ok(true)
    }
}

/// `user.flood` config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloodConfig {
    /// `uid_only`: the per-user identifier is the uid only (not uid-IP).
    pub uid_only: bool,
    /// `ip_limit` (50).
    pub ip_limit: i64,
    /// `ip_window` (3600).
    pub ip_window: i64,
    /// `user_limit` (5).
    pub user_limit: i64,
    /// `user_window` (21600).
    pub user_window: i64,
}

impl Default for FloodConfig {
    /// `core/modules/user/config/install/user.flood.yml`.
    fn default() -> Self {
        Self {
            uid_only: false,
            ip_limit: 50,
            ip_window: 3600,
            user_limit: 5,
            user_window: 21600,
        }
    }
}

impl FloodConfig {
    /// Reads `user.flood` from the `config` table (PHP format); the defaults
    /// for missing keys.
    pub async fn load(conn: &Connection) -> Result<Self> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let data = storage
            .read("", "user.flood")
            .await
            .map_err(|e| Error::Config(e.to_string()))?;
        let mut c = Self::default();
        let Some(Php::Array(a)) = data else {
            return Ok(c);
        };
        let int = |k: &str| match a.get(ArrayKey::str(k)) {
            Some(Php::Int(i)) => Some(*i),
            Some(Php::String(s)) => std::str::from_utf8(s).ok()?.parse().ok(),
            _ => None,
        };
        if let Some(Php::Bool(b)) = a.get(ArrayKey::str("uid_only")) {
            c.uid_only = *b;
        }
        c.ip_limit = int("ip_limit").unwrap_or(c.ip_limit);
        c.ip_window = int("ip_window").unwrap_or(c.ip_window);
        c.user_limit = int("user_limit").unwrap_or(c.user_limit);
        c.user_window = int("user_window").unwrap_or(c.user_window);
        Ok(c)
    }
}

/// The result of a login attempt (`UserLoginForm` validation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginResult {
    /// Authenticated: the caller finalizes the login ([`finalize_login`]).
    Success(UserAccount),
    /// "The username %name has not been activated or is blocked."
    Blocked,
    /// "Unrecognized username or password."
    Failed,
    /// 403 "Too many failed login attempts from your IP address."
    FloodIp,
    /// 403 "There have been more than @count failed login attempts for this account."
    FloodUser,
}

/// `UserLoginForm::validateAuthentication()` and `validateFinal()`.
#[derive(Debug, Clone)]
pub struct UserLogin {
    auth: UserAuthentication,
    flood: DatabaseFlood,
    config: FloodConfig,
}

impl UserLogin {
    /// The login checks with `user.flood` config `config`.
    pub fn new(auth: UserAuthentication, flood: DatabaseFlood, config: FloodConfig) -> Self {
        Self {
            auth,
            flood,
            config,
        }
    }

    /// Checks a login form submission from `client_ip`. Registers and clears
    /// flood events like PHP.
    pub async fn login(&self, name: &str, password: &str, client_ip: &str) -> Result<LoginResult> {
        let c = self.config;
        let password = password.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
        let mut identifier: Option<String> = None;
        let mut skip_clear = false;
        let mut triggered: Option<LoginResult> = None;
        let mut blocked = false;
        let mut uid: Option<UserAccount> = None;

        if !(name.is_empty() || name == "0") && !password.is_empty() {
            if !self
                .flood
                .is_allowed("user.failed_login_ip", c.ip_limit, c.ip_window, client_ip)
                .await?
            {
                triggered = Some(LoginResult::FloodIp);
            } else {
                match self.auth.lookup_account(name).await? {
                    Some(a) if !a.status => blocked = true,
                    Some(a) => {
                        let id = if c.uid_only {
                            a.uid.to_string()
                        } else {
                            format!("{}-{client_ip}", a.uid)
                        };
                        identifier = Some(id.clone());
                        if !self
                            .flood
                            .is_allowed("user.failed_login_user", 1, c.user_window, &id)
                            .await?
                        {
                            if !self
                                .flood
                                .is_allowed(
                                    "user.failed_login_user",
                                    c.user_limit,
                                    c.user_window,
                                    &id,
                                )
                                .await?
                            {
                                triggered = Some(LoginResult::FloodUser);
                            }
                        } else {
                            skip_clear = true;
                        }
                        if triggered.is_none()
                            && self
                                .auth
                                .authenticate_account(&a, password.as_bytes())
                                .await?
                        {
                            uid = Some(a);
                        }
                    }
                    None => {}
                }
            }
        }

        // validateFinal().
        match uid {
            None => {
                self.flood
                    .register("user.failed_login_ip", c.ip_window, client_ip)
                    .await?;
                if let Some(id) = &identifier {
                    self.flood
                        .register("user.failed_login_user", c.user_window, id)
                        .await?;
                }
                Ok(triggered.unwrap_or(if blocked {
                    LoginResult::Blocked
                } else {
                    LoginResult::Failed
                }))
            }
            Some(account) => {
                if !skip_clear && let Some(id) = &identifier {
                    self.flood.clear("user.failed_login_user", id).await?;
                }
                Ok(LoginResult::Success(account))
            }
        }
    }
}

/// `user_login_finalize()` (session part): a new session ID and `uid` in the
/// session. The caller also updates `users_field_data.login` and sets the
/// current user.
pub async fn finalize_login(
    manager: &crate::SessionManager,
    session: &Session,
    account: &UserAccount,
) {
    manager.regenerate(session).await;
    session.set("uid", serde_json::Value::from(account.uid));
}

/// `Cookie::getUserFromSession()`: the active user of the session's `uid`
/// with its roles; `None` for anonymous sessions and blocked or deleted users.
pub async fn user_from_session(
    conn: &Connection,
    session: &Session,
) -> Result<Option<UserSession>> {
    let uid = session.uid();
    if uid == 0 {
        return Ok(None);
    }
    let rows = conn
        .fetch_all(
            "SELECT * FROM {users_field_data} [u] WHERE [u].[uid] = :uid AND [u].[default_langcode] = 1",
            &args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await?;
    let Some(account) = rows.first().and_then(UserAccount::from_row) else {
        return Ok(None);
    };
    if !account.status {
        return Ok(None);
    }
    user_session(conn, account).await.map(Some)
}

/// The `UserSession` of a loaded account with its roles (an authentication
/// provider's account).
///
/// # Errors
///
/// A database error.
pub async fn user_session(conn: &Connection, account: UserAccount) -> Result<UserSession> {
    Ok(UserSession {
        uid: account.uid,
        roles: load_roles(conn, account.uid).await?,
        name: account.name,
        mail: account.mail,
        timezone: account.timezone,
        preferred_langcode: account.preferred_langcode,
        preferred_admin_langcode: account.preferred_admin_langcode,
    })
}
