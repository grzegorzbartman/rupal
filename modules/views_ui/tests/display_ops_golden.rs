//! the display operations and display
//! sections of the Views UI against PHP (`fixtures/display_ops.json`, made
//! by `fixtures/display_ops.php` on a standard scratch site):
//!
//! - "Add Feed" and "Duplicate as <type>": the new display in the view's
//!   values (byte-equal JSON, key order included) and the display the save
//!   writes (`init_display_extenders`, `add_cache_metadata`);
//! - the display plugins' option definitions (`defineOptions()`);
//! - the machine name and attachment sections: the form elements, the title,
//!   the validation errors and the display after the submit;
//! - the edit page's option summaries of attachment displays.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_form::FormState;
use rupal_module_views_ui::display_ops::{defined_options, duplicate_display_as, new_display};
use rupal_module_views_ui::edit::EditSite;
use rupal_module_views_ui::sections::{
    SectionCtx, build_section, submit_section, validate_section,
};
use rupal_module_views_ui::summary::{Display, SummaryContext, options_summary};
use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::php::{from_json, to_json};
use serde_json::{Map, Value as J, json};

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/display_ops.json")).unwrap()
}

fn php_array(v: &J) -> PhpArray {
    match from_json(v) {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
}

/// A Rupal form value as the fixture writes PHP's (markup as
/// `{"$markup": text}`).
fn norm(v: &Value) -> J {
    if let Some(text) = rupal_render::markup::value_as_markup(v) {
        return json!({"$markup": text});
    }
    match v {
        Value::Array(a) if !a.is_empty() && !is_list(a) => {
            let mut m = Map::new();
            for (k, x) in a.iter() {
                m.insert(rupal_form::php::key_str(k), norm(x));
            }
            J::Object(m)
        }
        Value::Array(a) => J::Array(a.iter().map(|(_, x)| norm(x)).collect()),
        other => to_json(other),
    }
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| rupal_form::php::key_str(k) == i.to_string())
}

fn display_json(storage: &PhpArray, id: &str) -> J {
    let displays = storage.get("display").and_then(Value::as_array).unwrap();
    to_json(displays.get(id).unwrap())
}

/// The cases whose saved `cache_metadata` Rupal does not calculate.
const CACHE_METADATA_NOT_CALCULATED: &[&str] = &["add-feed-users", "add-feed-term"];

