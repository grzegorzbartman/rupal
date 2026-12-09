//! PHP array helpers for form arrays (`$element['#prop']`, `Element::children()`,
//! `isset()`, `empty()`), and `t()` (`TranslatableMarkup` +
//! `FormattableMarkup::placeholderFormat()` without a translation layer).

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::markup::{markup_value, php_empty, value_as_markup};

/// `isset($a[$key])`.
pub fn isset(a: &PhpArray, key: &str) -> bool {
    a.get(ArrayKey::php(key.as_bytes()))
        .is_some_and(|v| !matches!(v, Value::Null))
}

/// `$a[$key]` (string key, PHP key conversion).
pub fn get<'a>(a: &'a PhpArray, key: &str) -> Option<&'a Value> {
    a.get(ArrayKey::php(key.as_bytes()))
}

/// `!empty($a[$key])`.
pub fn truthy(a: &PhpArray, key: &str) -> bool {
    get(a, key).is_some_and(|v| !php_empty(v))
}

/// `$a[$key]` as an array (a clone; empty when missing or not an array).
pub fn arr(a: &PhpArray, key: &str) -> PhpArray {
    match get(a, key) {
        Some(Value::Array(x)) => x.clone(),
        _ => PhpArray::new(),
    }
}

/// `&$a[$key]` as an array, made (or replaced) when it is not one.
pub fn arr_mut<'a>(a: &'a mut PhpArray, key: &str) -> &'a mut PhpArray {
    let k = ArrayKey::php(key.as_bytes());
    if !matches!(a.get(k.clone()), Some(Value::Array(_))) {
        a.insert(k.clone(), Value::Array(PhpArray::new()));
    }
    match a.get_mut(k) {
        Some(Value::Array(x)) => x,
        _ => unreachable_array(),
    }
}

fn unreachable_array() -> &'static mut PhpArray {
    // Never reached: the key was set to an array above. Leaks one empty
    // array instead of panicking in library code.
    Box::leak(Box::new(PhpArray::new()))
}

/// `$a[$key] = $v`.
pub fn set(a: &mut PhpArray, key: &str, v: Value) {
    a.insert(ArrayKey::php(key.as_bytes()), v);
}

/// `$a[$key][] = $v`.
pub fn push(a: &mut PhpArray, key: &str, v: Value) {
    arr_mut(a, key).push(v);
}

/// `$a += [$key => $v]`.
pub fn set_default(a: &mut PhpArray, key: &str, v: Value) {
    let k = ArrayKey::php(key.as_bytes());
    if !a.contains_key(k.clone()) {
        a.insert(k, v);
    }
}

/// `unset($a[$key])`.
pub fn unset(a: &mut PhpArray, key: &str) {
    a.remove(ArrayKey::php(key.as_bytes()));
}

/// `(string) $v` for scalars and markup objects.
pub fn to_str(v: &Value) -> String {
    if let Some(m) = value_as_markup(v) {
        return m.to_owned();
    }
    match v {
        Value::Null => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => String::new(),
        _ => rupal_component::php::to_php_string(v)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default(),
    }
}

/// `$a[$key]` as a string (`''` when missing).
pub fn str_of(a: &PhpArray, key: &str) -> String {
    get(a, key).map(to_str).unwrap_or_default()
}

