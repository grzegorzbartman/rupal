//! Golden test of the Views query builder: for each
//! case of `fixtures/query_matrix.json` (made by `fixtures/query_matrix.php`
//! on the reference site), Rust's SQL text and arguments must equal PHP's
//! `(string) $view->build_info['query']` after `execute()`, and the exposed
//! form errors must abort the same cases.
//!
//! With `RUPAL_REF_MYSQL_URL` (the reference site,
//! `mysql://db:db@127.0.0.1:<port>/db`) the cases also run on the database:
//! row IDs, total rows and current page must equal PHP's. Read-only.
//!
//! The comment admin view (`views.view.comment`) has its own matrix from the comment scratch site
//! (`fixtures/comment_query_matrix.php`); its rows run with
//! `RUPAL_CMT_MYSQL_URL` (the scratch database).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_module_views::data::{FieldStorage, ViewsData};
use rupal_module_views::handlers::{FilterEnv, ModerationWorkflowInfo};
use rupal_module_views::{ViewConfig, ViewContext, ViewExecutable};
use serde_json::Value as J;

fn view(id: &str) -> ViewConfig {
    let yaml = match id {
        "content" => include_str!("fixtures/views.view.content.yml"),
        "promoted_content" => include_str!("fixtures/views.view.promoted_content.yml"),
        "taxonomy_term" => include_str!("fixtures/site_views/views.view.taxonomy_term.yml"),
        "rupal_fields" => include_str!("fixtures/views.view.rupal_fields.yml"),
        "block_content" => include_str!("fixtures/site_views/views.view.block_content.yml"),
        "comment" => include_str!("fixtures/comment/views.view.comment.yml"),
        "files" => include_str!("fixtures/site_views/views.view.files.yml"),
        "moderated_content" => {
            include_str!("fixtures/default_views/views.view.moderated_content.yml")
        }
        "comments_recent" => include_str!("fixtures/default_views/views.view.comments_recent.yml"),
        "vui_articles" => {
            include_str!("../../views_ui/tests/fixtures/wizard.vui_articles.yml")
        }
        other => panic!("no fixture for {other}"),
    };
    ViewConfig::from_yaml(yaml).unwrap()
}

fn executable(case: &J, data: &ViewsData) -> ViewExecutable {
    let uid = case["uid"].as_u64().unwrap();
    // uid 1 has every permission; anonymous has none of the three node
    // permissions that the substitutions read.
    let admin = uid == 1;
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
            bundles: if case["view"] == "block_content" {
                vec![("basic".into(), "Basic block".into())]
            } else if case["view"] == "comment" {
                vec![("comment".into(), "Default comments".into())]
            } else {
                vec![("article".into(), "Article".into())]
            },
            node_grants: false,
            substitutions: ViewContext::substitutions(uid, &|_| admin),
            // The `editorial` workflow of the default views scratch site
            // (states by weight, then label; articles moderated).
            moderation_workflows: vec![ModerationWorkflowInfo {
                id: "editorial".into(),
                label: "Editorial".into(),
                states: vec![
                    ("draft".into(), "Draft".into()),
                    ("published".into(), "Published".into()),
                    ("archived".into(), "Archived".into()),
                ],
                bundles: vec![("node".into(), "article".into())],
            }],
            ..FilterEnv::default()
        },
        items_per_page: case["items_per_page"].as_u64(),
        args: case["view_args"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
            .unwrap_or_default(),
    };
    ViewExecutable::new(
        view(case["view"].as_str().unwrap()),
        case["display"].as_str().unwrap(),
        data,
        ctx,
    )
    .unwrap()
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

/// The views data of the reference site: the registrations and its
/// configurable node fields.
fn views_data() -> ViewsData {
    let mut data = ViewsData::collect();
    let storage = |name: &str, t: &str, target: Option<&str>| FieldStorage {
        entity_type: "node".into(),
        field_name: name.into(),
        field_type: t.into(),
        target_type: target.map(str::to_owned),
        language_join: true,
    };
    data.add_field_storages(&[
        storage("body", "text_long", None),
        storage("field_tags", "entity_reference", Some("taxonomy_term")),
        storage("field_image", "image", Some("file")),
    ]);
    data
}

/// PHP's `Sql::placeholder()` counts per process (`:taxonomy_index_tid2`,
/// `:views_combine3`): the name of the first use is compared.
fn normalize(sql: &str) -> String {
    let mut sql = sql.to_owned();
    for name in [":taxonomy_index_tid", ":views_combine", ":file_managed_fid"] {
        let mut out = String::with_capacity(sql.len());
        let mut rest = sql.as_str();
        while let Some(i) = rest.find(name) {
            let end = i + name.len();
            out.push_str(&rest[..end]);
            rest = rest[end..].trim_start_matches(|c: char| c.is_ascii_digit());
        }
        out.push_str(rest);
        sql = out;
    }
    sql
}

