//! the options forms of the views field
//! plugins (`handler_options::field`) against PHP's
//! `$handler->buildOptionsForm()` (`fixtures/field_forms.php` on the views
//! plugins scratch site, `fixtures/field_forms.py`).
//!
//! The `standard` plugin's form (FieldPluginBase alone) must equal PHP's
//! whole; every other case must differ from Rupal's `standard` form in
//! exactly the places, with the values, that PHP's differs from PHP's, and
//! keep PHP's order of the top-level keys. Markup is compared as
//! `{"$markup": text}`; a `#default_value` that PHP holds as markup (an
//! option default from `t()`) compares as its text; callables compare by
//! method name.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_form::FormState;
use rupal_module_views_ui::edit::EditSite;
use rupal_module_views_ui::form_base::FormKey;
use rupal_module_views_ui::handler_options::{Cx, Handler};
use rupal_module_views_ui::summary::Display;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::{Map, Value as J, json};

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/field_forms.json")).unwrap()
}

fn php(v: &J) -> Value {
    rupal_typed_data::php::from_json(v)
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i64::try_from(i).unwrap()))
}

/// A Rupal form value as the fixture writes PHP's.
fn norm(v: &Value, key: &str) -> J {
    if let Some(text) = rupal_render::markup::value_as_markup(v) {
        return if key == "#default_value" {
            J::String(text.to_owned())
        } else {
            json!({"$markup": text})
        };
    }
    match v {
        Value::Null => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Int(i) => json!(i),
        Value::Float(f) => json!(f),
        Value::String(_) => {
            let s = rupal_form::php::to_str(v);
            match s.rsplit_once("::") {
                Some((class, method)) if class.contains('\\') => J::String(format!("::{method}")),
                _ => J::String(s),
            }
        }
        Value::Array(a) if is_list(a) && !a.is_empty() => {
            J::Array(a.iter().map(|(_, x)| norm(x, "")).collect())
        }
        Value::Array(a) if a.is_empty() => J::Array(Vec::new()),
        Value::Array(a) => {
            let mut m = Map::new();
            for (k, x) in a.iter() {
                let k = rupal_form::php::key_str(k);
                let mut n = norm(x, &k);
                if k == "timezone"
                    && let J::Object(tz) = &mut n
                    && tz.contains_key("#options")
                {
                    tz.insert("#options".into(), J::String("$timezones".into()));
                }
                m.insert(k, n);
            }
            J::Object(m)
        }
        other => panic!("unexpected value {other:?}"),
    }
}

/// The PHP side: a `#default_value` that is `{"$markup": text}` is its text.
fn php_norm(v: &J, key: &str) -> J {
    match v {
        J::Object(m) if key == "#default_value" && m.len() == 1 && m.contains_key("$markup") => {
            m["$markup"].clone()
        }
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), php_norm(x, k))).collect()),
        J::Array(l) => J::Array(l.iter().map(|x| php_norm(x, "")).collect()),
        other => other.clone(),
    }
}

/// `field_forms.py`'s `diff()`.
fn diff(x: &J, y: &J, path: &str, out: &mut Vec<J>) {
    match (x, y) {
        (J::Object(a), J::Object(b)) => {
            for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                let p = format!("{path}/{k}");
                match (a.get(k), b.get(k)) {
                    (None, Some(v)) => out.push(json!(["+", p, v])),
                    (Some(_), None) => out.push(json!(["-", p, null])),
                    (Some(v), Some(w)) => diff(v, w, &p, out),
                    (None, None) => {}
                }
            }
        }
        (J::Array(a), J::Array(b)) if a.len() == b.len() => {
            for (i, (v, w)) in a.iter().zip(b).enumerate() {
                diff(v, w, &format!("{path}/{i}"), out);
            }
        }
        _ if x == y => {}
        _ => out.push(json!(["~", path, y])),
    }
}

