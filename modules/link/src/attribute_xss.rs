//! `Drupal\link\AttributeXss`: XSS filtering of link attributes.

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_twig::Attribute;
use rupal_twig::php::html_escape;

use rupal_component::html::decode_entities;
use rupal_component::url_helper::{AllowedProtocols, strip_dangerous_protocols};

use crate::url::php_text;

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

fn skip_spaces(s: &[u8]) -> usize {
    s.iter().take_while(|&&c| is_space(c)).count()
}

/// `UrlHelper::filterBadProtocol()`.
pub fn filter_bad_protocol(value: &str, allowed: &AllowedProtocols) -> String {
    html_escape(&strip_dangerous_protocols(&decode_entities(value), allowed))
}

/// `AttributeXss::attributes()`: parses an attribute string, drops unsafe
/// attributes and filters URL protocols. Returns name/value pairs in order.
fn attributes(input: &str, allowed: &AllowedProtocols) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let set = |out: &mut Vec<(String, String)>, name: &str, value: String| {
        if let Some(slot) = out.iter_mut().find(|(n, _)| n == name) {
            slot.1 = value;
        } else {
            out.push((name.to_owned(), value));
        }
    };
    let mut rest = input.as_bytes().to_vec();
    let mut mode = 0;
    let mut name = String::new();
    let mut skip = false;
    let mut skip_protocol = false;
    while !rest.is_empty() {
        let mut working = false;
        match mode {
            0 => {
                if rest[0].is_ascii_alphabetic() || rest[0] == b'-' {
                    let len = rest
                        .iter()
                        .take_while(|c| c.is_ascii_alphanumeric() || **c == b'-')
                        .count();
                    name = String::from_utf8_lossy(&rest[..len]).to_ascii_lowercase();
                    skip = name == "style"
                        || name.starts_with("on")
                        || name.starts_with("data-hx")
                        || name.starts_with("hx")
                        || name.starts_with('-')
                        || name.len() > 96;
                    skip_protocol = name.starts_with("data-")
                        || matches!(
                            name.as_str(),
                            "title" | "alt" | "rel" | "property" | "class" | "datetime"
                        );
                    working = true;
                    mode = 1;
                    rest.drain(..len);
                }
            }
            1 => {
                let sp = skip_spaces(&rest);
                if rest.get(sp) == Some(&b'=') {
                    let after = sp + 1 + skip_spaces(&rest[sp + 1..]);
                    working = true;
                    mode = 2;
                    rest.drain(..after);
                } else if sp > 0 {
                    working = true;
                    mode = 0;
                    if !skip {
                        set(&mut out, &name, name.clone());
                    }
                    rest.drain(..sp);
                }
            }
            _ => {
                mode = 0;
                working = true;
                let quoted = |q: u8, rest: &[u8]| -> Option<(String, usize)> {
                    if rest.first() != Some(&q) {
                        return None;
                    }
                    let close = rest[1..].iter().position(|&c| c == q)? + 1;
                    let after = &rest[close + 1..];
                    let sp = skip_spaces(after);
                    if sp == 0 && !after.is_empty() {
                        return None;
                    }
                    Some((
                        String::from_utf8_lossy(&rest[1..close]).into_owned(),
                        close + 1 + sp,
                    ))
                };
                let unquoted = |rest: &[u8]| -> Option<(String, usize)> {
                    let len = rest
                        .iter()
                        .take_while(|&&c| !is_space(c) && c != b'"' && c != b'\'')
                        .count();
                    if len == 0 {
                        return None;
                    }
                    let after = &rest[len..];
                    let sp = skip_spaces(after);
                    if sp == 0 && !after.is_empty() {
                        return None;
                    }
                    Some((String::from_utf8_lossy(&rest[..len]).into_owned(), len + sp))
                };
                let found = quoted(b'"', &rest)
                    .or_else(|| quoted(b'\'', &rest))
                    .or_else(|| unquoted(&rest));
                if let Some((raw, consumed)) = found {
                    let value = if skip_protocol {
                        raw
                    } else {
                        filter_bad_protocol(&raw, allowed)
                    };
                    if !skip {
                        set(&mut out, &name, value);
                    }
                    rest.drain(..consumed);
                }
            }
        }
        if !working {
            // "Not well-formed; remove and try again." The PCRE pattern removes
            // leading quoted strings and whitespace. It can match nothing (for
            // example at `=`); then one byte is removed so the loop ends (PHP
            // would loop; attribute strings from `Attribute` never get here).
            let removed = remove_malformed(&rest);
            rest.drain(..removed.max(1));
            mode = 0;
        }
    }
    if mode == 1 && !skip {
        set(&mut out, &name, name.clone());
    }
    out
}

/// Length of the match of `^("[^"]*("|$)|'[^']*('|$)||\S)*\s*`.
fn remove_malformed(s: &[u8]) -> usize {
    let mut i = 0;
    // The empty alternative matches before `\S`: the loop stops at anything
    // that is not a quote.
    while let Some(&q @ (b'"' | b'\'')) = s.get(i) {
        i = s[i + 1..]
            .iter()
            .position(|&c| c == q)
            .map_or(s.len(), |p| i + 1 + p + 1);
    }
    i + skip_spaces(&s[i..])
}

fn to_twig(v: &Value) -> rupal_twig::Value {
    match v {
        Value::Bool(b) => rupal_twig::Value::from(*b),
        Value::Null => rupal_twig::Value::from(()),
        Value::Array(a) => rupal_twig::Value::from(
            a.iter()
                .map(|(_, x)| rupal_twig::Value::from(php_text(x)))
                .collect::<Vec<_>>(),
        ),
        other => rupal_twig::Value::from(php_text(other)),
    }
}

/// Renders attributes like `new Attribute($attributes)` and `(string)` on it.
pub fn render_attributes(attrs: &PhpArray) -> String {
    let attribute = Attribute::default();
    for (k, v) in attrs.iter() {
        attribute.set(&key_string(k), &to_twig(v));
    }
    attribute.render_html()
}

fn key_string(k: &ArrayKey) -> String {
    match k {
        ArrayKey::Int(n) => n.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

/// `AttributeXss::sanitizeAttributes()`.
pub fn sanitize_attributes(attrs: &PhpArray, allowed: &AllowedProtocols) -> PhpArray {
    let mut new = PhpArray::new();
    for (key, value) in attrs.iter() {
        let key = key_string(key);
        // array_filter(explode(' ', $name)): drops '' and '0'.
        let names: Vec<&str> = key
            .split(' ')
            .filter(|n| !n.is_empty() && *n != "0")
            .collect();
        let Some(&last) = names.last() else {
            continue;
        };
        let mut with_values = PhpArray::new();
        for n in &names {
            with_values.insert(*n, Value::str(n));
        }
        with_values.insert(last, value.clone());
        let rendered = render_attributes(&with_values);
        let safe = attributes(&rendered, allowed);
        for (name, v) in safe {
            if with_values.get(name.as_str()).is_none() || new.get(name.as_str()).is_some() {
                continue;
            }
            let decoded = decode_entities(&v);
            let out = if name == "class" {
                let mut list = PhpArray::new();
                for part in decoded.split(' ') {
                    list.push(Value::str(part));
                }
                Value::Array(list)
            } else if name == last && matches!(value, Value::Bool(_)) {
                value.clone()
            } else {
                Value::str(&decoded)
            };
            new.insert(name.as_str(), out);
        }
    }
    new
}
