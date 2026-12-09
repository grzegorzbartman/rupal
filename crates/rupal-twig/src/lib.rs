//! Rupal Twig engine (spike S1).
//!
//! Drupal Twig templates run on MiniJinja. [`translate`] turns Twig syntax
//! into MiniJinja syntax; [`engine::TwigEngine`] adds the Twig and Drupal
//! semantics (PHP truthiness and comparison, `Attribute`, `render_var`,
//! `drupal_escape`, `t`, `without`, `clean_class`, ...).

pub mod attribute;
pub mod component;
pub mod engine;
pub mod escape;
pub mod php;
pub mod sandbox;
pub mod translate;

pub use attribute::{AttrValue, Attribute};
pub use component::{ComponentLoader, ComponentTemplate, is_component_id};
pub use engine::{
    AttachLibraryCallback, FormatDateCallback, JINJA_SUFFIX, JinjaLoader, LinkUrl, NestingLimit,
    RenderCallback, TwigEngine, Url, UrlCallback,
};
pub use minijinja::Value;
/// MiniJinja types that embedders (rupal-theme) need for host values, so they
/// do not depend on MiniJinja directly (the same version as rupal-twig).
pub use minijinja::value::{Enumerator, Kwargs, Object, ObjectRepr, Rest, ValueKind};
pub use minijinja::{Error, ErrorKind, State};
pub use sandbox::{
    HostObject, SandboxPolicy, SecurityError, TwigObject, TwigReturn, security_error_message,
};

/// Converts fixture JSON to template values.
///
/// Conventions (the same as `tests/fixtures/generate.php`):
/// `{"__attribute": {...}}` is an [`Attribute`], `{"__markup": "..."}` is a
/// safe string, `{"__url": "/path"}` is a [`Url`]. Other objects are maps.
pub fn value_from_json(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::from(()),
        serde_json::Value::Bool(b) => Value::from(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::from(i)
            } else {
                Value::from(n.as_f64().unwrap_or_default())
            }
        }
        serde_json::Value::String(s) => Value::from(s.clone()),
        serde_json::Value::Array(a) => {
            Value::from(a.iter().map(value_from_json).collect::<Vec<_>>())
        }
        serde_json::Value::Object(o) => {
            if let Some(a) = o.get("__attribute") {
                return Value::from_object(Attribute::from_value(&value_from_json(a)));
            }
            if let Some(serde_json::Value::String(m)) = o.get("__markup") {
                return Value::from_safe_string(m.clone());
            }
            if let Some(serde_json::Value::String(u)) = o.get("__url") {
                return Value::from_object(Url(u.clone()));
            }
            Value::from_pairs(o.iter().map(|(k, v)| (k.clone(), value_from_json(v))))
        }
    }
}
