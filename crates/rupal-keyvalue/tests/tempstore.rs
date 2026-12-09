//! TempStore parity with PHP Drupal 12.0.0-rc1: the operation sequence of
//! `tests/fixtures/tempstore.php` runs on a real database; the results, the
//! final `key_value_expire` rows (decoded values) and the number of
//! `semaphore` rows are compared with PHP on the same driver.
//!
//! SQLite always runs. MySQL, MariaDB and PostgreSQL run when
//! `RUPAL_TEST_MYSQL_URL`, `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL`
//! are set. Tables get the prefix `rupal_test_ts_` and are dropped.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Value};
use rupal_kernel::{ManualTime, TimeInterface};
use rupal_keyvalue::tempstore::{PRIVATE_OWNER_KEY, SHARED_OWNER_KEY};
use rupal_keyvalue::{
    CurrentUser, DatabaseExpirableFactory, DatabaseLockBackend, TempStoreFactory, TempStoreLock,
    TempStoreSession,
};
use serde_json::{Value as J, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const T0: i64 = 1_767_225_600;
const PREFIX: &str = "rupal_test_ts_";

#[derive(Debug, Default)]
struct Session(Mutex<HashMap<String, String>>);

impl Session {
    fn remove(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

impl TempStoreSession for Session {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: String) {
        self.0.lock().unwrap().insert(key.to_owned(), value);
    }
}

fn meta(m: Option<TempStoreLock>) -> J {
    m.map_or(J::Null, |m| json!([m.owner_id, m.updated]))
}

const fn user(uid: u64) -> CurrentUser {
    CurrentUser { uid }
}

async fn run_sequence(conn: Arc<Connection>) -> (Vec<J>, Vec<J>, i64) {
    let time = Arc::new(ManualTime::new(T0));
    let t: Arc<dyn TimeInterface> = time.clone();
    let kv = Arc::new(DatabaseExpirableFactory::new(conn.clone(), t.clone()));
    let lock = Arc::new(DatabaseLockBackend::new(conn.clone(), t.clone()));
    let factory = TempStoreFactory::new(kv.clone(), lock.clone(), t.clone(), None);
    let session = Arc::new(Session::default());
    let mut res = Vec::new();
    let mut r = |op: &str, v: J| res.push(json!([op, v]));

    // --- private -----------------------------------------------------------
    let p1 = factory.private("rupal_p", user(1), session.clone());
    p1.set("a", json!({"x": 1})).await.unwrap();
    r("p1.get(a)", p1.get("a").await.unwrap().into());
    r(
        "p1.getMetadata(a)",
        meta(p1.get_metadata("a").await.unwrap()),
    );
    let p2 = factory.private("rupal_p", user(2), session.clone());
    r("p2.get(a)", p2.get("a").await.unwrap().into());
    r("p2.delete(a)", json!(p2.delete("a").await.unwrap()));
    time.set(T0 + 5);
    p2.set("a", json!("two")).await.unwrap();
    r("p2.get(a) own", p2.get("a").await.unwrap().into());
    r("p1.delete(a)", json!(p1.delete("a").await.unwrap()));
    r("p1.get(a) deleted", p1.get("a").await.unwrap().into());
    r(
        "p1.getMetadata(a) deleted",
        meta(p1.get_metadata("a").await.unwrap()),
    );
    p1.set("keep", json!([true, null, 1.5, "ü"])).await.unwrap();
    let anon = factory.private("rupal_p", user(0), session.clone());
    session.set(PRIVATE_OWNER_KEY, "anon-owner-1".into());
    anon.set("k", json!(5)).await.unwrap();
    r("anon.get(k)", anon.get("k").await.unwrap().into());
    r(
        "anon.getMetadata(k)",
        meta(anon.get_metadata("k").await.unwrap()),
    );
    session.remove(PRIVATE_OWNER_KEY);
    r(
        "anon (no owner).get(k)",
        anon.get("k").await.unwrap().into(),
    );
    r(
        "anon (no owner).delete(k)",
        json!(anon.delete("k").await.unwrap()),
    );

    // --- shared ------------------------------------------------------------
    time.set(T0);
    let s1 = factory.shared("rupal_s", None, user(1), session.clone());
    r(
        "s1.setIfNotExists(a, v1)",
        json!(s1.set_if_not_exists("a", json!("v1")).await.unwrap()),
    );
    r(
        "s1.setIfNotExists(a, v2)",
        json!(s1.set_if_not_exists("a", json!("v2")).await.unwrap()),
    );
    let s2 = factory.shared("rupal_s", None, user(2), session.clone());
    r("s2.get(a)", s2.get("a").await.unwrap().into());
    r(
        "s2.getIfOwner(a)",
        s2.get_if_owner("a").await.unwrap().into(),
    );
    r(
        "s2.setIfOwner(a, v3)",
        json!(s2.set_if_owner("a", json!("v3")).await.unwrap()),
    );
    r(
        "s2.deleteIfOwner(a)",
        json!(s2.delete_if_owner("a").await.unwrap()),
    );
    time.set(T0 + 10);
    r(
        "s1.setIfOwner(a, v4)",
        json!(s1.set_if_owner("a", json!("v4")).await.unwrap()),
    );
    r(
        "s1.getMetadata(a)",
        meta(s1.get_metadata("a").await.unwrap()),
    );
    let s1str = factory.shared("rupal_s", Some(json!("1")), user(1), session.clone());
    r(
        "s(owner \"1\").getIfOwner(a)",
        s1str.get_if_owner("a").await.unwrap().into(),
    );
    s1.set("b", json!([1, 2])).await.unwrap();
    r("s1.get(b)", s1.get("b").await.unwrap().into());
    s1.delete("b").await.unwrap();
    r("s1.get(b) deleted", s1.get("b").await.unwrap().into());
    r(
        "s1.deleteIfOwner(zz)",
        json!(s1.delete_if_owner("zz").await.unwrap()),
    );
    r(
        "s1.setIfOwner(new)",
        json!(s1.set_if_owner("new", json!({"n": 1})).await.unwrap()),
    );
    let anon_s = factory.shared("rupal_s", Some(json!("anon-s")), user(0), session.clone());
    r(
        "anon.setIfNotExists(c)",
        json!(anon_s.set_if_not_exists("c", json!(true)).await.unwrap()),
    );
    r("session shared owner", session.get(SHARED_OWNER_KEY).into());
    anon_s.set("d", json!("dd")).await.unwrap();
    r(
        "anon.getIfOwner(d)",
        anon_s.get_if_owner("d").await.unwrap().into(),
    );

    // --- expire ------------------------------------------------------------
    time.set(T0);
    let short = TempStoreFactory::new(kv, lock, t, Some(100));
    let x = short.shared("rupal_x", None, user(1), session.clone());
    x.set("e", json!(1)).await.unwrap();
    time.set(T0 + 50);
    r("x.get(e) before expire", x.get("e").await.unwrap().into());
    time.set(T0 + 200);
    r("x.get(e) after expire", x.get("e").await.unwrap().into());
    r(
        "x.setIfNotExists(e) after expire",
        json!(x.set_if_not_exists("e", json!(2)).await.unwrap()),
    );

    // --- final rows --------------------------------------------------------
    let args = rupal_database::Args::new();
    let rows = conn
        .fetch_all(
            "SELECT [collection], [name], [value], [expire] FROM {key_value_expire} ORDER BY [collection], [name]",
            &args,
        )
        .await
        .unwrap()
        .iter()
        .map(|row| {
            let text = |c: &str| row.get(c).and_then(Value::to_php_string).unwrap();
            let value: J = match row.get("value") {
                Some(Value::Bytes(b)) => serde_json::from_slice(b).unwrap(),
                Some(Value::Str(s)) => serde_json::from_str(s).unwrap(),
                other => panic!("{other:?}"),
            };
            json!([
                text("collection"),
                text("name"),
                value,
                row.get("expire").and_then(Value::as_i64).unwrap()
            ])
        })
        .collect();
    let semaphore = conn
        .fetch_all("SELECT COUNT(*) AS n FROM {semaphore}", &args)
        .await
        .unwrap()[0]
        .get("n")
        .and_then(Value::as_i64)
        .unwrap();
    (res, rows, semaphore)
}

async fn run_driver(url: &str, dir: &str) {
    let conn = Arc::new(
        Connection::connect(
            url,
            ConnectionOptions {
                prefix: PREFIX.into(),
                ..ConnectionOptions::default()
            },
        )
        .await
        .unwrap(),
    );
    for t in ["key_value_expire", "semaphore"] {
        conn.drop_table(t).await.unwrap();
    }
    let (results, rows, semaphore) = run_sequence(conn.clone()).await;
    for t in ["key_value_expire", "semaphore"] {
        conn.drop_table(t).await.unwrap();
    }
    let path = format!(
        "{}/tests/fixtures/{dir}/tempstore.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let fx: J = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let php = fx["results"].as_array().unwrap();
    assert_eq!(results.len(), php.len(), "{dir}: result count");
    for (ours, theirs) in results.iter().zip(php) {
        assert_eq!(ours, theirs, "{dir}: {}", theirs[0]);
    }
    assert_eq!(&J::Array(rows), &fx["rows"], "{dir}: key_value_expire rows");
    assert_eq!(
        json!(semaphore),
        fx["semaphore_rows"],
        "{dir}: semaphore rows"
    );
    println!(
        "{dir}: {}/{} results and the final rows equal to PHP",
        php.len(),
        php.len()
    );
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test]
async fn tempstore_parity_sqlite() {
    let dir = std::env::temp_dir().join(format!("rupal-ts-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    run_driver(
        &format!("sqlite://{}", dir.join("t.sqlite").display()),
        "sqlite",
    )
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn tempstore_parity_mysql() {
    if let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") {
        run_driver(&url, "mysql").await;
    }
}

#[tokio::test]
async fn tempstore_parity_mariadb() {
    if let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") {
        run_driver(&url, "mariadb").await;
    }
}

#[tokio::test]
async fn tempstore_parity_pgsql() {
    if let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") {
        run_driver(&url, "pgsql").await;
    }
}

#[tokio::test]
async fn csrf_tokens_equal_php() {
    use rupal_keyvalue::{CsrfTokenGenerator, CsrfTokenSeed, MemoryStorage, PrivateKey, State};
    struct Seed(String);
    impl CsrfTokenSeed for Seed {
        fn csrf_token_seed(&self) -> Option<String> {
            Some(self.0.clone())
        }
        fn set_csrf_token_seed(&self, _: String) {}
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/csrf.json");
    let fx: J = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let csrf_fx = &fx["csrf"];
    let state = Arc::new(State::new(Arc::new(MemoryStorage::new(State::COLLECTION))));
    let key = Arc::new(PrivateKey::new(state));
    key.set(csrf_fx["private_key"].as_str().unwrap())
        .await
        .unwrap();
    let csrf = CsrfTokenGenerator::new(key, csrf_fx["hash_salt"].as_str().unwrap());
    let seed = Seed(csrf_fx["seed"].as_str().unwrap().to_owned());
    let mut n = 0;
    for row in csrf_fx["tokens"].as_array().unwrap() {
        let value = row["value"].as_str().unwrap();
        let token = csrf.get(&seed, value).await.unwrap();
        assert_eq!(token, row["token"].as_str().unwrap(), "{value}");
        assert_eq!(
            csrf.validate(&seed, &token, value).await.unwrap(),
            row["valid"].as_bool().unwrap()
        );
        assert_eq!(
            csrf.validate(&seed, &token, &format!("{value}x"))
                .await
                .unwrap(),
            row["valid_other"].as_bool().unwrap()
        );
        n += 1;
    }
    assert_eq!(n, 7);
    assert_eq!(
        PrivateKey::create().len() as u64,
        fx["private_key_length"].as_u64().unwrap()
    );
}

/// Reads the private key that PHP stored (a PHP `serialize()`d string in
/// `key_value`) of each live reference site. Read only: the test fails
/// before `PrivateKey::get()` when the site has no key (it would write one).
#[tokio::test]
async fn php_private_key_is_readable() {
    use rupal_keyvalue::private_key::PRIVATE_KEY_STATE;
    use rupal_keyvalue::{DatabaseStorage, PrivateKey, State};
    for var in [
        "RUPAL_TEST_MYSQL_URL",
        "RUPAL_TEST_MARIADB_URL",
        "RUPAL_TEST_PGSQL_URL",
    ] {
        let Some(url) = env_url(var) else {
            continue;
        };
        let conn = Arc::new(
            Connection::connect(&url, ConnectionOptions::default())
                .await
                .unwrap(),
        );
        let state = Arc::new(State::new(Arc::new(DatabaseStorage::new(
            conn,
            State::COLLECTION,
        ))));
        let Some(J::String(stored)) = state.get(PRIVATE_KEY_STATE).await.unwrap() else {
            panic!("{var}: the PHP site has no system.private_key");
        };
        assert_eq!(stored.len(), 74, "{var}");
        assert_eq!(PrivateKey::new(state).get().await.unwrap(), stored, "{var}");
    }
}
