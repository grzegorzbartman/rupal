//! `render_markup_only()` gives what
//! `Renderer::render()` gives for an array with only `#markup` or
//! `#plain_text`, and leaves the render context as it was (the element
//! bubbles nothing); it refuses every other array.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::markup_value;
use rupal_render::{
    BubbleableMetadata, Element, ElementInfoManager, RenderContext, Renderer, render_markup_only,
};

fn one(key: &str, v: Value) -> PhpArray {
    let mut a = PhpArray::new();
    a.insert(key, v);
    a
}

#[tokio::test]
async fn markup_only_arrays_render_like_the_renderer() {
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .build();
    let arrays = [
        one("#markup", Value::str("<em>a</em><script>alert(1)</script>")),
        one("#markup", Value::str("<a href=\"javascript:x()\">j</a>")),
        one("#markup", markup_value("<script>kept</script>")),
        one("#markup", Value::str("")),
        one("#markup", Value::Int(7)),
        one("#markup", Value::Bool(false)),
        one("#plain_text", Value::str("<b>&amp;</b>")),
        one("#plain_text", markup_value("<b>x</b>")),
        one("#plain_text", Value::Float(1.5)),
    ];
    for a in &arrays {
        let local = render_markup_only(a, renderer.protocols())
            .unwrap_or_else(|| panic!("{a:?}: not markup only"));
        // Rendered inside an outer frame with metadata, as a printed array
        // inside a template is.
        let mut context = RenderContext::new();
        let mut outer = Element::new();
        outer.cache_mut().tags = Some(vec!["node:1".into(), "a".into()]);
        outer.cache_mut().contexts = Some(vec!["user".into()]);
        context.push(BubbleableMetadata::from_element(&outer));
        let before = format!("{:?}", context.top());
        let mut el = Element::from_php(a).unwrap();
        let rendered = renderer.render(&mut el, &mut context).await.unwrap();
        assert_eq!(local, rendered, "{a:?}");
        assert_eq!(context.len(), 1);
        assert_eq!(format!("{:?}", context.top()), before, "{a:?}: bubbled");
    }
    let mut two = one("#markup", Value::str("x"));
    two.insert("#prefix", Value::str("<p>"));
    let mut cached = one("#markup", Value::str("x"));
    cached.insert("#cache", Value::Array(one("max-age", Value::Int(0))));
    for a in [
        two,
        cached,
        one("#markup", Value::Null),
        one("#markup", Value::Array(PhpArray::new())),
        one("#type", Value::str("markup")),
        one("child", Value::Array(one("#markup", Value::str("x")))),
        PhpArray::new(),
    ] {
        assert_eq!(render_markup_only(&a, renderer.protocols()), None, "{a:?}");
    }
}
