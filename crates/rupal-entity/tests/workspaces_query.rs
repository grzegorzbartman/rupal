//! workspaces' entity query alteration (`Drupal\workspaces\EntityQuery\
//! {Query, QueryTrait, Tables}`): for each
//! case of `tests/fixtures/workspaces_query/cases.json`, in Live and in the
//! `stage` workspace, the SQL text and its arguments equal PHP's
//! (`golden.json`, made by `parity/journeys/workspaces/query_matrix.php` on
//! the scratch site of `parity/journeys/workspaces/query_parity.sh`).
//!
//! The SQL test needs no database: the storages are built from the field
//! storages of the scratch site (an in-memory SQLite connection only holds
//! the driver). With `RUPAL_WSQ_MYSQL_URL` (the scratch database
//! `wsq_scratch`) the cases also run on the database inside the workspace
//! scope: the SQL with the table mappings read from the database and the
//! result IDs (in order) or counts equal PHP's. Read-only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_entity::base_field::FieldStorage;
use rupal_entity::entity_type::entity_type;
use rupal_entity::query::{ConditionGroup, EntityQuery, QueryResult, RelatedStorages, query_value};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Value as J, json};

fn php_value(j: &J) -> Value {
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Int(n.as_i64().unwrap()),
        J::String(s) => Value::str(s),
        other => panic!("value {other}"),
    }
}

fn apply(group: &mut ConditionGroup, conditions: &[J]) {
    for c in conditions {
        if let Some(sub) = c.get("or").or_else(|| c.get("and")) {
            let mut g = if c.get("or").is_some() {
                ConditionGroup::or()
            } else {
                ConditionGroup::and()
            };
            apply(&mut g, sub.as_array().unwrap());
            group.group(g);
        } else if let Some(f) = c.get("exists") {
            group.exists(f.as_str().unwrap());
        } else if let Some(f) = c.get("notExists") {
            group.not_exists(f.as_str().unwrap());
        } else {
            let a = c.as_array().unwrap();
            group.condition(
                a[0].as_str().unwrap(),
                query_value(&php_value(&a[1])),
                a.get(2).and_then(J::as_str).unwrap_or(""),
            );
        }
    }
}

