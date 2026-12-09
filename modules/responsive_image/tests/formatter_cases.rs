//! The `#type responsive_image` cases
//! against PHP's HTML (`fixtures/formatter_cases.json`, made by
//! `fixtures/formatter_cases.php` on a 12.0.0-rc1 scratch site; `itok`
//! masked, the public path `sites/default/files`): items without width and
//! height (the file's dimensions; a missing file), a missing responsive
//! image style, the original image of extensions outside Rupal's former
//! five-entry MIME map, the `sizes` mapping, the empty image. No Drupal
//! file is read (the breakpoints and the MIME map are Rust declarations).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_page::{PageConfig, PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::value_from_json;
use serde_json::Value as J;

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

/// The HTML of `responsive-image.html.twig` without its whitespace; an
/// empty `img_element` prints nothing.
fn html(v: &PhpArray) -> String {
    let img = array(v.get("img_element"));
    let img = if img.is_empty() {
        String::new()
    } else {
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
        format!("<img{} />", attrs(&array(iv.get("attributes"))))
    };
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
    php.split('\n').map(str::trim).collect()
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

/// The header bytes that `getimagesize()` reads: a 640x480 PNG.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    b
}

/// A GIF header.
fn gif(width: u16, height: u16) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend_from_slice(&width.to_le_bytes());
    b.extend_from_slice(&height.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0]);
    b
}

#[test]
fn responsive_image_cases_equal_php() {
    let fixture: J = serde_json::from_str(include_str!("fixtures/formatter_cases.json")).unwrap();
    let root = std::env::temp_dir().join(format!("rupal-ri-cases-{}", std::process::id()));
    let files = root.join("sites/default/files");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("drf-a.png"), png(640, 480)).unwrap();
    std::fs::write(files.join("drf-b.gif"), gif(300, 200)).unwrap();
    let mut config = PageConfig::default();
    for (name, data) in fixture["config"].as_object().unwrap() {
        let Value::Array(data) = value_from_json(data) else {
            panic!("{name}");
        };
        config.objects.insert(name.clone(), data);
    }
    let ctx = PageContext {
        config,
        site_root: root.clone(),
        modules: vec![
            "breakpoint".into(),
            "image".into(),
            "responsive_image".into(),
        ],
        installed_themes: vec!["olivero".into(), "claro".into(), "stark".into()],
        ..PageContext::default()
    };
    let cases = fixture["cases"].as_array().unwrap();
    let mut equal = 0;
    for case in cases {
        let style = case["style"].as_str().unwrap();
        let uri = case["uri"].as_str().unwrap();
        let mut attributes = PhpArray::new();
        attributes.insert("alt", Value::str("A test"));
        attributes.insert("loading", Value::str("lazy"));
        let mut v = PhpArray::new();
        v.insert("uri", Value::str(uri));
        v.insert("attributes", Value::Array(attributes));
        v.insert("responsive_image_style_id", Value::str(style));
        for key in ["width", "height"] {
            v.insert(key, case[key].as_i64().map_or(Value::Null, Value::Int));
        }
        rupal_module_responsive_image::preprocess_responsive_image(&mut v, &ctx).unwrap();
        assert_eq!(
            mask(&html(&v)),
            mask(&normalize(case["html"].as_str().unwrap())),
            "{style} {uri} {}x{}",
            case["width"],
            case["height"]
        );
        equal += 1;
    }
    std::fs::remove_dir_all(&root).ok();
    assert_eq!((equal, cases.len()), (11, 11));
}

/// The `sizes` mapping of an image whose dimensions nobody knows is PHP's
/// `LogicException` (a 500 page), not a 501.
#[test]
fn sizes_mapping_without_dimensions_is_php_error() {
    let fixture: J = serde_json::from_str(include_str!("fixtures/formatter_cases.json")).unwrap();
    let mut config = PageConfig::default();
    for (name, data) in fixture["config"].as_object().unwrap() {
        let Value::Array(data) = value_from_json(data) else {
            panic!("{name}");
        };
        config.objects.insert(name.clone(), data);
    }
    let ctx = PageContext {
        config,
        site_root: std::env::temp_dir().join("rupal-ri-cases-none"),
        modules: vec!["image".into(), "responsive_image".into()],
        ..PageContext::default()
    };
    let mut v = PhpArray::new();
    v.insert("uri", Value::str("public://none.png"));
    v.insert("responsive_image_style_id", Value::str("drf_sizes"));
    let err = rupal_module_responsive_image::preprocess_responsive_image(&mut v, &ctx).unwrap_err();
    assert!(
        err.starts_with("Could not determine image width for 'public://none.png' using image style with ID: medium."),
        "{err}"
    );
    assert!(!err.starts_with(rupal_page::error::NOT_IMPLEMENTED_MARK));
}

