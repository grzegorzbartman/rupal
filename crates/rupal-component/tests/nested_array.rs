// Integration test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, cases, error_class, load, php};
use rupal_component::nested_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::Value as J;

fn parents(v: &J) -> Vec<ArrayKey> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            J::Number(n) => ArrayKey::Int(n.as_i64().unwrap()),
            J::String(s) => ArrayKey::str(s),
            other => panic!("{other}"),
        })
        .collect()
}

fn array(v: &J) -> PhpArray {
    match php(v) {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
}

#[test]
fn get_value_and_key_exists() {
    let f = load("nested_array");
    let mut r = Report::new("NestedArray::getValue");
    for c in cases(&f, "get_value") {
        let a = php(&c["array"]);
        let p = parents(&c["parents"]);
        let want = c["key_exists"].as_bool().unwrap().then(|| php(&c["out"]));
        r.check((&a, &p), nested_array::get_value(&a, &p).cloned(), want);
    }
    r.finish();
    let mut r = Report::new("NestedArray::keyExists");
    for c in cases(&f, "key_exists") {
        let a = php(&c["array"]);
        let p = parents(&c["parents"]);
        r.check(
            (&a, &p),
            nested_array::key_exists(&a, &p),
            c["out"].as_bool().unwrap(),
        );
    }
    r.finish();
}

#[test]
fn set_value() {
    let f = load("nested_array");
    let mut r = Report::new("NestedArray::setValue");
    for c in cases(&f, "set_value") {
        let mut a = php(&c["array"]);
        let p = parents(&c["parents"]);
        let force = c["force"].as_bool().unwrap();
        let result = nested_array::set_value(&mut a, &p, php(&c["value"]), force);
        let got = match result {
            Ok(()) => Ok(a),
            Err(_) => Err("LogicException".to_owned()),
        };
        let want = match error_class(&c["out"]) {
            Some(e) => Err(e.to_owned()),
            None => Ok(php(&c["out"])),
        };
        r.check((&c["array"], &p, force), got, want);
    }
    r.finish();
}

#[test]
fn unset_value() {
    let f = load("nested_array");
    let mut r = Report::new("NestedArray::unsetValue");
    for c in cases(&f, "unset_value") {
        let mut a = php(&c["array"]);
        let p = parents(&c["parents"]);
        let existed = nested_array::unset_value(&mut a, &p);
        r.check(
            (&c["array"], &p),
            (a, existed),
            (php(&c["out"]), c["key_existed"].as_bool().unwrap()),
        );
    }
    r.finish();
}

#[test]
fn merge_deep_array() {
    let f = load("nested_array");
    let mut r = Report::new("NestedArray::mergeDeepArray");
    for c in cases(&f, "merge_deep_array") {
        let arrays: Vec<PhpArray> = array(&c["arrays"])
            .into_iter()
            .map(|(_, v)| match v {
                Value::Array(a) => a,
                other => panic!("{other:?}"),
            })
            .collect();
        let pk = c["preserve_integer_keys"].as_bool().unwrap();
        r.check(
            (&arrays, pk),
            nested_array::merge_deep_array(&arrays, pk),
            array(&c["out"]),
        );
        if !pk {
            assert_eq!(
                nested_array::merge_deep(&arrays),
                nested_array::merge_deep_array(&arrays, false)
            );
        }
    }
    r.finish();
}

#[test]
fn filter() {
    let f = load("nested_array");
    let mut r = Report::new("NestedArray::filter");
    let empty_string = |v: &Value| *v == Value::str("");
    let array_or_3 = |v: &Value| matches!(v, Value::Array(_)) || *v == Value::Int(3);
    for c in cases(&f, "filter") {
        let a = array(&c["array"]);
        r.check(&a, nested_array::filter(&a, None), array(&c["out"]));
        r.check(
            &a,
            nested_array::filter(&a, Some(&empty_string)),
            array(&c["out_empty_string"]),
        );
        r.check(
            &a,
            nested_array::filter(&a, Some(&array_or_3)),
            array(&c["out_array_or_3"]),
        );
    }
    r.finish();
}
