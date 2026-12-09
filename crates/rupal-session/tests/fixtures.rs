//! Golden fixtures from PHP Drupal 12.0.0-rc1 (`tests/fixtures/generate.sh`,
//! `session.json`): session cookie names and domains (1080 cases), the `sid`
//! hash, the `sessions` schema and the container defaults.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::schema::{ColumnSize, ColumnType, DefaultValue};
use rupal_session::{RequestInfo, SessionConfiguration, SessionHandler, SessionOptions};
use serde_json::Value;

fn load() -> Value {
    let path = format!("{}/tests/fixtures/session.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn variant(name: &str) -> SessionOptions {
    let mut o = SessionOptions::default();
    match name {
        "default" => {}
        "name_suffix abc" => o.name_suffix = "abc".into(),
        other => o.cookie_domain = Some(other.strip_prefix("cookie_domain ").unwrap().into()),
    }
    o
}

#[test]
fn cookie_names_and_domains_match_php() {
    let d = load();
    let cases = d["configuration"].as_array().unwrap();
    let mut n = 0;
    for c in cases {
        let config = SessionConfiguration::new(variant(c["variant"].as_str().unwrap()));
        let req = RequestInfo {
            host: c["php_host"].as_str().unwrap().into(),
            base_path: c["base_path"].as_str().unwrap().into(),
            secure: c["secure"].as_bool().unwrap(),
        };
        let o = config.options(&req);
        assert_eq!(o.name, c["name"].as_str().unwrap(), "{c}");
        assert_eq!(o.cookie_domain, c["cookie_domain"].as_str().unwrap(), "{c}");
        assert_eq!(
            o.cookie_secure,
            c["cookie_secure"].as_bool().unwrap(),
            "{c}"
        );
        assert!(config.has_session(&req, |name| name == o.name));
        n += 1;
    }
    assert_eq!(n, 1080);
}

#[test]
fn container_defaults_match_php() {
    let d = load();
    let o = &d["container"]["session.storage.options"];
    let r = SessionOptions::default();
    assert_eq!(o["gc_probability"], r.gc_probability);
    assert_eq!(o["gc_divisor"], r.gc_divisor);
    assert_eq!(o["gc_maxlifetime"], r.gc_maxlifetime);
    assert_eq!(o["cookie_lifetime"], r.cookie_lifetime);
    assert_eq!(o["cookie_samesite"], r.cookie_samesite.unwrap());
    assert_eq!(o["name_suffix"], r.name_suffix);
    assert!(o.get("cookie_domain").is_none());
    assert_eq!(
        d["container"]["session_write_interval"],
        rupal_session::manager::DEFAULT_WRITE_INTERVAL
    );
}

#[test]
fn sid_is_crypt_hash_base64() {
    for c in load()["hash_base64"].as_array().unwrap() {
        assert_eq!(
            rupal_component::crypt::hash_base64(c["id"].as_str().unwrap().as_bytes()),
            c["sid"].as_str().unwrap()
        );
    }
}

#[test]
fn schema_matches_php_schema_definition() {
    let d = load();
    let php = &d["schema"];
    let rust = SessionHandler::schema_definition();
    assert_eq!(php["description"], rust.description.clone().unwrap());
    let php_fields = php["fields"].as_object().unwrap();
    assert_eq!(
        php_fields.keys().collect::<Vec<_>>(),
        rust.fields.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
    for (name, f) in &rust.fields {
        let p = &php_fields[name];
        let type_ = match f.type_.unwrap() {
            ColumnType::Int => "int",
            ColumnType::VarcharAscii => "varchar_ascii",
            ColumnType::Blob => "blob",
            other => panic!("{other:?}"),
        };
        assert_eq!(p["type"], type_, "{name}");
        assert_eq!(p["description"], f.description.clone().unwrap(), "{name}");
        assert_eq!(
            p.get("not null").and_then(Value::as_bool),
            f.not_null,
            "{name}"
        );
        assert_eq!(
            p.get("unsigned").and_then(Value::as_bool),
            f.unsigned,
            "{name}"
        );
        assert_eq!(
            p.get("length").and_then(Value::as_u64),
            f.length.map(u64::from),
            "{name}"
        );
        let size = match f.size {
            Some(ColumnSize::Big) => Some("big"),
            None => None,
            other => panic!("{other:?}"),
        };
        assert_eq!(p.get("size").and_then(Value::as_str), size, "{name}");
        let default = match &f.default {
            Some(DefaultValue::Str(s)) => Some(Value::from(s.clone())),
            Some(DefaultValue::Int(i)) => Some(Value::from(*i)),
            None => None,
            other => panic!("{other:?}"),
        };
        assert_eq!(p.get("default").cloned(), default, "{name}");
    }
    assert_eq!(php["primary key"], serde_json::json!(["sid"]));
    assert_eq!(
        php["indexes"],
        serde_json::json!({"timestamp": ["timestamp"], "uid": ["uid"]})
    );
    assert_eq!(rust.indexes.len(), 2);
}
