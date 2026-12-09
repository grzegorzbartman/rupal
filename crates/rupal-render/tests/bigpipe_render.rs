//! BigPipe as a placeholder strategy: placeholder IDs equal to PHP's
//! `BigPipeStrategy::generateBigPipePlaceholderId()`, the placeholder forms
//! of `processPlaceholders()`.
// Test helpers use unwrap.
#![allow(clippy::unwrap_used)]

mod common;

use common::{fixture, renderer};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::scalar_to_string;
use rupal_render::php_json::{array_from_json, value_to_json};
use rupal_render::placeholder::{
    BigPipeRequest, BigPipeStrategy, PlaceholderStrategy, big_pipe_placeholder_id,
};
use rupal_render::{Element, RenderContext};
use serde_json::json;

#[tokio::test]
async fn big_pipe_placeholder_ids_match_php() {
    let r = renderer();
    let cases = fixture("render_partial.json");
    let mut checked = 0;
    for case in cases.as_array().unwrap() {
        let mut el = Element::from_php(&array_from_json(&case["input"]).unwrap()).unwrap();
        r.render(&mut el, &mut RenderContext::new()).await.unwrap();
        let placeholders = el
            .attached
            .as_ref()
            .unwrap()
            .get("placeholders")
            .and_then(Value::as_array)
            .unwrap()
            .clone();
        for (placeholder, id) in case["big_pipe_ids"].as_object().unwrap() {
            let render_array = placeholders
                .get(placeholder.as_str())
                .and_then(Value::as_array)
                .unwrap();
            assert_eq!(
                big_pipe_placeholder_id(placeholder, render_array),
                id.as_str().unwrap(),
                "{}",
                case["name"]
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 7);
}

fn strategy(has_session: bool, nojs_cookie: bool) -> BigPipeStrategy {
    BigPipeStrategy::new(BigPipeRequest {
        method_cacheable: true,
        has_session,
        nojs_cookie,
        ..BigPipeRequest::default()
    })
}

/// `BigPipeStrategy::processPlaceholders()`: JS placeholders, no-JS
/// placeholders with the cookie, attribute-safe placeholders, no session.
#[tokio::test]
async fn big_pipe_strategy_forms() {
    let r = renderer();
    let mut page = common::el(json!({
        "a": {"#markup": "<p>start</p>"},
        "slow": {"#lazy_builder": ["RupalRenderTest::lazyMeta", ["bp"]], "#create_placeholder": true},
        "messages": {"#type": "status_messages"},
    }));
    r.render(&mut page, &mut RenderContext::new())
        .await
        .unwrap();
    let mut placeholders = page
        .attached
        .as_ref()
        .unwrap()
        .get("placeholders")
        .and_then(Value::as_array)
        .unwrap()
        .clone();
    let mut lazy = PhpArray::new();
    lazy.push(Value::str("form_builder:renderFormTokenPlaceholder"));
    lazy.push(Value::Array(PhpArray::new()));
    let mut safe = PhpArray::new();
    safe.insert("#lazy_builder", Value::Array(lazy));
    placeholders.insert("form_token_placeholder_x", Value::Array(safe));
    assert!(
        strategy(false, false)
            .process_placeholders(&placeholders)
            .is_empty()
    );

    let js = strategy(true, false).process_placeholders(&placeholders);
    assert_eq!(js.len(), 2, "status messages deny BigPipe");
    let (key, slow) = js.iter().next().unwrap();
    let key = String::from_utf8(key.to_php_string()).unwrap();
    assert!(key.starts_with("<drupal-render-placeholder"), "{key}");
    let prefix = slow.get("#prefix").and_then(Value::as_str).unwrap();
    assert!(
        prefix.starts_with(
            "<span data-big-pipe-placeholder-id=\"callback=RupalRenderTest%3A%3AlazyMeta&amp;args%5B0%5D=bp&amp;token="
        ),
        "{prefix}"
    );
    assert_eq!(
        slow.get("interface_preview")
            .and_then(|p| p.get("#theme"))
            .and_then(Value::as_str),
        Some("big_pipe_interface_preview")
    );
    let contexts = slow.get("#cache").and_then(|c| c.get("contexts")).unwrap();
    assert_eq!(
        value_to_json(contexts),
        json!(["session.exists", "cookies:big_pipe_nojs"])
    );
    let token = js.get("form_token_placeholder_x").unwrap();
    assert_eq!(
        token.get("#markup").and_then(scalar_to_string).as_deref(),
        Some("big_pipe_nojs_placeholder_attribute_safe:form_token_placeholder_x")
    );
    let contexts = token.get("#cache").and_then(|c| c.get("contexts")).unwrap();
    assert_eq!(value_to_json(contexts), json!(["session.exists"]));

    let nojs = strategy(true, true).process_placeholders(&placeholders);
    let (_, slow) = nojs.iter().next().unwrap();
    let markup = slow.get("#markup").and_then(scalar_to_string).unwrap();
    assert!(
        markup.starts_with("<span data-big-pipe-nojs-placeholder-id=\"callback="),
        "{markup}"
    );
    assert!(
        slow.get("#attached")
            .and_then(|a| a.get("big_pipe_nojs_placeholders"))
            .and_then(|p| p.get(markup.as_str()))
            .is_some()
    );
}

#[test]
fn placeholder_order_is_page_order_without_duplicates() {
    let html = r#"<span data-big-pipe-placeholder-id="b&amp;x">1</span><span data-big-pipe-placeholder-id="a"></span><span data-big-pipe-placeholder-id="b&amp;x"></span>"#;
    assert_eq!(
        rupal_render::bigpipe::placeholder_order(html),
        vec!["b&amp;x".to_owned(), "a".to_owned()]
    );
}
