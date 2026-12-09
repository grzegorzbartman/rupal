//! Golden test of the views plugins:
//! each case of `fixtures/plugins_matrix.json` (made by
//! `fixtures/plugins_matrix.php` on the views plugins scratch site,
//! `parity/views-plugins/scratch.sh`) builds the in-memory view
//! `fixtures/plugins/views.view.rupal_plugins.yml` with the case's display
//! options, and Rust's SQL text and arguments, count SQL, arguments after
//! the default arguments, the flags (`abort`, `fail`, `denied`, `empty`)
//! and the display access must equal PHP's.
//!
//! PHP's `Sql::placeholder()` counts per process (`:node_field_data_nid3`)
//! and PHP prints `IN(:name[])` before `Connection::expandArguments()`: the
//! comparison drops the counter and expands the lists.
//!
//! With `RUPAL_VP_MYSQL_URL` (the scratch database,
//! `mysql://root:root@127.0.0.1:<port>/vp_scratch`) the cases also run on
//! the database: row IDs (as a set for `-ties` cases), the raw columns,
//! total rows and current page. Read-only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_module_views::data::{FieldStorage, ViewsData};
use rupal_module_views::fields;
use rupal_module_views::handlers::{FilterEnv, RequestFacts, RouteNode};
use rupal_module_views::{ViewConfig, ViewContext, ViewExecutable};
use rupal_php_compat::Value;
use serde_json::Value as J;

/// The fixed clock of the scratch site (`rupal_parity_clock`).
const NOW: i64 = 1_796_200_000;

fn cases() -> Vec<J> {
    let fixture: J = serde_json::from_str(include_str!("fixtures/plugins_matrix.json")).unwrap();
    fixture.as_array().unwrap().clone()
}

/// The nodes of the scratch site that the route cases name (`setup.php`):
/// nid => (uid, created, changed).
fn node(nid: i64) -> RouteNode {
    let (uid, created, changed) = match nid {
        4 => (1, 1_767_830_400, 1_767_832_800),
        5 => (2, 1_769_904_000, 1_769_907_000),
        10 => (3, 1_801_785_600, 1_801_791_600),
        other => panic!("no node {other} in the fixture"),
    };
    RouteNode {
        nid,
        uid,
        created,
        changed,
    }
}

/// The roles of the scratch site's users.
fn roles(uid: u64) -> Vec<String> {
    let mut r = vec![if uid == 0 {
        "anonymous".to_owned()
    } else {
        "authenticated".to_owned()
    }];
    match uid {
        1 => r.push("administrator".into()),
        2 => r.push("editor".into()),
        3 => r.push("writer".into()),
        _ => {}
    }
    r
}

fn config(case: &J) -> ViewConfig {
    let Ok(Value::Array(mut view)) = rupal_yaml::decode(
        include_str!("fixtures/plugins/views.view.rupal_plugins.yml").as_bytes(),
    ) else {
        panic!("base view");
    };
    if let Some(base) = case["base"].as_array() {
        view.insert("base_table", Value::str(base[0].as_str().unwrap()));
        view.insert("base_field", Value::str(base[1].as_str().unwrap()));
    }
    let Some(Value::Array(display)) = view.get_mut("display") else {
        panic!("display");
    };
    let Some(Value::Array(default)) = display.get_mut("default") else {
        panic!("default");
    };
    let Some(Value::Array(options)) = default.get_mut("display_options") else {
        panic!("display_options");
    };
    for (k, v) in case["options"].as_object().unwrap() {
        options.insert(k.as_str(), rupal_typed_data::php::from_json(v));
    }
    ViewConfig::from_php(&view).unwrap()
}

