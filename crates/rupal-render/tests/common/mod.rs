//! Shared helpers for the rupal-render fixture tests: the test callbacks of
//! `fixtures/generate.php` (class `RupalRenderTest`), a cache contexts
//! manager with the reference site's context values, and a test theme with
//! the `container` hook.
#![allow(clippy::unwrap_used, dead_code)]

use rupal_cache::{CacheContextsManager, FixedCacheContext};
use rupal_php_compat::Value;
use rupal_render::element_info::render_attributes;
use rupal_render::markup::{php_float_to_string, scalar_to_string};
use rupal_render::php_json::array_from_json;
use rupal_render::{
    CallbackRegistry, Element, RenderContext, RenderError, RenderString, Renderer, ThemeManager,
};
use serde_json::{Value as Json, json};
use std::sync::Arc;

pub fn fixture(name: &str) -> Json {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

pub fn el(v: Json) -> Element {
    Element::from_php(&array_from_json(&v).unwrap()).unwrap()
}

/// PHP `var_export($v, TRUE)` for scalars.
fn var_export(v: &Value) -> String {
    match v {
        Value::Null => "NULL".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => {
            let s = php_float_to_string(*f);
            if s.contains(['.', 'E', 'N', 'I']) {
                s
            } else {
                format!("{s}.0")
            }
        }
        Value::String(_) => {
            let s = scalar_to_string(v).unwrap();
            format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
        }
        _ => String::new(),
    }
}

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Null)
}

fn s(v: &Value) -> String {
    scalar_to_string(v).unwrap_or_default()
}

pub const T: &str = "RupalRenderTest::";

/// The callbacks of class `RupalRenderTest` in `generate.php`.
pub fn callbacks() -> CallbackRegistry {
    let mut r = CallbackRegistry::with_core();
    r.pre_render(format!("{T}preRenderUpper"), |mut e, _| {
        if let Some(m) = &e.markup {
            e.markup = Some(RenderString::plain(m.as_str().to_ascii_uppercase()));
        }
        Ok(e)
    });
    r.pre_render(format!("{T}preRenderAddChild"), |mut e, _| {
        e.set_child("added", el(json!({"#markup": "[added]", "#weight": -100})));
        Ok(e)
    });
    r.pre_render(format!("{T}preRenderAttach"), |mut e, _| {
        let attached = e.attached.get_or_insert_with(Default::default);
        match attached.entry("library") {
            Value::Array(a) => {
                a.push(Value::str("core/drupal"));
            }
            other => {
                let mut a = rupal_php_compat::PhpArray::new();
                a.push(Value::str("core/drupal"));
                *other = Value::Array(a);
            }
        }
        e.cache_mut()
            .tags
            .get_or_insert_with(Vec::new)
            .push("pre_render_tag".into());
        Ok(e)
    });
    r.pre_render(format!("{T}preRenderPrinted"), |mut e, _| {
        e.set_prop("#printed", &Value::Bool(true))?;
        Ok(e)
    });
    r.pre_render(format!("{T}preRenderSetMarkup"), |mut e, _| {
        e.markup = Some(RenderString::markup("<em>pre</em><script>x</script>"));
        Ok(e)
    });
    r.post_render(format!("{T}postRenderWrap"), |children, _| {
        Ok(format!("<div class=\"post\">{children}</div>"))
    });
    r.post_render(format!("{T}postRenderUpper"), |children, _| {
        Ok(children.to_ascii_uppercase())
    });
    r.lazy_builder_sync(format!("{T}lazyText"), |args| {
        Ok(el(json!({
            "#markup": format!("{} x {}", s(&arg(args, 0)), var_export(&arg(args, 1)))
        })))
    });
    r.lazy_builder_sync(format!("{T}lazyMeta"), |args| {
        let tag = s(&arg(args, 0));
        Ok(el(json!({
            "#markup": format!("<b>meta {tag}</b>"),
            "#cache": {"tags": [tag, "lazy"], "contexts": ["url.query_args"]},
            "#attached": {"library": ["core/once"], "drupalSettings": {"lazy": {tag: true}}},
        })))
    });
    r.lazy_builder_sync(format!("{T}lazyNested"), |args| {
        let depth = arg(args, 0).as_int().unwrap_or(0);
        if depth <= 0 {
            return Ok(el(json!({"#markup": "leaf", "#cache": {"tags": ["leaf"]}})));
        }
        Ok(el(json!({
            "a": {"#markup": format!("d{depth}:")},
            "b": {"#lazy_builder": [format!("{T}lazyNested"), [depth - 1]]},
            "c": {"#lazy_builder": [format!("{T}lazyMaxAge0"), [format!("n{depth}")]]},
        })))
    });
    r.lazy_builder_sync(format!("{T}lazyMaxAge0"), |args| {
        let x = s(&arg(args, 0));
        Ok(el(json!({
            "#markup": format!("now:{x}"),
            "#cache": {"max-age": 0, "tags": [format!("t:{x}")]},
            "#attached": {"library": [format!("core/lib{x}")]},
        })))
    });
    r.lazy_builder_sync(format!("{T}lazyUser"), |_| {
        Ok(el(
            json!({"#markup": "user-specific", "#cache": {"contexts": ["user"]}}),
        ))
    });
    r.lazy_builder_sync(format!("{T}lazySession"), |_| {
        Ok(el(
            json!({"#plain_text": "<session>", "#cache": {"contexts": ["session"]}}),
        ))
    });
    r.lazy_builder_sync(format!("{T}lazySettings"), |args| {
        let key = s(&arg(args, 0));
        Ok(el(json!({
            "#markup": format!("s:{key}"),
            "#attached": {"drupalSettings": {"ph": {key.clone(): 1}, "list": [key]}},
        })))
    });
    r.lazy_builder_sync(format!("{T}lazyEmpty"), |_| Ok(Element::new()));
    r
}

