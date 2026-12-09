//! Nested template renders are limited (found by the `twig_render` fuzz
//! target): a template that includes itself aborted
//! the process with a stack overflow, because each `include` starts a new
//! MiniJinja state and MiniJinja's recursion limit does not see it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rupal_twig::{TwigEngine, Value};

fn engine() -> TwigEngine {
    TwigEngine::new(Box::new(|name: &str| match name {
        "self.html.twig" => Some("{% include 'self.html.twig' %}".to_owned()),
        "fn.html.twig" => Some("{{ include('fn.html.twig') }}".to_owned()),
        "block.html.twig" => {
            Some("{% block b %}{{ block('b', 'block.html.twig') }}{% endblock %}".to_owned())
        }
        "deep.html.twig" => Some(
            "{% if n > 0 %}{% include 'deep.html.twig' with {n: n - 1} %}{% else %}end{% endif %}"
                .to_owned(),
        ),
        _ => None,
    }))
}

/// Runs `f` on a thread with the stack of a rupal-theme template thread (16 MB).
fn on_template_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn self_include_is_an_error_not_a_stack_overflow() {
    on_template_thread(|| {
        let e = engine();
        for name in ["self.html.twig", "fn.html.twig", "block.html.twig"] {
            let err = e.render(name, Value::from(())).unwrap_err().to_string();
            assert!(
                err.contains("Maximum template nesting level of 100 reached")
                    || err.contains("recursion limit exceeded"),
                "{name}: {err}"
            );
        }
        let err = e
            .render_inline("{% include 'self.html.twig' %}", Value::from(()))
            .unwrap_err();
        assert!(err.to_string().contains("nesting level"), "{err}");
    });
}

#[test]
fn nesting_below_the_limit_works_and_the_count_resets() {
    on_template_thread(|| {
        let e = engine();
        // An error leaves the counter at 0: the next render works again.
        assert!(e.render("self.html.twig", Value::from(())).is_err());
        let ctx = Value::from_pairs([("n", Value::from(90))]);
        assert_eq!(e.render("deep.html.twig", ctx).unwrap(), "end");
        let ctx = Value::from_pairs([("n", Value::from(120))]);
        assert!(e.render("deep.html.twig", ctx).is_err());
    });
}

/// A lowered limit (rupal-theme's inline renders on the async worker) stops deeper renders and says so; the
/// default limit is back when the guard ends.
#[test]
fn a_lowered_limit_stops_early_and_is_reported() {
    on_template_thread(|| {
        let e = engine();
        let deep = |n: i64| Value::from_pairs([("n", Value::from(n))]);
        {
            let limit = rupal_twig::NestingLimit::lower(8);
            assert_eq!(e.render("deep.html.twig", deep(5)).unwrap(), "end");
            assert!(!limit.hit());
            let err = e.render("deep.html.twig", deep(12)).unwrap_err();
            assert!(err.to_string().contains("nesting level of 8"), "{err}");
            assert!(limit.hit());
        }
        assert_eq!(e.render("deep.html.twig", deep(12)).unwrap(), "end");
    });
}
