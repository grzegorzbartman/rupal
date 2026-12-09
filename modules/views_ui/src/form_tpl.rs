//! Form array templates: the options forms
//! of the views handler plugins are PHP form arrays with a few computed
//! values. They are declared as PHP values (`src/data/handler_options.rs`: one
//! template per PHP method, written by hand; `src/data/options_forms.rs`:
//! drafted from PHP's forms by `tests/fixtures/options_forms.{php,py}`;
//! [`Val`] declarations) and resolved against
//! variables:
//!
//! - `{$t: "text", $args: {"@x": ...}}`: `t()` (the arguments resolved);
//! - `{$m: "text"}`: markup (a PHP `MarkupInterface` that is not `t()`);
//! - `{$v: "a.b"}`: the variable at a dotted path (`Null` when missing);
//! - `{$not: "a.b"}`: `!$v` as a boolean;
//! - `{$str: "a.b"}`: `(string) $v`;
//! - `{$concat: [...]}`: the parts as one string (`'<p>' . t(...) . '</p>'`);
//! - `$if: "a.b"` / `$if: "!a.b"` inside a mapping: the mapping is dropped
//!   when the variable is empty (or not empty);
//! - a key `name|variant`: the key `name` (for the `if`/`else` variants of
//!   one PHP element).
//!
//! Every other value is copied, so a template reads like the PHP array.

use std::collections::HashMap;
use std::sync::OnceLock;

use rupal_form::php::{t, to_str};
use rupal_php_compat::val::Val;
use rupal_php_compat::{PhpArray, Value};

/// The parsed templates of one YAML file, by name.
#[derive(Debug)]
pub struct Templates {
    docs: PhpArray,
}

impl Templates {
    /// Parses a template file (a mapping of template name → form array).
    #[must_use]
    pub fn parse(yaml: &[u8]) -> Self {
        let docs = match rupal_yaml::decode(yaml) {
            Ok(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        Self { docs }
    }

    /// The templates of a mapping of template name → form array.
    #[must_use]
    pub fn from_array(docs: PhpArray) -> Self {
        Self { docs }
    }

    /// The templates of a declaration (a mapping of template name → form
    /// array).
    #[must_use]
    pub fn from_val(val: &Val) -> Self {
        Self {
            docs: val.to_array(),
        }
    }

    /// The template `name` resolved against `vars` (empty when unknown).
    #[must_use]
    pub fn build(&self, name: &str, vars: &PhpArray) -> PhpArray {
        self.build_path(&[name], vars)
    }

    /// The template at a nested path (`handlers`, `argument`, ...).
    #[must_use]
    pub fn build_path(&self, path: &[&str], vars: &PhpArray) -> PhpArray {
        match self.raw(path).and_then(|d| resolve(d, vars)) {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        }
    }

    /// The unresolved value at a nested path (the `defaults` of a
    /// generated form).
    #[must_use]
    pub fn raw(&self, path: &[&str]) -> Option<&Value> {
        let (first, rest) = path.split_first()?;
        let mut cur = self.docs.get(*first)?;
        for p in rest {
            cur = match cur {
                Value::Array(a) => a.get(*p)?,
                _ => return None,
            };
        }
        Some(cur)
    }
}

/// The templates of a declaration, converted once.
pub fn cached(name: &'static str, val: &'static Val) -> &'static Templates {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<&'static str, &'static Templates>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let mut map = match cache.lock() {
        Ok(m) => m,
        Err(e) => e.into_inner(),
    };
    map.entry(name)
        .or_insert_with(|| Box::leak(Box::new(Templates::from_val(val))))
}

