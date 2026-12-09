//! Rupal's own Jinja2 templates: every template of the
//! built-in themes compiles, and the template API (`items`, `values`,
//! `is empty`, `t()`, attribute objects, autoescape) works on plain Jinja2
//! templates loaded by the engine's Jinja loader, without the Twig
//! translator.

use std::collections::HashMap;
use std::sync::Arc;

use rupal_twig::{TwigEngine, Value};

#[test]
fn every_rupal_template_compiles() {
    let mut count = 0;
    for theme in rupal_template::themes() {
        let templates = rupal_template::Templates::new(theme.name)
            .unwrap()
            .with_override_dir(None);
        for name in templates.names() {
            let source = templates.source(&name).unwrap();
            if let Err(e) = TwigEngine::compile_jinja(&name, &source) {
                panic!("{}: {name}: {e}", theme.name);
            }
            count += 1;
        }
    }
    assert!(count > 60, "{count} templates");
}

fn engine(templates: &[(&str, &str)]) -> TwigEngine {
    let map: HashMap<String, String> = templates
        .iter()
        .map(|(n, s)| ((*n).to_owned(), (*s).to_owned()))
        .collect();
    // Twig names load nothing: a Jinja template never goes through Twig.
    let engine = TwigEngine::new(Box::new(|_| None));
    engine.set_jinja_loader(Arc::new(move |name: &str| map.get(name).cloned()));
    engine
}

#[test]
fn template_api() {
    let e = engine(&[
        (
            "t.html.jinja",
            "{% for k, v in list|items %}{{ k }}={{ v }};{% endfor %}|\
         {% for k, v in map|items %}{{ k }}={{ v }};{% endfor %}|\
         {{ map|values|join(',') }}|\
         {{ 'yes' if '' is empty }}{{ 'no' if 'x' is empty }}|\
         {{ t('Hello @name', {'@name': '<b>'}) }}|\
         {{ 'Save'|t }}|\
         <p{{ create_attribute({'id': 'x'}).addClass('a', none, 'b') }}>|\
         {{ html }}|{% include 'inc.html.jinja' %}",
        ),
        ("inc.html.jinja", "inc:{{ map.b }}"),
    ]);
    let map: std::collections::BTreeMap<&str, Value> =
        [("a", Value::from(1)), ("b", Value::from(2))].into();
    let ctx: std::collections::BTreeMap<&str, Value> = [
        ("list", Value::from(vec!["x", "y"])),
        ("map", Value::from(map)),
        ("html", Value::from("<script>")),
    ]
    .into();
    let ctx = Value::from(ctx);
    let out = e.render("t.html.jinja", ctx).unwrap();
    assert_eq!(
        out,
        "0=x;1=y;|a=1;b=2;|1,2|yes|Hello &lt;b&gt;|Save|\
         <p id=\"x\" class=\"a b\">|&lt;script&gt;|inc:2"
    );
}

/// `locale_translation_update_info` with updates and missing projects
/// (the status report's rows; the demo site has none to show).
#[test]
fn locale_translation_update_info_renders_its_lists() {
    let name = "locale-translation-update-info.html.jinja";
    let source = rupal_template::Templates::new("rupal_base")
        .unwrap()
        .with_override_dir(None)
        .source(name)
        .unwrap();
    let e = engine(&[(name, source.as_str())]);
    let item = |pairs: &[(&'static str, &'static str)]| {
        Value::from(
            pairs
                .iter()
                .map(|(k, v)| (*k, Value::from(*v)))
                .collect::<std::collections::BTreeMap<_, _>>(),
        )
    };
    let ctx: std::collections::BTreeMap<&str, Value> = [
        ("modules", Value::from(vec!["Drupal core", "Views"])),
        (
            "updates",
            Value::from(vec![item(&[("name", "Drupal core")])]),
        ),
        (
            "not_found",
            Value::from(vec![item(&[
                ("name", "Pathauto"),
                ("version", ""),
                ("info", "File not found."),
            ])]),
        ),
    ]
    .into();
    let out = e.render(name, Value::from(ctx)).unwrap();
    let text: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.contains(
            "<summary class=\"r-locale-update__summary\">Updates for: Drupal core, Views</summary>"
        ),
        "{text}"
    );
    assert!(text.contains("<li>Drupal core</li>"), "{text}");
    assert!(
        text.contains("<li>Pathauto (no version). File not found.</li>"),
        "{text}"
    );
    let ctx: std::collections::BTreeMap<&str, Value> = [(
        "not_found",
        Value::from(vec![item(&[("name", "A")]), item(&[("name", "B")])]),
    )]
    .into();
    let out = e.render(name, Value::from(ctx)).unwrap();
    assert!(out.contains("Missing translations for 2 projects"), "{out}");
}

#[test]
fn twig_names_do_not_reach_the_jinja_loader() {
    let e = engine(&[("page.html.jinja", "jinja")]);
    // A Twig template name is not a Rupal template.
    assert!(e.render("page.html.twig", Value::from(())).is_err());
    assert_eq!(
        e.render("page.html.jinja", Value::from(())).unwrap(),
        "jinja"
    );
}

/// Regression: Rupal's `link(text, url)` on a `Url` object is a
/// `#type link` render array printed by the renderer, like Drupal's
/// `TwigExtension::getLink()`. Before, it printed `<a href>` itself, so a
/// route with `_csrf_token` (the account menu's logout link) kept the CSRF
/// placeholder string: the same "token" for every session, and logout
/// failed. The renderer's link pre-render replaces the placeholder per
/// session (proof with two sessions: `scripts/screenshots-rupal.js`).
#[test]
fn link_with_a_url_object_is_a_render_array() {
    let mut e = engine(&[(
        "m.html.jinja",
        "{{ link('Log out', url, {'class': ['r-menu__link']}) }}|{{ link('Plain', '/x') }}",
    )]);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen2 = Arc::clone(&seen);
    e.set_render_callback(Arc::new(move |v: &Value| {
        let get = |k: &str| {
            v.get_item(&Value::from(k))
                .ok()
                .map(|x| x.to_string())
                .unwrap_or_default()
        };
        let has_url = v
            .get_item(&Value::from("#url"))
            .is_ok_and(|u| !u.is_undefined());
        seen2
            .lock()
            .unwrap()
            .push((get("#type"), get("#title"), has_url));
        Ok(Some(
            "<a href=\"/user/logout?token=SESSION\">Log out</a>".to_owned(),
        ))
    }));
    let url = Value::from_object(rupal_twig::LinkUrl {
        href: "/user/logout?token=PLACEHOLDER".into(),
        attributes: Value::from(()),
        route_name: Some("user.logout".into()),
        options: Value::from(()),
    });
    let ctx: std::collections::BTreeMap<&str, Value> = [("url", url)].into();
    let out = e.render("m.html.jinja", Value::from(ctx)).unwrap();
    assert_eq!(
        out,
        "<a href=\"/user/logout?token=SESSION\">Log out</a>|<a href=\"/x\">Plain</a>"
    );
    assert!(!out.contains("PLACEHOLDER"));
    assert_eq!(
        *seen.lock().unwrap(),
        [("link".to_owned(), "Log out".to_owned(), true)]
    );
}
