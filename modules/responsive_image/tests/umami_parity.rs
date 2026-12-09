//! `#type responsive_image` of the demo_umami styles equals PHP's HTML
//! (`fixtures/umami_responsive_images.json`: the `<source>` and `<img>`
//! attributes in order; `itok` masked). The breakpoints come from the
//! Drupal source (`RUPAL_DRUPAL_ROOT`; skipped when it is missing).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_page::{PageConfig, PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::value_from_json;
use serde_json::Value as J;

fn drupal_root() -> Option<std::path::PathBuf> {
    rupal_test_support::drupal_root_with("core/profiles/demo_umami/themes/umami")
}

fn attrs(a: &PhpArray) -> String {
    let mut out = String::new();
    for (k, v) in a.iter() {
        let v = rupal_typed_data::php::to_string(v).unwrap_or_default();
        out.push_str(&format!(
            " {}=\"{}\"",
            String::from_utf8_lossy(&k.to_php_string()),
            rupal_component::html::escape(&v)
        ));
    }
    out
}

fn array(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
        None => PhpArray::new(),
    }
}

/// The HTML of `responsive-image.html.twig` without its whitespace.
fn html(v: &PhpArray) -> String {
    let img = array(v.get("img_element"));
    let mut iv = PhpArray::new();
    iv.insert("attributes", Value::Array(array(img.get("#attributes"))));
    for (from, to) in [
        ("#uri", "uri"),
        ("#width", "width"),
        ("#height", "height"),
        ("#alt", "alt"),
        ("#title", "title"),
    ] {
        if let Some(x) = img.get(from) {
            iv.insert(to, x.clone());
        }
    }
    rupal_module_image::preprocess_image(&mut iv);
    let img = format!("<img{} />", attrs(&array(iv.get("attributes"))));
    if v.get("output_image_tag") == Some(&Value::Bool(true)) {
        return img;
    }
    let mut out = String::from("<picture>");
    for (_, s) in array(v.get("sources")).iter() {
        out.push_str(&format!("<source{}/>", attrs(&array(Some(s)))));
    }
    out.push_str(&img);
    out.push_str("</picture>");
    out
}

fn normalize(php: &str) -> String {
    let mut out = String::new();
    for part in php.split('\n') {
        out.push_str(part.trim());
    }
    out
}

fn mask(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("itok=") {
        out.push_str(&rest[..i + 5]);
        out.push('X');
        rest = &rest[i + 5..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(rest.len());
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn responsive_images_of_umami_equal_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let fixture: J =
        serde_json::from_str(include_str!("fixtures/umami_responsive_images.json")).unwrap();
    let mut config = PageConfig::default();
    for (name, data) in fixture["config"].as_object().unwrap() {
        let Value::Array(data) = value_from_json(data) else {
            panic!("{name}");
        };
        config.objects.insert(name.clone(), data);
    }
    let ctx = PageContext {
        config,
        site_root: root,
        modules: vec![
            "breakpoint".into(),
            "image".into(),
            "responsive_image".into(),
        ],
        installed_themes: vec!["umami".into()],
        ..PageContext::default()
    };
    let cases = fixture["cases"].as_array().unwrap();
    for case in cases {
        let style = case["style"].as_str().unwrap();
        let mut attributes = PhpArray::new();
        attributes.insert("alt", Value::str("A quiche"));
        attributes.insert("loading", Value::str("lazy"));
        let mut v = PhpArray::new();
        v.insert("uri", Value::str("public://mediterranean-quiche-umami.jpg"));
        v.insert("attributes", Value::Array(attributes));
        v.insert("responsive_image_style_id", Value::str(style));
        v.insert("width", Value::Int(case["width"].as_i64().unwrap()));
        v.insert("height", Value::Int(case["height"].as_i64().unwrap()));
        rupal_module_responsive_image::preprocess_responsive_image(&mut v, &ctx).unwrap();
        assert_eq!(
            mask(&html(&v)),
            normalize(case["html"].as_str().unwrap()),
            "{style} {}x{}",
            case["width"],
            case["height"]
        );
    }
    assert_eq!(cases.len(), 8);
}

#[test]
fn style_ids_and_keyed_mappings_follow_config_order() {
    let fixture: J =
        serde_json::from_str(include_str!("fixtures/umami_responsive_images.json")).unwrap();
    let Value::Array(hero) = value_from_json(&fixture["config"]["responsive_image.styles.hero"])
    else {
        panic!("hero");
    };
    let style = rupal_module_responsive_image::ResponsiveImageStyle::from_config(&hero);
    let breakpoints: Vec<&str> = style
        .keyed_mappings
        .iter()
        .map(|(b, _)| b.as_str())
        .collect();
    assert_eq!(
        breakpoints,
        [
            "umami.hero_wide",
            "umami.hero_large",
            "umami.hero_medium",
            "umami.hero_tiny"
        ]
    );
    assert_eq!(
        rupal_field::formatter::responsive_image_style_ids(&hero),
        [
            "scale_crop_7_3_medium",
            "scale_crop_7_3_wide",
            "scale_crop_7_3_large",
            "scale_crop_7_3_tiny"
        ]
    );
}
