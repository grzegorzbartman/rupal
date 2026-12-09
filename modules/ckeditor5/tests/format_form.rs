//! The CKEditor 5 settings of the text format form:
//! [`submit`] (`CKEditor5::validateConfigurationForm()` with the pair
//! validation, the editor and `allowed_html` that the save stores) on the
//! standard profile's `basic_html`, with the values that the no-JS form
//! posts. Expected: the rows and messages of PHP Drupal 12.0.0-rc1 after the
//! same posts on a standard scratch site (`parity/journeys/ckeditor5`,
//! fixtures `tests/fixtures/format_form/`, 2026-12-04).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_config::default_config::{Collection, objects};
use rupal_config::schema::{SchemaRegistry, SiteServices};
use rupal_module_ckeditor5::format_form::{SubmitInput, Submitted, submit};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

// The standard profile's default config.
use rupal_module_standard as _;

const MODULES: &[&str] = &["system", "filter", "editor", "ckeditor5", "file"];

fn fixture(name: &str) -> Json {
    let path = format!(
        "{}/tests/fixtures/format_form/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn get(name: &str) -> PhpArray {
    objects("standard", Collection::Install)
        .unwrap()
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, d)| d)
        .unwrap_or_else(|| panic!("{name}"))
}

fn json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::from(*i),
        Value::Float(f) => serde_json::Number::from_f64(*f).map_or(Json::Null, Json::Number),
        Value::String(s) => Json::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => {
            let list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| *k == rupal_php_compat::ArrayKey::Int(i as i64));
            if list {
                Json::Array(a.iter().map(|(_, v)| json(v)).collect())
            } else {
                Json::Object(
                    a.iter()
                        .map(|(k, v)| {
                            (
                                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                json(v),
                            )
                        })
                        .collect(),
                )
            }
        }
        _ => Json::Null,
    }
}

fn s(v: &str) -> Value {
    Value::str(v)
}

