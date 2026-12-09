//! Session storage and authentication on real databases.
//!
//! SQLite always runs. MySQL and PostgreSQL run when `RUPAL_TEST_MYSQL_URL`
//! and `RUPAL_TEST_PGSQL_URL` are set (reference sites, docs/guides/session-auth.md).
//! Writes go only to tables with the prefix `rupal_test_sess_`, which are
//! dropped. On the reference sites, `users_field_data`, `user__roles`,
//! `sessions` and `config` are only read: `admin`/`admin` is authenticated
//! against the real hash, and the real `sessions` columns are compared with
//! the table that Rupal makes.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions, Value, args};
use rupal_kernel::{ManualTime, TimeInterface};
use rupal_keyvalue::{CsrfTokenGenerator, DatabaseFlood, MemoryStorage, PrivateKey, State};
use rupal_password::{PasswordInterface, PhpPassword, PhpassHashedPassword};
use rupal_session::account::AccountInterface;
use rupal_session::auth::{finalize_login, user_from_session};
use rupal_session::{
    FloodConfig, LoginResult, RequestInfo, SessionConfiguration, SessionCookie, SessionHandler,
    SessionManager, SessionOptions, UserAuthentication, UserLogin,
};
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_767_225_600;
const PREFIX: &str = "rupal_test_sess_";

fn request() -> RequestInfo {
    RequestInfo {
        host: "rupal-ref.ddev.site".into(),
        base_path: String::new(),
        secure: false,
    }
}

async fn connect(url: &str, prefix: &str) -> Arc<Connection> {
    Arc::new(
        Connection::connect(
            url,
            ConnectionOptions {
                prefix: prefix.into(),
                ..ConnectionOptions::default()
            },
        )
        .await
        .unwrap(),
    )
}

fn manager(conn: &Arc<Connection>, time: &Arc<ManualTime>) -> SessionManager {
    let t: Arc<dyn TimeInterface> = time.clone();
    let options = SessionOptions {
        gc_probability: 0,
        ..SessionOptions::default()
    };
    SessionManager::new(
        SessionHandler::new(conn.clone(), t.clone()),
        SessionConfiguration::new(options),
        t,
        None,
    )
}

async fn row(conn: &Connection) -> Vec<(i64, String, i64)> {
    conn.fetch_all(
        "SELECT [uid], [hostname], [timestamp] FROM {sessions} ORDER BY [timestamp]",
        &Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("uid").and_then(Value::as_i64).unwrap(),
            r.get_str("hostname").unwrap_or_default().to_owned(),
            r.get("timestamp").and_then(Value::as_i64).unwrap(),
        )
    })
    .collect()
}

