//! Single-directory components in templates: the
//! `provider:name` loader, the component prologue (`attach_library()`,
//! `data-component-id`, `componentMetadata`) and `icon()`.
//! Outputs are PHP's (`rupal-theme/tests/fixtures/sdc/sdc.json` renders the
//! same templates through the renderer).

#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex};

use rupal_twig::{ComponentTemplate, TwigEngine, Value};

const BADGE: &str = "<div{{ attributes.addClass('toolbar-badge', 'toolbar-badge--' ~ status|default('info')) }}>\n  {% block label %}\n    {{ label }}\n  {% endblock %}\n</div>\n";

fn engine(main: &'static str) -> (TwigEngine, Arc<Mutex<Vec<String>>>) {
    let mut e = TwigEngine::new(Box::new(move |name| {
        (name == "main").then(|| main.to_owned())
    }));
    e.set_component_loader(Arc::new(|name: &str| {
        (name == "navigation:badge").then(|| ComponentTemplate {
            id: "navigation:badge".into(),
            library: "core/components.navigation--badge".into(),
            source: BADGE.into(),
            metadata: rupal_twig::value_from_json(&serde_json::json!({
                "path": "core/modules/navigation/components/badge",
                "machineName": "badge",
            })),
        })
    }));
    let libs: Arc<Mutex<Vec<String>>> = Arc::default();
    let l = libs.clone();
    e.set_attach_library_callback(Arc::new(move |name: &str| {
        l.lock().unwrap().push(name.to_owned());
        Ok(String::new())
    }));
    (e, libs)
}

fn render(main: &'static str) -> (String, Vec<String>) {
    let (e, libs) = engine(main);
    let out = e.render("main", Value::from(())).unwrap();
    let l = libs.lock().unwrap().clone();
    (out, l)
}

#[test]
fn include_adds_component_id_and_library() {
    let (out, libs) = render(
        "{{ include('navigation:badge', {status: 'info', label: 'Hi'}, with_context: false) }}",
    );
    assert_eq!(
        out,
        "<div data-component-id=\"navigation:badge\" class=\"toolbar-badge toolbar-badge--info\">\n      Hi\n  </div>\n"
    );
    assert_eq!(libs, ["core/components.navigation--badge"]);
}

#[test]
fn embed_blocks_see_the_component_context() {
    let (out, libs) = render(
        "{% embed 'navigation:badge' %}{% block label %}One {{ attributes.hasAttribute('data-component-id') ? 'yes' }}{% endblock %}{% endembed %}|{% embed 'navigation:badge' with {status: 'success'} %}{% block label %}Two{% endblock %}{% endembed %}",
    );
    assert_eq!(
        out,
        "<div data-component-id=\"navigation:badge\" class=\"toolbar-badge toolbar-badge--info\">\n  One yes</div>\n|<div data-component-id=\"navigation:badge\" class=\"toolbar-badge toolbar-badge--success\">\n  Two</div>\n"
    );
    assert_eq!(libs.len(), 2);
}

#[test]
fn shared_attribute_object_is_changed() {
    let (out, _) = render(
        "{% set a = create_attribute({'class': ['shared']}) %}{{ include('navigation:badge', {attributes: a, label: 'L'}) }}[{{ a }}]",
    );
    assert_eq!(
        out,
        "<div class=\"shared toolbar-badge toolbar-badge--info\" data-component-id=\"navigation:badge\">\n      L\n  </div>\n[ class=\"shared toolbar-badge toolbar-badge--info\" data-component-id=\"navigation:badge\"]"
    );
}

#[test]
fn variant_and_metadata() {
    let (e, _) = engine("unused");
    let out = e
        .render_inline(
            "{{ include('navigation:badge', {variant: 'big', label: 'V'}) }}",
            Value::from(()),
        )
        .unwrap();
    assert!(
        out.starts_with(
            "<div data-component-id=\"navigation:badge\" data-component-variant=\"big\" class="
        ),
        "{out}"
    );
}

#[test]
fn icon_function_returns_a_render_array() {
    let e = TwigEngine::new(Box::new(|_| None));
    let out = e
        .render_inline(
            "{{ icon('navigation', 'chevron', {size: 16})|json_encode|raw }}|{{ icon('navigation', null)|length }}|{{ icon(null, 'x')|length }}",
            Value::from(()),
        )
        .unwrap();
    assert_eq!(
        out,
        "{\"#type\":\"icon\",\"#pack_id\":\"navigation\",\"#icon_id\":\"chevron\",\"#settings\":{\"size\":16}}|0|0"
    );
}