fn executable(case: &J, data: &ViewsData) -> ViewExecutable {
    let uid = case["uid"].as_u64().unwrap();
    let admin = uid == 1;
    let query: Vec<(String, String)> = case["query"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    let route = case["route"].as_object().unwrap();
    let ctx = ViewContext {
        query,
        env: FilterEnv {
            bundles: vec![
                ("article".into(), "Article".into()),
                ("page".into(), "Basic page".into()),
            ],
            substitutions: ViewContext::substitutions(uid, &|_| admin),
            request: RequestFacts {
                uid,
                roles: roles(uid),
                now: NOW,
                timezone_offset: 0,
                timezone: "UTC".into(),
                path: case["path"].as_str().unwrap().to_owned(),
                node: route.get("node").map(|n| node(n.as_i64().unwrap())),
                user: route.get("user").map(|u| u.as_i64().unwrap()),
            },
            ..FilterEnv::default()
        },
        items_per_page: None,
        args: case["view_args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect(),
    };
    ViewExecutable::new(config(case), "default", data, ctx).unwrap()
}

/// The views data of the scratch site: the registrations and `field_tags`.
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
        // the generic fields of `setup.php`.
        storage("body", "text_long", None),
        storage("field_rating", "integer", None),
        storage("field_featured", "boolean", None),
    ]);
    data
}

/// [`views_data`] with the case's handler definitions (`views_data`: the
/// format of `markup` fields).
fn case_views_data(case: &J) -> ViewsData {
    let mut data = views_data();
    for entry in case["views_data"].as_array().into_iter().flatten() {
        let (table, field, def) = (
            entry[0].as_str().unwrap(),
            entry[1].as_str().unwrap(),
            &entry[2],
        );
        if let Some(format) = def["format"].as_str() {
            data.table_mut(table).field_mut(field).markup_format = Some(format.to_owned());
        }
    }
    data
}

fn args_json(args: &rupal_database::Args) -> serde_json::Map<String, J> {
    let mut m = serde_json::Map::new();
    for (k, v) in args.iter() {
        let j = match v {
            rupal_database::Value::Int(i) => J::from(*i),
            rupal_database::Value::Str(s) => J::from(s.clone()),
            other => J::from(format!("{other:?}")),
        };
        m.insert(k.clone(), j);
    }
    m
}

/// `:name` placeholders without PHP's per-process counter (the views
/// placeholders, not `db_condition_placeholder_N`/`views_join_condition_N`).
fn strip_counters(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let b = sql.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b':' && i + 1 < b.len() && (b[i + 1].is_ascii_lowercase() || b[i + 1] == b'_') {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let name = &sql[start..i];
            if name.starts_with(":db_condition_placeholder_")
                || name.starts_with(":views_join_condition_")
            {
                out.push_str(name);
                continue;
            }
            // `__N` of an expanded list stays.
            let (head, list) = match name.rfind("__") {
                Some(p)
                    if name[p + 2..].chars().all(|c| c.is_ascii_digit()) && p + 2 < name.len() =>
                {
                    (&name[..p], &name[p..])
                }
                _ => (name, ""),
            };
            out.push_str(head.trim_end_matches(|c: char| c.is_ascii_digit()));
            out.push_str(list);
            continue;
        }
        out.push(char::from(b[i]));
        i += 1;
    }
    out
}

/// PHP's SQL and arguments with the `IN(:name[])` lists expanded like
/// `Connection::expandArguments()`.
fn php_expanded(sql: &str, args: &J) -> (String, serde_json::Map<String, J>) {
    let mut sql = sql.to_owned();
    let mut out = serde_json::Map::new();
    for (k, v) in args.as_object().cloned().unwrap_or_default() {
        if let Some(base) = k.strip_suffix("[]") {
            let values: Vec<J> = match &v {
                J::Array(a) => a.clone(),
                J::Object(o) => o.values().cloned().collect(),
                other => vec![other.clone()],
            };
            let names: Vec<String> = (0..values.len()).map(|i| format!("{base}__{i}")).collect();
            sql = sql.replace(&k, &names.join(", "));
            for (n, v) in names.into_iter().zip(values) {
                out.insert(n, v);
            }
        } else {
            out.insert(k, v);
        }
    }
    (sql, out)
}

fn normalized_args(m: &serde_json::Map<String, J>) -> std::collections::BTreeMap<String, J> {
    m.iter()
        .map(|(k, v)| (strip_counters(k), v.clone()))
        .collect()
}