#[test]
fn display_operations_equal_php() {
    let f = fixture();
    let mut checked = 0;
    let mut diffs = Vec::new();
    for (case, op) in f["ops"].as_object().unwrap() {
        let mut storage = php_array(&f["views"][op["view"].as_str().unwrap()]);
        let plugin = op["type"].as_str().unwrap();
        let new_id = match op["op"].as_str().unwrap() {
            "add" => new_display(&mut storage, plugin),
            _ => duplicate_display_as(&mut storage, op["source"].as_str().unwrap(), plugin),
        }
        .unwrap();
        if new_id != op["new_id"].as_str().unwrap() {
            diffs.push(format!("{case}: new ID {new_id} != {}", op["new_id"]));
            continue;
        }
        // The values of the tempstore: byte-equal JSON (key order too).
        let ours = serde_json::to_string(&display_json(&storage, &new_id)).unwrap();
        let theirs = serde_json::to_string(&op["display"]).unwrap();
        if ours != theirs {
            diffs.push(format!("{case}: display\n  ours {ours}\n  php  {theirs}"));
        }
        // The save (ViewEditForm::save()): the display extenders, the
        // cache metadata (equal as a map: the config save sorts keys).
        let mut values = storage.clone();
        rupal_module_views_ui::save::init_display_extenders(&mut values);
        rupal_module_views_ui::cache_metadata::add_cache_metadata(&mut values, false);
        let mut saved = display_json(&values, &new_id);
        let mut php_saved = op["saved_display"].clone();
        // `calculate()` does not know the `users_field_data` base table and
        // the `taxonomy_term` view's handlers (docs/guides/modules/
        // views_ui.md "Gaps"): the new display is saved without
        // `cache_metadata`. Masked, and checked to stay so.
        if CACHE_METADATA_NOT_CALCULATED.contains(&case.as_str()) {
            assert!(
                saved.get("cache_metadata").is_none(),
                "{case}: calculated now"
            );
            php_saved.as_object_mut().unwrap().remove("cache_metadata");
        }
        // The config schema casts a display's `position` and the
        // `cache_metadata` contexts are a sorted list on both sides.
        for d in [&mut saved, &mut php_saved] {
            if let Some(contexts) = d.pointer_mut("/cache_metadata/contexts")
                && let J::Array(list) = contexts
            {
                list.sort_by_key(ToString::to_string);
            }
        }
        if saved != php_saved {
            diffs.push(format!(
                "{case}: saved display\n  ours {saved}\n  php  {php_saved}"
            ));
        }
        checked += 1;
    }
    assert_eq!(checked, f["ops"].as_object().unwrap().len());
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

#[test]
fn defined_options_equal_php() {
    let f = fixture();
    let mut n = 0;
    for (view, plugins) in f["definitions"].as_object().unwrap() {
        for (plugin, tree) in plugins.as_object().unwrap() {
            let ours = to_json(&Value::Array(defined_options(plugin)));
            // Key order too: filterByDefinedOptions() keeps the stored order,
            // but the list is PHP's.
            assert_eq!(
                serde_json::to_string(&ours).unwrap(),
                serde_json::to_string(tree).unwrap(),
                "{view}/{plugin}"
            );
            n += 1;
        }
    }
    assert_eq!(n, 12);
}

#[test]
fn sections_equal_php() {
    let f = fixture();
    let base = php_array(&f["views"]["promoted_content"]);
    let site = EditSite::default();
    let mut diffs = Vec::new();
    for (case, s) in f["sections"].as_object().unwrap() {
        let mut storage = base.clone();
        storage.insert("display", from_json(&f["sections_storage"]));
        let display_id = s["display"].as_str().unwrap();
        let section = s["section"].as_str().unwrap();
        let d = Display::new(&storage, display_id).unwrap();
        let cx = SectionCtx {
            d: &d,
            storage: &storage,
            site: &site,
            ajax: false,
        };
        let mut options = PhpArray::new();
        let suffix = build_section(section, &cx, &mut options)
            .unwrap()
            .unwrap_or_else(|| panic!("{case}: no section"));
        let title = format!(
            "{}: {suffix}",
            rupal_form::php::str_of(&d.display(), "display_title")
        );
        if s["form"]["#title"] != json!(title) {
            diffs.push(format!("{case}: title {title} != {}", s["form"]["#title"]));
        }
        let mut php_elements = Map::new();
        for (k, v) in s["form"].as_object().unwrap() {
            if !k.starts_with('#') {
                php_elements.insert(k.clone(), v.clone());
            }
        }
        let ours = norm(&Value::Array(options));
        if ours != J::Object(php_elements.clone()) {
            diffs.push(format!(
                "{case}: form\n  ours {ours}\n  php  {}",
                J::Object(php_elements)
            ));
        }
        let Some(values) = s.get("values") else {
            continue;
        };
        let mut state = FormState::new();
        for (k, v) in values.as_object().unwrap() {
            state.set_value(k, from_json(v));
        }
        validate_section(section, &d, &mut state).unwrap();
        let errors: Map<String, J> = state
            .errors
            .iter()
            .map(|(k, v)| (k.clone(), norm(v)))
            .collect();
        let php_errors = match &s["errors"] {
            J::Object(m) => m.clone(),
            _ => Map::new(),
        };
        if errors != php_errors {
            diffs.push(format!("{case}: errors {errors:?} != {php_errors:?}"));
        }
        if errors.is_empty() {
            let submit = submit_section(section, &d, &state).unwrap();
            let mut after = storage.clone();
            for (option, value) in submit.sets {
                rupal_module_views_ui::display_form::set_option(
                    &mut after, display_id, &option, value,
                );
            }
            if let Some(new_id) = submit.new_id
                && let Some(Value::Array(displays)) = after.get_mut("display")
                && let Some(Value::Array(display)) = displays.get_mut(display_id)
            {
                display.insert("new_id", new_id);
            }
            let ours = display_json(&after, display_id);
            if ours != s["after"] {
                diffs.push(format!(
                    "{case}: after submit\n  ours {ours}\n  php  {}",
                    s["after"]
                ));
            }
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

#[test]
fn attachment_summaries_equal_php() {
    let f = fixture();
    let view = php_array(&f["attach_view"]);
    let ctx = SummaryContext {
        permission_title: &|p| (p == "access content").then(|| "View published content".into()),
        view_mode_label: &|_, m| (m == "teaser").then(|| "Teaser".into()),
        multilingual: false,
        role_label: &|_| None,
    };
    let mut diffs = Vec::new();
    let mut checked = 0;
    for (display_id, expect) in f["attach_summaries"].as_object().unwrap() {
        let d = Display::new(&view, display_id).unwrap();
        let (categories, options) = options_summary(&d, &ctx);
        for (key, c) in expect["categories"].as_object().unwrap() {
            match categories.iter().find(|x| &x.key == key) {
                Some(x) if json!(x.title) == c["title"] && json!(x.column) == c["column"] => {}
                other => diffs.push(format!("{display_id} category {key}: {other:?}")),
            }
        }
        let mut got: Vec<&str> = options.iter().map(|o| o.key.as_str()).collect();
        let mut want: Vec<&str> = expect["options"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        got.sort_unstable();
        want.sort_unstable();
        if got != want {
            diffs.push(format!("{display_id} keys: {got:?} != {want:?}"));
        }
        for o in &options {
            let Some(e) = expect["options"].get(&o.key) else {
                continue;
            };
            checked += 1;
            let ours = json!({
                "category": o.category,
                "title": o.title,
                "value": o.value,
                "setting": o.setting,
                "desc": o.desc,
                "defaulted": d.is_defaulted(&o.key),
            });
            let theirs = json!({
                "category": e["category"],
                "title": e["title"],
                "value": e["value"],
                "setting": e.get("setting"),
                "desc": e.get("desc"),
                "defaulted": e["defaulted"],
            });
            if ours != theirs {
                diffs.push(format!("{display_id} {}: {ours} != {theirs}", o.key));
            }
        }
    }
    assert!(checked >= 40, "{checked}");
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