fn site(facts: &J) -> EditSite {
    let mut site = EditSite::default();
    for (k, v) in facts["rewrite_elements"].as_object().unwrap() {
        site.rewrite_elements
            .push((k.clone(), v.as_str().unwrap().to_owned()));
    }
    for f in facts["date_formats"].as_array().unwrap() {
        site.date_formats.push((
            f[0].as_str().unwrap().to_owned(),
            f[1].as_str().unwrap().to_owned(),
            f[2].as_str().unwrap().to_owned(),
        ));
    }
    site.request_time = facts["request_time"].as_i64().unwrap();
    site.timezone = facts["timezone"].as_str().unwrap().to_owned();
    site
}

/// Rupal's form of a case: `Handler::new()` on the item, the views data
/// definition's facts (`float`, `format`), `build_options_form()`.
fn build(view: &PhpArray, site: &EditSite, item: &J, definition: &J) -> J {
    let Value::Array(item) = php(item) else {
        panic!()
    };
    let mut h = Handler::new("field", &item, true).unwrap_or_else(|e| panic!("{e}"));
    if let J::Object(d) = definition {
        for (k, v) in d {
            if k != "id" {
                h.facts.insert(k.as_str(), php(v));
            }
        }
    }
    let display = Display::new(view, "page_1").unwrap();
    let id = rupal_form::php::str_of(&item, "id");
    let key = FormKey::new("handler", "page_1", "field", &id);
    let cx = Cx {
        display: &display,
        key: &key,
        view_id: "content",
        site,
        ajax: false,
    };
    let mut form = PhpArray::new();
    let mut state = FormState::default();
    h.build_options_form(&mut form, &mut state, &cx)
        .unwrap_or_else(|e| panic!("{id}: {e}"));
    norm(&Value::Array(form), "")
}

#[test]
fn field_plugin_options_forms_equal_php() {
    let f = fixture();
    let Value::Array(view) = php(&f["facts"]["view"]) else {
        panic!()
    };
    let site = site(&f["facts"]);
    // The time zone options of the `date` plugin.
    let mut zones = PhpArray::new();
    zones.insert(
        "",
        rupal_form::php::t("- Default site/user timezone -", &[]),
    );
    for (k, v) in rupal_form::timezone::options_list_by_region(false).iter() {
        zones.insert(k.clone(), v.clone());
    }
    let mut zone_diff = Vec::new();
    diff(
        &php_norm(&f["timezones"], ""),
        &norm(&Value::Array(zones), ""),
        "",
        &mut zone_diff,
    );
    assert!(zone_diff.is_empty(), "time zones: {zone_diff:?}");
    let standard_item = json!({"id": "title", "table": "node_field_data", "field": "title", "plugin_id": "standard"});
    let ours_standard = build(&view, &site, &standard_item, &J::Null);
    let php_standard = php_norm(&f["standard"], "");
    let mut whole = Vec::new();
    diff(&php_standard, &ours_standard, "", &mut whole);
    assert!(
        whole.is_empty(),
        "standard: {}",
        serde_json::to_string(&whole).unwrap()
    );
    let mut checked = 0;
    let mut bad = Vec::new();
    for (name, case) in f["cases"].as_object().unwrap() {
        let ours = build(&view, &site, &case["item"], &case["definition"]);
        let mut d = Vec::new();
        diff(&ours_standard, &ours, "", &mut d);
        let want: Vec<J> = case["diff"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                // A markup `#default_value` of the standard form: PHP's diff
                // went into `$markup`.
                let mut x = php_norm(x, "");
                if let Some(p) = x[1]
                    .as_str()
                    .and_then(|p| p.strip_suffix("/#default_value/$markup"))
                {
                    x[1] = J::String(format!("{p}/#default_value"));
                }
                x
            })
            .collect();
        let keys: Vec<String> = ours.as_object().unwrap().keys().cloned().collect();
        let want_keys: Vec<String> = case["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap().to_owned())
            .collect();
        if d != want || keys != want_keys {
            bad.push(format!(
                "{name}:\n ours {}\n php  {}\n keys {keys:?}\n php  {want_keys:?}",
                serde_json::to_string(&d).unwrap(),
                serde_json::to_string(&want).unwrap()
            ));
        }
        checked += want.len();
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    eprintln!(
        "standard form equal; {} cases, {checked}/{checked} differences equal",
        f["cases"].as_object().unwrap().len()
    );
}