#[test]
fn plugins_sql_equals_php() {
    let all = cases();
    let mut byte_equal = 0;
    for case in &all {
        let name = case["name"].as_str().unwrap();
        let data = case_views_data(case);
        let mut v = executable(case, &data);
        v.build(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            !v.errors.is_empty(),
            case["abort"].as_bool().unwrap(),
            "{name}: abort"
        );
        assert_eq!(v.failed, case["fail"].as_bool().unwrap(), "{name}: fail");
        assert_eq!(
            v.denied,
            case["denied"].as_bool().unwrap(),
            "{name}: denied"
        );
        assert_eq!(
            v.empty_result,
            case["empty"].as_bool().unwrap(),
            "{name}: empty"
        );
        let after: Vec<String> = case["args_after"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(v.ctx.args, after, "{name}: arguments");
        let uid = case["uid"].as_u64().unwrap();
        assert_eq!(
            v.access(&roles(uid), &|_| uid == 1).unwrap(),
            case["access"].as_bool().unwrap(),
            "{name}: access"
        );
        let Some(php_sql) = case["sql"].as_str() else {
            continue;
        };
        let select = v.final_select(Driver::MySql, None).unwrap();
        let (sql, args) = select.to_sql().unwrap();
        let (php_sql, php_args) = php_expanded(php_sql, &case["args"]);
        assert_eq!(
            strip_counters(&sql),
            strip_counters(&php_sql),
            "{name}: SQL"
        );
        assert_eq!(
            normalized_args(&args_json(&args)),
            normalized_args(&php_args),
            "{name}: arguments"
        );
        let (count_sql, _) = v.count_select(Driver::MySql).unwrap().to_sql().unwrap();
        let (php_count, _) = php_expanded(case["count_sql"].as_str().unwrap(), &case["args"]);
        assert_eq!(
            strip_counters(&count_sql),
            strip_counters(&php_count),
            "{name}: count SQL"
        );
        if sql == php_sql {
            byte_equal += 1;
        }
    }
    eprintln!(
        "{} cases, {byte_equal} SQL byte-equal after the list expansion",
        all.len()
    );
}

/// The date formulas are MySQL's (`MysqlDateSql`): other drivers refuse.
#[test]
fn date_formulas_are_mysql_only() {
    let data = views_data();
    let case = cases()
        .into_iter()
        .find(|c| c["name"] == "arg-date_year")
        .unwrap();
    let mut v = executable(&case, &data);
    v.build(&data).unwrap();
    assert!(v.final_select(Driver::Sqlite, None).is_err());
}

#[tokio::test]
async fn plugins_rows_equal_php_on_the_scratch_site() {
    let Some(url) = rupal_test_support::env("RUPAL_VP_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let data = views_data();
    let all = cases();
    let mut equal = 0;
    for case in &all {
        let name = case["name"].as_str().unwrap();
        let mut v = executable(case, &data);
        let result = v.execute(&conn, &data, None).await.unwrap();
        let mut ids: Vec<i64> = result.rows.iter().map(|r| r.id).collect();
        let mut php: Vec<i64> = case["row_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|j| j.as_i64().unwrap())
            .collect();
        if name.ends_with("-ties") {
            ids.sort_unstable();
            php.sort_unstable();
        } else if let Some(raw) = case["raw_rows"].as_array() {
            for (php_row, row) in raw.iter().zip(&result.rows) {
                for (k, x) in php_row.as_object().unwrap() {
                    if k == "index" {
                        continue;
                    }
                    let php_value = match x {
                        J::String(s) => Some(s.clone()),
                        J::Null => None,
                        other => Some(other.to_string()),
                    };
                    assert_eq!(
                        row.value(k).map(str::to_owned),
                        php_value,
                        "{name}: column {k}"
                    );
                }
            }
        }
        assert_eq!(ids, php, "{name}: row IDs");
        equal += 1;
    }
    eprintln!("{equal}/{} cases equal on the database", all.len());
}

#[test]
fn cases_cover_the_new_plugins() {
    let all = cases();
    assert!(all.len() >= 98, "{} cases", all.len());
}

/// The date formats of the scratch site (`core.date_format.*` of Drupal
/// 12's `standard`).
fn date_pattern(kind: &str) -> &'static str {
    match kind {
        "long" => "l, j F Y - H:i",
        "short" => "j M Y - H:i",
        "html_date" => "Y-m-d",
        _ => "D, j M Y - H:i",
    }
}

fn format_date(timestamp: i64, kind: &str, custom: &str, tz: &str) -> String {
    let pattern = if kind == "custom" {
        custom.to_owned()
    } else {
        date_pattern(kind).to_owned()
    };
    let tz = if tz.is_empty() { "UTC" } else { tz };
    let d = rupal_component::datetime::DateTimePlus::create_from_timestamp(
        timestamp,
        Some(tz),
        &rupal_component::datetime::Settings::default(),
    )
    .unwrap();
    rupal_string_translation::format_date(&d, &pattern, None).unwrap()
}

/// The text of one simple field output as `getField()` renders it.
fn output_text(output: &fields::Output) -> String {
    match output {
        fields::Output::Text(t) | fields::Output::Link { text: t, .. } => fields::plain_text(t),
        // ProcessedText with `plain_text` escapes the text; the other
        // formats keep its markup (stripped here).
        fields::Output::Processed { text, format } if format == "plain_text" => {
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        fields::Output::Processed { text, .. } => fields::plain_text(text),
        fields::Output::Dropbutton => String::new(),
    }
}

/// the values of the simple field plugins (`render-*`
/// cases: `boolean`, `numeric`, `date`, `url`, `markup`, `custom`, the
/// entity links and `dropbutton`, with the empty texts) equal the text of
/// PHP's `getField()` for every row and field.
#[tokio::test]
async fn plugins_field_values_equal_php() {
    let Some(url) = rupal_test_support::env("RUPAL_VP_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let published: std::collections::HashMap<i64, bool> = conn
        .fetch_all(
            "SELECT [nid], [status] FROM {node_field_data}",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                r.get("nid").unwrap().as_i64().unwrap(),
                r.get("status").unwrap().as_i64() == Some(1),
            )
        })
        .collect();
    let (mut cells, mut cases_seen) = (0, 0);
    for case in cases().iter().filter(|c| c.get("fields").is_some()) {
        let name = case["name"].as_str().unwrap();
        let uid = case["uid"].as_u64().unwrap();
        let data = case_views_data(case);
        let mut v = executable(case, &data);
        let result = v.execute(&conn, &data, None).await.unwrap();
        let facts = fields::DateFacts {
            now: NOW,
            timezone: "UTC",
            format: &format_date,
        };
        let php_rows = case["fields"].as_array().unwrap();
        assert_eq!(php_rows.len(), result.rows.len(), "{name}: rows");
        for (row, php) in result.rows.iter().zip(php_rows) {
            let status = published[&row.id];
            // No grant module, no other permission: the administrator
            // may do anything, the others view published nodes.
            let access = |op: &str| uid == 1 || (op == "view" && status);
            let mut texts: Vec<(String, fields::Output)> = Vec::new();
            for f in &v.fields {
                let value = f.field_alias.as_deref().and_then(|a| row.value(a));
                let format = f.alias("format").and_then(|a| row.value(a));
                let out = fields::output(f, value, format, &facts, &access)
                    .unwrap_or_else(|| panic!("{name}: {} is not a simple field", f.item.id));
                let text = if out == fields::Output::Dropbutton {
                    rupal_module_views::render::dropbutton_fields(&f.item.options)
                        .iter()
                        .filter_map(|id| texts.iter().find(|(k, _)| k == id))
                        .filter(|(_, o)| matches!(o, fields::Output::Link { .. }))
                        .map(|(_, o)| output_text(o))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    output_text(&out)
                };
                assert_eq!(
                    text,
                    php[&f.item.id]["text"].as_str().unwrap(),
                    "{name}: row {} field {}",
                    row.id,
                    f.item.id
                );
                texts.push((f.item.id.clone(), out));
                cells += 1;
            }
        }
        cases_seen += 1;
    }
    eprintln!("{cases_seen} render cases, {cells}/{cells} field values equal");
}

/// `Result::render()` and `Counter::getValue()` (PHP's formulas on the
/// `some` pager of the base view: 20 items, no pager links).
#[test]
fn result_summary_and_counter_like_php() {
    let data = views_data();
    let case = cases()
        .into_iter()
        .find(|c| c["name"] == "filter-numeric-between")
        .unwrap();
    let v = executable(&case, &data);
    let mut options = rupal_php_compat::PhpArray::new();
    options.insert(
        "content",
        Value::str("Displaying @start - @end of @total (@label, @page_count page)"),
    );
    assert_eq!(
        v.result_summary(&options, 6, 6).as_deref(),
        Some("Displaying 1 - 6 of 6 (Rupal plugins, 1 page)")
    );
    // No rows: nothing, unless the area shows on an empty view.
    assert_eq!(v.result_summary(&options, 0, 0), None);
    options.insert("empty", Value::Bool(true));
    assert_eq!(
        v.result_summary(&options, 0, 0).as_deref(),
        Some("Displaying 0 - 0 of 0 (Rupal plugins, 0 page)")
    );
    let mut counter = rupal_php_compat::PhpArray::new();
    counter.insert("counter_start", Value::str("1"));
    assert_eq!(v.counter_value(&counter, 2), 3);
    counter.insert("counter_start", Value::str("10"));
    assert_eq!(v.counter_value(&counter, 0), 10);
    counter.insert("counter_start", Value::str("x"));
    assert_eq!(v.counter_value(&counter, 0), 1);
}

/// argument summaries (`summary-*` cases): the summary
/// style, the rows' names (`summaryName()`), arguments
/// (`summaryArgument()`) and counts equal PHP's on the scratch database.
#[tokio::test]
async fn summary_rows_equal_php() {
    let Some(url) = rupal_test_support::env("RUPAL_VP_MYSQL_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let users: std::collections::HashMap<String, String> = conn
        .fetch_all(
            "SELECT [uid], [name] FROM {users_field_data}",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                r.get("uid").unwrap().to_php_string().unwrap(),
                r.get("name").unwrap().to_php_string().unwrap_or_default(),
            )
        })
        .collect();
    let (mut rows, mut seen) = (0, 0);
    for case in cases().iter().filter(|c| c.get("summary").is_some()) {
        let name = case["name"].as_str().unwrap();
        let data = views_data();
        let mut v = executable(case, &data);
        let result = v.execute(&conn, &data, None).await.unwrap();
        let (index, aliases) = v
            .summary
            .clone()
            .unwrap_or_else(|| panic!("{name}: summary"));
        assert_eq!(
            v.arguments[index].item.id,
            case["summary_level"].as_str().unwrap(),
            "{name}: summary level"
        );
        assert_eq!(v.style, case["summary_style"].as_str().unwrap(), "{name}");
        let php = case["summary"].as_array().unwrap();
        assert_eq!(result.rows.len(), php.len(), "{name}: rows");
        let a = &v.arguments[index];
        for (row, p) in result.rows.iter().zip(php) {
            let label = |id: &str| users.get(id).cloned();
            assert_eq!(
                a.summary_name(&aliases, row, &v.ctx.env, &label),
                p["name"].as_str().unwrap(),
                "{name}: name"
            );
            assert_eq!(
                a.summary_argument(&aliases, row),
                p["argument"].as_str().unwrap(),
                "{name}: argument"
            );
            assert_eq!(
                row.value(&aliases.count_alias).unwrap(),
                p["count"].as_i64().unwrap().to_string(),
                "{name}: count"
            );
            rows += 1;
        }
        seen += 1;
    }
    assert!(seen >= 14, "{seen} summary cases");
    eprintln!("{seen} summary cases, {rows}/{rows} summary rows equal");
}

// ---------------------------------------------------------------------------
// FieldPluginBase::renderText() (`make_link`, `trim`,
// `strip_tags`, `nl2br`, `trim_whitespace`, the "more" link) and the entity
// links' `output_url_as_text`/`absolute`.
// ---------------------------------------------------------------------------

const RT_ROUTES: &str = "\
'<front>':\n  path: '/'\n\
entity.node.canonical:\n  path: '/node/{node}'\n\
entity.node.edit_form:\n  path: '/node/{node}/edit'\n\
entity.node.delete_form:\n  path: '/node/{node}/delete'\n\
system.admin_content:\n  path: '/admin/content'\n\
search.view_node_search:\n  path: '/search/node'\n";

/// The routes of the scratch site that the cases link to.
fn rt_routes() -> std::sync::Arc<rupal_routing::RouteProvider> {
    let parsed = rupal_routing::parse_routing_yml(RT_ROUTES.as_bytes()).unwrap();
    std::sync::Arc::new(rupal_routing::RouteProvider::build(&parsed.routes, &[]).unwrap())
}

/// `Url::toString()` on the scratch site (`http://vrw-scratch`).
fn rt_generate(
    routes: &rupal_routing::RouteProvider,
) -> impl Fn(&rupal_routing::Url) -> Option<String> + '_ {
    move |url| {
        rupal_routing::UrlGenerator::new(
            routes,
            rupal_routing::UrlContext::root("http", "vrw-scratch"),
        )
        .to_string(url)
        .ok()
        .map(|g| g.url)
    }
}

