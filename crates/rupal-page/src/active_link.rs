//! `ActiveLinkResponseFilter::setLinkActiveClass()`: for anonymous HTML
//! responses, the tags whose `data-drupal-link-system-path` is the current
//! path (or `<front>` on the front page), whose language (`hreflang` of an
//! `<a>`, `data-drupal-language` of other tags) is the URL language and whose
//! `data-drupal-link-query` is the current query get the class `is-active`
//! and `aria-current="page"`.
//!
//! PHP parses the opening tag with `DOMDocument::loadHTML()` and writes it
//! back with `saveXML()`: attributes keep their order, `class` changes in
//! place, `aria-current` is appended, values are written with `&amp;`,
//! `&lt;`, `&gt;` and `&quot;`.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// One attribute of an opening tag.
struct Attr {
    name: String,
    value: Option<String>,
}

fn decode_entities(s: &str) -> String {
    rupal_component::html::decode_entities(s)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Parses `<name a="b" c>`; `None` when the tag is not simple.
fn parse_tag(tag: &str) -> Option<(String, Vec<Attr>)> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let name = inner[..i].to_ascii_lowercase();
    if name.is_empty() {
        return None;
    }
    let mut attrs = Vec::new();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let attr_name = inner[start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let vs = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let v = inner.get(vs..i)?.to_owned();
                i += 1;
                v
            } else {
                let vs = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                inner[vs..i].to_owned()
            };
            if !attrs.iter().any(|a: &Attr| a.name == attr_name) {
                attrs.push(Attr {
                    name: attr_name,
                    value: Some(decode_entities(&value)),
                });
            }
        } else if !attr_name.is_empty() && !attrs.iter().any(|a: &Attr| a.name == attr_name) {
            attrs.push(Attr {
                name: attr_name,
                value: None,
            });
        }
    }
    Some((name, attrs))
}

fn attr<'a>(attrs: &'a [Attr], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.value.as_deref().unwrap_or(""))
}

/// `Json::encode()` of the query (`ksort()`ed), as PHP compares it.
fn query_json(query: &[(String, String)]) -> String {
    let mut q: Vec<&(String, String)> = query.iter().collect();
    q.sort_by(|a, b| a.0.cmp(&b.0));
    let mut arr = PhpArray::new();
    for (k, v) in q {
        arr.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
    }
    crate::json::encode(&Value::Array(arr))
}

/// `ActiveLinkResponseFilter::setLinkActiveClass()`.
pub fn set_link_active_class(
    html: &str,
    current_path: &str,
    is_front: bool,
    url_language: &str,
    query: &[(String, String)],
) -> String {
    let key_current = format!(
        "data-drupal-link-system-path=\"{}\"",
        rupal_component::html::escape(current_path)
    );
    let key_front = "data-drupal-link-system-path=\"&lt;front&gt;\"";
    let query_json = (!query.is_empty()).then(|| query_json(query));
    let mut html = html.to_owned();
    let mut offset = 0;
    loop {
        let rest = html.get(offset..).unwrap_or("");
        let pos_current = rest.find(&key_current).map(|p| p + offset);
        let pos_front = if is_front {
            rest.find(key_front).map(|p| p + offset)
        } else {
            None
        };
        let pos = match (pos_current, pos_front) {
            (None, None) => break,
            (Some(c), None) => c,
            (None, Some(f)) => f,
            (Some(c), Some(f)) => c.min(f),
        };
        let Some(start) = html[..pos].rfind('<') else {
            break;
        };
        let Some(end) = html[pos..].find('>').map(|e| e + pos) else {
            break;
        };
        let tag = html[start..=end].to_owned();
        let Some((name, mut attrs)) = parse_tag(&tag) else {
            offset = end + 1;
            continue;
        };
        let class = attr(&attrs, "class").unwrap_or("").to_owned();
        let mut add = !class.split(' ').any(|c| c == "is-active");
        if add && !url_language.is_empty() {
            let lang_attr = if name == "a" {
                "hreflang"
            } else {
                "data-drupal-language"
            };
            if let Some(l) = attr(&attrs, lang_attr)
                && l != url_language
            {
                add = false;
            }
        }
        if add {
            let link_query = attr(&attrs, "data-drupal-link-query");
            add = match (&query_json, link_query) {
                (Some(q), Some(l)) => q == l,
                (Some(_), None) => false,
                (None, Some(_)) => false,
                (None, None) => true,
            };
        }
        if add {
            let new_class = if class.is_empty() {
                "is-active".to_owned()
            } else {
                format!("{class} is-active")
            };
            match attrs.iter_mut().find(|a| a.name == "class") {
                Some(a) => a.value = Some(new_class),
                None => attrs.push(Attr {
                    name: "class".into(),
                    value: Some(new_class),
                }),
            }
            match attrs.iter_mut().find(|a| a.name == "aria-current") {
                Some(a) => a.value = Some("page".into()),
                None => attrs.push(Attr {
                    name: "aria-current".into(),
                    value: Some("page".into()),
                }),
            }
            let mut updated = format!("<{name}");
            for a in &attrs {
                updated.push_str(&format!(
                    " {}=\"{}\"",
                    a.name,
                    xml_escape(a.value.as_deref().unwrap_or(""))
                ));
            }
            updated.push('>');
            html = html.replace(&tag, &updated);
            offset = end + 1 - tag.len() + updated.len();
        } else {
            offset = end + 1;
        }
    }
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_the_link_of_the_current_language() {
        let html = r#"<ul><li data-drupal-language="en" data-drupal-link-system-path="node/1" class="en"><a href="/node/1" class="language-link" hreflang="en" data-drupal-link-system-path="node/1">English</a></li><li data-drupal-language="de" data-drupal-link-system-path="node/1" class="de"><a href="/de/node/1" class="language-link" hreflang="de" data-drupal-link-system-path="node/1">German</a></li></ul>"#;
        let out = set_link_active_class(html, "node/1", false, "de", &[]);
        assert_eq!(
            out,
            r#"<ul><li data-drupal-language="en" data-drupal-link-system-path="node/1" class="en"><a href="/node/1" class="language-link" hreflang="en" data-drupal-link-system-path="node/1">English</a></li><li data-drupal-language="de" data-drupal-link-system-path="node/1" class="de is-active" aria-current="page"><a href="/de/node/1" class="language-link is-active" hreflang="de" data-drupal-link-system-path="node/1" aria-current="page">German</a></li></ul>"#
        );
    }

    #[test]
    fn query_must_match() {
        let html = r#"<a href="/x?a=1" data-drupal-link-query="{&quot;a&quot;:&quot;1&quot;}" data-drupal-link-system-path="x">X</a><a href="/x" data-drupal-link-system-path="x">Y</a>"#;
        let q = vec![("a".to_owned(), "1".to_owned())];
        let out = set_link_active_class(html, "x", false, "en", &q);
        assert!(out.starts_with(r#"<a href="/x?a=1" data-drupal-link-query="{&quot;a&quot;:&quot;1&quot;}" data-drupal-link-system-path="x" class="is-active" aria-current="page">"#));
        assert!(out.ends_with(r#"<a href="/x" data-drupal-link-system-path="x">Y</a>"#));
    }
}