fn cases() -> Vec<J> {
    let fixture: J = serde_json::from_str(include_str!("fixtures/query_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

fn comment_cases() -> Vec<J> {
    let fixture: J =
        serde_json::from_str(include_str!("fixtures/comment_query_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

/// The default views of Phase 6.4 (`fixtures/default_views_matrix.php`).
fn default_views_cases() -> Vec<J> {
    let fixture: J =
        serde_json::from_str(include_str!("fixtures/default_views_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

#[test]
fn default_views_sql_equals_php() {
    sql_cases_equal_php(&default_views_cases());
}

#[tokio::test]
async fn default_views_rows_equal_php_on_the_reference_site() {
    rows_equal_php("RUPAL_REF_MYSQL_URL", &default_views_cases()).await;
}

/// The views on the default views scratch site
/// (`fixtures/moderated_matrix.php`): `moderated_content`, `comments_recent`.
fn moderated_cases() -> Vec<J> {
    let fixture: J = serde_json::from_str(include_str!("fixtures/moderated_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

#[test]
fn moderated_sql_equals_php() {
    sql_cases_equal_php(&moderated_cases());
}

/// `RUPAL_VD_MYSQL_URL`: the scratch database of
/// `parity/default-views/scratch.sh` (read-only).
#[tokio::test]
async fn moderated_rows_equal_php_on_the_scratch_site() {
    rows_equal_php("RUPAL_VD_MYSQL_URL", &moderated_cases()).await;
}

#[test]
fn sql_equals_php() {
    sql_cases_equal_php(&cases());
}

#[test]
fn comment_sql_equals_php() {
    sql_cases_equal_php(&comment_cases());
}

fn sql_cases_equal_php(all: &[J]) {
    let data = views_data();
    let mut checked = 0;
    let mut byte_equal = 0;
    for case in all {
        let case = case.clone();
        let name = case["name"].as_str().unwrap();
        let mut v = executable(&case, &data);
        v.build(&data).unwrap();
        let abort = case["abort"].as_bool().unwrap();
        assert_eq!(!v.errors.is_empty(), abort, "{name}: abort");
        // An argument that does not validate fails in execute() (database).
        if abort || case["fail"].as_bool().unwrap_or(false) {
            checked += 1;
            continue;
        }
        let select = v.final_select(Driver::MySql, None).unwrap();
        let (sql, args) = select.to_sql().unwrap();
        let php_sql = case["sql"].as_str().unwrap();
        assert_eq!(normalize(&sql), normalize(php_sql), "{name}: SQL");
        assert_eq!(
            normalize(&args_json(&args).to_string()),
            normalize(&case["args"].to_string()),
            "{name}: arguments"
        );
        let (count_sql, _) = v.count_select(Driver::MySql).unwrap().to_sql().unwrap();
        assert_eq!(
            normalize(&count_sql),
            normalize(case["count_sql"].as_str().unwrap()),
            "{name}: count SQL"
        );
        if sql == php_sql {
            byte_equal += 1;
        }
        checked += 1;
    }
    assert_eq!(checked, all.len());
    eprintln!("{checked} cases, {byte_equal} byte-equal without normalization");
}

#[tokio::test]
async fn rows_equal_php_on_the_reference_site() {
    rows_equal_php("RUPAL_REF_MYSQL_URL", &cases()).await;
}

#[tokio::test]
async fn comment_rows_equal_php_on_the_scratch_site() {
    rows_equal_php("RUPAL_CMT_MYSQL_URL", &comment_cases()).await;
}

async fn rows_equal_php(env: &str, all: &[J]) {
    let Some(url) = rupal_test_support::env(env) else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let data = views_data();
    let mut equal = 0;
    for case in all {
        let name = case["name"].as_str().unwrap();
        let mut v = executable(case, &data);
        let result = v.execute(&conn, &data, None).await.unwrap();
        let ids: Vec<i64> = result.rows.iter().map(|r| r.id).collect();
        let php: Vec<i64> = case["row_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|j| j.as_i64().unwrap())
            .collect();
        // The columns of the rows (`raw_rows`: the scalar properties of
        // PHP's ResultRow objects).
        if let Some(raw) = case["raw_rows"].as_array() {
            assert_eq!(raw.len(), result.rows.len(), "{name}: rows");
            for (php_row, row) in raw.iter().zip(&result.rows) {
                for (k, v) in php_row.as_object().unwrap() {
                    if k == "index" {
                        continue;
                    }
                    assert_eq!(row.value(k), v.as_str(), "{name}: column {k}");
                }
            }
        }
        if name.ends_with("-ties") {
            // Equal sort values have no fixed order in MySQL.
            let (mut a, mut b) = (ids.clone(), php.clone());
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b, "{name}: row IDs (as a set)");
        } else {
            assert_eq!(ids, php, "{name}: row IDs");
        }
        // PHP's total_rows is the count query's fetchField(): a string.
        let php_total = case["total_rows"]
            .as_u64()
            .or_else(|| case["total_rows"].as_str().and_then(|s| s.parse().ok()));
        // `some` pagers: PHP's total depends on the display (feed: none).
        if case["current_page"].is_null() {
            equal += 1;
            continue;
        }
        assert_eq!(result.total_rows, php_total, "{name}: total rows");
        assert_eq!(
            result.current_page,
            case["current_page"].as_u64(),
            "{name}: current page"
        );
        equal += 1;
    }
    eprintln!("{equal}/{} cases equal", all.len());
}