fn arr(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// The plugin values that the form posts for basic_html of `standard`.
fn posted_plugins(source: &str) -> PhpArray {
    let mut headings = PhpArray::new();
    for h in ["heading2", "heading3", "heading4", "heading5", "heading6"] {
        headings.insert(h, s(h));
    }
    let mut p = PhpArray::new();
    p.insert(
        "ckeditor5_heading",
        arr(&[("enabled_headings", Value::Array(headings))]),
    );
    p.insert(
        "ckeditor5_sourceEditing",
        arr(&[("allowed_tags", s(source))]),
    );
    p.insert(
        "ckeditor5_list",
        arr(&[
            ("startIndex", s("1")),
            ("multiBlock", s("1")),
            ("styles", s("1")),
        ]),
    );
    p.insert(
        "ckeditor5_image",
        arr(&[
            ("status", s("1")),
            ("directory", s("inline-images")),
            ("max_size", s("")),
            (
                "max_dimensions",
                arr(&[("width", s("")), ("height", s(""))]),
            ),
        ]),
    );
    p.insert("ckeditor5_imageResize", arr(&[("allow_resize", s("1"))]));
    p
}

const SOURCE: &str =
    "<a hreflang> <blockquote cite> <cite> <dd> <dl> <dt> <h2 id> <h3 id> <h4 id> <h5 id> <h6 id>";
const TOOLBAR: &str = r#"["bold","italic","|","link","|","bulletedList","numberedList","|","blockQuote","drupalInsertImage","|","heading","code","|","sourceEditing"]"#;

/// The filter values that the form posts for basic_html (statuses,
/// weights, the settings of `filter_html`).
fn posted_filters(format: &PhpArray) -> PhpArray {
    let stored = format.get("filters").and_then(Value::as_array).unwrap();
    let mut out = PhpArray::new();
    for (id, f) in stored.iter() {
        let f = f.as_array().unwrap();
        let mut c = PhpArray::new();
        c.insert("status", s("1"));
        c.insert(
            "weight",
            s(&rupal_typed_data::php::to_string(f.get("weight").unwrap()).unwrap()),
        );
        if id.to_php_string() == b"filter_html" {
            let settings = f.get("settings").and_then(Value::as_array).unwrap();
            c.insert(
                "settings",
                arr(&[(
                    "allowed_html",
                    settings.get("allowed_html").unwrap().clone(),
                )]),
            );
        }
        out.insert(id.clone(), Value::Array(c));
    }
    out
}

fn run(toolbar: &str, plugins: &PhpArray) -> Submitted {
    let modules: Vec<String> = MODULES.iter().map(|m| (*m).to_owned()).collect();
    let registry = SchemaRegistry::installed(Some("standard"), &modules, &[]).unwrap();
    let services = SiteServices {
        modules: modules.clone(),
        profile: Some("standard".into()),
        ..SiteServices::default()
    };
    let editor = get("editor.editor.basic_html");
    let format = get("filter.format.basic_html");
    let filters = posted_filters(&format);
    submit(
        SubmitInput {
            stored_editor: &editor,
            stored_format: &format,
            modules: &modules,
            default_scheme: "public",
            toolbar,
            plugins,
            filters: Some(&filters),
        },
        &registry,
        &services,
    )
    .unwrap()
}

fn check(out: &Submitted, expected: &str) {
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let php = fixture(expected);
    let editor = &php["editor.editor.basic_html"];
    let rust = json(&Value::Array(out.editor.clone()));
    assert_eq!(
        rust["settings"], editor["settings"],
        "settings ({expected})"
    );
    assert_eq!(
        rust["image_upload"], editor["image_upload"],
        "image_upload ({expected})"
    );
    assert_eq!(
        out.allowed_html.as_deref(),
        php["filter.format.basic_html"]["filters"]["filter_html"]["settings"]["allowed_html"]
            .as_str(),
        "allowed_html ({expected})"
    );
}

/// The message of a step in PHP's journey output.
fn php_message(step: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/format_form/messages.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let line = text
        .lines()
        .find(|l| l.starts_with(&format!("{step}: ")))
        .unwrap();
    line.split_once(" :: ").unwrap().1.to_owned()
}

/// The text of error messages as the journey prints them.
fn plain(errors: &[(String, String)]) -> String {
    let joined = errors
        .iter()
        .map(|(_, m)| m.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = String::new();
    let mut in_tag = false;
    for c in joined.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn unchanged_save_stores_phps_rows() {
    check(&run(TOOLBAR, &posted_plugins(SOURCE)), "unchanged.json");
}

#[test]
fn adding_a_toolbar_item_adds_its_default_settings_and_tags() {
    let toolbar = TOOLBAR.replace(r#""code","#, r#""code","codeBlock","#);
    check(
        &run(&toolbar, &posted_plugins(SOURCE)),
        "add_code_block.json",
    );
}

#[test]
fn image_upload_settings_are_stored_typed() {
    let mut plugins = posted_plugins(SOURCE);
    plugins.insert(
        "ckeditor5_image",
        arr(&[
            ("status", s("1")),
            ("directory", s("inline-images/journey")),
            ("max_size", s("2 MB")),
            (
                "max_dimensions",
                arr(&[("width", s("800")), ("height", s("600"))]),
            ),
        ]),
    );
    let out = run(TOOLBAR, &plugins);
    let php = fixture("image_upload_settings.json");
    let rust = json(&Value::Array(out.editor));
    assert_eq!(
        rust["image_upload"],
        php["editor.editor.basic_html"]["image_upload"]
    );
}

#[test]
fn redundant_source_editing_tags_fail_with_phps_message() {
    let out = run(
        TOOLBAR,
        &posted_plugins(&format!("{SOURCE} <strong> <p class>")),
    );
    assert_eq!(
        out.errors
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>(),
        vec!["editor][settings][plugins][ckeditor5_sourceEditing][allowed_tags"]
    );
    // The journey prints the message without tags and with a space before
    // the final period (the `</em>.` of the placeholder).
    assert_eq!(
        plain(&out.errors).replace(" .", "."),
        php_message("source editing redundant strong").replace(" .", ".")
    );
}

#[test]
fn an_unknown_toolbar_item_fails_with_phps_message() {
    let toolbar = TOOLBAR.replace(
        r#""sourceEditing"]"#,
        r#""sourceEditing","rupalNoSuchItem"]"#,
    );
    let out = run(&toolbar, &posted_plugins(SOURCE));
    assert_eq!(out.errors.len(), 1);
    assert_eq!(out.errors[0].0, "editor][settings][toolbar][items");
    assert_eq!(plain(&out.errors), php_message("invalid toolbar item"));
    let out = run("[]", &posted_plugins(SOURCE));
    assert_eq!(plain(&out.errors), php_message("empty toolbar"));
}
