//! Golden fixtures from PHP Drupal 12.0.0-rc1 (`fixtures/generate.php`):
//! `renderInIsolation()` output and the bubbled `#cache` and `#attached` of
//! the root, `render()` with placeholders, `Element::children()` order and
//! element info.
// Test helpers use unwrap.
#![allow(clippy::unwrap_used)]

mod common;

use common::{fixture, renderer};
use rupal_php_compat::{ArrayKey, Value};
use rupal_render::php_json::{array_from_json, array_to_json, value_from_json};
use rupal_render::{Element, ElementInfoManager, RenderContext};
use serde_json::{Value as Json, json};

fn cache_json(el: &Element) -> Json {
    el.cache
        .as_ref()
        .map(|c| array_to_json(&c.to_php()))
        .unwrap_or(Json::Null)
}

fn attached_json(el: &Element) -> Json {
    el.attached
        .as_ref()
        .map(array_to_json)
        .unwrap_or(Json::Null)
}

#[tokio::test]
async fn render_in_isolation_matches_php() {
    let r = renderer();
    let cases = fixture("render_cases.json");
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 150, "{} cases", cases.len());
    let mut failures = Vec::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        if let Some(e) = case.get("exception") {
            failures.push(format!("{name}: PHP exception {e}"));
            continue;
        }
        let mut el = Element::from_php(&array_from_json(&case["input"]).unwrap()).unwrap();
        let out = match r.render_in_isolation(&mut el).await {
            Ok(o) => o,
            Err(e) => {
                failures.push(format!("{name}: error {e}"));
                continue;
            }
        };
        let expected = case["output"].as_str().unwrap();
        if out != expected {
            failures.push(format!(
                "{name}: output\n  php:  {expected:?}\n  rust: {out:?}"
            ));
        }
        if cache_json(&el) != case["cache"] {
            failures.push(format!(
                "{name}: #cache\n  php:  {}\n  rust: {}",
                case["cache"],
                cache_json(&el)
            ));
        }
        if attached_json(&el) != case["attached"] {
            failures.push(format!(
                "{name}: #attached\n  php:  {}\n  rust: {}",
                case["attached"],
                attached_json(&el)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[tokio::test]
async fn render_with_placeholders_matches_php() {
    let r = renderer();
    let cases = fixture("render_partial.json");
    let mut failures = Vec::new();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut el = Element::from_php(&array_from_json(&case["input"]).unwrap()).unwrap();
        let mut ctx = RenderContext::new();
        let out = r.render(&mut el, &mut ctx).await.unwrap();
        if out != case["output"].as_str().unwrap() {
            failures.push(format!(
                "{name}: output\n  php:  {}\n  rust: {out:?}",
                case["output"]
            ));
        }
        if attached_json(&el) != case["attached"] {
            failures.push(format!(
                "{name}: #attached\n  php:  {}\n  rust: {}",
                case["attached"],
                attached_json(&el)
            ));
        }
        if cache_json(&el) != case["cache"] {
            failures.push(format!(
                "{name}: #cache\n  php:  {}\n  rust: {}",
                case["cache"],
                cache_json(&el)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn children_order_matches_php() {
    let cases = fixture("children_order.json");
    for case in cases.as_array().unwrap() {
        let mut php = json!({"#markup": "x"});
        for (i, w) in case["weights"].as_array().unwrap().iter().enumerate() {
            php[format!("k{i}")] = if w.is_null() {
                json!([])
            } else {
                json!({"#weight": w})
            };
        }
        let mut el = Element::from_php(&array_from_json(&php).unwrap()).unwrap();
        let keys: Vec<String> = el
            .child_keys(case["sort"].as_bool().unwrap())
            .into_iter()
            .map(|k| match k {
                ArrayKey::Str(s) => String::from_utf8(s).unwrap(),
                ArrayKey::Int(i) => i.to_string(),
            })
            .collect();
        let expected: Vec<String> = case["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(keys, expected, "weights {}", case["weights"]);
        assert_eq!(
            el.sorted.map(Json::Bool).unwrap_or(Json::Null),
            case["sorted"],
            "weights {}",
            case["weights"]
        );
    }
}

#[test]
fn element_info_matches_php() {
    let info = fixture("element_info.json");
    let m = ElementInfoManager::with_core();
    for (type_, expected) in info.as_object().unwrap() {
        let got = array_to_json(&m.get_info(type_));
        assert_eq!(got, expected["core"], "element info of {type_}");
        // Same key order as PHP (`$element += $info` keeps it).
        let got_keys: Vec<&String> = got.as_object().unwrap().keys().collect();
        let php_keys: Vec<&String> = expected["core"].as_object().unwrap().keys().collect();
        assert_eq!(got_keys, php_keys, "key order of {type_}");
    }
}

#[test]
fn php_json_round_trip() {
    let cases = fixture("render_cases.json");
    for case in cases.as_array().unwrap() {
        let v = value_from_json(&case["input"]);
        let Value::Array(a) = &v else { panic!() };
        assert_eq!(array_to_json(a), case["input"], "{}", case["name"]);
    }
}
