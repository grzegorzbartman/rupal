//! Filter plugins and text formats against PHP golden data
//! (`tests/fixtures/filters.json`, made by `tests/fixtures/generate.sh`).
//!
//! Each case is equal, or "not ported" (the Rust filter refuses the input:
//! the page answers 501). A wrong output fails the test; the counts are
//! printed. `PASS_MIN_*` keep the counts from going down.

#![allow(clippy::unwrap_used)]

use rupal_module_filter::{FilterConfig, FilterEnv, TextFormat, apply_filter_in, process_text_in};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

const PASS_MIN_FILTERS: usize = 413;
const PASS_MIN_FORMATS: usize = 135;

/// Known differences (filter or format, case): `Html::load()` of
/// rupal-component parses with html5ever (HTML5 tree construction);
/// masterminds/html5 is a simpler parser (the list in
/// `docs/guides/component-utility.md`). The DOM-based filters inherit it:
/// - `pre`: html5ever drops the newline right after `<pre>`;
/// - `autop_blocks`: html5ever adds `<tbody>` to `<table><tr>`;
/// - `caption_link`: the `<a>` of the caption (`Xss::filter()` reads the
///   attribute as a tag) is nested in an `<a>`: html5ever closes the outer
///   one, masterminds nests them; in `full_html` the `<figure>` that
///   `filter_caption` put in a `<p>` makes the `</p>` stray, which
///   html5ever answers with an empty `<p></p>`.
const KNOWN: &[(&str, &str)] = &[
    ("filter_htmlcorrector", "pre"),
    ("filter_html_image_secure", "pre"),
    ("full_html", "pre"),
    ("filter_htmlcorrector", "autop_blocks"),
    ("filter_html_image_secure", "autop_blocks"),
    ("full_html", "autop_blocks"),
    ("filter_html", "caption_link"),
    ("basic_html", "caption_link"),
    ("restricted_html", "caption_link"),
    ("full_html", "caption_link"),
];

fn known(name: &str, case: &Json) -> bool {
    KNOWN
        .iter()
        .any(|(n, c)| *n == name && case.as_str() == Some(*c))
}

fn php(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(php(v));
            }
            Value::Array(out)
        }
        Json::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(k.as_str(), php(v));
            }
            Value::Array(out)
        }
    }
}

fn fixture() -> Json {
    serde_json::from_str(include_str!("fixtures/filters.json")).unwrap()
}

/// The site facts of the image filters as on the reference site: the local
/// image of the inputs below a site root (a PNG header written by the test;
/// `getimagesize()` reads no more), the request host of `drush
/// php:script`, and PHP's icon of a removed image (Rupal's own icon is
/// `rupal_base`'s).
fn env(test: &str) -> FilterEnv {
    let root = std::env::temp_dir().join(format!(
        "rupal-filters-parity-{test}-{}",
        std::process::id()
    ));
    let image = root.join("core/misc/druplicon.png");
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&[0, 0, 0, 88, 0, 0, 0, 100, 8, 6, 0, 0, 0]);
    std::fs::write(&image, png).unwrap();
    FilterEnv {
        base_path: "/".into(),
        site_root: Some(root),
        scheme_and_host: Some("http://default".into()),
        public_files: None,
        error_icon: Some("/core/misc/icons/e32700/error.svg".into()),
        files: Some(Vec::new()),
    }
}

#[test]
fn filters_match_php() {
    let data = fixture();
    let env = env("filters");
    let (mut equal, mut not_ported, mut known_diff, mut wrong) = (0, 0, 0, Vec::new());
    for case in data["filters"].as_array().unwrap() {
        let settings = match php(&case["settings"]) {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        };
        let filter = FilterConfig {
            id: case["filter"].as_str().unwrap().to_owned(),
            provider: "filter".into(),
            status: true,
            weight: 0,
            settings,
        };
        let input = case["input"]
            .as_str()
            .unwrap()
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        match apply_filter_in(&filter, &input, &env).map(|(t, _)| t) {
            Ok(out) if out == case["output"].as_str().unwrap() => equal += 1,
            Ok(_) if known(&filter.id, &case["case"]) => known_diff += 1,
            Ok(out) => wrong.push(format!(
                "{} {}: got {out:?}, PHP {:?}",
                filter.id, case["case"], case["output"]
            )),
            Err(_) => {
                not_ported += 1;
                println!("not ported: {} {}", filter.id, case["case"]);
            }
        }
    }
    println!(
        "filters: {equal} equal, {not_ported} not ported, {known_diff} known differences, {} different",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(equal >= PASS_MIN_FILTERS, "{equal} < {PASS_MIN_FILTERS}");
}

#[test]
fn formats_match_php() {
    let data = fixture();
    let env = env("formats");
    let mut config = rupal_page::PageConfig::default();
    for (name, c) in data["format_config"].as_object().unwrap() {
        if let Value::Array(a) = php(c) {
            config.objects.insert(format!("filter.format.{name}"), a);
        }
    }
    let (mut equal, mut not_ported, mut known_diff, mut wrong) = (0, 0, 0, Vec::new());
    for case in data["formats"].as_array().unwrap() {
        let format = case["format"].as_str().unwrap();
        let input = case["input"].as_str().unwrap();
        match process_text_in(&config, Some(format), input, &[], &env) {
            Ok(Some((out, _))) if out == case["output"].as_str().unwrap() => equal += 1,
            Ok(_) if known(format, &case["case"]) => known_diff += 1,
            Ok(other) => wrong.push(format!(
                "{format} {}: got {other:?}, PHP {:?}",
                case["case"], case["output"]
            )),
            Err(_) => {
                not_ported += 1;
                println!("not ported: {format} {}", case["case"]);
            }
        }
    }
    println!(
        "formats: {equal} equal, {not_ported} not ported, {known_diff} known differences, {} different",
        wrong.len()
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(equal >= PASS_MIN_FORMATS, "{equal} < {PASS_MIN_FORMATS}");
    let _ = TextFormat::from_config(&PhpArray::new());
}
