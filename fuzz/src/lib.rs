//! Helpers for the fuzz targets: value equality with
//! NaN, and an HTML scanner that checks the XSS property of filtered output.

use rupal_php_compat::{PhpArray, Value};

/// `a == b`, except that NaN equals NaN and object/array order counts.
pub fn same_value(a: &Value, b: &Value) -> bool {
    same_value_with(a, b, |x, y| x.to_bits() == y.to_bits())
}

/// [`same_value`] with floats equal to 14 significant digits: Symfony YAML
/// dumps a float with PHP's `(string)` cast (`precision` = 14), so
/// `1.4385017319856093e147` comes back as `1.4385017319856E+147` in PHP too.
pub fn same_value_yaml(a: &Value, b: &Value) -> bool {
    same_value_with(a, b, |x, y| format!("{x:.13e}") == format!("{y:.13e}"))
}

fn same_value_with(a: &Value, b: &Value, float_eq: fn(f64, f64) -> bool) -> bool {
    match (a, b) {
        (Value::Float(x), Value::Float(y)) => (x.is_nan() && y.is_nan()) || float_eq(*x, *y),
        (Value::Array(x), Value::Array(y)) => same_array_with(x, y, float_eq),
        (Value::Object(x), Value::Object(y)) => {
            x.class == y.class && same_array_with(&x.props, &y.props, float_eq)
        }
        _ => a == b,
    }
}

/// [`same_value`] for arrays.
pub fn same_array(a: &PhpArray, b: &PhpArray) -> bool {
    same_array_with(a, b, |x, y| x.to_bits() == y.to_bits())
}

fn same_array_with(a: &PhpArray, b: &PhpArray, float_eq: fn(f64, f64) -> bool) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|((ka, va), (kb, vb))| ka == kb && same_value_with(va, vb, float_eq))
}

/// One start tag of an HTML document, as a browser tokenizes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// The tag name, lower case.
    pub name: String,
    /// The attributes: lower-case name and raw (not decoded) value.
    pub attributes: Vec<(String, String)>,
}

fn is_html_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0C' | '\r')
}

/// The start tags of `html`, with the HTML5 tokenizer rules for tag names
/// and attributes (comments are skipped; raw text elements are not special).
pub fn start_tags(html: &str) -> Vec<Tag> {
    let chars: Vec<char> = html.chars().collect();
    let mut tags = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '<' {
            i += 1;
            continue;
        }
        // Comment: `<!--` ... `-->`.
        if chars[i..].starts_with(&['<', '!', '-', '-']) {
            let rest: String = chars[i + 4..].iter().collect();
            match rest.find("-->") {
                Some(end) => {
                    i += 4 + rest[..end].chars().count() + 3;
                    continue;
                }
                None => break,
            }
        }
        if !chars.get(i + 1).is_some_and(char::is_ascii_alphabetic) {
            i += 1;
            continue;
        }
        i += 1;
        let mut name = String::new();
        while i < chars.len() && !is_html_space(chars[i]) && chars[i] != '/' && chars[i] != '>' {
            name.push(chars[i].to_ascii_lowercase());
            i += 1;
        }
        let mut attributes = Vec::new();
        loop {
            while i < chars.len() && (is_html_space(chars[i]) || chars[i] == '/') {
                i += 1;
            }
            if i >= chars.len() || chars[i] == '>' {
                i += 1;
                break;
            }
            // Attribute name: the first character may be `=`.
            let mut attr = String::new();
            attr.push(chars[i].to_ascii_lowercase());
            i += 1;
            while i < chars.len()
                && !is_html_space(chars[i])
                && !matches!(chars[i], '/' | '>' | '=')
            {
                attr.push(chars[i].to_ascii_lowercase());
                i += 1;
            }
            let mut j = i;
            while j < chars.len() && is_html_space(chars[j]) {
                j += 1;
            }
            let mut value = String::new();
            if chars.get(j) == Some(&'=') {
                i = j + 1;
                while i < chars.len() && is_html_space(chars[i]) {
                    i += 1;
                }
                match chars.get(i) {
                    Some(q @ ('"' | '\'')) => {
                        let q = *q;
                        i += 1;
                        while i < chars.len() && chars[i] != q {
                            value.push(chars[i]);
                            i += 1;
                        }
                        i += 1;
                    }
                    _ => {
                        while i < chars.len() && !is_html_space(chars[i]) && chars[i] != '>' {
                            value.push(chars[i]);
                            i += 1;
                        }
                    }
                }
            }
            attributes.push((attr, value));
        }
        tags.push(Tag { name, attributes });
    }
    tags
}

/// Attributes that `Xss::attributes()` does not filter for protocols.
const NO_PROTOCOL_FILTER: &[&str] = &["title", "alt", "rel", "property", "class", "datetime"];

/// The URL scheme a browser sees in an attribute value: entities decoded,
/// tabs and new lines removed, leading C0 controls and spaces trimmed.
pub fn browser_scheme(raw_value: &str) -> Option<String> {
    let decoded = rupal_component::html::decode_entities(raw_value);
    let cleaned: String = decoded
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let trimmed = cleaned.trim_start_matches(|c: char| c <= ' ');
    let colon = trimmed.find(':')?;
    let scheme = &trimmed[..colon];
    let valid = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

/// The first XSS problem in filtered HTML: an event handler attribute, a
/// `style` attribute or a URL attribute with a scheme outside `allowed`.
pub fn xss_problem(html: &str, allowed: &[&str]) -> Option<String> {
    for tag in start_tags(html) {
        for (name, value) in &tag.attributes {
            if name.starts_with("on") {
                return Some(format!("event handler `{name}` on <{}>", tag.name));
            }
            if name == "style" {
                return Some(format!("style attribute on <{}>", tag.name));
            }
            if name.starts_with("data-") || NO_PROTOCOL_FILTER.contains(&name.as_str()) {
                continue;
            }
            if let Some(scheme) = browser_scheme(value)
                && !allowed.contains(&scheme.as_str())
            {
                return Some(format!(
                    "scheme `{scheme}` in `{name}` of <{}>: {value:?}",
                    tag.name
                ));
            }
        }
    }
    None
}

/// Drupal's default `system.filter:protocols`.
pub const DEFAULT_PROTOCOLS: &[&str] = &[
    "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
    "webcal", "rtsp",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_finds_handlers_and_schemes() {
        assert!(xss_problem("<a href=\"x\" onclick=\"y\">", DEFAULT_PROTOCOLS).is_some());
        assert!(xss_problem("<a href=\"java&#x09;script:x\">", DEFAULT_PROTOCOLS).is_some());
        assert!(xss_problem("<a href=\" JAVASCRIPT:x\">", DEFAULT_PROTOCOLS).is_some());
        assert!(xss_problem("<a href=\"http://x\">a</a>", DEFAULT_PROTOCOLS).is_none());
        assert!(
            xss_problem(
                "&lt;a onclick=x&gt; <!-- <a onclick=x> -->",
                DEFAULT_PROTOCOLS
            )
            .is_none()
        );
        assert!(xss_problem("<img/src=x/onerror=y>", DEFAULT_PROTOCOLS).is_none());
        assert!(xss_problem("<img/src=x onerror=y>", DEFAULT_PROTOCOLS).is_some());
    }
}
