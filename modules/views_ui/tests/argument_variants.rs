//! the options forms of the argument
//! plugins of revision 10 are `node_nid`'s form with their class, summary
//! label and trailing options (`handler_options::argument`). PHP's forms
//! (the sentinel dump of `fixtures/options_forms.php`) differ from
//! `node_nid`'s in the places `fixtures/argument_variants.json` lists
//! (`fixtures/argument_variants.py`); Rupal's derived forms must differ in
//! exactly the same places with the same values.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_module_views_ui::handler_options::argument::form_entry;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::Value as J;

fn key(k: &ArrayKey) -> String {
    match k {
        ArrayKey::Int(i) => i.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

/// A PHP list (keys 0..n).
fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i64::try_from(i).unwrap()))
}

/// `argument_variants.py`'s `diff()` on PHP values.
fn diff(x: &Value, y: &Value, path: &str, out: &mut Vec<(String, String, Value)>) {
    match (x, y) {
        (Value::Array(a), Value::Array(b)) if !(is_list(a) && is_list(b)) || a.len() == b.len() => {
            let mut keys: Vec<ArrayKey> = a.iter().map(|(k, _)| k.clone()).collect();
            keys.extend(
                b.iter()
                    .map(|(k, _)| k.clone())
                    .filter(|k| !a.contains_key(k.clone())),
            );
            for k in keys {
                let p = format!("{path}/{}", key(&k));
                match (a.get(k.clone()), b.get(k.clone())) {
                    (None, Some(v)) => out.push(("+".into(), p, v.clone())),
                    (Some(_), None) => out.push(("-".into(), p, Value::Null)),
                    (Some(v), Some(w)) => diff(v, w, &p, out),
                    (None, None) => {}
                }
            }
        }
        _ if x == y => {}
        _ => out.push(("~".into(), path.to_owned(), y.clone())),
    }
}

#[test]
fn derived_argument_forms_differ_from_node_nid_like_php() {
    let fixture: serde_json::Map<String, J> =
        serde_json::from_str(include_str!("fixtures/argument_variants.json")).unwrap();
    let base = Value::Array(form_entry("node_nid").unwrap());
    let mut checked = 0;
    for (plugin, php) in &fixture {
        let derived = Value::Array(form_entry(plugin).unwrap_or_else(|| panic!("{plugin}")));
        let mut ours = Vec::new();
        diff(&base, &derived, "", &mut ours);
        let php: Vec<(String, String, Value)> = php
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                (
                    d[0].as_str().unwrap().to_owned(),
                    d[1].as_str().unwrap().to_owned(),
                    rupal_typed_data::php::from_json(&d[2]),
                )
            })
            .collect();
        assert_eq!(ours, php, "{plugin}");
        checked += php.len();
    }
    assert_eq!(fixture.len(), 12);
    eprintln!(
        "{} plugins, {checked}/{checked} differences equal",
        fixture.len()
    );
}
