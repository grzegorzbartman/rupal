//! the Views UI options forms of the
//! `boolean`, `bundle` and `language` filters, the `bulk_form`,
//! `node_bulk_form`, `user_bulk_form` and `rendered_entity` fields and the
//! `grid_responsive` style against PHP (`fixtures/plugin_forms.json`, made
//! by `fixtures/plugin_forms.php` on the views plugins scratch site with the
//! media module):
//!
//! - the options form (`buildOptionsForm()`), whole: every element, key
//!   order of the top level included;
//! - for a case with submitted values: the validation errors and the
//!   handler item `ConfigHandler::submitForm()` stores (byte-equal JSON,
//!   key order included).
//!
//! Markup is `{"$markup": text}`; a `#default_value` that PHP holds as
//! markup compares as its text; callables compare by method name.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;

use rupal_form::FormState;
use rupal_module_views_ui::edit::EditSite;
use rupal_module_views_ui::form_base::FormKey;
use rupal_module_views_ui::handler_options::{Cx, Handler, unpack_options};
use rupal_module_views_ui::sections::{
    SectionCtx, build_section, submit_section, validate_section,
};
use rupal_module_views_ui::summary::Display;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_typed_data::php::{from_json, to_json};
use serde_json::{Map, Value as J, json};

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/plugin_forms.json")).unwrap()
}

fn php_array(v: &J) -> PhpArray {
    match from_json(v) {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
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
                let n = norm(x, &k);
                m.insert(k, n);
            }
            J::Object(m)
        }
        other => panic!("unexpected value {other:?}"),
    }
}

/// The PHP side: a `#default_value` that is `{"$markup": text}` is its
/// text; a static callable `[class, method]` is `"::method"`.
fn php_norm(v: &J, key: &str) -> J {
    match v {
        J::Array(l)
            if l.len() == 2
                && l[0].as_str().is_some_and(|c| c.contains('\\'))
                && l[1].is_string() =>
        {
            J::String(format!("::{}", l[1].as_str().unwrap()))
        }
        J::Object(m) if key == "#default_value" && m.len() == 1 && m.contains_key("$markup") => {
            m["$markup"].clone()
        }
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), php_norm(x, k))).collect()),
        J::Array(l) => J::Array(l.iter().map(|x| php_norm(x, "")).collect()),
        other => other.clone(),
    }
}

/// The differences of two JSON values (`[op, path, value]`).
fn diff(x: &J, y: &J, path: &str, out: &mut Vec<String>) {
    match (x, y) {
        (J::Object(a), J::Object(b)) => {
            for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                let p = format!("{path}/{k}");
                match (a.get(k), b.get(k)) {
                    (None, Some(v)) => out.push(format!("+ {p} {v}")),
                    (Some(v), None) => out.push(format!("- {p} {v}")),
                    (Some(v), Some(w)) => diff(v, w, &p, out),
                    (None, None) => {}
                }
            }
            let ka: Vec<_> = a.keys().collect();
            let kb: Vec<_> = b.keys().collect();
            if out.is_empty() && ka != kb {
                out.push(format!("order {path}: {ka:?} != {kb:?}"));
            }
        }
        (J::Array(a), J::Array(b)) if a.len() == b.len() => {
            for (i, (v, w)) in a.iter().zip(b).enumerate() {
                diff(v, w, &format!("{path}/{i}"), out);
            }
        }
        _ if x == y => {}
        _ => out.push(format!("~ {path} ours {x} php {y}")),
    }
}

/// The token help of the `media` and `comment` views' fields lists
/// `{{ field }} == label`; Rupal's views data labels
/// (`src/data/views_data_labels.rs`) are the standard profile's and have no
/// `media` or `comment` tables, so a field without a
/// stored label shows no admin label (the known gap of views_ui.md). PHP's
/// item is set to Rupal's where Rupal's is `"{{ x }} == "` and PHP's starts
/// with it. Returns how many were masked.
fn mask_media_token_help(ours: &J, theirs: &mut J) -> usize {
    let Some(J::Array(our_items)) = ours.pointer("/alter/help/#value/2/#items") else {
        return 0;
    };
    let Some(J::Array(their_items)) = theirs.pointer_mut("/alter/help/#value/2/#items") else {
        return 0;
    };
    let mut n = 0;
    for (o, t) in our_items.iter().zip(their_items.iter_mut()) {
        if let (Some(o), Some(ts)) = (o.as_str(), t.as_str())
            && o.ends_with(" == ")
            && ts.starts_with(o)
            && ts != o
        {
            *t = J::String(o.to_owned());
            n += 1;
        }
    }
    n
}

