//! `Element::preRenderTextFormat()` in a Rupal theme:
//! the textarea gets Rupal's editor settings in `data-r-editor`; no CKEditor
//! 5 library and no `drupalSettings` are attached. Rupal's own config (the
//! `standard` default config), no Drupal file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Keep the ckeditor5 plugin linked.
use rupal_module_ckeditor5 as _;

use rupal_page::{PageConfig, PageContext};
use rupal_php_compat::{PhpArray, Value};

const CONFIG: &[(&str, &str)] = &[
    (
        "editor.editor.basic_html",
        "format: basic_html
editor: ckeditor5
settings:
  toolbar:
    items: [bold, italic, '|', link, '|', bulletedList, numberedList, '|', blockQuote, drupalInsertImage, '|', heading, code, '|', sourceEditing]
  plugins:
    ckeditor5_heading:
      enabled_headings: [heading2, heading3, heading4, heading5, heading6]
image_upload:
  status: true
  scheme: public
  directory: inline-images
",
    ),
    (
        "filter.format.basic_html",
        "format: basic_html
name: 'Basic HTML'
status: true
filters:
  filter_html:
    id: filter_html
    provider: filter
    status: true
    weight: -10
    settings:
      allowed_html: '<a hreflang href> <blockquote cite> <br> <cite> <code> <dd> <dl> <dt> <em> <h2 id> <h3 id> <h4 id> <h5 id> <h6 id> <img src alt data-entity-uuid data-entity-type height width data-caption data-align> <li> <ol start type> <p> <strong> <ul type>'
      filter_html_help: false
      filter_html_nofollow: false
",
    ),
    (
        "filter.format.restricted_html",
        "format: restricted_html
name: 'Restricted HTML'
status: true
filters: {}
",
    ),
];

fn context(theme: &str) -> PageContext {
    let mut config = PageConfig::default();
    for (name, yaml) in CONFIG {
        let Value::Array(data) = rupal_yaml::decode(yaml.as_bytes()).unwrap() else {
            panic!("{name}");
        };
        config.objects.insert((*name).to_owned(), data);
    }
    PageContext {
        config,
        theme: theme.to_owned(),
        modules: ["ckeditor5", "editor", "filter", "system", "user", "node"]
            .map(str::to_owned)
            .to_vec(),
        ..PageContext::default()
    }
}

fn arr(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// A processed `text_format` element of a body field.
fn element(value: &str) -> rupal_render::Element {
    let el = arr(&[
        ("#type", Value::str("text_format")),
        ("#base_type", Value::str("textarea")),
        (
            "value",
            arr(&[
                ("#type", Value::str("textarea")),
                ("#id", Value::str("edit-body-0-value")),
                ("#value", Value::str(value)),
            ]),
        ),
        (
            "format",
            arr(&[
                (
                    "format",
                    arr(&[
                        ("#type", Value::str("select")),
                        ("#name", Value::str("body[0][format]")),
                        ("#value", Value::str("basic_html")),
                        (
                            "#options",
                            arr(&[
                                ("basic_html", Value::str("Basic HTML")),
                                ("restricted_html", Value::str("Restricted HTML")),
                            ]),
                        ),
                    ]),
                ),
                ("guidelines", arr(&[])),
            ]),
        ),
    ]);
    let Value::Array(a) = el else { unreachable!() };
    rupal_render::Element::from_php(&a).unwrap()
}

#[test]
fn a_rupal_theme_gets_rupal_editor_settings_on_the_textarea() {
    let ctx = context("rupal_admin");
    let out = rupal_module_editor::element::pre_render_text_format(element("<p>Hi</p>"), &ctx)
        .unwrap()
        .to_php();
    let value = out.get("value").and_then(Value::as_array).unwrap();
    let attrs = value.get("#attributes").and_then(Value::as_array).unwrap();
    let json = rupal_typed_data::php::to_string(attrs.get("data-r-editor").unwrap()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(
        v["src"]
            .as_str()
            .unwrap()
            .starts_with("/rupal/themes/rupal_base/js/prosemirror.min.js?v="),
        "{json}"
    );
    let basic = &v["formats"]["basic_html"];
    assert_eq!(basic["label"], "Basic HTML");
    assert_eq!(
        basic["toolbar"],
        serde_json::json!([
            "bold",
            "italic",
            "|",
            "link",
            "|",
            "bulletList",
            "orderedList",
            "|",
            "blockquote",
            "image",
            "|",
            "heading",
            "code",
            "|",
            "source"
        ])
    );
    // drupalInsertImage with uploads on: the image command and its upload
    // URL, the CSRF token a placeholder.
    assert_eq!(basic["unmapped"], serde_json::json!([]));
    let url = basic["imageUpload"]["url"].as_str().unwrap();
    assert!(
        url.starts_with("/ckeditor5/upload-image/basic_html?token="),
        "{url}"
    );
    assert_eq!(
        basic["imageUpload"]["accept"],
        ".jpg,.jpeg,.jpe,.jfif,.png,.gif"
    );
    assert_eq!(basic["allowed"]["a"]["href"], true);
    assert!(v["formats"].get("restricted_html").is_none());
    assert_eq!(v["strings"]["bold"], "Bold");
    // The select still names the textarea (Drupal's markup); no CKEditor 5
    // library and no drupalSettings.
    let format = out.get("format").and_then(Value::as_array).unwrap();
    let select = format.get("format").and_then(Value::as_array).unwrap();
    let sattrs = select.get("#attributes").and_then(Value::as_array).unwrap();
    assert_eq!(
        sattrs.get("data-editor-for"),
        Some(&Value::str("edit-body-0-value"))
    );
    let attached = out.get("#attached").and_then(Value::as_array);
    let printed = attached.map_or_else(String::new, |a| {
        String::from_utf8_lossy(&rupal_php_compat::serialize(&Value::Array(a.clone()))).into_owned()
    });
    assert!(!printed.contains("editor/drupal.editor"), "{printed}");
    assert!(!printed.contains("drupalSettings"), "{printed}");
    assert!(!printed.contains("ckeditor5/internal"), "{printed}");
    // The token placeholder of the upload URL is rendered by the page.
    assert!(
        printed.contains("route_processor_csrf:renderPlaceholderCsrfToken"),
        "{printed}"
    );
    assert!(
        printed.contains("ckeditor5/upload-image/basic_html"),
        "{printed}"
    );
}
