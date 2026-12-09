//! Golden fixtures from PHP Drupal 12.0.0-rc1 (Symfony YAML 8.2). See `tests/fixtures/generate.sh`.
//!
//! For each fixture: `ser` = PHP `serialize(Yaml::decode($file))` and
//! `enc` = PHP `Yaml::encode(Yaml::decode($file))`. `serialize()` keeps every
//! PHP type (int, float, string, bool, null, int or string keys) and the key order.
// Test helpers outside #[test] functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read as _;
use std::path::{Path, PathBuf};

use rupal_php_compat::{Value, serialize, unserialize};
use rupal_yaml::{decode, encode};
use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A fixture string: plain JSON string, or `{"b64": ...}` for bytes that are not UTF-8.
fn bytes(j: &Json) -> Vec<u8> {
    use base64::Engine as _;
    match j {
        Json::String(s) => s.as_bytes().to_vec(),
        Json::Object(o) => base64::engine::general_purpose::STANDARD
            .decode(o["b64"].as_str().unwrap())
            .unwrap(),
        _ => panic!("bad fixture string {j}"),
    }
}

fn read_json(name: &str) -> Json {
    let path = fixtures().join(name);
    let raw = if name.ends_with(".gz") {
        let mut s = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap())
            .read_to_string(&mut s)
            .unwrap();
        s
    } else {
        std::fs::read_to_string(&path).unwrap()
    };
    serde_json::from_str(&raw).unwrap()
}

/// The Drupal 12.0.0-rc1 source tree (`tmp/drupal` of the main checkout).
fn drupal_core() -> Option<PathBuf> {
    rupal_test_support::drupal_core()
}

fn show(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if s.len() > 600 {
        format!("{}...", &s[..s.floor_char_boundary(600)])
    } else {
        s.into_owned()
    }
}

/// Compares one file: decode parity, and encode parity of the decoded value.
/// Returns the failures.
fn check_file(name: &str, raw: &[u8], expected: &Json, failures: &mut Vec<String>) {
    let Some(value) = check_decode(name, raw, expected, failures) else {
        return;
    };
    match encode(&value) {
        Ok(enc) => {
            let want = bytes(&expected["enc"]);
            if enc.as_bytes() != want {
                failures.push(format!(
                    "{name}: encode differs\n--- php\n{}\n--- rust\n{}",
                    show(&want),
                    show(enc.as_bytes())
                ));
            }
        }
        Err(e) => failures.push(format!("{name}: Rust encode error: {e}")),
    }
}

/// Decode parity: the same value as PHP, or an error where PHP throws one.
/// Returns the value when it equals the PHP value.
fn check_decode(
    name: &str,
    raw: &[u8],
    expected: &Json,
    failures: &mut Vec<String>,
) -> Option<Value> {
    let decoded = decode(raw);
    if let Some(err) = expected.get("error") {
        if let Ok(v) = decoded {
            failures.push(format!(
                "{name}: PHP error {err}, Rust gave {}",
                show(&serialize(&v))
            ));
        }
        return None;
    }
    let value = match decoded {
        Ok(v) => v,
        Err(e) => {
            failures.push(format!("{name}: Rust decode error: {e}"));
            return None;
        }
    };
    let ser = serialize(&value);
    let want = bytes(&expected["ser"]);
    if ser != want {
        failures.push(format!(
            "{name}: decode differs\n  php:  {}\n  rust: {}",
            show(&want),
            show(&ser)
        ));
        return None;
    }
    Some(value)
}

fn report(set: &str, total: usize, failures: &[String]) {
    eprintln!("{set}: {}/{total} pass", total - failures.len());
    for f in failures.iter().take(40) {
        eprintln!("{f}\n");
    }
    assert!(failures.is_empty(), "{set}: {} failures", failures.len());
}

fn check_config_export(site: &str) {
    let expected = read_json(&format!("cex-{site}.json"));
    let expected = expected.as_object().unwrap();
    let mut failures = Vec::new();
    for (name, exp) in expected {
        let raw = std::fs::read(fixtures().join(format!("cex-{site}")).join(name)).unwrap();
        check_file(name, &raw, exp, &mut failures);
        // The export file itself is what PHP encode() wrote: decode → encode is byte-identical.
        if let Ok(v) = decode(&raw)
            && let Ok(enc) = encode(&v)
            && enc.as_bytes() != raw
        {
            failures.push(format!("{name}: round trip differs from the export file"));
        }
    }
    report(&format!("config export {site}"), expected.len(), &failures);
}

#[test]
fn config_export_mysql() {
    check_config_export("mysql");
}

