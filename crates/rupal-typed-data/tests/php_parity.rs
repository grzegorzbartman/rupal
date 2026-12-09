//! Parity with PHP Drupal 12.0.0-rc1 (`tests/fixtures/typed_data.json`,
//! made by `tests/fixtures/typed_data.sh`): data types, casts and the
//! violations of typed data validation.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_typed_data::php::{from_json, to_json};
use rupal_typed_data::{
    DataDefinition, DataTypeKind, NoEnvironment, TypedDataManager, data_types, validate,
};
use serde_json::Value as J;

fn fixture() -> J {
    let raw = include_str!("fixtures/typed_data.json");
    serde_json::from_str(raw).unwrap()
}

#[test]
fn core_data_types_match_php() {
    let f = fixture();
    let rust: Vec<_> = data_types();
    let mut checked = 0;
    for t in f["data_types"].as_array().unwrap() {
        let id = t["id"].as_str().unwrap();
        if id.contains(':') || matches!(id, "entity" | "entity_reference" | "layout_section") {
            continue; // rupal-entity and layout_builder (not ported)
        }
        let r = rust
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("data type {id} missing"));
        assert_eq!(
            matches!(r.kind, DataTypeKind::Primitive(_)),
            t["primitive"].as_bool().unwrap(),
            "{id} primitive"
        );
        assert_eq!(
            matches!(r.kind, DataTypeKind::List),
            t["list"].as_bool().unwrap(),
            "{id}"
        );
        assert_eq!(
            matches!(r.kind, DataTypeKind::Complex),
            t["complex"].as_bool().unwrap(),
            "{id}"
        );
        assert_eq!(
            to_json(&Value::Array((r.constraints)())),
            normalize(&t["constraints"]),
            "{id}"
        );
        assert_eq!(r.provider, t["provider"].as_str().unwrap(), "{id}");
        checked += 1;
    }
    assert_eq!(checked, 20);
}

/// PHP `[]` and `{}` are the same empty array.
fn normalize(v: &J) -> J {
    match v {
        J::Object(m) if m.is_empty() => J::Array(Vec::new()),
        J::Object(m) => J::Object(m.iter().map(|(k, v)| (k.clone(), normalize(v))).collect()),
        J::Array(a) => J::Array(a.iter().map(normalize).collect()),
        other => other.clone(),
    }
}

#[test]
fn casts_match_php() {
    let f = fixture();
    let mut n = 0;
    for case in f["casts"].as_array().unwrap() {
        let ty = case["type"].as_str().unwrap();
        let def = DataDefinition::create(ty);
        let value = from_json(&case["value"]);
        let data = TypedDataManager::create(&def, value).unwrap();
        assert_eq!(
            to_json(&data.casted_value()),
            case["casted"],
            "getCastedValue {ty} {}",
            case["value"]
        );
        assert_eq!(
            data.string(),
            case["string"].as_str().unwrap(),
            "getString {ty} {}",
            case["value"]
        );
        n += 1;
    }
    assert_eq!(n, 348);
}

fn constraints_of(v: &J) -> PhpArray {
    match from_json(v) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

fn add_constraints(mut def: DataDefinition, constraints: &PhpArray) -> DataDefinition {
    for (k, v) in constraints.iter() {
        let ArrayKey::Str(name) = k else {
            panic!("constraint name")
        };
        def = def.constraint(&String::from_utf8_lossy(name), v.clone());
    }
    def
}

fn options(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

#[test]
fn validations_match_php() {
    let f = fixture();
    let mut failures = Vec::new();
    let mut n = 0;
    for case in f["validations"].as_array().unwrap() {
        let kind = case["kind"].as_str().unwrap();
        let def = match kind {
            "data" => add_constraints(
                DataDefinition::create(case["type"].as_str().unwrap())
                    .required(case["required"].as_bool().unwrap()),
                &constraints_of(&case["constraints"]),
            ),
            "list" => {
                let item = add_constraints(
                    DataDefinition::create(case["type"].as_str().unwrap()),
                    &constraints_of(&case["item_constraints"]),
                );
                add_constraints(
                    DataDefinition::list_of(item).required(case["required"].as_bool().unwrap()),
                    &constraints_of(&case["constraints"]),
                )
            }
            _ => DataDefinition::map()
                .property(
                    "name",
                    DataDefinition::create("string")
                        .required(true)
                        .constraint("Length", options(&[("max", Value::Int(2))])),
                )
                .property(
                    "age",
                    DataDefinition::create("integer").constraint(
                        "Range",
                        options(&[("min", Value::Int(0)), ("max", Value::Int(150))]),
                    ),
                ),
        };
        let value = from_json(&case["value"]);
        let result = TypedDataManager::create(&def, value)
            .map_err(|e| e.to_string())
            .and_then(|data| validate(&data, &NoEnvironment).map_err(|e| e.0));
        let expected_exception = case.get("exception").and_then(J::as_str);
        match (result, expected_exception) {
            (Err(_), Some(_)) => {}
            (Ok(report), None) => {
                let got: Vec<(String, String)> = report
                    .violations
                    .iter()
                    .map(|v| (v.property_path.clone(), v.message.clone()))
                    .collect();
                let want: Vec<(String, String)> = case["violations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| {
                        (
                            v["path"].as_str().unwrap().to_owned(),
                            v["message"].as_str().unwrap().to_owned(),
                        )
                    })
                    .collect();
                if got != want {
                    failures.push(format!("{case}\n  rust: {got:?}"));
                }
            }
            (got, want) => {
                failures.push(format!("{case}\n  rust: {got:?}, php exception: {want:?}"))
            }
        }
        n += 1;
    }
    assert_eq!(n, 607);
    assert!(
        failures.is_empty(),
        "{} of {n} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