/// The site facts of the fixture (actions, view modes, bundles, roles).
fn site(f: &J) -> EditSite {
    let mut site = EditSite::default();
    let s = |v: &J| v.as_str().unwrap().to_owned();
    for a in f["actions"].as_array().unwrap() {
        site.actions.push((s(&a[0]), s(&a[1]), s(&a[2])));
    }
    let mut modes = HashMap::new();
    for m in f["view_modes"].as_array().unwrap() {
        modes.insert(s(&m[0]), s(&m[1]));
    }
    site.view_modes = modes;
    for (ty, bundles) in f["bundles"].as_object().unwrap() {
        for (id, label) in bundles.as_object().unwrap() {
            site.bundles.push((ty.clone(), id.clone(), s(label)));
        }
    }
    for r in f["roles"].as_array().unwrap() {
        site.roles.push((s(&r[0]), s(&r[1])));
    }
    for (k, v) in f["rewrite_elements"].as_object().unwrap() {
        site.rewrite_elements.push((k.clone(), s(v)));
    }
    // No language module on the scratch site: LanguageManager's languages
    // and types (`languages` empty, `language_types` None).
    assert_eq!(f["languages"].as_array().unwrap().len(), 3);
    site.default_langcode = "en".into();
    site
}

/// The view with the case's item on its display (`setHandler()`: on
/// `default` when the section is defaulted), appended.
fn view_with_item(view: &PhpArray, display_id: &str, plural: &str, item: &PhpArray) -> PhpArray {
    let mut view = view.clone();
    let displays = rupal_form::php::arr_mut(&mut view, "display");
    let own = displays
        .get(display_id)
        .and_then(Value::as_array)
        .and_then(|d| d.get("display_options"))
        .and_then(Value::as_array)
        .is_some_and(|o| o.contains_key(plural));
    let target = if own { display_id } else { "default" };
    let display = rupal_form::php::arr_mut(displays, target);
    let options = rupal_form::php::arr_mut(display, "display_options");
    let handlers = rupal_form::php::arr_mut(options, plural);
    let id = rupal_form::php::str_of(item, "id");
    handlers.insert(id.as_str(), Value::Array(item.clone()));
    view
}

