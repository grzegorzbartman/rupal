//! Security review S-07: the config reads by name prefix escape the prefix
//! for `LIKE` (`escape_like()` + the driver's `ESCAPE` clause), so `_` in an
//! entity type or bundle name matches only `_`. PHP gets the same result
//! from exact matches (`loadByProperties()` of field configs).
//!
//! Needs no Drupal file (SQLite in memory).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, args};

#[tokio::test]
async fn underscore_of_a_bundle_is_no_wildcard() {
    let conn = Connection::connect("sqlite::memory:", ConnectionOptions::default())
        .await
        .unwrap();
    conn.query(
        "CREATE TABLE {config} (collection VARCHAR(255) NOT NULL DEFAULT '', name VARCHAR(255) NOT NULL, data BLOB, PRIMARY KEY (collection, name))",
        &args![],
    )
    .await
    .unwrap();
    for name in [
        "field.field.node.a_b.field_one",
        "field.field.node.axb.field_two",
        "field.field.node.a_b_c.field_three",
        "field.field.node.a%b.field_four",
        "field.storage.a_b.field_one",
        "field.storage.axb.field_two",
    ] {
        let field = name.rsplit('.').next().unwrap();
        let data = format!("a:1:{{s:10:\"field_name\";s:{}:\"{field}\";}}", field.len());
        conn.query(
            "INSERT INTO {config} (collection, name, data) VALUES ('', :name, :data)",
            &args![":name" => name, ":data" => data],
        )
        .await
        .unwrap();
    }
    // Before the fix the storages of `a_b` had `axb`'s field too.
    let storages = rupal_entity::sql::configurable_field_storages(&conn, "a_b")
        .await
        .unwrap();
    let names: Vec<&str> = storages.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["field_one"]);
    let names = rupal_entity::sql::bundle_field_names(&conn, "node", "a_b")
        .await
        .unwrap();
    assert_eq!(names, ["field_one"]);
    let names = rupal_entity::sql::bundle_field_names(&conn, "node", "a%b")
        .await
        .unwrap();
    assert_eq!(names, ["field_four"]);
}