/// The variable at a dotted path.
#[must_use]
pub fn lookup<'a>(vars: &'a PhpArray, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let mut cur = vars.get(parts.next()?)?;
    for p in parts {
        cur = match cur {
            Value::Array(a) => a.get(p)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

fn condition(vars: &PhpArray, cond: &Value) -> bool {
    let cond = to_str(cond);
    match cond.strip_prefix('!') {
        Some(path) => !truthy(lookup(vars, path)),
        None => truthy(lookup(vars, &cond)),
    }
}

/// Resolves one template value; `None` drops it (a failed `$if`).
fn resolve(v: &Value, vars: &PhpArray) -> Option<Value> {
    let Value::Array(a) = v else {
        return Some(v.clone());
    };
    if let Some(text) = a.get("$t") {
        let mut args = Vec::new();
        if let Some(Value::Array(given)) = a.get("$args") {
            for (k, v) in given.iter() {
                args.push((rupal_form::php::key_str(k), resolve(v, vars)?));
            }
        }
        let args: Vec<(&str, Value)> = args.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        return Some(t(&to_str(text), &args));
    }
    if let Some(text) = a.get("$m") {
        return Some(rupal_render::markup::markup_value(&to_str(text)));
    }
    if let Some(path) = a.get("$v") {
        return Some(lookup(vars, &to_str(path)).cloned().unwrap_or(Value::Null));
    }
    if let Some(path) = a.get("$str") {
        // `(string) $value`.
        return Some(Value::str(&match lookup(vars, &to_str(path)) {
            Some(Value::Bool(true)) => "1".to_owned(),
            Some(Value::Bool(false) | Value::Null) | None => String::new(),
            Some(v) => to_str(v),
        }));
    }
    if let Some(path) = a.get("$not") {
        return Some(Value::Bool(!truthy(lookup(vars, &to_str(path)))));
    }
    if let Some(Value::Array(parts)) = a.get("$concat") {
        let mut out = String::new();
        for (_, p) in parts.iter() {
            out.push_str(&to_str(&resolve(p, vars)?));
        }
        return Some(Value::str(&out));
    }
    if let Some(cond) = a.get("$if")
        && !condition(vars, cond)
    {
        return None;
    }
    let mut out = PhpArray::new();
    for (k, child) in a.iter() {
        if matches!(k, rupal_php_compat::ArrayKey::Str(s) if s.as_slice() == b"$if") {
            continue;
        }
        if let Some(r) = resolve(child, vars) {
            // `key|variant`: one of several conditional variants of `key`.
            let key = match k {
                rupal_php_compat::ArrayKey::Str(s) if s.contains(&b'|') => {
                    let name = rupal_form::php::key_str(k);
                    let base = name.split('|').next().unwrap_or_default().to_owned();
                    rupal_php_compat::ArrayKey::from(base.as_str())
                }
                _ => k.clone(),
            };
            out.insert(key, r);
        }
    }
    Some(Value::Array(out))
}

/// Inserts every key of `part` into `form` (an existing key keeps its
/// position, like `$form[$key] = ...` in PHP).
pub fn merge(form: &mut PhpArray, part: PhpArray) {
    for (k, v) in part.iter() {
        form.insert(k.clone(), v.clone());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn resolves_variables_conditions_and_concat() {
        let tpl = Templates::parse(
            br#"
x:
  a:
    '#type': checkbox
    '#default_value': {$v: opt.alter.trim}
    '#weight': -103
  b:
    $if: "!opt.exposed"
    '#markup': {$concat: ['<p>', {$v: opt.id}, '</p>']}
  c:
    $if: opt.exposed
    '#value': 1
"#,
        );
        let vars = crate::arr(&[(
            "opt",
            Value::Array(crate::arr(&[
                ("id", Value::str("title")),
                ("exposed", Value::Bool(false)),
                (
                    "alter",
                    Value::Array(crate::arr(&[("trim", Value::Bool(true))])),
                ),
            ])),
        )]);
        let form = tpl.build("x", &vars);
        assert_eq!(
            form.get("a")
                .and_then(Value::as_array)
                .and_then(|a| a.get("#default_value")),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            form.get("b")
                .and_then(Value::as_array)
                .and_then(|a| a.get("#markup"))
                .map(to_str),
            Some("<p>title</p>".to_owned())
        );
        assert!(form.get("c").is_none());
        assert!(
            form.get("b")
                .and_then(Value::as_array)
                .is_some_and(|b| !b.contains_key("$if"))
        );
    }

    #[test]
    fn string_casts_markup_and_variants() {
        let tpl = Templates::parse(
            br#"
x:
  multiple: {$str: opt.multiple}
  none: {$str: opt.missing}
  count: {$str: opt.count}
  help: {$m: '<em>raw</em>'}
  'v|on':
    $if: opt.multiple
    '#value': on
  'v|off':
    $if: "!opt.multiple"
    '#value': off
"#,
        );
        let vars = crate::arr(&[(
            "opt",
            Value::Array(crate::arr(&[
                ("multiple", Value::Bool(true)),
                ("count", Value::Int(3)),
            ])),
        )]);
        let form = tpl.build("x", &vars);
        let text = |k: &str| form.get(k).map(to_str);
        // `(string) TRUE`, `(string) NULL`, `(string) 3`.
        assert_eq!(text("multiple"), Some("1".to_owned()));
        assert_eq!(text("none"), Some(String::new()));
        assert_eq!(text("count"), Some("3".to_owned()));
        // `Markup::create()`: not escaped again when rendered.
        assert_eq!(
            form.get("help")
                .and_then(rupal_render::markup::value_as_markup),
            Some("<em>raw</em>")
        );
        // One variant of `v`, under the key without its suffix.
        assert_eq!(
            form.get("v")
                .and_then(Value::as_array)
                .and_then(|v| v.get("#value"))
                .map(to_str),
            Some("on".to_owned())
        );
        assert!(!form.contains_key("v|on") && !form.contains_key("v|off"));
    }
}
