//! `AccessPolicyProcessor::calculate()` inside a `PermissionsMemo` scope
//! (one per request in `rupal-http`): the roles are read once per request,
//! and a config write (a saved role) makes the next calculation read them
//! again. SQLite; no Drupal file.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_access::{AccessPolicyProcessor, PermissionsMemo};
use rupal_config::DatabaseStorage;
use rupal_database::{Connection, ConnectionOptions, DatabaseScope};
use rupal_php_compat::{PhpArray, Value};
use rupal_session::UserSession;

fn role(id: &str, permissions: &[&str]) -> Value {
    let mut a = PhpArray::new();
    a.insert("id", Value::str(id));
    a.insert("label", Value::str(id));
    a.insert("is_admin", Value::Bool(false));
    let mut p = PhpArray::new();
    for name in permissions {
        p.push(Value::str(name));
    }
    a.insert("permissions", Value::Array(p));
    Value::Array(a)
}

/// The role reads among the statements of a scope.
fn role_reads(scope: &DatabaseScope) -> usize {
    scope
        .statements()
        .iter()
        .filter(|s| s.starts_with("SELECT") && s.contains("user.role."))
        .count()
}

#[tokio::test]
async fn roles_are_read_once_per_request() {
    let dir = std::env::temp_dir().join(format!("rupal-permissions-memo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.join("db.sqlite").display());
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    DatabaseStorage::new(&conn).ensure_table().await.unwrap();
    DatabaseStorage::cached(&conn)
        .write(
            "",
            "user.role.anonymous",
            &role("anonymous", &["access content"]),
        )
        .await
        .unwrap();
    let account = UserSession::anonymous();
    let p = AccessPolicyProcessor::default();

    let scope = DatabaseScope::with_statement_log();
    let c = Arc::clone(&conn);
    let (first, second, third) = Arc::clone(&scope)
        .run(PermissionsMemo::scope(async {
            let first = p.calculate(&c, &account).await.unwrap();
            let second = p.calculate(&c, &account).await.unwrap();
            // A saved role: the next calculation reads the roles again.
            DatabaseStorage::cached(&c)
                .write("", "user.role.anonymous", &role("anonymous", &[]))
                .await
                .unwrap();
            let third = p.calculate(&c, &account).await.unwrap();
            (first, second, third)
        }))
        .await;
    assert!(first.has_permission("access content"));
    assert_eq!(first, second);
    assert!(!third.has_permission("access content"), "{third:?}");
    assert_eq!(role_reads(&scope), 2, "{:#?}", scope.statements());

    // Outside a memo scope every call reads the roles (CLI, tests).
    let scope = DatabaseScope::with_statement_log();
    let c = Arc::clone(&conn);
    Arc::clone(&scope)
        .run(async {
            p.calculate(&c, &account).await.unwrap();
            p.calculate(&c, &account).await.unwrap();
        })
        .await;
    assert_eq!(role_reads(&scope), 2, "{:#?}", scope.statements());
    let _ = std::fs::remove_dir_all(&dir);
}