/// The string of a `Markup` object value (`#prefix`, `#suffix`).
fn markup(v: Option<&Value>) -> String {
    match v {
        Some(Value::Object(o)) => o
            .props
            .iter()
            .find(|(k, _)| k.to_php_string() == b"\0*\0string")
            .and_then(|(_, s)| s.as_str())
            .unwrap_or_default()
            .to_owned(),
        Some(other) => rupal_typed_data::php::to_string(other).unwrap_or_default(),
        None => String::new(),
    }
}

/// `image_link: file` (`FileUrlGenerator::generate()`, a `base:` URL): the
/// formatter's `<a>` around the responsive image equals PHP's
/// (`links.cases` of the fixture: the picture of an account). The `content`
/// link goes through the image formatter's route link (`link_image()`); its
/// PHP output is in the fixture but needs the route table (not run here).
#[test]
fn file_links_equal_php() {
    let fixture: J = serde_json::from_str(include_str!("fixtures/formatter_cases.json")).unwrap();
    let mut config = PageConfig::default();
    for (name, data) in fixture["config"].as_object().unwrap() {
        let Value::Array(data) = value_from_json(data) else {
            panic!("{name}");
        };
        config.objects.insert(name.clone(), data);
    }
    let ctx = PageContext {
        config,
        modules: vec!["image".into(), "responsive_image".into()],
        installed_themes: vec!["stark".into()],
        ..PageContext::default()
    };
    let mut equal = 0;
    for case in fixture["links"]["cases"].as_array().unwrap() {
        if case["image_link"] != "file" {
            continue;
        }
        let style = case["style"].as_str().unwrap();
        let base = rupal_file::url::public_base_uri("public://drf-a.png").unwrap();
        let url = rupal_theme::values::url_value(&rupal_routing::Url {
            target: rupal_routing::UrlTarget::Unrouted {
                uri: base,
                external: false,
            },
            options: PhpArray::new(),
        });
        let mut item = PhpArray::new();
        item.insert("uri", Value::str("public://drf-a.png"));
        item.insert("alt", Value::str("A test"));
        item.insert("title", Value::Null);
        item.insert("width", Value::Int(640));
        item.insert("height", Value::Int(480));
        let mut attributes = PhpArray::new();
        attributes.insert("loading", Value::str("lazy"));
        let mut v = PhpArray::new();
        v.insert("item", Value::Array(item));
        v.insert("attributes", Value::Array(attributes));
        v.insert("responsive_image_style_id", Value::str(style));
        v.insert("url", url);
        rupal_module_responsive_image::preprocess_responsive_image_formatter(&mut v, &ctx);
        assert_eq!(
            v.get("url"),
            Some(&Value::Null),
            "{style}: the prefix prints the link"
        );
        let ri = array(v.get("responsive_image"));
        let mut iv = PhpArray::new();
        for (from, to) in [
            ("#uri", "uri"),
            ("#width", "width"),
            ("#height", "height"),
            ("#attributes", "attributes"),
            ("#responsive_image_style_id", "responsive_image_style_id"),
        ] {
            if let Some(x) = ri.get(from) {
                iv.insert(to, x.clone());
            }
        }
        rupal_module_responsive_image::preprocess_responsive_image(&mut iv, &ctx).unwrap();
        let got = format!(
            "{}{}{}",
            markup(ri.get("#prefix")),
            html(&iv),
            markup(ri.get("#suffix"))
        );
        assert_eq!(
            mask(&got),
            // The template indentation between `<a>` and the image (masked).
            mask(&normalize(case["html"].as_str().unwrap()).replace(">  <", "><")),
            "{style} file link"
        );
        equal += 1;
    }
    assert_eq!(equal, 2);
}
