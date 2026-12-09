//! Loads PHP-created entities from the reference database with
//! `SqlContentEntityStorage` (rupal-database) and compares every stored
//! value with PHP `toArray()` (`tests/fixtures/entities.json`, made by
//! `tests/fixtures/entities.sh`). Read-only.
//!
//! Skips without `RUPAL_REF_MYSQL_URL` (the reference site of spike S3:
//! `mysql://db:db@127.0.0.1:<port>/db`, port from `ddev describe -j`).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::entity_type::entity_type;
use rupal_entity::sql::SqlContentEntityStorage;
use serde_json::{Value as J, json};

#[tokio::test]
async fn loaded_entities_equal_php_to_array() {
    let Some(url) = rupal_test_support::env("RUPAL_REF_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let fixture: J = serde_json::from_str(include_str!("fixtures/entities.json")).unwrap();
    let mut checked = 0;
    for case in fixture.as_array().unwrap() {
        let t = entity_type(case["entity_type"].as_str().unwrap()).unwrap();
        let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
        let values = storage
            .load(case["id"].as_i64().unwrap())
            .await
            .unwrap()
            .unwrap();
        let rust: serde_json::Map<String, J> = values
            .iter()
            .map(|(name, items)| {
                let items: Vec<J> = items
                    .iter()
                    .map(|item| {
                        J::Object(
                            item.iter()
                                .map(|(p, v)| (p.clone(), json!(v.to_php_string())))
                                .collect(),
                        )
                    })
                    .collect();
                (name.clone(), J::Array(items))
            })
            .collect();
        let rust = J::Object(rust);
        assert_eq!(
            serde_json::to_string_pretty(&rust).unwrap(),
            serde_json::to_string_pretty(&case["values"]).unwrap(),
            "{} {}",
            case["entity_type"],
            case["id"]
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}
