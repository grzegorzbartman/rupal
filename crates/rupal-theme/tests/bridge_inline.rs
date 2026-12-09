//! Inline template renders: a template that
//! prints no render array (or only `#markup` arrays) renders on the calling
//! thread, with no hop to a template thread; a template that prints an array
//! that needs the renderer renders on a template thread from the start. The
//! output is the same with inline renders on and off. (The nesting limit of
//! an inline attempt: `rupal-twig/tests/nesting_limit.rs`.)
//!
//! This file is its own test binary: the inline switch is process-wide (the
//! bridge counts belong to each theme manager).

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::{CallbackRegistry, Element, ElementInfoManager, Renderer};
use rupal_theme::{ActiveTheme, TemplateBridgeCounts, TwigThemeManager, set_inline_templates};

/// A renderer and its theme manager (the owner of the bridge counts);
/// `in_place`: [`rupal_render::RendererBuilder::in_place`].
fn renderer(override_dir: &std::path::Path, in_place: bool) -> (Renderer, Arc<TwigThemeManager>) {
    let data = common::load("registry.json");
    let templates = rupal_template::Templates::new("rupal_base")
        .unwrap()
        .with_override_dir(Some(override_dir.to_path_buf()));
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
    .with_rupal_templates(Arc::new(templates));
    let theme = Arc::new(theme);
    let renderer = Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(CallbackRegistry::with_core())
        .theme(theme.clone())
        .in_place(in_place)
        .build();
    (renderer, theme)
}

/// What the third item of the list is.
#[derive(Debug, Clone, Copy)]
enum Third {
    /// No third item.
    None,
    /// `['#markup' => '<em>three</em>']`: rendered where the template runs.
    Markup,
    /// `['#prefix' => ..., '#markup' => ...]`: needs the renderer.
    Prefixed,
}

/// An `item_list` (with the suggestion `theme`) of plain strings and a
/// third item.
fn item_list(theme: &str, third: Third) -> Element {
    let mut a = PhpArray::new();
    let mut hooks = PhpArray::new();
    hooks.push(Value::str(&format!("item_list__{theme}")));
    hooks.push(Value::str("item_list"));
    a.insert("#theme", Value::Array(hooks));
    let mut items = PhpArray::new();
    items.push(Value::str("one <b>"));
    items.push(Value::str("two"));
    let mut markup = PhpArray::new();
    match third {
        Third::None => {}
        Third::Markup => {
            markup.insert("#markup", Value::str("<em>three</em><script>x</script>"));
            items.push(Value::Array(markup));
        }
        Third::Prefixed => {
            markup.insert("#prefix", Value::str("<i>"));
            markup.insert("#markup", Value::str("<em>three</em>"));
            items.push(Value::Array(markup));
        }
    }
    a.insert("#items", Value::Array(items));
    Element::from_php(&a).unwrap()
}

fn delta(theme: &TwigThemeManager, before: TemplateBridgeCounts) -> TemplateBridgeCounts {
    let now = theme.bridge_counts();
    TemplateBridgeCounts {
        inline_renders: now.inline_renders - before.inline_renders,
        inline_stops: now.inline_stops - before.inline_stops,
        thread_renders: now.thread_renders - before.thread_renders,
        requests: now.requests - before.requests,
        local_arrays: now.local_arrays - before.local_arrays,
        in_place_arrays: now.in_place_arrays - before.in_place_arrays,
        in_place_stops: now.in_place_stops - before.in_place_stops,
    }
}

async fn render(
    (renderer, theme): &(Renderer, Arc<TwigThemeManager>),
    mut el: Element,
) -> (String, TemplateBridgeCounts) {
    let before = theme.bridge_counts();
    let out = renderer.render_in_isolation(&mut el).await.unwrap();
    (out, delta(theme, before))
}

fn counts(
    inline_renders: u64,
    inline_stops: u64,
    thread_renders: u64,
    requests: u64,
    local_arrays: u64,
) -> TemplateBridgeCounts {
    TemplateBridgeCounts {
        inline_renders,
        inline_stops,
        thread_renders,
        requests,
        local_arrays,
        in_place_arrays: 0,
        in_place_stops: 0,
    }
}

#[tokio::test]
async fn leaf_templates_render_without_a_thread_hop() {
    let dir = std::env::temp_dir().join(format!("rupal-bridge-inline-{}", std::process::id()));
    let templates = dir.join("rupal_base").join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    let list = "<ul>{% for k, i in items|items %}<li>{{ i.value }}</li>{% endfor %}</ul>";
    std::fs::write(templates.join("item-list--plain.html.jinja"), list).unwrap();
    // Includes itself 12 times (Jinja's own includes: MiniJinja's recursion
    // limit, not rupal-twig's nesting count).
    std::fs::write(
        templates.join("item-list--deep.html.jinja"),
        "{% set n = 12 %}{% include 'deep-level.html.jinja' %}",
    )
    .unwrap();
    std::fs::write(
        templates.join("deep-level.html.jinja"),
        "{% if n > 0 %}{% set n = n - 1 %}[{% include 'deep-level.html.jinja' %}]{% endif %}",
    )
    .unwrap();
    let renderer = renderer(&dir, true);

    let cases = [
        ("plain", Third::None),
        ("plain", Third::Markup),
        ("plain", Third::Prefixed),
        ("deep", Third::None),
    ];
    let mut inline_outputs = Vec::new();
    set_inline_templates(true);
    for (theme, third) in cases {
        inline_outputs.push(render(&renderer, item_list(theme, third)).await);
    }
    set_inline_templates(false);
    for (i, (theme, third)) in cases.into_iter().enumerate() {
        let (out, c) = render(&renderer, item_list(theme, third)).await;
        assert_eq!(
            out, inline_outputs[i].0,
            "{theme} {third:?}: inline and thread differ"
        );
        assert_eq!(c.inline_renders + c.inline_stops, 0, "{c:?}");
        assert_eq!(c.thread_renders, 1, "{c:?}");
    }
    set_inline_templates(true);

    // Strings only: rendered here, no thread, no round trip.
    let (out, c) = &inline_outputs[0];
    assert_eq!(out, "<ul><li>one &lt;b&gt;</li><li>two</li></ul>");
    assert_eq!(*c, counts(1, 0, 0, 0, 0));
    // A `#markup` array renders here too, filtered like the renderer does.
    let (out, c) = &inline_outputs[1];
    assert_eq!(
        out,
        "<ul><li>one &lt;b&gt;</li><li>two</li><li><em>three</em>x</li></ul>"
    );
    assert_eq!(*c, counts(1, 0, 0, 0, 1));
    // An array that needs the renderer renders in place: no thread, no round trip.
    let (out, c) = &inline_outputs[2];
    let prefixed = "<ul><li>one &lt;b&gt;</li><li>two</li><li><i><em>three</em></li></ul>";
    assert_eq!(out, prefixed);
    assert_eq!(
        *c,
        TemplateBridgeCounts {
            in_place_arrays: 1,
            ..counts(1, 0, 0, 0, 0)
        }
    );
    // Without in-place renders it stops the attempt; the template thread
    // renders the whole template and the array (one round trip).
    let off = self::renderer(&dir, false);
    let (out, c) = render(&off, item_list("plain", Third::Prefixed)).await;
    assert_eq!(out, prefixed);
    assert_eq!(c, counts(0, 1, 1, 1, 0));
    let (out, c) = &inline_outputs[3];
    assert_eq!(out, &format!("{}{}", "[".repeat(12), "]".repeat(12)));
    assert_eq!(*c, counts(1, 0, 0, 0, 0));
    std::fs::remove_dir_all(&dir).unwrap();
}