/// The request lifecycle: lazy start, write on change, write interval,
/// regenerate, destroy, GC.
async fn session_lifecycle(conn: Arc<Connection>) {
    conn.drop_table("sessions").await.unwrap();
    let time = Arc::new(ManualTime::new(T0));
    let m = manager(&conn, &time);
    let req = request();
    let name = m.configuration().name(&req);
    let no_cookie = |_: &str| None;

    // 1. Anonymous request with nothing stored: no row, no cookie, no table.
    let s = m.start(&req, no_cookie).await.unwrap();
    // CSRF seed alone does not keep the session (PHP: metadata bag is ignored).
    let csrf = CsrfTokenGenerator::new(
        Arc::new(PrivateKey::new(Arc::new(State::new(Arc::new(
            MemoryStorage::new(State::COLLECTION),
        ))))),
        "salt",
    );
    let token = csrf.get(s.as_ref(), "form").await.unwrap();
    assert!(csrf.validate(s.as_ref(), &token, "form").await.unwrap());
    assert_eq!(
        m.save(&s, &req, "10.0.0.1").await.unwrap(),
        SessionCookie::Keep
    );
    assert!(!conn.table_exists("sessions").await.unwrap());

    // 2. Something stored: the table is made, a row written, a cookie set.
    let s = m.start(&req, no_cookie).await.unwrap();
    s.set("core.tempstore.private.owner", json!("anon-owner"));
    let cookie = m.save(&s, &req, "10.0.0.1").await.unwrap();
    let SessionCookie::Set { id, options } = &cookie else {
        panic!("{cookie:?}")
    };
    assert_eq!(id.len(), 43);
    assert_eq!(options.name, name);
    let header = cookie.header_value(T0).unwrap();
    assert!(
        header.starts_with(&format!("{name}={id}; expires=")),
        "{header}"
    );
    assert!(
        header.ends_with(
            "; Max-Age=2000000; path=/; domain=.rupal-ref.ddev.site; HttpOnly; SameSite=Lax"
        ),
        "{header}"
    );
    assert_eq!(row(&conn).await, vec![(0, "10.0.0.1".into(), T0)]);
    let sid = conn
        .fetch_field("SELECT [sid] FROM {sessions}", &Args::new())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        sid.as_str()
            .map(str::to_owned)
            .or_else(|| sid.to_php_string()),
        Some(rupal_component::crypt::hash_base64(id.as_bytes()))
    );
    let id = id.clone();
    let cookie_fn = |n: &str| (n == name).then(|| id.clone());

    // 3. Next request within the write interval, no change: no write.
    time.set(T0 + 60);
    let s = m.start(&req, cookie_fn).await.unwrap();
    assert_eq!(
        s.get("core.tempstore.private.owner"),
        Some(json!("anon-owner"))
    );
    assert_eq!(
        m.save(&s, &req, "10.0.0.2").await.unwrap(),
        SessionCookie::Keep
    );
    assert_eq!(row(&conn).await, vec![(0, "10.0.0.1".into(), T0)]);

    // 4. After the write interval: the metadata changes, the row is written.
    time.set(T0 + 200);
    let s = m.start(&req, cookie_fn).await.unwrap();
    m.save(&s, &req, "10.0.0.2").await.unwrap();
    assert_eq!(row(&conn).await, vec![(0, "10.0.0.2".into(), T0 + 200)]);

    // 5. Login: regenerate (old row deleted), uid stored, new cookie.
    let s = m.start(&req, cookie_fn).await.unwrap();
    let seed_before = rupal_keyvalue::CsrfTokenSeed::csrf_token_seed(s.as_ref());
    let account = rupal_session::UserAccount {
        uid: 7,
        name: "u".into(),
        pass: None,
        status: true,
        mail: String::new(),
        timezone: String::new(),
        preferred_langcode: String::new(),
        preferred_admin_langcode: String::new(),
    };
    finalize_login(&m, &s, &account).await;
    assert_ne!(
        rupal_keyvalue::CsrfTokenSeed::csrf_token_seed(s.as_ref()),
        seed_before
    );
    let cookie = m.save(&s, &req, "10.0.0.2").await.unwrap();
    let SessionCookie::Set { id: id2, .. } = &cookie else {
        panic!("{cookie:?}")
    };
    assert_ne!(id2, &id);
    assert_eq!(row(&conn).await, vec![(7, "10.0.0.2".into(), T0 + 200)]);
    assert_eq!(m.handler().read(&id).await, Vec::<u8>::new());

    // 6. An unknown or old ID starts an empty session with a new ID.
    let s = m.start(&req, cookie_fn).await.unwrap();
    assert_eq!(s.id(), None);
    assert_eq!(s.uid(), 0);
    assert!(s.is_obsolete());
    assert!(matches!(
        m.save(&s, &req, "x").await.unwrap(),
        SessionCookie::Delete { .. }
    ));

    // 7. Logout: destroy deletes the row and the cookie.
    let id2 = id2.clone();
    let s = m
        .start(&req, |n: &str| (n == name).then(|| id2.clone()))
        .await
        .unwrap();
    assert_eq!(s.uid(), 7);
    let c = m.destroy(&s, &req).await;
    assert!(c.header_value(T0).unwrap().contains("=; expires="));
    assert!(row(&conn).await.is_empty());

    // 8. GC: sessions older than gc_maxlifetime go.
    for (i, at) in [T0, T0 + 100_000, T0 + 250_000].into_iter().enumerate() {
        time.set(at);
        let s = m.start(&req, no_cookie).await.unwrap();
        s.set("n", json!(i));
        m.save(&s, &req, "x").await.unwrap();
    }
    time.set(T0 + 300_000);
    assert_eq!(m.handler().gc(200_000).await, Some(1));
    assert_eq!(row(&conn).await.len(), 2);
    m.delete_all(0).await;
    assert!(row(&conn).await.is_empty());

    conn.drop_table("sessions").await.unwrap();
}

