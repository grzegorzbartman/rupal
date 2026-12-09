//! the Views UI preview against PHP's
//! `ViewUI::renderPreview()` (`fixtures/preview.php` on the views plugins
//! scratch site after `parity/views-plugins/journey11.sh` and
//! `journey12.sh`): the query the preview prints (`build_info['query']`
//! with its arguments quoted and replaced, `preview::query_text()`) and the
//! path row (`preview::display_url()`) of each case; with
//! `RUPAL_VP_MYSQL_URL` (that scratch database) also the result rows.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_module_views::data::{FieldStorage, ViewsData};
use rupal_module_views::handlers::{FilterEnv, RequestFacts};
use rupal_module_views::{ViewConfig, ViewContext, ViewExecutable};
use rupal_module_views_ui::preview::{display_url, query_text};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as J;

/// The fixed clock of the scratch site (`rupal_parity`).
const NOW: i64 = 1_796_200_000;

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/preview.json")).unwrap()
}

fn views_data() -> ViewsData {
    let mut data = ViewsData::collect();
    let storage = |name: &str, field_type: &str, target: Option<&str>| FieldStorage {
        entity_type: "node".into(),
        field_name: name.into(),
        field_type: field_type.into(),
        target_type: target.map(str::to_owned),
        language_join: true,
    };
    data.add_field_storages(&[
        storage("field_tags", "entity_reference", Some("taxonomy_term")),
        storage("body", "text_long", None),
        storage("field_rating", "integer", None),
        storage("field_featured", "boolean", None),
    ]);
    data
}

fn values(f: &J, view: &str) -> PhpArray {
    match rupal_typed_data::php::from_json(&f["views"][view]) {
        Value::Array(a) => a,
        _ => panic!("view {view}"),
    }
}

fn args(case: &J) -> Vec<String> {
    case["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_owned())
        .collect()
}

/// The preview's executable: the administrator (uid 1) on the display.
fn executable(
    values: &PhpArray,
    display: &str,
    args: Vec<String>,
    data: &ViewsData,
) -> ViewExecutable {
    let ctx = ViewContext {
        query: Vec::new(),
        env: FilterEnv {
            bundles: vec![
                ("article".into(), "Article".into()),
                ("page".into(), "Basic page".into()),
            ],
            substitutions: ViewContext::substitutions(1, &|_| true),
            request: RequestFacts {
                uid: 1,
                roles: vec!["authenticated".into(), "administrator".into()],
                now: NOW,
                timezone_offset: 0,
                timezone: "UTC".into(),
                path: "/admin/structure/views".into(),
                node: None,
                user: None,
            },
            ..FilterEnv::default()
        },
        items_per_page: None,
        args,
    };
    let config = ViewConfig::from_php(values).unwrap();
    ViewExecutable::new(config, display, data, ctx).unwrap()
}

#[test]
fn preview_query_and_path_equal_php() {
    let f = fixture();
    let data = views_data();
    let mut queries = 0;
    let mut paths = 0;
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let view = values(&f, case["view"].as_str().unwrap());
        let display = case["display"].as_str().unwrap();
        let rows = &case["rows"];
        let mut v = executable(&view, display, args(case), &data);
        v.build(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        let select = v.final_select(Driver::MySql, None).unwrap();
        let (sql, sql_args) = select.to_sql().unwrap();
        assert_eq!(
            query_text(&sql, &sql_args),
            rows["Query"].as_str().unwrap(),
            "{name}: query"
        );
        queries += 1;
        let path = display_url(&view, display, &args(case))
            .unwrap_or_else(|| "This display has no path.".into());
        assert_eq!(path, rows["Path"].as_str().unwrap(), "{name}: path");
        paths += 1;
    }
    eprintln!("preview queries {queries}/{queries} equal, paths {paths}/{paths} equal");
}

#[tokio::test]
async fn preview_rows_equal_php_on_the_scratch_site() {
    let Some(url) = rupal_test_support::env("RUPAL_VP_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let f = fixture();
    let data = views_data();
    let mut equal = 0;
    let cases = f["cases"].as_array().unwrap();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let view = values(&f, case["view"].as_str().unwrap());
        let display = case["display"].as_str().unwrap();
        let mut v = executable(&view, display, args(case), &data);
        let result = v.execute(&conn, &data, None).await.unwrap();
        let ids: Vec<i64> = result.rows.iter().map(|r| r.id).collect();
        let php: Vec<i64> = case["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|j| j.as_i64().unwrap())
            .collect();
        assert_eq!(ids, php, "{name}: rows");
        equal += 1;
    }
    eprintln!(
        "{equal}/{} preview row lists equal on the database",
        cases.len()
    );
}
