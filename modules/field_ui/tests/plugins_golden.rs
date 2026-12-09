//! Golden test of the widgets and formatters of the display forms: for every field type of the Field UI, PHP's
//! applicable plugin options, default settings, `settingsForm()` and
//! `settingsSummary()` (with the defaults and the settings variants of
//! `parity/journeys/field-ui-bundles/plugins.php`; fixture
//! `tests/fixtures/plugins.json` written by `plugins.py`) against
//! `rupal_module_field_ui::plugin_settings` and
//! `rupal_field::crud::plugin_default_settings()`.
//!
//! Compared: the keys of every form array in order, and every value as PHP
//! prints it (`(string)`; markup as its string, a `Url` as its route). The
//! time zone lists of the selects are compared as one marker (both sides
//! list PHP's zones, `rupal_form::timezone`). The digits of the date and
//! time plugins are masked: PHP's forms format "now" (`new DrupalDateTime()`)
//! a few seconds after the request time the fixture has.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_field::crud::{self, DisplayContext};
use rupal_module_field_ui::plugin_settings::{self, FieldInfo, SiteFacts};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

fn fixture() -> Json {
    serde_json::from_str(include_str!("fixtures/plugins.json")).unwrap()
}

/// The `responsive_image` formatter (and, with the contributed module, the
/// `text_textarea_with_summary` widget) on a site with `responsive_image`
/// (`plugins_more.php`).
fn fixture_more() -> Json {
    serde_json::from_str(include_str!("fixtures/plugins_more.json")).unwrap()
}

/// A fixture value as `(key, value)` pairs (`{"$a": [[k, v], ...]}`).
fn pairs(v: &Json) -> Vec<(String, Json)> {
    v["$a"]
        .as_array()
        .unwrap_or_else(|| panic!("not an array: {v}"))
        .iter()
        .map(|p| (key_text(&p[0]), p[1].clone()))
        .collect()
}

fn key_text(k: &Json) -> String {
    match k {
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A normalized tree: an array is a list of `[key, value]`, a scalar is
/// PHP's string of it.
fn norm_fixture(v: &Json) -> Json {
    match v {
        Json::Object(o) if o.contains_key("$a") => Json::Array(
            pairs(v)
                .into_iter()
                .map(|(k, x)| Json::Array(vec![Json::String(k), norm_fixture(&x)]))
                .collect(),
        ),
        Json::Object(o) if o.contains_key("$m") => o["$m"].clone(),
        Json::Object(o) if o.contains_key("$url") => {
            Json::String(format!("url:{}", key_text(&o["$url"])))
        }
        Json::Object(o) if o.contains_key("$f") => {
            Json::String(rupal_php_compat::format_php_float(o["$f"].as_f64().unwrap()).to_string())
        }
        Json::Bool(true) => Json::String("1".into()),
        Json::Bool(false) | Json::Null => Json::String(String::new()),
        Json::Number(n) => Json::String(n.to_string()),
        Json::String(s) => Json::String(s.clone()),
        other => panic!("unexpected {other}"),
    }
}

fn norm_value(v: &Value) -> Json {
    match v {
        Value::Array(a) => {
            let mut items: Vec<Json> = Vec::new();
            let regions = a.iter().any(|(k, x)| {
                matches!(x, Value::Array(_))
                    && ["Africa", "America", "Europe"]
                        .contains(&rupal_form::php::key_str(k).as_str())
            });
            for (k, x) in a.iter() {
                if regions && matches!(x, Value::Array(_)) {
                    continue;
                }
                items.push(Json::Array(vec![
                    Json::String(rupal_form::php::key_str(k)),
                    norm_value(x),
                ]));
            }
            if regions {
                items.push(Json::Array(vec![
                    Json::String("$tz".into()),
                    Json::String("1".into()),
                ]));
            }
            Json::Array(items)
        }
        Value::Object(o) if o.class.as_str().ends_with("\\Url") => Json::String(format!(
            "url:{}",
            rupal_form::php::str_of(&o.props, "routeName")
        )),
        other => Json::String(rupal_form::php::to_str(other)),
    }
}

/// The fixture's PHP value (settings) as a `PhpArray`.
fn php_value(v: &Json) -> Value {
    match v {
        Json::Object(o) if o.contains_key("$a") => {
            let mut a = PhpArray::new();
            for (k, x) in pairs(v) {
                match k.parse::<i64>() {
                    Ok(n) if n.to_string() == k => a.insert(n, php_value(&x)),
                    _ => a.insert(k.as_str(), php_value(&x)),
                };
            }
            Value::Array(a)
        }
        Json::Object(o) if o.contains_key("$m") => Value::str(o["$m"].as_str().unwrap()),
        Json::Object(o) if o.contains_key("$f") => Value::Float(o["$f"].as_f64().unwrap()),
        Json::Bool(b) => Value::Bool(*b),
        Json::Null => Value::Null,
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap()), Value::Int),
        Json::String(s) => Value::str(s),
        other => panic!("unexpected {other}"),
    }
}

