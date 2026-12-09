//! Golden test of workspaces' `ViewsOperations::viewsQueryAlter()`:
//! the `content` and `promoted_content`
//! views (page_1, admin) and the in-memory `rupal_fields` view (the
//! dedicated tables of `body` and `field_tags`) in Live and in the `stage`
//! workspace. Rust's SQL,
//! arguments and count SQL must equal PHP's (`fixtures/workspaces_matrix.json`,
//! made by `parity/journeys/workspaces/views_matrix.php` on the scratch site
//! of `parity/journeys/workspaces/views_parity.sh`).
//!
//! With `RUPAL_WSV_MYSQL_URL` (the scratch database `wsv_scratch`) the cases
//! also run on the database inside the workspace scope: the row IDs, the
//! total, and the title and revision ID of each loaded entity must equal
//! PHP's. Read-only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_entity::base_field::FieldStorage;
use rupal_entity::table_mapping::TableMapping;
use rupal_module_views::data::{FieldStorage as ViewsFieldStorage, ViewsData};
use rupal_module_views::handlers::FilterEnv;
use rupal_module_views::workspaces::{WorkspaceEntityType, WorkspaceViewsAlter};
use rupal_module_views::{ViewConfig, ViewContext, ViewExecutable};
use serde_json::Value as J;