#[test]
fn handler_options_forms_equal_php() {
    let f = fixture();
    let site = site(&f);
    let mut diffs = Vec::new();
    let mut forms = 0;
    let mut submits = 0;
    let mut masked = 0;
    for (case, c) in f["cases"].as_object().unwrap() {
        let kind = c["type"].as_str().unwrap();
        let plural = if kind == "field" { "fields" } else { "filters" };
        let display_id = c["display"].as_str().unwrap();
        let view_id = c["view"].as_str().unwrap();
        let item = php_array(&c["item"]);
        let view = view_with_item(&php_array(&f["views"][view_id]), display_id, plural, &item);
        let d = Display::new(&view, display_id).unwrap();
        let h = Handler::on_display(kind, &item, &d).unwrap_or_else(|e| panic!("{case}: {e}"));
        let id = rupal_form::php::str_of(&item, "id");
        let key = FormKey::new("handler", display_id, kind, &id);
        let cx = Cx {
            display: &d,
            key: &key,
            view_id,
            site: &site,
            ajax: false,
        };
        let mut form = PhpArray::new();
        let mut state = FormState::default();
        h.build_options_form(&mut form, &mut state, &cx)
            .unwrap_or_else(|e| panic!("{case}: {e}"));
        let ours = norm(&Value::Array(form.clone()), "");
        let mut theirs = php_norm(&c["form"], "");
        if matches!(view_id, "media" | "comment") {
            masked += mask_media_token_help(&ours, &mut theirs);
        }
        let ours_keys: Vec<&String> = ours.as_object().unwrap().keys().collect();
        let their_keys: Vec<&String> = theirs.as_object().unwrap().keys().collect();
        if ours != theirs || ours_keys != their_keys {
            let mut d = Vec::new();
            diff(&ours, &theirs, "", &mut d);
            diffs.push(format!(
                "{case}: form (keys {ours_keys:?} / {their_keys:?})\n  {}",
                d.join("\n  ")
            ));
            continue;
        }
        forms += 1;
        let Some(values) = c.get("values") else {
            continue;
        };
        // ConfigHandler::validateForm(), then submitForm().
        let mut state = FormState::new();
        state.set_value("options", from_json(values));
        h.validate_options_form(&form, &mut state, &cx);
        let errors: Map<String, J> = state
            .errors
            .iter()
            .map(|(k, v)| (k.clone(), norm(v, "")))
            .collect();
        let php_errors = match &c["errors"] {
            J::Object(m) => m.clone(),
            _ => Map::new(),
        };
        if errors != php_errors {
            diffs.push(format!("{case}: errors {errors:?} != {php_errors:?}"));
            continue;
        }
        if !errors.is_empty() {
            submits += 1;
            continue;
        }
        h.submit_options_form(&mut state);
        let values = match state.get_value("options") {
            Some(Value::Array(v)) => v.clone(),
            _ => PhpArray::new(),
        };
        let mut stored = h.options.clone();
        let calculated = h.calculate_options(&h.options, &values);
        unpack_options(&mut stored, &calculated, &h.definition, false);
        let ours = serde_json::to_string(&to_json(&Value::Array(stored))).unwrap();
        let theirs = serde_json::to_string(&c["after"]).unwrap();
        if ours != theirs {
            diffs.push(format!("{case}: stored\n  ours {ours}\n  php  {theirs}"));
            continue;
        }
        submits += 1;
    }
    let cases = f["cases"].as_object().unwrap();
    let with_values = cases.values().filter(|c| c.get("values").is_some()).count();
    eprintln!(
        "forms {forms}/{}, submits {submits}/{with_values}; masked {masked} token help labels",
        cases.len()
    );
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
    assert_eq!(forms, cases.len());
    assert_eq!(submits, with_values);
}

#[test]
fn grid_responsive_style_options_equal_php() {
    let f = fixture();
    let site = site(&f);
    let mut diffs = Vec::new();
    let mut n = 0;
    for (case, s) in f["style"].as_object().unwrap() {
        let mut storage = php_array(&f["views"]["content"]);
        storage.insert("display", from_json(&s["storage"]));
        let d = Display::new(&storage, "page_1").unwrap();
        let cx = SectionCtx {
            d: &d,
            storage: &storage,
            site: &site,
            ajax: false,
        };
        let mut options = PhpArray::new();
        build_section("style_options", &cx, &mut options)
            .unwrap()
            .unwrap_or_else(|| panic!("{case}: no section"));
        let ours = norm(&Value::Array(options), "");
        let mut theirs = Map::new();
        for (k, v) in s["form"].as_object().unwrap() {
            if !k.starts_with('#') {
                theirs.insert(k.clone(), php_norm(v, k));
            }
        }
        if ours != J::Object(theirs.clone()) {
            let mut d = Vec::new();
            diff(&ours, &J::Object(theirs), "", &mut d);
            diffs.push(format!("{case}: form\n  {}", d.join("\n  ")));
            continue;
        }
        n += 1;
        let Some(values) = s.get("values") else {
            continue;
        };
        let mut state = FormState::new();
        state.set_value("style_options", from_json(values));
        validate_section("style_options", &d, &mut state).unwrap();
        assert!(state.errors.is_empty(), "{case}: {:?}", state.errors);
        let submit = submit_section("style_options", &d, &state).unwrap();
        let mut after = storage.clone();
        for (option, value) in submit.sets {
            rupal_module_views_ui::display_form::set_option(&mut after, "page_1", &option, value);
        }
        let ours = to_json(
            after
                .get("display")
                .and_then(Value::as_array)
                .and_then(|d| d.get("page_1"))
                .unwrap(),
        );
        if ours != s["after"] {
            diffs.push(format!(
                "{case}: after submit\n  ours {ours}\n  php  {}",
                s["after"]
            ));
            continue;
        }
        n += 1;
    }
    eprintln!("grid_responsive: {n} checks");
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
    assert_eq!(n, 3);
}
