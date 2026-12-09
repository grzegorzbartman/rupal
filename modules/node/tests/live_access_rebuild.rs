//! `node_access_rebuild()` parity with node grants: on a copy of the
//! access parity database (`rupal_access_grants`, with bogus `node_access`
//! rows and the needs-rebuild state), Rust's rebuild with the Rust port of
//! the PHP test module `rupal_access_grants` writes the same rows as PHP
//! `NodeAccessRebuild::rebuild()` on another copy
//! (`crates/rupal-update/tests/fixtures/node_access_grants_php_rows.tsv`).
//!
//! Prepare: `crates/rupal-update/tests/fixtures/node_access.sh prepare grants`,
//! then `RUPAL_UPD_GRANTS_MYSQL=mysql://root:root@127.0.0.1:<port>/upd_grants_rust`.
//! Without the variable the test is skipped. It writes the copy only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_entity::access::{
    NodeAccessRecords, NodeAccessRecordsArgs, NodeGrant, NodeGrants, NodeGrantsArgs,
};
use rupal_hook::HookRegistry;
use rupal_session::AccountInterface;

rupal_hook::module!("rupal_access_grants");

/// `RupalAccessGrantsHooks::nodeGrants()` of the PHP test module.
#[rupal_hook::hook(NodeGrants)]
fn node_grants(args: &mut NodeGrantsArgs<'_>) -> Vec<(String, Vec<i64>)> {
    let mut grants = vec![(
        "rupal_author".to_owned(),
        vec![i64::try_from(args.account.id()).unwrap()],
    )];
    if args.account.has_role("content_editor") {
        grants.push(("rupal_role".to_owned(), vec![1]));
    }
    grants
}

/// `RupalAccessGrantsHooks::nodeAccessRecords()` of the PHP test module.
#[rupal_hook::hook(NodeAccessRecords)]
fn node_access_records(args: &mut NodeAccessRecordsArgs<'_>) -> Vec<NodeGrant> {
    let node = args.node;
    let text = |f: &str, p: &str| {
        node.get_value(f, p)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let grant = |realm: &str, gid: i64, v: bool, u: bool, d: bool| NodeGrant {
        realm: realm.to_owned(),
        gid,
        grant_view: v,
        grant_update: u,
        grant_delete: d,
        langcode: None,
    };
    let mut grants = vec![grant(
        "rupal_author",
        text("uid", "target_id").parse().unwrap_or(0),
        true,
        true,
        true,
    )];
    if text("status", "value") == "1" {
        grants.push(grant("rupal_role", 1, true, true, false));
        if text("title", "value").contains("public") {
            grants.push(grant("all", 0, true, false, false));
        }
    }
    grants
}

async fn rows(conn: &Connection) -> String {
    let mut out = String::new();
    for sql in [
        "SELECT nid, langcode, fallback, gid, realm, grant_view, grant_update, grant_delete FROM {node_access} ORDER BY nid, realm, gid, langcode",
        "SELECT name, value FROM {key_value} WHERE collection = 'state' AND name LIKE 'node.%' ORDER BY name",
    ] {
        for row in conn.fetch_all(sql, &Args::new()).await.unwrap() {
            let cells: Vec<String> = row
                .to_strings()
                .into_iter()
                .map(|(_, v)| v.unwrap_or_else(|| "NULL".into()))
                .collect();
            out.push_str(&cells.join("\t"));
            out.push('\n');
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn node_access_rebuild_with_grants_matches_php() {
    let Some(url) = rupal_test_support::env("RUPAL_UPD_GRANTS_MYSQL") else {
        return;
    };
    let golden = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/rupal-update/tests/fixtures/node_access_grants_php_rows.tsv"
    ))
    .unwrap();
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let registry = HookRegistry::build(&[__RUPAL_MODULE]).unwrap();
    let n = rupal_module_node::updates::node_access_rebuild(&conn, Some(&registry))
        .await
        .unwrap();
    assert_eq!(n, 6, "nodes written");
    assert_eq!(rows(&conn).await, golden);
}
