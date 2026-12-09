//! Golden test: the Rust settings.php reader against values that PHP 8.5 evaluated
//! (`reference/dump-settings.php`) for the reference sites.
//!
//! Rule: every value that Rust reads must equal the PHP value at the same path.
//! PHP can have more values (from skipped statements such as `include`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use rupal_php_compat::{ArrayKey, Value, read_settings_php};
use serde_json::Value as Json;
use std::path::Path;

fn check(rust: &Value, php: &Json, path: &str, leaves: &mut usize) {
    match rust {
        Value::Array(arr) => {
            for (key, value) in arr.iter() {
                let k = match key {
                    ArrayKey::Int(n) => n.to_string(),
                    ArrayKey::Str(s) => String::from_utf8_lossy(s).to_string(),
                };
                let child = match php {
                    Json::Object(map) => map.get(&k),
                    Json::Array(list) => k.parse::<usize>().ok().and_then(|i| list.get(i)),
                    _ => None,
                };
                let child = child.unwrap_or_else(|| panic!("PHP has no value at {path}/{k}"));
                check(value, child, &format!("{path}/{k}"), leaves);
            }
        }
        Value::String(bytes) => {
            *leaves += 1;
            assert_eq!(
                php.as_str(),
                Some(String::from_utf8_lossy(bytes).as_ref()),
                "at {path}"
            );
        }
        Value::Int(n) => {
            *leaves += 1;
            assert_eq!(php.as_i64(), Some(*n), "at {path}");
        }
        Value::Bool(b) => {
            *leaves += 1;
            assert_eq!(php.as_bool(), Some(*b), "at {path}");
        }
        Value::Null => {
            *leaves += 1;
            assert!(php.is_null(), "at {path}");
        }
        Value::Float(f) => {
            *leaves += 1;
            assert_eq!(php.as_f64(), Some(*f), "at {path}");
        }
        other => panic!("unexpected value at {path}: {other:?}"),
    }
}

#[test]
fn reference_settings_files_match_php() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings");
    for site in [
        "rupal-ref",
        "rupal-ref-postgres",
        "rupal-ref-mariadb",
        "ddev",
    ] {
        let src = std::fs::read_to_string(dir.join(format!("{site}.settings.php"))).unwrap();
        let php: Json = serde_json::from_str(
            &std::fs::read_to_string(dir.join(format!("{site}.expected.json"))).unwrap(),
        )
        .unwrap();
        let rust = read_settings_php(&src);
        let mut leaves = 0;
        for var in ["databases", "settings", "config"] {
            if let Some(value) = rust.var(var) {
                check(value, &php[var], var, &mut leaves);
            }
        }
        println!(
            "{site}: {leaves} values equal to PHP, {} statements skipped: {:?}",
            rust.skipped.len(),
            rust.skipped
                .iter()
                .map(|s| (s.line, s.reason.as_str()))
                .collect::<Vec<_>>()
        );
        assert!(leaves > 3, "{site}: too few values read");
    }
}
