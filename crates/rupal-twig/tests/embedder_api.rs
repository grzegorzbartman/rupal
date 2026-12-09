//! The embedder API that rupal-theme uses: render callback, attach_library,
//! active theme, path()/url(), method calls on null.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use rupal_twig::{TwigEngine, Value};

fn engine(src: &'static str) -> TwigEngine {
    TwigEngine::new(Box::new(move |name: &str| {
        (name == "t.html.twig").then(|| src.to_string())
    }))
}

fn ctx(json: &str) -> Value {
    rupal_twig::value_from_json(&serde_json::from_str(json).unwrap())
}

#[test]
fn method_call_on_null_is_null() {
    // default_admin details.html.twig: `description_attributes.addClass(...)`
    // when the variable is null.
    let e = engine("[{{ attributes.addClass('x') }}][{{ missing.foo().bar() }}]");
    assert_eq!(e.render("t.html.twig", ctx("{}")).unwrap(), "[][]");
    let e = engine("<b{{ attributes.addClass('x') }}>");
    let out = e
        .render("t.html.twig", ctx(r#"{"attributes": {"__attribute": {}}}"#))
        .unwrap();
    assert_eq!(out, "<b class=\"x\">");
}

#[test]
fn attribute_class_prints_as_a_string() {
    // default_admin update-version.html.twig: `class="{{ attributes.class }} ..."`
    // prints the AttributeArray (array_unique(array_filter()), escaped).
    let e = engine("<div class=\"{{ attributes.class }} v\"{{ attributes|without('class') }}>");
    let out = e
        .render(
            "t.html.twig",
            ctx(r#"{"attributes": {"__attribute": {"class": ["a", "", "b", "a"], "id": "x"}}}"#),
        )
        .unwrap();
    assert_eq!(out, "<div class=\"a b v\" id=\"x\">");
}

#[test]
fn date_filter_uses_the_format_date_callback() {
    let mut e = engine("{{ d|date('Y-M-d') }}|{{ d|date }}");
    e.set_format_date_callback(Arc::new(|ts, kind, format, tz| {
        Ok(format!("{ts}/{kind}/{format}/{tz}"))
    }));
    let out = e
        .render("t.html.twig", ctx(r#"{"d": "1796400000"}"#))
        .unwrap();
    assert_eq!(
        out,
        "1796400000/custom/Y-M-d/|1796400000/custom/F j, Y H:i/"
    );
}

#[test]
fn render_callback_sees_filtered_render_arrays() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let mut e =
        engine("{{ content|without('b') }}|{% for k in content|keys %}{{ k }},{% endfor %}");
    e.set_render_callback(Arc::new(move |v: &Value| {
        let keys: Vec<String> = v.try_iter().unwrap().map(|k| k.to_string()).collect();
        log.lock().unwrap().push(keys.join(","));
        Ok(Some(format!("<rendered {}>", keys.join(","))))
    }));
    let out = e
        .render(
            "t.html.twig",
            ctx(r##"{"content": {"a": {"#markup": "A"}, "b": {"#markup": "B"}}}"##),
        )
        .unwrap();
    assert_eq!(out, "<rendered a>|a,b,");
    assert_eq!(*seen.lock().unwrap(), vec!["a".to_string()]);
}

#[test]
fn render_callback_none_uses_builtin_renderer() {
    let mut e = engine("{{ content }}");
    e.set_render_callback(Arc::new(|_v: &Value| Ok(None)));
    let out = e
        .render(
            "t.html.twig",
            ctx(r##"{"content": {"#markup": "<b>x</b>"}}"##),
        )
        .unwrap();
    assert_eq!(out, "<b>x</b>");
}

#[test]
fn attach_library_active_theme_and_urls() {
    let libs: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = libs.clone();
    let mut e = engine(
        "{{ attach_library('claro/details') }}{{ active_theme() }}:{{ active_theme_path() }} \
         {{ path('entity.node.canonical', {'node': 1}) }} {{ url('<front>') }}",
    );
    e.set_attach_library_callback(Arc::new(move |name: &str| {
        log.lock().unwrap().push(name.to_string());
        Ok(String::new())
    }));
    e.set_active_theme("claro", "core/themes/claro");
    e.set_url_callback(Arc::new(|route, params, _options, absolute| {
        let base = if absolute { "http://example.com" } else { "" };
        Ok(match route {
            "<front>" => format!("{base}/"),
            _ => format!("{base}/node/{}", params.get_attr("node").unwrap()),
        })
    }));
    let out = e.render("t.html.twig", ctx("{}")).unwrap();
    assert_eq!(out, "claro:core/themes/claro /node/1 http://example.com/");
    assert_eq!(*libs.lock().unwrap(), vec!["claro/details".to_string()]);
}

/// Twig `ForNode`: a variable created inside a loop is dropped when the loop
/// ends, so an inner loop's assignment does not reach the next iteration of
/// the outer loop; a variable that existed before the loop keeps its value
/// (default_admin `views-view-table.html.twig`).
#[test]
fn loop_variables_follow_twig_scoping() {
    let e = engine(
        "{% set kept = 'a' %}{% for row in [1, 2] %}{% for c in [1, 2] %}[{{ x|default('-') }}]{% if c == 2 %}{% set x = row %}{% endif %}{% set kept = kept ~ c %}{% endfor %}{% endfor %}{{ kept }}",
    );
    assert_eq!(
        e.render("t.html.twig", ctx("{}")).unwrap(),
        "[-][-][-][-]a1212"
    );
}
