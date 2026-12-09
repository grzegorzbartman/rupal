//! `#attributes` that `FormBuilder` puts on a lazy builder element (an
//! entity view that PHP renders with `#pre_render`) reach the built element
//! first, before its own attributes (the
//! `data-drupal-selector` of the media library widget's rendered entity).
// Test helpers use unwrap.
#![allow(clippy::unwrap_used)]

mod common;

use common::{callbacks, contexts, el};
use rupal_render::Renderer;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn lazy_element_attributes_go_first_into_the_built_element() {
    let mut cb = callbacks();
    cb.lazy_builder_sync("test_entity_view".to_owned(), |_| {
        Ok(el(json!({
            "#type": "html_tag",
            "#tag": "article",
            "#attributes": {"class": ["preview"]},
            "#value": "x",
        })))
    });
    let renderer = Renderer::builder()
        .callbacks(cb)
        .contexts(Arc::new(contexts()))
        .theme(Arc::new(common::TestTheme))
        .build();
    let mut with = el(json!({
        "#lazy_builder": ["test_entity_view", []],
        "#attributes": {"data-drupal-selector": "edit-rendered-entity"},
    }));
    assert_eq!(
        renderer.render_root(&mut with).await.unwrap(),
        "<article data-drupal-selector=\"edit-rendered-entity\" class=\"preview\">x</article>\n"
    );
    let mut without = el(json!({"#lazy_builder": ["test_entity_view", []]}));
    assert_eq!(
        renderer.render_root(&mut without).await.unwrap(),
        "<article class=\"preview\">x</article>\n"
    );
}