#[test]
fn config_export_postgres() {
    check_config_export("postgres");
}

fn check_core(fixture: &str) {
    let Some(core) = drupal_core() else {
        return;
    };
    // PHP's decoded values of every core YAML file: Drupal-derived data that
    // only this oracle test reads (excluded from the standalone repository).
    if rupal_test_support::oracle_fixture(&fixtures().join(fixture)).is_none() {
        return;
    }
    let expected = read_json(fixture);
    let expected = expected.as_object().unwrap();
    let mut failures = Vec::new();
    for (name, exp) in expected {
        let raw = std::fs::read(core.join(name)).unwrap();
        check_file(name, &raw, exp, &mut failures);
    }
    report(fixture, expected.len(), &failures);
}

#[test]
fn core_yml_files() {
    check_core("core-yml.json.gz");
}

#[test]
fn core_test_yml_files() {
    check_core("core-tests-yml.json.gz");
}

#[test]
fn tricky_values() {
    check_values("tricky.json");
}

/// 3000 seeded random values (strings from YAML-relevant characters, nested arrays).
#[test]
fn random_values() {
    check_values("random.json.gz");
}

/// A bigger random run that is not committed:
/// `generate.php random <out.json> <count> <seed>`, then
/// `RUPAL_YAML_EXTRA_VALUES=<out.json> cargo test -p rupal-yaml --test fixtures extra`.
#[test]
fn random_values_extra() {
    if let Ok(path) = std::env::var("RUPAL_YAML_EXTRA_VALUES") {
        check_values(&path);
    }
}

/// PHP value (as `serialize()`) → encode must equal PHP; decode of that output must equal PHP.
fn check_values(fixture: &str) {
    let cases = read_json(fixture);
    let cases = cases.as_array().unwrap();
    let mut failures = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let ser = bytes(&case["ser"]);
        let value = unserialize(&ser).unwrap();
        let want = bytes(&case["enc"]);
        match encode(&value) {
            Ok(enc) if enc.as_bytes() == want => {}
            Ok(enc) => failures.push(format!(
                "case {i} {}: encode differs\n--- php\n{}\n--- rust\n{}",
                show(&ser),
                show(&want),
                show(enc.as_bytes())
            )),
            Err(e) => failures.push(format!("case {i}: encode error {e}")),
        }
        // Decode the PHP output again: the same value as PHP decode() gives.
        match (decode(&want), case.get("dec")) {
            (Ok(v), Some(dec)) if serialize(&v) == bytes(dec) => {}
            (Err(_), None) => {}
            (Ok(v), dec) => failures.push(format!(
                "case {i}: decode of {} differs\n  php:  {}\n  rust: {}",
                show(&want),
                dec.map(|d| show(&bytes(d))).unwrap_or_default(),
                show(&serialize(&v))
            )),
            (Err(e), _) => {
                failures.push(format!("case {i}: decode error {e} for {}", show(&want)));
            }
        }
    }
    report(fixture, cases.len(), &failures);
}

/// 149 hand-written YAML documents for the parser edge cases.
#[test]
fn parser_edge_cases() {
    check_docs("docs.json");
}

/// About 6000 seeded random edits of the edge-case documents and of core config files.
#[test]
fn parser_mutations() {
    check_docs("mutations.json.gz");
}

/// A bigger mutation run that is not committed:
/// `generate.php mutations <out.json> <count> <seed>`, then
/// `RUPAL_YAML_EXTRA_DOCS=<out.json> cargo test -p rupal-yaml --test fixtures extra`.
#[test]
fn parser_mutations_extra() {
    if let Ok(path) = std::env::var("RUPAL_YAML_EXTRA_DOCS") {
        check_docs(&path);
    }
}

/// YAML document → decode must equal PHP decode, or fail where PHP fails.
fn check_docs(fixture: &str) {
    let cases = read_json(fixture);
    let cases = cases.as_array().unwrap();
    let mut failures = Vec::new();
    let mut known = 0;
    for case in cases {
        let yaml = case["yaml"].as_str().unwrap();
        // Known difference: PHP constants need PHP code. Rupal gives an error.
        if yaml.contains("!php/const")
            && decode(yaml.as_bytes())
                .is_err_and(|e| e.message.contains("not supported in Rupal YAML"))
        {
            known += 1;
            continue;
        }
        let name = format!("{yaml:?}");
        check_decode(&name, yaml.as_bytes(), case, &mut failures);
    }
    eprintln!("{fixture}: {known} known differences (!php/const)");
    report(fixture, cases.len() - known, &failures);
}