/// Cache contexts with the reference site's values (`render_cache.json`).
pub fn contexts() -> CacheContextsManager {
    let cache = fixture("render_cache.json");
    let values = cache["context_values"].as_object().unwrap();
    let mut m = CacheContextsManager::new();
    let value = |id: &str| -> String {
        values
            .get(id)
            .and_then(Json::as_str)
            .unwrap_or("x")
            .to_owned()
    };
    for id in [
        "user",
        "user.roles",
        "user.permissions",
        "url",
        "url.path",
        "url.query_args",
        "theme",
        "session",
        "session.exists",
        "route",
        "timezone",
    ] {
        let mut context = FixedCacheContext::new(value(id));
        // getCacheableMetadata() on the reference site (anonymous user).
        match id {
            "user.roles" => context.metadata.tags = vec!["config:user.role.anonymous".into()],
            "user.permissions" => context.metadata.tags = vec!["access_policies".into()],
            _ => {}
        }
        m.register(id, Arc::new(context));
    }
    m.register(
        "languages",
        Arc::new(FixedCacheContext::new(value(
            "languages:language_interface",
        ))),
    );
    m
}

/// A theme with the `container` hook of `container.html.twig` (system
/// module, no parent: no classes).
#[derive(Debug)]
pub struct TestTheme;

#[async_trait::async_trait]
impl ThemeManager for TestTheme {
    async fn render(
        &self,
        hook: &str,
        element: &Element,
        _renderer: &Renderer,
        _context: &mut RenderContext,
    ) -> Result<Option<String>, RenderError> {
        match hook {
            "container" => {
                let attributes = element
                    .attributes
                    .as_ref()
                    .map(render_attributes)
                    .unwrap_or_default();
                let children = element
                    .children_markup
                    .as_ref()
                    .map(RenderString::as_str)
                    .unwrap_or_default();
                Ok(Some(format!("<div{attributes}>{children}</div>\n")))
            }
            _ => Ok(Some(String::new())),
        }
    }
}

pub fn renderer() -> Renderer {
    Renderer::builder()
        .callbacks(callbacks())
        .contexts(Arc::new(contexts()))
        .theme(Arc::new(TestTheme))
        .build()
}
