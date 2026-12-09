//! Installer parity with PHP Drupal 12.0.0-rc1 (`drush site:install minimal`).
//!
//! Goldens (`tests/fixtures/generate.sh`):
//! - `schemas.json`: `getEntitySchema()` and the dedicated tables of node,
//!   user and path_alias, `hook_schema()` of node/user/dblog;
//! - `minimal.mysql.json`: the database after `drush site:install minimal`
//!   (`SHOW CREATE TABLE`, row counts, `config` rows, `key_value`, users).
//!
//! The live test installs into the empty scratch database of
//! `RUPAL_INST_DB_URL` (a MySQL database whose name starts with `inst_`;
//! all its tables are dropped first) and compares it with the golden.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// The crates that register default config, schema and update facts.
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_big_pipe,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_ckeditor5,
    rupal_module_comment,
    rupal_module_content_moderation,
    rupal_module_content_translation,
    rupal_module_contextual,
    rupal_module_dblog,
    rupal_module_editor,
    rupal_module_field_ui,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_serialization,
    rupal_module_standard,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_workflows,
    rupal_module_workspaces,
);

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue};
use rupal_installer::schema::{entity_type_tables, php_from_json};
use rupal_installer::{Defaults, InstallOptions, install};
use rupal_php_compat::{PhpArray, Value, unserialize};
use serde_json::Value as J;

fn golden(name: &str) -> J {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A PHP value as JSON: lists (keys 0..n-1) become arrays.
fn json(v: &Value) -> J {
    match v {
        Value::Null => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Int(i) => J::from(*i),
        Value::Float(f) => J::from(*f),
        Value::String(s) => J::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => {
            let is_list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| k.to_php_string() == i.to_string().into_bytes());
            if is_list && !a.is_empty() {
                J::Array(a.iter().map(|(_, v)| json(v)).collect())
            } else if a.is_empty() {
                J::Array(Vec::new())
            } else {
                J::Object(
                    a.iter()
                        .map(|(k, v)| {
                            (
                                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                json(v),
                            )
                        })
                        .collect(),
                )
            }
        }
        Value::Object(o) => serde_json::json!({ "__class": o.class.as_str() }),
        _ => J::String("<other>".into()),
    }
}

/// PHP `json_encode()` writes `[]` for an empty array; normalize `{}` too.
fn norm(v: &J) -> J {
    match v {
        J::Object(o) if o.is_empty() => J::Array(Vec::new()),
        J::Object(o) => J::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        J::Array(a) => J::Array(a.iter().map(norm).collect()),
        x => x.clone(),
    }
}

/// The declared `hook_schema()` arrays (`src/hook_schema_data.rs`) equal PHP's (the committed `schemas*.json` goldens).
#[test]
fn declared_hook_schema_matches_php() {
    let declared = rupal_installer::schema::embedded_schema().unwrap();
    let minimal = golden("schemas.json");
    let standard = golden("schemas.standard.json");
    let cases = [
        ("node", &minimal["hook_schema"]["node"]),
        ("user", &minimal["hook_schema"]["user"]),
        ("file", &standard["hook_schema"]["file"]),
        ("layout_builder", &standard["hook_schema"]["layout_builder"]),
        ("menu_tree", &minimal["runtime"]["menu_tree"]),
        ("router", &minimal["runtime"]["router"]),
    ];
    for (name, php) in cases {
        let rust = declared
            .get(name)
            .unwrap_or_else(|| panic!("{name} declared"));
        assert_eq!(norm(&json(rust)), norm(php), "{name}");
    }
}