/// A key as PHP prints it.
pub fn key_str(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// A key as a PHP value (`Int` or `String`).
pub fn key_value(k: &ArrayKey) -> Value {
    match k {
        ArrayKey::Int(i) => Value::Int(*i),
        ArrayKey::Str(s) => Value::String(s.clone()),
    }
}

/// A value used as an array key (`$a[$v]`).
pub fn value_key(v: &Value) -> ArrayKey {
    match v {
        Value::Int(i) => ArrayKey::Int(*i),
        Value::Bool(b) => ArrayKey::Int(i64::from(*b)),
        // Floats are truncated (PHP 8.1+ deprecates fractional floats).
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => ArrayKey::Int(*f as i64),
        Value::Null => ArrayKey::Str(Vec::new()),
        other => ArrayKey::php(to_str(other).as_bytes()),
    }
}

/// `$element['#parents']` as keys.
pub fn parents(a: &PhpArray) -> Vec<ArrayKey> {
    arr(a, "#parents")
        .iter()
        .map(|(_, v)| value_key(v))
        .collect()
}

/// A list of keys as a PHP list.
pub fn keys_value(keys: &[ArrayKey]) -> Value {
    let mut l = PhpArray::new();
    for k in keys {
        l.push(key_value(k));
    }
    Value::Array(l)
}

/// `implode('][', $parents)`.
pub fn implode_parents(keys: &[ArrayKey]) -> String {
    keys.iter().map(key_str).collect::<Vec<_>>().join("][")
}

/// A list of strings as a PHP list.
pub fn list<S: AsRef<str>>(items: &[S]) -> Value {
    let mut l = PhpArray::new();
    for s in items {
        l.push(Value::str(s.as_ref()));
    }
    Value::Array(l)
}

/// `Element::child()`: a key that does not start with `#`.
pub fn is_child_key(k: &ArrayKey) -> bool {
    match k {
        ArrayKey::Int(_) => true,
        ArrayKey::Str(s) => s.first() != Some(&b'#'),
    }
}

/// `Element::children($element, $sort)`: child keys whose values are arrays
/// (or NULL), sorted by `#weight` like PHP when `sort` and not `#sorted`.
pub fn children(a: &PhpArray, sort: bool) -> Vec<ArrayKey> {
    let mut out: Vec<(ArrayKey, f64)> = Vec::new();
    let mut needs_sort = false;
    for (k, v) in a.iter() {
        if !is_child_key(k) {
            continue;
        }
        match v {
            Value::Array(c) => {
                if let Some(w) = get(c, "#weight") {
                    needs_sort = true;
                    out.push((k.clone(), rupal_render::markup::php_number(w)));
                } else {
                    out.push((k.clone(), 0.0));
                }
            }
            Value::Null => out.push((k.clone(), 0.0)),
            _ => {}
        }
    }
    if sort && needs_sort && !truthy(a, "#sorted") {
        let n = out.len().max(1) as f64;
        let mut keyed: Vec<(f64, usize, ArrayKey)> = out
            .into_iter()
            .enumerate()
            .map(|(i, (k, w))| ((w * 1000.0).floor() + i as f64 / n, i, k))
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        return keyed.into_iter().map(|(_, _, k)| k).collect();
    }
    out.into_iter().map(|(k, _)| k).collect()
}

/// `$count / 1000` with PHP's int/float result.
pub fn weight_value(count: i64) -> Value {
    if count % 1000 == 0 {
        Value::Int(count / 1000)
    } else {
        Value::Float(count as f64 / 1000.0)
    }
}

/// Html escape (`Html::escape()`).
fn escape(s: &str) -> String {
    rupal_component::html::escape(s)
}

/// An argument of [`t`]: plain text (escaped) or markup (printed as is).
pub fn arg_text(v: &Value) -> String {
    match value_as_markup(v) {
        Some(m) => m.to_owned(),
        None => escape(&to_str(v)),
    }
}

/// `t($template, $args)`: `FormattableMarkup::placeholderFormat()` (no
/// translation): `@x` escaped, `%x` escaped in `<em class="placeholder">`,
/// `:x` URL (bad protocols stripped) escaped. Returns a markup string.
pub fn format(template: &str, args: &[(&str, Value)]) -> String {
    let mut reps: Vec<(String, String)> = args
        .iter()
        .map(|(k, v)| {
            let text = arg_text(v);
            let r = match k.chars().next() {
                Some('%') => format!("<em class=\"placeholder\">{text}</em>"),
                Some(':') => escape(&rupal_component::url_helper::strip_dangerous_protocols(
                    &to_str(v),
                    &rupal_render::default_filter_protocols(),
                )),
                _ => text,
            };
            ((*k).to_owned(), r)
        })
        .collect();
    reps.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    'outer: while !rest.is_empty() {
        for (k, r) in &reps {
            if !k.is_empty() && rest.starts_with(k.as_str()) {
                out.push_str(r);
                rest = &rest[k.len()..];
                continue 'outer;
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// `t()` as a markup value (`TranslatableMarkup`): the translation in the
/// request's interface language, then the
/// placeholders.
pub fn t(template: &str, args: &[(&str, Value)]) -> Value {
    let template = rupal_string_translation::translate(template, "");
    markup_value(&format(&template, args))
}

/// PHP loose `==` for the scalar cases of the Form API (button values,
/// `#default_value == 0`).
pub fn loose_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Array(x), Value::Array(y)) => x == y,
        (Value::Array(x), Value::Int(0) | Value::Null)
        | (Value::Int(0) | Value::Null, Value::Array(x)) => x.is_empty(),
        (Value::Bool(x), other) | (other, Value::Bool(x)) => *x == !php_empty(other),
        (Value::Null, other) | (other, Value::Null) => {
            php_empty(other) && !matches!(other, Value::Array(_))
        }
        _ => {
            let sa = to_str(a);
            let sb = to_str(b);
            match (num(&sa), num(&sb)) {
                (Some(x), Some(y)) => x == y,
                _ => sa == sb,
            }
        }
    }
}

/// `is_numeric()` + value.
pub fn num(s: &str) -> Option<f64> {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    if t.is_empty() {
        return None;
    }
    let ok = t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'));
    if !ok || t.starts_with(['e', 'E']) {
        return None;
    }
    t.parse::<f64>().ok()
}