fn cases() -> Vec<J> {
    let fixture: J = serde_json::from_str(include_str!("fixtures/workspaces_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

fn view(id: &str) -> ViewConfig {
    let yaml = match id {
        "content" => include_str!("fixtures/views.view.content.yml"),
        "promoted_content" => include_str!("fixtures/views.view.promoted_content.yml"),
        "rupal_fields" => include_str!("fixtures/views.view.rupal_fields.yml"),
        other => panic!("no fixture for {other}"),
    };
    ViewConfig::from_yaml(yaml).unwrap()
}

fn executable(case: &J, data: &ViewsData) -> ViewExecutable {
    let query: Vec<(String, String)> = case["query"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    let ctx = ViewContext {
        query,
        env: FilterEnv {
            multilingual: false,
            bundles: vec![("article".into(), "Article".into())],
            node_grants: false,
            substitutions: ViewContext::substitutions(1, &|_| true),
            ..FilterEnv::default()
        },
        items_per_page: None,
        args: Vec::new(),
    };
    ViewExecutable::new(
        view(case["view"].as_str().unwrap()),
        case["display"].as_str().unwrap(),
        data,
        ctx,
    )
    .unwrap()
}

/// The views data of the scratch site: the registrations and the two
/// configurable node fields of `views_setup.php`.
fn views_data() -> ViewsData {
    let mut data = ViewsData::collect();
    let storage = |name: &str, t: &str, target: Option<&str>| ViewsFieldStorage {
        entity_type: "node".into(),
        field_name: name.into(),
        field_type: t.into(),
        target_type: target.map(str::to_owned),
        language_join: true,
    };
    data.add_field_storages(&[
        storage("body", "string_long", None),
        storage("field_tags", "entity_reference", Some("user")),
    ]);
    data
}

/// The `node` facts of the scratch site: the base fields' table mapping
/// and the dedicated tables of `body` and `field_tags`.
fn node_facts() -> WorkspaceEntityType {
    let et = rupal_entity::entity_type::entity_type("node").unwrap();
    let storages: Vec<FieldStorage> = et
        .base_field_definitions()
        .iter()
        .map(|f| FieldStorage::from_base_field("node", f))
        .collect();
    let mapping = TableMapping::create(et, storages, "");
    let mut facts = WorkspaceEntityType::from_mapping(et, &mapping);
    assert!(facts.dedicated_tables.is_empty());
    for field in ["body", "field_tags"] {
        facts
            .dedicated_tables
            .push((format!("node__{field}"), format!("node_revision__{field}")));
    }
    facts
}

fn args_json(args: &rupal_database::Args) -> J {
    let mut m = serde_json::Map::new();
    for (k, v) in args.iter() {
        let j = match v {
            rupal_database::Value::Int(i) => J::from(*i),
            rupal_database::Value::Str(s) => J::from(s.clone()),
            other => J::from(format!("{other:?}")),
        };
        m.insert(k.clone(), j);
    }
    J::Object(m)
}

#[test]
fn node_facts_are_phps() {
    let t = node_facts();
    assert_eq!(t.base_entity_table, "node_field_data");
    assert_eq!(t.base_revision_table, "node_field_revision");
    assert_eq!(t.revision_key, "vid");
    assert_eq!(t.association_id_field, "target_entity_id");
    // Not revisionable: nid, vid, type, uuid, default_langcode? (the
    // entity keys); revisionable: the rest of node_field_data.
    for c in [
        "title", "status", "promote", "sticky", "created", "changed", "uid",
    ] {
        assert!(t.revisionable_columns.iter().any(|x| x == c), "{c}");
    }
    for c in ["nid", "vid", "type"] {
        assert!(!t.revisionable_columns.iter().any(|x| x == c), "{c}");
    }
    assert_eq!(t.dedicated_tables.len(), 2);
}

#[test]
fn sql_equals_php() {
    let data = views_data();
    let all = cases();
    let mut byte_equal = 0;
    for case in &all {
        let name = case["name"].as_str().unwrap();
        let mut v = executable(case, &data);
        if let Some(ws) = case["workspace"].as_str() {
            v.workspace_alter = Some(WorkspaceViewsAlter {
                workspace: ws.to_owned(),
                multilingual: false,
                entity_types: vec![node_facts()],
            });
        }
        v.build(&data).unwrap();
        let (sql, args) = v
            .final_select(Driver::MySql, None)
            .unwrap()
            .to_sql()
            .unwrap();
        assert_eq!(sql, case["sql"].as_str().unwrap(), "{name}: SQL");
        assert_eq!(args_json(&args), case["args"], "{name}: arguments");
        let (count_sql, count_args) = v.count_select(Driver::MySql).unwrap().to_sql().unwrap();
        assert_eq!(
            count_sql,
            case["count_sql"].as_str().unwrap(),
            "{name}: count SQL"
        );
        assert_eq!(
            args_json(&count_args),
            case["count_args"],
            "{name}: count arguments"
        );
        byte_equal += 1;
    }
    assert_eq!(byte_equal, all.len());
    assert_eq!(all.len(), 12);
    eprintln!(
        "{byte_equal}/{} cases byte-equal (SQL, arguments, count SQL)",
        all.len()
    );
}

/// `RUPAL_WSV_MYSQL_URL`: the scratch database of
/// `parity/journeys/workspaces/views_parity.sh` (read-only).
#[tokio::test]
async fn rows_equal_php_on_the_scratch_site() {
    let Some(url) = rupal_test_support::env("RUPAL_WSV_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let data = views_data();
    let all = cases();
    let mut equal = 0;
    for case in &all {
        let name = case["name"].as_str().unwrap().to_owned();
        let workspace =
            case["workspace"]
                .as_str()
                .map(|id| rupal_entity::workspaces::ActiveWorkspace {
                    id: id.to_owned(),
                    label: "Stage".into(),
                    owner: 1,
                    parent: None,
                });
        let rows = rupal_entity::workspaces::scope(workspace, async {
            let cache = rupal_entity::memory_cache::EntityMemoryCache::new();
            cache
                .scope(async {
                    let mut v = executable(case, &data);
                    let result = v.execute(&conn, &data, None).await.unwrap();
                    // The table mapping read from the database gives PHP's SQL.
                    let (sql, _) = v.last_query.clone().unwrap();
                    assert_eq!(sql, case["sql"].as_str().unwrap(), "{name}: SQL");
                    let et = rupal_entity::entity_type::entity_type("node").unwrap();
                    let storage = rupal_entity::sql::SqlContentEntityStorage::new(&conn, et)
                        .await
                        .unwrap();
                    let mut rows = Vec::new();
                    for r in &result.rows {
                        let values = storage.load(r.id).await.unwrap().unwrap();
                        let get = |field: &str, property: &str| {
                            values
                                .iter()
                                .find(|(f, _)| f == field)
                                .and_then(|(_, items)| items.first())
                                .and_then(|i| i.iter().find(|(p, _)| p == property))
                                .and_then(|(_, v)| v.to_php_string())
                                .unwrap()
                        };
                        rows.push(J::from(vec![
                            J::from(r.id),
                            J::from(get("title", "value")),
                            J::from(get("vid", "value").parse::<i64>().unwrap()),
                        ]));
                    }
                    (rows, result.total_rows)
                })
                .await
        })
        .await;
        assert_eq!(J::from(rows.0), case["rows"], "{name}: rows");
        // A full pager's total is the count query's fetchField() (a string);
        // the `some` pager of `rupal_fields` counts the result (no count
        // query).
        if let Some(total) = case["total_rows"].as_str() {
            assert_eq!(rows.1, Some(total.parse().unwrap()), "{name}: total rows");
        }
        equal += 1;
    }
    eprintln!("{equal}/{} cases: rows equal", all.len());
}