fn site(facts: &Json) -> SiteFacts {
    let strs = |v: &Json| -> Vec<(String, String)> {
        pairs(v)
            .into_iter()
            .map(|(k, x)| (k, norm_fixture(&x).as_str().unwrap().to_owned()))
            .collect()
    };
    SiteFacts {
        image_styles: strs(&facts["image_styles"]),
        // `plugins_more.php` reads none: PHP's empty array is `[]`.
        view_modes: facts["view_modes"]
            .as_object()
            .map(|o| o.iter().map(|(t, v)| (t.clone(), strs(v))).collect())
            .unwrap_or_default(),
        date_formats: facts["date_formats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f[0].as_str().unwrap().to_owned(),
                    f[1].as_str().unwrap().to_owned(),
                    f[2].as_str().unwrap().to_owned(),
                )
            })
            .collect(),
        request_time: facts["request_time"].as_i64().unwrap(),
        timezone: facts["timezone"].as_str().unwrap().to_owned(),
        administer_image_styles: true,
        responsive_image_styles: facts.get("responsive_image_styles").map(|styles| {
            styles
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    (
                        s[0].as_str().unwrap().to_owned(),
                        s[1].as_str().unwrap().to_owned(),
                        plugin_settings::has_image_style_mappings(&php_value(&s[2])),
                    )
                })
                .collect()
        }),
        administer_responsive_image_styles: true,
    }
}

fn masked(plugin: &str, s: String) -> String {
    if plugin.starts_with("datetime_") || plugin.starts_with("timestamp") {
        s.chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect()
    } else {
        s
    }
}

#[test]
fn plugin_options_forms_and_summaries_equal_php() {
    let checked = compare(&fixture());
    assert!(checked > 100, "only {checked} cases");
}

#[test]
fn responsive_image_formatter_equals_php() {
    let fx = fixture_more();
    // The style without mappings is not offered; the summaries of a missing
    // style ask for one.
    let site = site(&fx["facts"]);
    assert_eq!(
        site.responsive_image_styles
            .as_ref()
            .unwrap()
            .iter()
            .filter(|s| s.2)
            .count(),
        2
    );
    let checked = compare(&fx);
    assert_eq!(checked, 4, "the responsive_image cases");
}