fn php_array(v: &J) -> rupal_php_compat::PhpArray {
    match rupal_typed_data::php::from_json(v) {
        Value::Array(a) => a,
        _ => rupal_php_compat::PhpArray::new(),
    }
}

/// Every rewritten field of `render_text.json` (`render_text.php` on the
/// views plugins scratch site): renderText() on PHP's output without the
/// rewrite (`raw`) with the tokens of the fields before it equals PHP's
/// output with it (`final`), byte for byte; the fields without a rewrite
/// keep their output.
#[test]
fn render_text_equals_php() {
    use rupal_module_views::render_text;
    let fixture: J = serde_json::from_str(include_str!("fixtures/render_text.json")).unwrap();
    let routes = rt_routes();
    let router = rupal_routing::Router::shared(std::sync::Arc::clone(&routes));
    let protocols = rupal_routing::default_filter_protocols();
    let validator = rupal_routing::RouterPathValidator::new(&router, protocols.clone());
    let generate = rt_generate(&routes);
    let env = render_text::LinkEnv {
        validator: &validator,
        protocols: &protocols,
        generate: &generate,
        base_path: "/",
    };
    let (mut checked, mut rewritten) = (0, 0);
    for case in fixture.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        if name.starts_with("entity-link") {
            continue;
        }
        for row in case["rows"].as_array().unwrap() {
            let mut tokens: Vec<(String, String)> = Vec::new();
            for f in row["fields"].as_array().unwrap() {
                let id = f["id"].as_str().unwrap();
                let raw = f["raw"].as_str().unwrap();
                let alter = php_array(&case["alter"][id]);
                let mut own = tokens.clone();
                own.push((id.to_owned(), raw.to_owned()));
                let text = rupal_form::php::str_of(&alter, "text");
                let value = if rupal_form::php::truthy(&alter, "alter_text") && !text.is_empty() {
                    render_text::token_replace(&text, &own)
                } else {
                    raw.to_owned()
                };
                let out = if render_text::needed(&alter) {
                    rewritten += 1;
                    render_text::render_text(&alter, &value, &own, None, &env)
                } else {
                    value
                };
                assert_eq!(
                    out,
                    f["final"].as_str().unwrap(),
                    "{name}: node {} field {id}",
                    row["nid"]
                );
                tokens.push((id.to_owned(), out));
                checked += 1;
            }
        }
    }
    assert!(rewritten >= 60, "{rewritten} rewritten values");
    eprintln!("{checked}/{checked} field outputs equal ({rewritten} rewritten)");
}