/// The users tables of the test (prefixed): an active admin with a Drupal 7
/// hash (rehash on login), a blocked user, a user with roles.
async fn make_users(conn: &Connection) {
    for t in ["users_field_data", "user__roles", "flood"] {
        conn.drop_table(t).await.unwrap();
    }
    conn.query(
        "CREATE TABLE {users_field_data} (uid INT NOT NULL, langcode VARCHAR(12) NOT NULL, preferred_langcode VARCHAR(12), preferred_admin_langcode VARCHAR(12), name VARCHAR(60) NOT NULL, pass VARCHAR(255), mail VARCHAR(254), timezone VARCHAR(32), status SMALLINT, created INT, changed INT, access INT, login INT, init VARCHAR(254), default_langcode SMALLINT NOT NULL)",
        &Args::new(),
    )
    .await
    .unwrap();
    conn.query(
        "CREATE TABLE {user__roles} (bundle VARCHAR(128), deleted SMALLINT, entity_id INT, revision_id INT, langcode VARCHAR(32), delta INT, roles_target_id VARCHAR(255))",
        &Args::new(),
    )
    .await
    .unwrap();
    // Drupal 7 hash of "admin" (PHP fixture rupal-password passwords.json).
    let d7 = "$S$Dabcdefghmg3vjnM.kZVoT2WgynG4XensjTkjdPyP8Ps0s0.YwVj";
    let users: [(i64, &str, Option<&str>, i64); 4] = [
        (0, "", None, 0),
        (1, "admin", Some(d7), 1),
        (2, "blocked", Some(d7), 0),
        (3, "Editor", Some(d7), 1),
    ];
    for (uid, name, pass, status) in users {
        conn.query(
            "INSERT INTO {users_field_data} (uid, langcode, preferred_langcode, preferred_admin_langcode, name, pass, mail, timezone, status, default_langcode) VALUES (:uid, 'en', 'en', NULL, :name, :pass, '', 'UTC', :status, 1)",
            &args![":uid" => uid, ":name" => name, ":pass" => pass.map_or(Value::Null, Value::from), ":status" => status],
        )
        .await
        .unwrap();
    }
    conn.query(
        "INSERT INTO {user__roles} (bundle, deleted, entity_id, revision_id, langcode, delta, roles_target_id) VALUES ('user', 0, 3, 3, 'en', 0, 'editor')",
        &Args::new(),
    )
    .await
    .unwrap();
}

async fn auth_flow(conn: Arc<Connection>) {
    make_users(&conn).await;
    let time = Arc::new(ManualTime::new(T0));
    let t: Arc<dyn TimeInterface> = time.clone();
    let password: Arc<dyn PasswordInterface> =
        Arc::new(PhpassHashedPassword::new(PhpPassword::default()));
    let auth = UserAuthentication::new(conn.clone(), password.clone());
    let flood = DatabaseFlood::new(conn.clone(), t.clone());
    let config = FloodConfig {
        user_limit: 2,
        ..FloodConfig::default()
    };
    let login = UserLogin::new(auth.clone(), flood.clone(), config);
    let ip = "192.0.2.1";

    // Wrong password, unknown user, blocked user, empty password.
    assert_eq!(
        login.login("admin", "wrong", ip).await.unwrap(),
        LoginResult::Failed
    );
    assert_eq!(
        login.login("nobody", "admin", ip).await.unwrap(),
        LoginResult::Failed
    );
    assert_eq!(
        login.login("blocked", "admin", ip).await.unwrap(),
        LoginResult::Blocked
    );
    assert_eq!(
        login.login("admin", "  ", ip).await.unwrap(),
        LoginResult::Failed
    );
    // Case-insensitive name; password with surrounding white space is trimmed.
    let r = login.login("EDITOR", " admin\n", ip).await.unwrap();
    let LoginResult::Success(editor) = r else {
        panic!("{r:?}")
    };
    assert_eq!(editor.uid, 3);
    // The Drupal 7 hash was rehashed to argon2id.
    let hash = auth.load(3).await.unwrap().unwrap().pass.unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=65536,t=4,p=1$"),
        "{hash}"
    );
    assert!(!password.needs_rehash(&hash));

    // Per-user flood: limit 2 failed logins in the window.
    assert_eq!(
        login.login("admin", "bad1", ip).await.unwrap(),
        LoginResult::Failed
    );
    assert_eq!(
        login.login("admin", "admin", ip).await.unwrap(),
        LoginResult::FloodUser
    );
    // From another IP the default identifier (uid-IP) is not blocked; success
    // clears that identifier's events.
    let r = login.login("admin", "admin", "192.0.2.2").await.unwrap();
    assert!(
        matches!(r, LoginResult::Success(ref a) if a.uid == 1),
        "{r:?}"
    );
    // After the window, the user can log in again.
    time.set(T0 + 21_601);
    assert!(matches!(
        login.login("admin", "admin", ip).await.unwrap(),
        LoginResult::Success(_)
    ));
    // IP flood: 50 failures from one IP in an hour.
    for _ in 0..50 {
        flood
            .register("user.failed_login_ip", 3600, "198.51.100.9")
            .await
            .unwrap();
    }
    assert_eq!(
        login.login("admin", "admin", "198.51.100.9").await.unwrap(),
        LoginResult::FloodIp
    );

    // Cookie provider: uid in the session -> the active user with roles.
    let m = manager(&conn, &time);
    let s = m.start(&request(), |_: &str| None).await.unwrap();
    finalize_login(&m, &s, &editor).await;
    let user = user_from_session(&conn, &s).await.unwrap().unwrap();
    assert_eq!(user.roles(false), vec!["authenticated", "editor"]);
    assert_eq!(user.account_name(), "Editor");
    s.set("uid", json!(2));
    assert_eq!(user_from_session(&conn, &s).await.unwrap(), None, "blocked");
    s.set("uid", json!(99));
    assert_eq!(user_from_session(&conn, &s).await.unwrap(), None, "deleted");

    for t in ["users_field_data", "user__roles", "flood", "sessions"] {
        conn.drop_table(t).await.unwrap();
    }
}