/// Compares every case of a fixture; panics with the differences, returns
/// the number of cases.
fn compare(fx: &Json) -> usize {
    let site = site(&fx["facts"]);
    let mut checked = 0;
    let mut failures = Vec::new();
    for (key, entry) in fx["types"].as_object().unwrap() {
        let field_type = entry["type"].as_str().unwrap();
        let variant = key.split(':').nth(1).unwrap_or_default();
        let (target_type, datetime_type) = match field_type {
            "entity_reference" => (variant, ""),
            "datetime" => (
                "",
                if variant == "date" {
                    "date"
                } else {
                    "datetime"
                },
            ),
            _ => ("", ""),
        };
        let info = FieldInfo {
            name: "field_fx",
            label: "FX",
            entity_type: "node",
            field_type,
            target_type,
            datetime_type,
            on_label: "On",
            off_label: "Off",
            site: &site,
        };
        for (kind, context) in [
            ("widget", DisplayContext::Form),
            ("formatter", DisplayContext::View),
        ] {
            let php: Vec<(String, String)> = pairs(&entry[format!("{kind}_options")])
                .into_iter()
                .map(|(k, v)| (k, v.as_str().unwrap().to_owned()))
                .collect();
            let rupal: Vec<(String, String)> = plugin_settings::plugin_options_for_site(
                context,
                "field_fx",
                field_type,
                target_type,
                &site,
            )
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
            if php != rupal {
                failures.push(format!("{key} {kind} options: php {php:?} rupal {rupal:?}"));
            }
            for (plugin, p) in entry[format!("{kind}s")].as_object().into_iter().flatten() {
                let defaults = crud::plugin_default_settings(context, plugin);
                let php_defaults = norm_fixture(&p["defaults"]);
                if norm_value(&Value::Array(defaults)) != php_defaults {
                    failures.push(format!("{key} {plugin} defaults: php {php_defaults}"));
                }
                for (n, case) in p["cases"].as_array().unwrap().iter().enumerate() {
                    let Value::Array(settings) = php_value(&case["settings"]) else {
                        panic!("settings")
                    };
                    let form = plugin_settings::settings_form(context, plugin, &settings, info);
                    let Some(form) = form else {
                        failures.push(format!("{key} {plugin}: no settings form"));
                        continue;
                    };
                    let a = masked(plugin, norm_fixture(&case["form"]).to_string());
                    let b = masked(plugin, norm_value(&Value::Array(form)).to_string());
                    if a != b {
                        let i = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
                        let at = |s: &str| {
                            s.chars()
                                .skip(i.saturating_sub(80))
                                .take(240)
                                .collect::<String>()
                        };
                        failures.push(format!(
                            "{key} {plugin} case {n} form:\n  php   ...{}\n  rupal ...{}",
                            at(&a),
                            at(&b)
                        ));
                    }
                    let php_summary: Vec<String> = case["summary"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| masked(plugin, s.as_str().unwrap().to_owned()))
                        .collect();
                    let summary: Vec<String> =
                        plugin_settings::settings_summary(context, plugin, &settings, info)
                            .into_iter()
                            .map(|s| masked(plugin, s))
                            .collect();
                    if php_summary != summary {
                        failures.push(format!(
                            "{key} {plugin} case {n} summary: php {php_summary:?} rupal {summary:?}"
                        ));
                    }
                    checked += 1;
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        checked,
        failures.join("\n")
    );
    checked
}

/// `TextareaWithSummaryWidget` of the contributed `text_with_summary` 1.0.0
/// (Drupal 12 has no `text_with_summary` field type in core). Not a PHP
/// run: the expected values are read from the module's source
/// (`defaultSettings()`, `settingsForm()` on `TextareaWidget`,
/// `settingsSummary()`), because the module's code was not installed on a
/// scratch site.
#[test]
fn text_textarea_with_summary_follows_the_contributed_module() {
    let site = SiteFacts {
        timezone: "UTC".into(),
        ..SiteFacts::default()
    };
    let info = FieldInfo {
        name: "field_fx",
        label: "FX",
        entity_type: "node",
        field_type: "text_with_summary",
        target_type: "",
        datetime_type: "",
        on_label: "On",
        off_label: "Off",
        site: &site,
    };
    let defaults =
        crud::plugin_default_settings(DisplayContext::Form, "text_textarea_with_summary");
    assert_eq!(
        norm_value(&Value::Array(defaults.clone())).to_string(),
        r#"[["rows","9"],["summary_rows","3"],["placeholder",""],["show_summary",""]]"#
    );
    let help =
        "Default number of rows for the text area. A WYSIWYG editor may override this setting.";
    let placeholder_help = "Text that will be shown inside the field until a value is entered. This hint is usually a sample value or a brief description of the expected format.";
    let form = plugin_settings::settings_form(
        DisplayContext::Form,
        "text_textarea_with_summary",
        &defaults,
        info,
    )
    .unwrap();
    let expected = serde_json::json!([
        [
            "rows",
            [
                ["#type", "number"],
                ["#title", "Rows"],
                ["#default_value", "9"],
                ["#required", "1"],
                ["#min", "1"],
                ["#description", help]
            ]
        ],
        [
            "placeholder",
            [
                ["#type", "textarea"],
                ["#title", "Placeholder"],
                ["#default_value", ""],
                ["#description", placeholder_help]
            ]
        ],
        [
            "summary_rows",
            [
                ["#type", "number"],
                ["#title", "Summary rows"],
                ["#default_value", "3"],
                ["#description", help],
                ["#required", "1"],
                ["#min", "1"]
            ]
        ],
        [
            "show_summary",
            [
                ["#type", "checkbox"],
                ["#title", "Always show the summary field"],
                ["#default_value", ""]
            ]
        ],
    ]);
    assert_eq!(norm_value(&Value::Array(form)), expected);
    let summary = |s: &PhpArray| {
        plugin_settings::settings_summary(
            DisplayContext::Form,
            "text_textarea_with_summary",
            s,
            info,
        )
    };
    assert_eq!(
        summary(&defaults),
        ["Number of rows: 9", "Number of summary rows: 3"]
    );
    let mut s = defaults.clone();
    s.insert("rows", Value::Int(4));
    s.insert("summary_rows", Value::Int(2));
    s.insert("placeholder", Value::str("P"));
    s.insert("show_summary", Value::Bool(true));
    assert_eq!(
        summary(&s),
        [
            "Number of rows: 4",
            "Placeholder: P",
            "Number of summary rows: 2",
            "Summary field will always be visible"
        ]
    );
    // The widget is offered for the field type (`field_types`).
    assert_eq!(
        plugin_settings::plugin_options(DisplayContext::Form, "field_fx", "text_with_summary", ""),
        [("text_textarea_with_summary", "Text area with a summary")]
    );
}