fn query(case: &J) -> EntityQuery {
    let mut q = EntityQuery::new();
    q.access_check(false);
    let mut group = ConditionGroup::and();
    apply(&mut group, case["conditions"].as_array().unwrap());
    q.group(group);
    for s in case["sort"].as_array().unwrap() {
        q.sort(s[0].as_str().unwrap(), s[1].as_str().unwrap());
    }
    if let Some(r) = case["range"].as_array() {
        q.range(r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
    }
    if case["count"].as_bool().unwrap_or(false) {
        q.count();
    }
    q
}

fn cases() -> Vec<J> {
    let cases: J =
        serde_json::from_str(include_str!("fixtures/workspaces_query/cases.json")).unwrap();
    cases["cases"].as_array().unwrap().clone()
}

fn golden() -> J {
    serde_json::from_str(include_str!("fixtures/workspaces_query/golden.json")).unwrap()
}

fn args_json(args: &rupal_database::Args) -> J {
    let mut m = serde_json::Map::new();
    for (k, v) in args.iter() {
        m.insert(k.clone(), J::from(v.to_php_string().unwrap_or_default()));
    }
    J::Object(m)
}

/// The field storages of `type_id` on the scratch site: the base fields,
/// workspaces' `workspace` field of a supported type, and the configurable
/// fields of `views_setup.php` (`body`, `field_tags`) for `node`.
fn storages(type_id: &str) -> Vec<FieldStorage> {
    let t = entity_type(type_id).unwrap();
    let mut out: Vec<FieldStorage> = t
        .base_field_definitions()
        .iter()
        .map(|f| FieldStorage::from_base_field(type_id, f))
        .collect();
    if rupal_entity::workspaces::is_entity_type_supported(t) {
        out.push(FieldStorage::from_base_field(
            type_id,
            &rupal_entity::workspaces::revision_metadata_field(),
        ));
    }
    if type_id == "node" {
        out.push(FieldStorage::configurable(
            "body",
            "string_long",
            1,
            &PhpArray::new(),
            "node-body",
        ));
        let mut settings = PhpArray::new();
        settings.insert("target_type", Value::str("user"));
        out.push(FieldStorage::configurable(
            "field_tags",
            "entity_reference",
            -1,
            &settings,
            "node-field_tags",
        ));
    }
    out
}

#[tokio::test]
async fn sql_equals_php() {
    let conn = Connection::connect("sqlite::memory:", ConnectionOptions::default())
        .await
        .unwrap();
    let golden = golden();
    let mut related = RelatedStorages::new();
    related.insert(
        "user".into(),
        SqlContentEntityStorage::with_storages(
            &conn,
            entity_type("user").unwrap(),
            storages("user"),
        ),
    );
    let mut equal = 0;
    let mut total = 0;
    for (ws_name, ws) in [("live", None), ("stage", Some("stage"))] {
        let php = golden[ws_name]["entity_queries"].as_array().unwrap();
        for (case, php) in cases().iter().zip(php) {
            let name = format!("{ws_name}-{}", case["name"].as_str().unwrap());
            assert_eq!(name, php["name"].as_str().unwrap());
            let type_id = case["entity_type"].as_str().unwrap();
            let storage = SqlContentEntityStorage::with_storages(
                &conn,
                entity_type(type_id).unwrap(),
                storages(type_id),
            );
            let select = query(case)
                .build_in(&storage, &related, Driver::MySql, ws)
                .unwrap();
            let (sql, args) = select.to_sql().unwrap();
            total += 1;
            assert_eq!(sql, php["sql"].as_str().unwrap(), "{name}: SQL");
            assert_eq!(args_json(&args), php["args"], "{name}: arguments");
            equal += 1;
        }
    }
    assert_eq!(total, 32);
    eprintln!("{equal}/{total} entity query cases: SQL and arguments byte-equal");
}

/// `RUPAL_WSQ_MYSQL_URL`: the scratch database of
/// `parity/journeys/workspaces/query_parity.sh` (read-only).
#[tokio::test]
async fn results_equal_php_on_the_scratch_site() {
    let Some(url) = rupal_test_support::env("RUPAL_WSQ_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let golden = golden();
    let mut equal = 0;
    let mut total = 0;
    for (ws_name, ws) in [("live", None), ("stage", Some("stage"))] {
        let php = golden[ws_name]["entity_queries"].as_array().unwrap();
        for (case, php) in cases().iter().zip(php) {
            let name = php["name"].as_str().unwrap().to_owned();
            let workspace = ws.map(|id: &str| rupal_entity::workspaces::ActiveWorkspace {
                id: id.to_owned(),
                label: "Stage".into(),
                owner: 1,
                parent: None,
            });
            let (sql, result) = rupal_entity::workspaces::scope(workspace, async {
                let t = entity_type(case["entity_type"].as_str().unwrap()).unwrap();
                let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
                let q = query(case);
                let related = q.related_storages(&storage).await.unwrap();
                let (sql, _) = q.build_with(&storage, &related).unwrap().to_sql().unwrap();
                (sql, q.execute(&storage).await.unwrap())
            })
            .await;
            total += 1;
            assert_eq!(
                sql,
                php["sql"].as_str().unwrap(),
                "{name}: SQL (database mapping)"
            );
            let rust = match result {
                QueryResult::Count(n) => json!({"count": n}),
                QueryResult::Ids(ids) => json!({"ids": ids}),
            };
            let expected = php
                .get("count")
                .map_or_else(|| json!({"ids": php["ids"]}), |n| json!({"count": n}));
            assert_eq!(rust, expected, "{name}: result");
            equal += 1;
        }
    }
    eprintln!("{equal}/{total} entity query cases: results equal on the scratch database");
}

/// `AliasRepository::getBaseQuery()` and `WorkspacesAliasRepository::
/// getBaseQuery()` with the fields of a lookup: SQL and arguments equal
/// PHP's (`golden.json` `alias.base_sql`).
#[test]
fn alias_base_query_equals_php() {
    let golden = golden();
    let mut equal = 0;
    for (ws_name, ws) in [("live", None), ("stage", Some("stage"))] {
        let mut query = rupal_entity::workspaces::path_alias_base_query(Driver::MySql, ws);
        query.fields("base_table", &["id", "path", "alias", "langcode"]);
        let (sql, args) = query.to_sql().unwrap();
        assert_eq!(
            sql,
            golden[ws_name]["alias"]["base_sql"].as_str().unwrap(),
            "{ws_name}"
        );
        let sorted = |j: &J| {
            let mut v: Vec<(String, J)> = j
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        assert_eq!(
            sorted(&args_json(&args)),
            sorted(&golden[ws_name]["alias"]["base_args"]),
            "{ws_name}: arguments"
        );
        equal += 1;
    }
    eprintln!("{equal}/2 alias base queries: SQL and arguments byte-equal");
}
