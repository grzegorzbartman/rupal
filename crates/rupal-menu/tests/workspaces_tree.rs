//! `WorkspacesMenuTreeStorage::loadLinks()`: the `main` menu tree of the scratch site of
//! `parity/journeys/workspaces/query_parity.sh`, all links and enabled links
//! only, in Live and in the `stage` workspace: plugin ID, title, enabled,
//! route and parameters of each element equal PHP's
//! (`crates/rupal-entity/tests/fixtures/workspaces_query/golden.json`).
//!
//! Database: `RUPAL_WSQ_MYSQL_URL`
//! (`mysql://root:root@127.0.0.1:<db port>/wsq_scratch`). Read-only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_menu::{MenuTreeParameters, MenuTreeStorage};
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Value as J, json};

/// The path validator of the scratch site's link URIs: `/node/N` is
/// `entity.node.canonical`.
fn match_path(path: &str) -> Option<(String, PhpArray)> {
    let nid = path.strip_prefix("/node/")?;
    let mut params = PhpArray::new();
    params.insert("node", Value::str(nid));
    Some(("entity.node.canonical".to_owned(), params))
}

fn element_json(link: &rupal_menu::MenuLinkDefinition) -> J {
    let mut params = serde_json::Map::new();
    for (k, v) in link.route_parameters.iter() {
        let key = match k {
            rupal_php_compat::ArrayKey::Int(i) => i.to_string(),
            rupal_php_compat::ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
        };
        params.insert(
            key,
            J::from(match v {
                Value::Int(i) => i.to_string(),
                other => other.as_str().unwrap_or_default().to_owned(),
            }),
        );
    }
    json!({
        "id": link.id,
        "title": link.title.text(),
        "enabled": link.enabled,
        "route_name": link.route_name,
        "route_parameters": J::Object(params),
    })
}

fn php_json(element: &J) -> J {
    let mut e = element.clone();
    // getRouteParameters(): strings or integers; compared as strings.
    let params: serde_json::Map<String, J> = e["route_parameters"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                J::from(v.as_str().map_or_else(|| v.to_string(), str::to_owned)),
            )
        })
        .collect();
    e["route_parameters"] = J::Object(params);
    e
}

#[tokio::test]
async fn main_menu_equals_php_on_the_scratch_site() {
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
    let rows = rupal_menu::links::load_rows(&conn).await.unwrap();
    let tracked: Vec<i64> = conn
        .fetch_all(
            "SELECT target_entity_revision_id FROM {workspace_association} WHERE workspace = 'stage' AND target_entity_type_id = 'menu_link_content' ORDER BY target_entity_revision_id",
            &Args::new(),
        )
        .await
        .unwrap()
        .iter()
        .map(|r| r.get_i64("target_entity_revision_id").unwrap())
        .collect();
    assert_eq!(tracked.len(), 2);
    let mut equal = 0;
    for ws in ["live", "stage"] {
        let mut storage = MenuTreeStorage::new(rows.clone());
        if ws == "stage" {
            let definitions =
                rupal_menu::content::revision_definitions(&conn, &tracked, &match_path)
                    .await
                    .unwrap();
            storage = storage.with_workspace_definitions(definitions);
        }
        for (key, only_enabled) in [("all", false), ("enabled", true)] {
            let mut parameters = MenuTreeParameters::default();
            if only_enabled {
                parameters = parameters.only_enabled_links();
            }
            let tree = storage.load_tree("main", &parameters);
            let rust: Vec<J> = tree.iter().map(|(_, e)| element_json(&e.link)).collect();
            let php: Vec<J> = golden[ws]["menu"][key]
                .as_array()
                .unwrap()
                .iter()
                .map(php_json)
                .collect();
            assert_eq!(rust, php, "{ws} {key}");
            equal += 1;
        }
    }
    eprintln!("{equal}/4 main menu trees equal PHP's");
}
