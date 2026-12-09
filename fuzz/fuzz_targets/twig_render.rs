//! Twig translator + render (sandbox on, fuel limit): no panic, no
//! unbounded recursion, bounded work per input.
#![no_main]

use std::sync::Mutex;

use libfuzzer_sys::fuzz_target;
use rupal_twig::{Attribute, TwigEngine, Url, Value};

/// The current input, also served as the template `self.html.twig`.
static CURRENT: Mutex<String> = Mutex::new(String::new());

fn engine() -> TwigEngine {
    let mut engine = TwigEngine::new(Box::new(|name: &str| {
        match name {
        "self.html.twig" => CURRENT.lock().ok().map(|s| s.clone()),
        "block.html.twig" => Some(
            "<div{{ attributes.addClass('b') }}>{% block content %}{{ content }}{% endblock %}</div>"
                .to_owned(),
        ),
        "@core/x.html.twig" => Some("{{ label|upper }}".to_owned()),
        _ => None,
    }
    }));
    engine.set_fuel(Some(200_000));
    engine
}

fn context() -> Value {
    Value::from_pairs([
        ("label", Value::from("<b>Label</b> & \"quoted\"")),
        ("safe", Value::from_safe_string("<em>safe</em>".to_owned())),
        ("n", Value::from(42)),
        ("f", Value::from(-1.5)),
        (
            "list",
            Value::from(vec![Value::from(1), Value::from("two"), Value::from(())]),
        ),
        (
            "map",
            Value::from_pairs([
                ("a", Value::from("x")),
                ("#markup", Value::from("<p>m</p>")),
            ]),
        ),
        (
            "attributes",
            Value::from_object(Attribute::from_value(&Value::from_pairs([
                (
                    "class",
                    Value::from(vec![Value::from("c1"), Value::from("c2")]),
                ),
                ("id", Value::from("main")),
            ]))),
        ),
        ("url", Value::from_object(Url("/node/1".to_owned()))),
        ("content", Value::from("content")),
    ])
}

fuzz_target!(|data: &[u8]| {
    let src = String::from_utf8_lossy(data).into_owned();
    if let Ok(mut current) = CURRENT.lock() {
        current.clone_from(&src);
    }
    // A new engine for each input: MiniJinja caches loaded templates.
    let engine = engine();
    // Translate errors and render errors are fine; only panics and hangs count.
    let _ = engine.render_inline(&src, context());
    let _ = engine.render("self.html.twig", context());
});
