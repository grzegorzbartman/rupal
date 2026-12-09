//! In-place renders of printed arrays:
//! `rupal_render::render_in_place()` gives what `Renderer::render()` gives
//! for links, `html_tag`, dropbuttons, item lists with links, form inputs,
//! attachments and nested containers: the same markup, and the same render
//! context after its metadata is merged (`apply_bubbled()`), also on a plain
//! thread without a runtime (a template thread). Arrays that need the async
//! renderer are refused and leave nothing behind. A template that mixes
//! in-place renders and round trips gives the same output and bubbled
//! metadata with in-place renders on and off.
//!
//! This file is its own test binary: the in-place switch and the bridge
//! counters are process-wide.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::{array_from_json, array_to_json};
use rupal_render::{
    BubbleableMetadata, CallbackRegistry, Element, ElementInfoManager, RenderContext, Renderer,
    apply_bubbled, render_in_place,
};
use rupal_routing::{GeneratedUrl, Url, UrlTarget};
use rupal_theme::values::url_value;
use rupal_theme::{ActiveTheme, TwigThemeManager};
use serde_json::json;

const LAZY: &str = "test:lazy";

fn generate(url: &Url) -> Option<GeneratedUrl> {
    let (path, contexts) = match &url.target {
        UrlTarget::Route { name, .. } if name == "<current>" => {
            ("/current".to_owned(), vec!["route".to_owned()])
        }
        UrlTarget::Route { name, .. } => (format!("/r/{name}"), Vec::new()),
        UrlTarget::Unrouted { uri, .. } => (uri.clone(), Vec::new()),
    };
    let absolute = url
        .options
        .get("absolute")
        .is_some_and(|v| matches!(v, Value::Bool(true)));
    let mut cache_contexts = contexts;
    if absolute {
        cache_contexts.push("url.site".to_owned());
    }
    Some(GeneratedUrl {
        url: if absolute {
            format!("http://example.com{path}")
        } else {
            path
        },
        cache_contexts,
        csrf_placeholders: Vec::new(),
    })
}

/// A renderer and its theme manager (the owner of the bridge counts).
fn renderer(override_dir: Option<&std::path::Path>) -> (Renderer, Arc<TwigThemeManager>) {
    renderer_with(override_dir, true)
}

/// `in_place`: [`rupal_render::RendererBuilder::in_place`].
fn renderer_with(
    override_dir: Option<&std::path::Path>,
    in_place: bool,
) -> (Renderer, Arc<TwigThemeManager>) {
    let data = common::load("registry.json");
    let templates = rupal_template::Templates::new("rupal_base")
        .unwrap()
        .with_override_dir(override_dir.map(std::path::Path::to_path_buf));
    let theme = TwigThemeManager::new(
        ActiveTheme {
            name: "rupal_base".to_owned(),
            path: data["themes"]["stark"]["path"].as_str().unwrap().to_owned(),
            regions: Vec::new(),
        },
        common::build_registry("stark"),
        HashMap::new(),
        Vec::new(),
    )
    .with_rupal_templates(Arc::new(templates))
    .with_urls(generate)
    .with_internal_paths(|url| match &url.target {
        UrlTarget::Route { name, .. } => Some(format!("r/{name}")),
        UrlTarget::Unrouted { .. } => None,
    });
    let mut callbacks = CallbackRegistry::with_core();
    theme.register_link_callbacks(&mut callbacks);
    callbacks.lazy_builder_sync(LAZY, |_| {
        let a = array_from_json(&json!({
            "#markup": "<b>lazy</b>",
            "#attached": {"library": ["test/lazy"]},
            "#cache": {"tags": ["lazy:1"], "contexts": ["user"]}
        }))
        .unwrap();
        Element::from_php(&a)
    });
    let theme = Arc::new(theme);
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(callbacks)
        .theme(theme.clone())
        .in_place(in_place)
        .build();
    (renderer, theme)
}

fn url(route: &str, options: serde_json::Value) -> Value {
    url_value(&Url::from_route(
        route,
        PhpArray::new(),
        array_from_json(&options).unwrap_or_default(),
    ))
}

fn with(mut a: PhpArray, key: &str, v: Value) -> PhpArray {
    a.insert(key, v);
    a
}

fn arr(j: serde_json::Value) -> PhpArray {
    array_from_json(&j).unwrap()
}