/// Read only: `admin`/`admin` against the reference site's real hash, the
/// real `user.flood` config, and the real `sessions` columns.
async fn reference_site(url: &str) {
    let site = connect(url, "").await;
    let password: Arc<dyn PasswordInterface> = Arc::new(PhpPassword::default());
    let auth = UserAuthentication::new(site.clone(), password.clone());
    let admin = auth.lookup_account("admin").await.unwrap().unwrap();
    assert_eq!(admin.uid, 1);
    assert!(admin.status);
    let hash = admin.pass.clone().unwrap();
    // No rehash needed: authenticate_account() does not write.
    assert!(!password.needs_rehash(&hash));
    assert!(auth.authenticate_account(&admin, b"admin").await.unwrap());
    assert!(!auth.authenticate_account(&admin, b"Admin").await.unwrap());
    assert!(auth.lookup_account("no such user").await.unwrap().is_none());
    assert_eq!(
        FloodConfig::load(&site).await.unwrap(),
        FloodConfig::default()
    );

    // The sessions table that Rupal makes has the columns of PHP's.
    let test = connect(url, PREFIX).await;
    test.drop_table("sessions").await.unwrap();
    test.create_table("sessions", &SessionHandler::schema_definition())
        .await
        .unwrap();
    // MySQL comments hold `{users}` with the table prefix.
    let strip = |rows: Vec<rupal_database::Row>| {
        rows.iter()
            .map(|r| {
                r.to_assoc()
                    .into_iter()
                    .map(|(k, v)| (k, v.map(|v| v.replace(PREFIX, ""))))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let ours = strip(test.introspect_columns("sessions").await.unwrap());
    test.drop_table("sessions").await.unwrap();
    // PHP makes the table at the first session write: a site where nobody
    // logged in has none.
    if site.table_exists("sessions").await.unwrap() {
        assert_eq!(
            ours,
            strip(site.introspect_columns("sessions").await.unwrap())
        );
        eprintln!("{url}: sessions columns equal to PHP's");
    } else {
        eprintln!("{url}: the site has no sessions table yet; columns not compared");
    }
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

fn sqlite_url(tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("rupal-sess-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.sqlite");
    let _ = std::fs::remove_file(&file);
    format!("sqlite://{}", file.display())
}

#[tokio::test]
async fn sqlite_session_lifecycle() {
    session_lifecycle(connect(&sqlite_url("life"), PREFIX).await).await;
}

#[tokio::test]
async fn sqlite_auth_flow() {
    auth_flow(connect(&sqlite_url("auth"), PREFIX).await).await;
}

#[tokio::test]
async fn mysql_live() {
    let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    session_lifecycle(connect(&url, PREFIX).await).await;
    auth_flow(connect(&url, PREFIX).await).await;
    reference_site(&url).await;
}

#[tokio::test]
async fn pgsql_live() {
    let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") else {
        return;
    };
    session_lifecycle(connect(&url, PREFIX).await).await;
    auth_flow(connect(&url, PREFIX).await).await;
    reference_site(&url).await;
}

#[tokio::test]
async fn mariadb_live() {
    let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") else {
        return;
    };
    session_lifecycle(connect(&url, PREFIX).await).await;
    auth_flow(connect(&url, PREFIX).await).await;
    reference_site(&url).await;
}