#[test]
fn entity_type_tables_match_php() {
    let g = golden("schemas.json");
    let mut tables = 0;
    let mut errors = Vec::new();
    for id in ["node", "user", "path_alias"] {
        let t = rupal_entity::entity_type::entity_type(id).unwrap();
        let rust = entity_type_tables(t).unwrap();
        let php = g["entity"][id].as_object().unwrap();
        let names: Vec<&str> = rust.iter().map(|(n, _)| n.as_str()).collect();
        let php_names: Vec<&str> = php.keys().map(String::as_str).collect();
        assert_eq!(names, php_names, "{id}: tables");
        for (name, schema) in &rust {
            tables += 1;
            let r = norm(&json(&Value::Array(schema.clone())));
            let p = norm(&php[name]);
            // Same keys, values and list order; map key order is free
            // (serde_json maps compare without order).
            if r != p {
                errors.push(format!("{name}:\n rust {r}\n php  {p}"));
            }
            // The PHP array round-trips through the Schema API conversion.
            let from_php = php_from_json(&php[name]);
            rupal_installer::schema::table_spec(from_php.as_array().unwrap()).unwrap();
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(tables, 9);
}

async fn fetch(conn: &Connection, sql: &str) -> Vec<rupal_database::Row> {
    conn.fetch_all(sql, &Args::new()).await.unwrap()
}

fn text(v: Option<&DbValue>) -> String {
    v.and_then(DbValue::to_php_string).unwrap_or_default()
}

fn bytes(v: Option<&DbValue>) -> Vec<u8> {
    match v {
        Some(DbValue::Bytes(b)) => b.clone(),
        Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
        None => Vec::new(),
    }
}

/// Drops the top-level `uuid` key (random in each install).
fn mask_uuid(v: &Value) -> Value {
    match v {
        Value::Array(a) => {
            let mut a: PhpArray = a.clone();
            if a.contains_key("uuid") {
                a.insert("uuid", Value::str("<uuid>"));
            }
            Value::Array(a)
        }
        x => x.clone(),
    }
}

#[test]
fn standard_entity_type_tables_match_php() {
    let g = golden("schemas.standard.json");
    // Tables of configurable fields come from their field storage config.
    let config_fields = [
        "block_content__body",
        "block_content_revision__body",
        "user__user_picture",
    ];
    let mut tables = 0;
    let mut errors = Vec::new();
    for (id, php) in g["entity"].as_object().unwrap() {
        let t = rupal_entity::entity_type::entity_type(id).unwrap();
        let rust = entity_type_tables(t).unwrap();
        let php = php.as_object().unwrap();
        let names: Vec<&str> = rust.iter().map(|(n, _)| n.as_str()).collect();
        let php_names: Vec<&str> = php
            .keys()
            .map(String::as_str)
            .filter(|n| !config_fields.contains(n))
            .collect();
        assert_eq!(names, php_names, "{id}: tables");
        for (name, schema) in &rust {
            tables += 1;
            let r = norm(&json(&Value::Array(schema.clone())));
            let p = norm(&php[name]);
            if r != p {
                errors.push(format!("{name}:\n rust {r}\n php  {p}"));
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(tables, 25);
}

/// The install order of `install_profile_modules()` (PHP: the order of the
/// "module installed" log entries of `drush site:install standard`).
#[test]
fn standard_module_order_matches_php() {
    let list = rupal_installer::extension::ExtensionList::declared();
    let order = list.profile_modules("standard", Some("mysql")).unwrap();
    let php = [
        "mysql",
        "path_alias",
        "system",
        "user",
        "config",
        "help",
        "page_cache",
        "dynamic_page_cache",
        "big_pipe",
        "dblog",
        "automated_cron",
        "announcements_feed",
        "path",
        "block",
        "field",
        "filter",
        "text",
        "block_content",
        "breakpoint",
        "file",
        "editor",
        "ckeditor5",
        "contextual",
        "datetime",
        "field_ui",
        "image",
        "layout_discovery",
        "layout_builder",
        "link",
        "views",
        "menu_link_content",
        "menu_ui",
        "navigation",
        "node",
        "options",
        "taxonomy",
        "views_ui",
    ];
    assert_eq!(order, php);
    let batches = list.install_batches(&order);
    assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [20, 17]);
    let minimal = list.profile_modules("minimal", Some("mysql")).unwrap();
    assert_eq!(
        minimal,
        [
            "mysql",
            "path_alias",
            "system",
            "user",
            "dblog",
            "page_cache",
            "dynamic_page_cache",
            "block",
            "field",
            "filter",
            "text",
            "node"
        ]
    );
}

#[tokio::test]
async fn install_matches_php_golden() {
    let Some(url) = rupal_test_support::env("RUPAL_INST_DB_URL") else {
        return;
    };
    check_install(&url, "minimal", "minimal.mysql.json", &[]).await;
}

#[tokio::test]
async fn install_standard_matches_php_golden() {
    let Some(url) = rupal_test_support::env("RUPAL_INST_STD_DB_URL") else {
        return;
    };
    // views.view_route_names: written by the Views route subscriber on the
    // router rebuild (PHP runtime data like router.path_roots).
    check_install(
        &url,
        "standard",
        "standard.mysql.json",
        &["views.view_route_names"],
    )
    .await;
}

/// Installs `profile` into the scratch database of `url` (all its tables are
/// dropped first) and compares it with the golden dump.
async fn check_install(url: &str, profile: &str, golden_name: &str, extra_state_runtime: &[&str]) {
    let Some(root) = rupal_test_support::drupal_root() else {
        return;
    };
    let url = url.to_owned();
    let db = url.rsplit('/').next().unwrap_or_default().to_owned();
    assert!(
        db.starts_with("inst_") || db.starts_with("std_"),
        "scratch database names start with inst_ or std_ ({db})"
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    for row in fetch(&conn, "SHOW TABLES").await {
        let t = row.columns()[0].1.to_php_string().unwrap();
        conn.query(&format!("DROP TABLE `{t}`"), &Args::new())
            .await
            .unwrap();
    }
    let _ = root;
    let mut opts = InstallOptions::new(profile);
    // The database of `drush site:install` (PHP's themes, no Rupal additions).
    opts.defaults = Defaults::Drupal;
    opts.site_name = "Rupal".into();
    opts.account_pass = "admin".into();
    let report = install(&conn, &opts).await.unwrap();
    let g = golden(golden_name);

    // 1. Tables and DDL. Rupal's sessions use ANSI sql_mode; dump.php reads
    // SHOW CREATE TABLE with the server default, so use one plain session.
    let plain = Connection::connect(
        &url,
        ConnectionOptions {
            max_connections: Some(1),
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    plain
        .query("SET SESSION sql_mode = ''", &Args::new())
        .await
        .unwrap();
    let auto_increment = regex::Regex::new(r" AUTO_INCREMENT=\d+").unwrap();
    let mut ddl = BTreeMap::new();
    for row in fetch(&plain, "SHOW TABLES").await {
        let t = row.columns()[0].1.to_php_string().unwrap();
        let create = fetch(&plain, &format!("SHOW CREATE TABLE `{t}`")).await;
        let sql = text(create[0].columns().get(1).map(|(_, v)| v));
        let sql = auto_increment.replace(&sql, "").into_owned();
        ddl.insert(t, sql);
    }
    let php_tables = g["tables"].as_object().unwrap();
    let names: BTreeSet<&str> = ddl.keys().map(String::as_str).collect();
    let php_names: BTreeSet<&str> = php_tables.keys().map(String::as_str).collect();
    assert_eq!(names, php_names, "table list");
    let mut columns = 0;
    for (t, sql) in &ddl {
        assert_eq!(sql, php_tables[t].as_str().unwrap(), "DDL of {t}");
        columns += sql
            .lines()
            .filter(|l| l.trim_start().starts_with('`'))
            .count();
    }

    // 2. Config: same names, same data except UUIDs (PHP serialize, key order included).
    let mut config = BTreeMap::new();
    for row in fetch(&conn, "SELECT name, data FROM config WHERE collection = ''").await {
        config.insert(
            text(row.get("name")),
            unserialize(&bytes(row.get("data"))).unwrap(),
        );
    }
    let php_config = g["config"].as_object().unwrap();
    assert_eq!(
        config.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        php_config
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        "config names"
    );
    let mut byte_equal = 0;
    for (name, data) in &config {
        let php = unserialize(php_config[name].as_str().unwrap().as_bytes()).unwrap();
        if *data == php {
            byte_equal += 1;
        }
        assert_eq!(mask_uuid(data), mask_uuid(&php), "config {name}");
    }

    // 3. key_value.
    let mut kv: BTreeMap<String, BTreeMap<String, J>> = BTreeMap::new();
    for row in fetch(&conn, "SELECT collection, name, value FROM key_value").await {
        let v = unserialize(&bytes(row.get("value"))).expect("PHP serialize() format");
        kv.entry(text(row.get("collection")))
            .or_default()
            .insert(text(row.get("name")), json(&v));
    }
    let php_kv = g["key_value"].as_object().unwrap();
    // Not written by Rupal ("Gaps"): PHP objects, PHP router and container data.
    let gaps = [
        "entity.definitions.installed",
        "entity.storage_schema.sql",
        "hook_data",
    ];
    let mut state_runtime = vec!["router.path_roots", "routing.menu_masks.router"];
    state_runtime.extend_from_slice(extra_state_runtime);
    let state_random = [
        "system.cron_key",
        "install_time",
        "asset.css_js_query_string",
    ];
    for (collection, php) in php_kv {
        if gaps.contains(&collection.as_str()) {
            assert!(!kv.contains_key(collection), "{collection} is a listed gap");
            continue;
        }
        let rust = kv
            .get(collection)
            .unwrap_or_else(|| panic!("missing {collection}"));
        let php = php.as_object().unwrap();
        if collection.starts_with("config.entity.key_store.") {
            // uuid:<random> keys: compare the multiset of (key kind, names).
            let pairs = |m: Vec<(String, J)>| {
                let mut v: Vec<String> = m
                    .into_iter()
                    .map(|(k, v)| {
                        let kind = if k.starts_with("uuid:") {
                            "uuid".into()
                        } else {
                            k
                        };
                        format!("{kind}={}", norm(&v))
                    })
                    .collect();
                v.sort();
                v
            };
            assert_eq!(
                pairs(rust.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
                pairs(php.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
                "{collection}"
            );
            continue;
        }
        for (k, v) in php {
            if collection == "state" && state_runtime.contains(&k.as_str()) {
                assert!(!rust.contains_key(k), "state {k} is a listed gap");
                continue;
            }
            let r = rust
                .get(k)
                .unwrap_or_else(|| panic!("missing {collection}.{k}"));
            if collection == "state" && state_random.contains(&k.as_str()) {
                assert_eq!(
                    std::mem::discriminant(r),
                    std::mem::discriminant(v),
                    "state {k} type"
                );
                if k == "system.cron_key" {
                    assert_eq!(r.as_str().unwrap().len(), v.as_str().unwrap().len());
                }
                continue;
            }
            assert_eq!(norm(r), norm(v), "{collection}.{k}");
        }
        assert_eq!(
            rust.len()
                + if collection == "state" {
                    state_runtime.len()
                } else {
                    0
                },
            php.len(),
            "{collection}: number of keys"
        );
    }

    // 4. Users: same rows except UUIDs, password salts and times.
    let rows = fetch(&conn, "SELECT * FROM users_field_data ORDER BY uid").await;
    let php_rows = g["rows"]["users_field_data"].as_array().unwrap();
    assert_eq!(rows.len(), php_rows.len());
    for (row, php) in rows.iter().zip(php_rows) {
        for (col, v) in row.to_assoc() {
            let p = &php[&col];
            match col.as_str() {
                "created" | "changed" => assert_eq!(v, Some(opts.request_time.to_string())),
                "pass" => match v {
                    Some(hash) => {
                        assert!(rupal_password::password_verify(b"admin", &hash));
                        assert_eq!(&hash[..30], &p.as_str().unwrap()[..30], "hash parameters");
                    }
                    None => assert!(p.is_null()),
                },
                _ => {
                    let p = match p {
                        J::Null => None,
                        J::String(s) => Some(s.clone()),
                        x => Some(x.to_string()),
                    };
                    assert_eq!(v, p, "users_field_data.{col}");
                }
            }
        }
    }

    // User roles (standard: user 1 gets the administrator role).
    let rows = fetch(&conn, "SELECT * FROM user__roles ORDER BY entity_id, delta").await;
    let php_rows = g["rows"]["user__roles"].as_array().unwrap();
    assert_eq!(rows.len(), php_rows.len(), "user__roles rows");
    for (row, php) in rows.iter().zip(php_rows) {
        for (col, v) in row.to_assoc() {
            let p = match &php[&col] {
                J::Null => None,
                J::String(s) => Some(s.clone()),
                x => Some(x.to_string()),
            };
            assert_eq!(v, p, "user__roles.{col}");
        }
    }

    // 5. Row counts.
    let mut count_diffs = Vec::new();
    for (t, php) in g["counts"].as_object().unwrap() {
        let n = fetch(&conn, &format!("SELECT COUNT(*) AS n FROM `{t}`")).await[0]
            .get_i64("n")
            .unwrap();
        if n != php.as_i64().unwrap() {
            count_diffs.push(format!("{t}: rust {n}, php {php}"));
        }
    }
    // Runtime rows PHP writes at the end of the install ("Gaps"); PHP
    // rebuilds router and menu_tree on `drush cr`.
    assert_eq!(
        count_diffs
            .iter()
            .map(|d| d.split(':').next().unwrap())
            .collect::<Vec<_>>(),
        ["key_value", "menu_tree", "router", "watchdog"],
        "{count_diffs:?}"
    );
    eprintln!(
        "parity: {} tables ({columns} columns) equal DDL; {} config objects equal ({byte_equal} byte-equal, the rest differ only in UUIDs); modules {:?}; count gaps {count_diffs:?}",
        ddl.len(),
        config.len(),
        report.modules
    );
}