/// The arrays that render in place: name, array.
fn cases() -> Vec<(&'static str, PhpArray)> {
    let link = |title: serde_json::Value, route: &str, options: serde_json::Value| {
        with(
            arr(json!({"#type": "link", "#title": title, "#attributes": {"class": ["button"]}})),
            "#url",
            url(route, options),
        )
    };
    let mut links = PhpArray::new();
    for (key, title) in [("edit", "Edit"), ("delete", "Delete <x>")] {
        let mut l = arr(json!({"title": title}));
        l.insert(
            "url",
            url(
                &format!("entity.node.{key}_form"),
                json!({"query": {"destination": "/admin/content"}}),
            ),
        );
        links.insert(key, Value::Array(l));
    }
    let dropbutton = with(
        arr(json!({
            "#theme": "links__dropbutton__operations",
            "#attributes": {"class": ["dropbutton"]},
            "#theme_wrappers": ["dropbutton_wrapper"],
            "#attached": {"library": ["core/drupal.dropbutton"]},
        })),
        "#links",
        Value::Array(links),
    );
    let mut items = PhpArray::new();
    items.push(Value::Array(link(json!("One"), "system.admin", json!({}))));
    items.push(Value::Array(arr(json!({
        "#markup": "two",
        "#cache": {"tags": ["item:2"]},
        "#attached": {"library": ["test/two"]}
    }))));
    items.push(Value::str("three <i>"));
    let item_list = with(
        arr(json!({"#theme": "item_list"})),
        "#items",
        Value::Array(items),
    );
    let mut container = arr(json!({
        "#type": "container",
        "#attributes": {"class": ["c"]},
        "#cache": {"contexts": ["languages:language_interface"]},
        "a": {"#type": "html_tag", "#tag": "em", "#value": "a",
              "#attached": {"library": ["test/a"], "drupalSettings": {"x": {"a": 1}}}},
        "c": {"#markup": "c", "#weight": -1, "#attached": {"library": ["test/c"]},
              "#cache": {"max-age": 30}}
    }));
    container.insert(
        "b",
        Value::Array(link(json!("B"), "<current>", json!({"absolute": true}))),
    );
    vec![
        (
            "link",
            link(
                json!("Edit <b>"),
                "entity.node.edit_form",
                json!({"query": {"destination": "/admin/content"}}),
            ),
        ),
        (
            "link with an array title and active class",
            link(
                json!({"#markup": "<em>x</em>", "#cache": {"tags": ["t:1"]}}),
                "system.admin",
                json!({"set_active_class": true, "query": {"a": "b"}}),
            ),
        ),
        (
            "link to <current>, absolute",
            link(json!("Here"), "<current>", json!({"absolute": true})),
        ),
        (
            "html_tag",
            arr(json!({
                "#type": "html_tag", "#tag": "span", "#value": "x <y>",
                "#attributes": {"class": ["a"], "title": "t"},
                "#attached": {"library": ["core/drupal"]},
                "#cache": {"tags": ["node:1"], "contexts": ["user.permissions"], "max-age": 60}
            })),
        ),
        ("dropbutton", dropbutton),
        ("item list with a link", item_list),
        (
            "checkbox input in a form element",
            arr(json!({
                "#theme": "input__checkbox",
                "#theme_wrappers": ["form_element"],
                "#type": "checkbox",
                "#title": "Update node 1",
                "#title_display": "invisible",
                "#attributes": {"type": "checkbox", "name": "node_bulk_form[0]", "value": "1",
                                "class": ["form-checkbox"]},
                "#id": "edit-node-bulk-form-0",
                "#children": ""
            })),
        ),
        (
            "attach_library()",
            arr(json!({"#attached": {"library": ["core/once"]}})),
        ),
        (
            "absolute url()",
            arr(json!({"#markup": "http://example.com/x", "#cache": {"contexts": ["url.site"]}})),
        ),
        ("nested container", container),
        (
            "prefixed markup",
            arr(
                json!({"#prefix": "<i>", "#markup": "<em>m</em><script>s</script>", "#suffix": "</i>"}),
            ),
        ),
        (
            "access denied",
            arr(json!({"#markup": "hidden", "#access": false})),
        ),
    ]
}

/// The arrays that need the async renderer.
fn refused() -> Vec<(&'static str, PhpArray)> {
    vec![
        (
            "lazy builder",
            arr(json!({"#lazy_builder": [LAZY, []], "#cache": {"tags": ["x"]}})),
        ),
        (
            "child with cache keys",
            arr(json!({"a": {"#markup": "a", "#cache": {"keys": ["k"]}}})),
        ),
        (
            "nested lazy builder",
            arr(json!({"#theme": "item_list", "#items": [{"#lazy_builder": [LAZY, []]}]})),
        ),
    ]
}

/// An outer frame with metadata, as the frame of the element whose template
/// prints the array.
fn outer() -> RenderContext {
    let mut context = RenderContext::new();
    let mut el = Element::new();
    el.cache_mut().tags = Some(vec!["node:9".into(), "a".into()]);
    el.cache_mut().contexts = Some(vec!["user".into()]);
    el.attached = Some(arr(
        json!({"library": ["outer/lib"], "drupalSettings": {"x": {"o": 2}}}),
    ));
    context.push(BubbleableMetadata::from_element(&el));
    context
}

