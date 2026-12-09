//! `UpdateProcessor::parseXml()`: the release history XML as PHP's array
//! (SimpleXML string casts: the direct text of an element; elements of a
//! namespace, like `dc:creator`, are not children).

use rupal_php_compat::{ArrayKey, PhpArray, Value};

fn elements<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    node.children()
        .filter(|c| c.is_element() && c.tag_name().namespace().is_none())
}

fn child<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    elements(node).find(|c| c.tag_name().name() == name)
}

/// `(string) $element`: the element's own text nodes.
fn text(node: roxmltree::Node<'_, '_>) -> String {
    node.children()
        .filter(roxmltree::Node::is_text)
        .filter_map(|t| t.text())
        .collect()
}

fn key(s: &str) -> ArrayKey {
    ArrayKey::php(s.as_bytes())
}

/// The project data, or `None` (invalid XML or no `short_name`).
#[must_use]
pub fn parse_xml(raw: &str) -> Option<PhpArray> {
    let doc = roxmltree::Document::parse(raw).ok()?;
    let root = doc.root_element();
    child(root, "short_name")?;
    let mut data = PhpArray::new();
    for c in elements(root) {
        data.insert(key(c.tag_name().name()), Value::str(&text(c)));
    }
    let mut releases = PhpArray::new();
    if let Some(list) = child(root, "releases") {
        for release in elements(list) {
            let version = child(release, "version").map(text).unwrap_or_default();
            let mut r = PhpArray::new();
            for c in elements(release) {
                r.insert(key(c.tag_name().name()), Value::str(&text(c)));
            }
            let mut terms = PhpArray::new();
            if let Some(t) = child(release, "terms") {
                for term in elements(t) {
                    let name = child(term, "name").map(text).unwrap_or_default();
                    let value = child(term, "value").map(text).unwrap_or_default();
                    match terms.entry(key(&name)) {
                        Value::Array(a) => {
                            a.push(Value::str(&value));
                        }
                        slot => {
                            let mut a = PhpArray::new();
                            a.push(Value::str(&value));
                            *slot = Value::Array(a);
                        }
                    }
                }
            }
            r.insert("terms", Value::Array(terms));
            releases.insert(key(&version), Value::Array(r));
        }
    }
    data.insert("releases", Value::Array(releases));
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_like_simplexml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<project xmlns:dc="http://purl.org/dc/elements/1.1/"><title>Drupal core</title><short_name>drupal</short_name><dc:creator>Drupal</dc:creator><terms><term><name>Projects</name><value>Drupal core</value></term></terms><releases><release><name>drupal 1.0.0</name><version>1.0.0</version><files><file><url>x</url></file></files><terms><term><name>Release type</name><value>Bug fixes</value></term><term><name>Release type</name><value>Security update</value></term></terms><security covered="1">Covered &amp; more</security></release></releases></project>"#;
        let d = parse_xml(xml).unwrap();
        let keys: Vec<String> = d
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect();
        assert_eq!(keys, ["title", "short_name", "terms", "releases"]);
        assert_eq!(d.get("terms"), Some(&Value::str("")));
        let r = d
            .get("releases")
            .and_then(Value::as_array)
            .and_then(|r| r.get("1.0.0"))
            .and_then(Value::as_array)
            .unwrap();
        let rk: Vec<String> = r
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect();
        assert_eq!(rk, ["name", "version", "files", "terms", "security"]);
        assert_eq!(r.get("files"), Some(&Value::str("")));
        assert_eq!(r.get("security"), Some(&Value::str("Covered & more")));
        let types = r
            .get("terms")
            .and_then(Value::as_array)
            .and_then(|t| t.get("Release type"))
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(types.len(), 2);
        assert!(parse_xml("<project><title>x</title></project>").is_none());
        assert!(parse_xml("not xml").is_none());
    }
}
