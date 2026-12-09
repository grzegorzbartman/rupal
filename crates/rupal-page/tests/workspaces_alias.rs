//! `WorkspacesAliasRepository`: the
//! lookups by system path and by alias of the scratch site of
//! `parity/journeys/workspaces/query_parity.sh` in Live and in the `stage`
//! workspace equal PHP's `lookupBySystemPath()`/`lookupByAlias()`
//! (`crates/rupal-entity/tests/fixtures/workspaces_query/golden.json`).
//!
//! Database: `RUPAL_WSQ_MYSQL_URL`
//! (`mysql://root:root@127.0.0.1:<db port>/wsq_scratch`). Read-only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions};
use rupal_page::path_alias::AliasMap;
use serde_json::Value as J;

#[tokio::test]
async fn lookups_equal_php_on_the_scratch_site() {
    let Some(url) = rupal_test_support::env("RUPAL_WSQ_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let golden: J = serde_json::from_str(include_str!(
        "../../rupal-entity/tests/fixtures/workspaces_query/golden.json"
    ))
    .unwrap();
    let mut equal = 0;
    for (ws_name, ws) in [("live", None), ("stage", Some("stage"))] {
        let workspace = ws.map(|id: &str| rupal_entity::workspaces::ActiveWorkspace {
            id: id.to_owned(),
            label: "Stage".into(),
            owner: 1,
            parent: None,
        });
        let map = rupal_entity::workspaces::scope(workspace, AliasMap::load(&conn))
            .await
            .unwrap();
        for (path, alias) in golden[ws_name]["alias"]["by_path"].as_object().unwrap() {
            // getAliasByPath(): the path itself when there is no alias.
            let expected = alias.as_str().unwrap_or(path);
            assert_eq!(map.alias_by_path(path, "en"), expected, "{ws_name} {path}");
            equal += 1;
        }
        for (alias, path) in golden[ws_name]["alias"]["by_alias"].as_object().unwrap() {
            let expected = path.as_str().unwrap_or(alias);
            assert_eq!(
                map.path_by_alias(alias, "en"),
                expected,
                "{ws_name} {alias}"
            );
            equal += 1;
        }
    }
    eprintln!("{equal}/16 alias lookups equal PHP's");
}