#[tokio::test]
async fn in_place_renders_equal_the_renderer() {
    let (renderer, _) = renderer(None);
    let shared = renderer.shared();
    assert!(Arc::ptr_eq(&shared, &shared.shared()));
    for (name, array) in cases() {
        let mut real_context = outer();
        let mut el = Element::from_php(&array).unwrap();
        let real = renderer.render(&mut el, &mut real_context).await.unwrap();
        for thread in [false, true] {
            let (markup, bubbled) = if thread {
                // A plain thread without a runtime, as a template thread.
                let shared = Arc::clone(&shared);
                let a = array.clone();
                std::thread::spawn(move || render_in_place(&shared, &a))
                    .join()
                    .unwrap()
            } else {
                render_in_place(&shared, &array)
            }
            .unwrap_or_else(|| panic!("{name}: not rendered in place"));
            assert_eq!(markup, real, "{name} (thread {thread})");
            let mut context = outer();
            apply_bubbled(&mut context, bubbled);
            assert_eq!(context.len(), real_context.len(), "{name}");
            assert_eq!(
                format!("{:?}", context.top()),
                format!("{:?}", real_context.top()),
                "{name} (thread {thread}): bubbled metadata"
            );
        }
    }
}

#[tokio::test]
async fn arrays_that_need_the_async_renderer_are_refused() {
    let (renderer, _) = renderer(None);
    let shared = renderer.shared();
    for (name, array) in refused() {
        assert!(
            render_in_place(&shared, &array).is_none(),
            "{name}: rendered in place"
        );
        // The normal render works.
        let mut context = outer();
        let mut el = Element::from_php(&array).unwrap();
        let out = renderer.render(&mut el, &mut context).await.unwrap();
        assert!(out.contains("lazy") || out.contains('a'), "{name}: {out}");
    }
    assert!(!rupal_render::in_place::active());
}

#[tokio::test]
async fn templates_give_the_same_page_with_in_place_renders_on_and_off() {
    let dir = std::env::temp_dir().join(format!("rupal-in-place-{}", std::process::id()));
    let templates = dir.join("rupal_base").join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    // Prints each item; the attach_library() call between them.
    std::fs::write(
        templates.join("item-list--mixed.html.jinja"),
        "<ul>{% for k, i in items|items %}<li>{{ i.value }}</li>{% if loop.index == 2 %}\
         {{ attach_library('test/between') }}{% endif %}{% endfor %}</ul>",
    )
    .unwrap();
    let mixed = || {
        let mut items = PhpArray::new();
        // A block uses an HTML ID: the inline attempt of the template
        // renders it in place, then stops at the lazy builder; the run on
        // the template thread must get the same ID (`block-x`, not
        // `block-x--2`).
        items.push(Value::Array(arr(json!({
            "#theme": "block", "#id": "x", "#plugin_id": "system_powered_by_block",
            "#base_plugin_id": "system_powered_by_block", "#derivative_plugin_id": null,
            "#configuration": {"label": "L", "label_display": "0", "provider": "system"},
            "content": {"#markup": "c"}
        }))));
        let mut cases = cases().into_iter();
        // A link, the lazy builder (a round trip), an html_tag, a
        // dropbutton, the lazy builder again, a nested container.
        items.push(Value::Array(cases.next().unwrap().1));
        items.push(Value::Array(arr(json!({"#lazy_builder": [LAZY, []]}))));
        let rest: Vec<_> = cases.collect();
        items.push(Value::Array(rest[2].1.clone()));
        items.push(Value::Array(rest[3].1.clone()));
        items.push(Value::Array(arr(json!({"#lazy_builder": [LAZY, []]}))));
        items.push(Value::Array(rest[8].1.clone()));
        let a = with(
            arr(json!({"#theme": ["item_list__mixed", "item_list"],
                       "#cache": {"tags": ["list"]}})),
            "#items",
            Value::Array(items),
        );
        Element::from_php(&a).unwrap()
    };
    let mut results = Vec::new();
    for on in [true, false, true] {
        // A request's renderer and theme manager: the counts are this
        // render's only, whatever other tests render meanwhile.
        let (renderer, theme) = renderer_with(Some(&dir), on);
        let mut el = mixed();
        let out = renderer.render_in_isolation(&mut el).await.unwrap();
        let counts = theme.bridge_counts();
        let in_place = counts.in_place_arrays;
        let requests = counts.requests;
        if on {
            assert!(in_place >= 5, "in place {in_place}");
            assert_eq!(requests, 2, "the two lazy builders");
        } else {
            assert_eq!(in_place, 0);
        }
        let cache = el.cache.as_ref().map(|c| array_to_json(&c.to_php()));
        let attached = el.attached.as_ref().map(array_to_json);
        results.push((out, format!("{cache:?}"), format!("{attached:?}")));
    }
    assert!(results[0].0.contains("<b>lazy</b>"), "{}", results[0].0);
    assert!(results[0].0.contains("id=\"block-x\""), "{}", results[0].0);
    assert!(results[0].2.contains("test/between"), "{}", results[0].2);
    assert_eq!(results[0], results[1], "in place on and off differ");
    assert_eq!(results[0], results[2]);
    std::fs::remove_dir_all(&dir).unwrap();
}