/// The entity links of `render_text.json`: `output_url_as_text` (the URL,
/// without the destination of the edit link) and `absolute` (the link's
/// `href`) equal PHP's output.
#[test]
fn entity_link_urls_equal_php() {
    use rupal_module_views::handlers::FieldPlugin;
    use rupal_module_views::render::entity_link_url;
    let fixture: J = serde_json::from_str(include_str!("fixtures/render_text.json")).unwrap();
    let routes = rt_routes();
    let generate = rt_generate(&routes);
    let case = fixture
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "entity-link-url-text")
        .unwrap();
    let mut checked = 0;
    for row in case["rows"].as_array().unwrap() {
        let nid = row["nid"].as_i64().unwrap();
        for f in row["fields"].as_array().unwrap() {
            let id = f["id"].as_str().unwrap();
            let options = &case["options"][id];
            let plugin = match options["plugin_id"].as_str() {
                Some("entity_link") => FieldPlugin::EntityLink,
                Some("entity_link_edit") => FieldPlugin::EntityLinkEdit,
                Some("entity_link_delete") => FieldPlugin::EntityLinkDelete,
                _ => continue,
            };
            let absolute = options["absolute"].as_bool().unwrap_or(false);
            let php = f["final"].as_str().unwrap();
            if options["output_url_as_text"].as_bool().unwrap_or(false) {
                let url = entity_link_url(plugin, nid, "en", None, absolute);
                assert_eq!(generate(&url).unwrap(), php, "{id} of node {nid}");
            } else {
                let url = entity_link_url(plugin, nid, "en", Some("/"), absolute);
                let href = generate(&url).unwrap();
                assert!(
                    php.contains(&format!("href=\"{href}\"")),
                    "{id} of node {nid}: {php}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 12);
    eprintln!("{checked}/{checked} entity link URLs equal");
}

/// The wrapper element of the row renderer through the renderer: the
/// `#post_render` callback reads the rendered `value` and `tokens`
/// children (`row_outputs()` builds it from the field outputs).
#[tokio::test]
async fn render_text_wrapper_renders_its_children() {
    use rupal_module_views::render_text;
    use rupal_render::{CallbackRegistry, Element, Renderer};
    let routes = rt_routes();
    let mut callbacks = CallbackRegistry::with_core();
    let r = std::sync::Arc::clone(&routes);
    callbacks.post_render(render_text::POST_RENDER, move |_, el| {
        let router = rupal_routing::Router::shared(std::sync::Arc::clone(&r));
        let protocols = rupal_routing::default_filter_protocols();
        let validator = rupal_routing::RouterPathValidator::new(&router, protocols.clone());
        let generate = rt_generate(&r);
        let env = render_text::LinkEnv {
            validator: &validator,
            protocols: &protocols,
            generate: &generate,
            base_path: "/",
        };
        Ok(render_text::post_render(el, &env))
    });
    let renderer = Renderer::builder().callbacks(callbacks).build();
    let markup = |m: &str| {
        let mut a = rupal_php_compat::PhpArray::new();
        a.insert("#markup", Value::str(m));
        a
    };
    let alter = php_array(&serde_json::json!({
        "make_link": true, "path": "node/{{ nid }}", "alt": "Go {{ title }}",
        "strip_tags": true, "trim": true, "max_length": 9, "word_boundary": true, "ellipsis": true,
    }));
    let w = render_text::wrapper(
        &alter,
        markup("<p>Article <b>one</b> two</p>"),
        vec![
            ("nid".into(), markup("7")),
            ("title".into(), markup("Article one")),
        ],
    );
    let mut el = Element::from_php(&w).unwrap();
    let html = renderer.render_root(&mut el).await.unwrap();
    assert_eq!(
        html,
        "<a href=\"/node/7\" title=\"Go Article one\">Article…</a>"
    );
}
