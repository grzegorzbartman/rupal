//! `RssResponseRelativeUrlFilter`: the response subscriber that rewrites
//! root-relative URLs in the item descriptions of an RSS response
//! (`Content-Type: application/rss+xml`) to absolute URLs.
//!
//! PHP loads the RSS with `DOMDocument::loadXML()` and writes it back with
//! `saveXML()`, so every RSS response is re-serialized by libxml2, also when
//! nothing changes: namespace declarations move before the other
//! attributes, empty elements become `<x/>`, character references are
//! written as characters and the prolog whitespace is dropped. A document
//! with a parse error is returned unchanged (`libxml_get_errors()`).
//! This module parses the small XML subset that the views RSS templates
//! produce (elements, attributes, text, the five predefined entities,
//! character references, comments, CDATA) and writes it like libxml2.

/// One XML node.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Element(XmlElement),
    Text(String),
    Comment(String),
    CData(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct XmlElement {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

/// A parsed document: the XML declaration and the root element.
#[derive(Debug)]
struct Document {
    declaration: Option<String>,
    root: XmlElement,
}

struct Parser<'a> {
    s: &'a str,
    pos: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.s[self.pos..]
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    fn skip_ws(&mut self) {
        let n = self.rest().len()
            - self
                .rest()
                .trim_start_matches([' ', '\t', '\r', '\n'])
                .len();
        self.pos += n;
    }

    fn name(&mut self) -> Option<String> {
        let end = self
            .rest()
            .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=' | '<'))
            .unwrap_or(self.rest().len());
        if end == 0 {
            return None;
        }
        let n = self.rest()[..end].to_owned();
        self.pos += end;
        Some(n)
    }

    fn until(&mut self, end: &str) -> Option<String> {
        let i = self.rest().find(end)?;
        let v = self.rest()[..i].to_owned();
        self.pos += i + end.len();
        Some(v)
    }

    fn document(&mut self) -> Option<Document> {
        let declaration = if self.eat("<?xml") {
            Some(self.until("?>")?.trim().to_owned())
        } else {
            None
        };
        loop {
            self.skip_ws();
            if self.eat("<!--") {
                self.until("-->")?;
            } else {
                break;
            }
        }
        if !self.eat("<") {
            return None;
        }
        let root = self.element()?;
        loop {
            self.skip_ws();
            if self.eat("<!--") {
                self.until("-->")?;
            } else {
                break;
            }
        }
        if !self.rest().is_empty() {
            return None;
        }
        Some(Document { declaration, root })
    }

    /// After `<`.
    fn element(&mut self) -> Option<XmlElement> {
        let name = self.name()?;
        let mut attributes = Vec::new();
        loop {
            self.skip_ws();
            if self.eat("/>") {
                return Some(XmlElement {
                    name,
                    attributes,
                    children: Vec::new(),
                });
            }
            if self.eat(">") {
                break;
            }
            let attr = self.name()?;
            self.skip_ws();
            if !self.eat("=") {
                return None;
            }
            self.skip_ws();
            let quote = if self.eat("\"") {
                "\""
            } else if self.eat("'") {
                "'"
            } else {
                return None;
            };
            let raw = self.until(quote)?;
            if raw.contains('<') || attributes.iter().any(|(a, _)| *a == attr) {
                return None;
            }
            // Attribute value normalization: literal whitespace becomes a
            // space; character references keep theirs.
            let raw = raw.replace(['\n', '\t', '\r'], " ");
            attributes.push((attr, decode(&raw)?));
        }
        let mut children = Vec::new();
        loop {
            if self.eat("</") {
                let end = self.name()?;
                self.skip_ws();
                if end != name || !self.eat(">") {
                    return None;
                }
                return Some(XmlElement {
                    name,
                    attributes,
                    children,
                });
            }
            if self.eat("<!--") {
                children.push(Node::Comment(self.until("-->")?));
            } else if self.eat("<![CDATA[") {
                children.push(Node::CData(self.until("]]>")?));
            } else if self.eat("<") {
                children.push(Node::Element(self.element()?));
            } else {
                let end = self.rest().find('<')?;
                let raw = self.rest()[..end].to_owned();
                self.pos += end;
                if raw.contains("]]>") {
                    return None;
                }
                let text = decode(&raw)?;
                match children.last_mut() {
                    Some(Node::Text(t)) => t.push_str(&text),
                    _ => children.push(Node::Text(text)),
                }
            }
        }
    }
}

/// Decodes the predefined entities and character references; `None` for
/// an undefined entity (a libxml2 error).
fn decode(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let end = rest.find(';')?;
        let name = &rest[..end];
        rest = &rest[end + 1..];
        let c = match name {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(h) = name.strip_prefix("#x") {
                    u32::from_str_radix(h, 16).ok()?
                } else {
                    name.strip_prefix('#')?.parse().ok()?
                };
                char::from_u32(code)?
            }
        };
        out.push(c);
    }
    out.push_str(rest);
    Some(out)
}

fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

fn escape_attribute(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c => out.push(c),
        }
    }
}

fn is_namespace(attr: &str) -> bool {
    attr == "xmlns" || attr.starts_with("xmlns:")
}

fn write_element(e: &XmlElement, out: &mut String) {
    out.push('<');
    out.push_str(&e.name);
    let ns = e.attributes.iter().filter(|(a, _)| is_namespace(a));
    let other = e.attributes.iter().filter(|(a, _)| !is_namespace(a));
    for (a, v) in ns.chain(other) {
        out.push(' ');
        out.push_str(a);
        out.push_str("=\"");
        escape_attribute(v, out);
        out.push('"');
    }
    if e.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for c in &e.children {
        match c {
            Node::Element(x) => write_element(x, out),
            Node::Text(t) => escape_text(t, out),
            Node::Comment(t) => {
                out.push_str("<!--");
                out.push_str(t);
                out.push_str("-->");
            }
            Node::CData(t) => {
                out.push_str("<![CDATA[");
                out.push_str(t);
                out.push_str("]]>");
            }
        }
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// `nodeValue` of an element: the concatenated text of its descendants.
fn node_value(e: &XmlElement) -> String {
    let mut s = String::new();
    for c in &e.children {
        match c {
            Node::Text(t) | Node::CData(t) => s.push_str(t),
            Node::Element(x) => s.push_str(&node_value(x)),
            Node::Comment(_) => {}
        }
    }
    s
}

/// `getElementsByTagName('description')` of each `item`: replaces the first
/// child of each non-empty description by the transformed HTML.
fn transform(e: &mut XmlElement, in_item: bool, scheme_and_host: &str) {
    let in_item = in_item || e.name == "item";
    if in_item && e.name == "description" {
        let html = node_value(e);
        if !html.is_empty() && !html.eq("0") {
            let t = rupal_component::html::transform_root_relative_urls_to_absolute(
                &html,
                scheme_and_host,
            );
            if let Some(first) = e.children.first_mut() {
                *first = Node::Text(t);
            }
        }
    }
    for c in &mut e.children {
        if let Node::Element(x) = c {
            transform(x, in_item, scheme_and_host);
        }
    }
}

/// `RssResponseRelativeUrlFilter::transformRootRelativeUrlsToAbsolute()`:
/// the RSS markup with absolute URLs in the item descriptions, written
/// like `DOMDocument::saveXML()`; unchanged when it does not parse.
#[must_use]
pub fn relative_url_filter(rss: &str, scheme_and_host: &str) -> String {
    let mut parser = Parser { s: rss, pos: 0 };
    let Some(mut doc) = parser.document() else {
        return rss.to_owned();
    };
    transform(&mut doc.root, false, scheme_and_host);
    let mut out = String::with_capacity(rss.len() + 64);
    // libxml2 writes `version` and the declared `encoding` (no
    // `standalone` unless given).
    let decl = doc.declaration.unwrap_or_default();
    let attr = |name: &str| {
        let i = decl.find(&format!("{name}="))?;
        let rest = &decl[i + name.len() + 1..];
        let q = rest.chars().next()?;
        let rest = &rest[1..];
        rest.find(q).map(|j| rest[..j].to_owned())
    };
    out.push_str("<?xml version=\"");
    out.push_str(&attr("version").unwrap_or_else(|| "1.0".into()));
    out.push('"');
    if let Some(enc) = attr("encoding") {
        out.push_str(" encoding=\"");
        out.push_str(&enc);
        out.push('"');
    }
    out.push_str("?>\n");
    write_element(&doc.root, &mut out);
    out.push('\n');
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn empty_channel_like_php() {
        let rendered = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss version=\"2.0\" xml:base=\"http://h/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n  <channel>\n    <title>Rust</title>\n    <description></description>\n  </channel>\n</rss>\n";
        assert_eq!(
            relative_url_filter(rendered, "http://h"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss xmlns:dc=\"http://purl.org/dc/elements/1.1/\" version=\"2.0\" xml:base=\"http://h/\">\n  <channel>\n    <title>Rust</title>\n    <description/>\n  </channel>\n</rss>\n"
        );
    }

    #[test]
    fn parse_error_returns_the_input() {
        let bad = "<?xml version=\"1.0\"?><rss><a>&nbsp;</a></rss>";
        assert_eq!(relative_url_filter(bad, "http://h"), bad);
    }

    #[test]
    fn character_references_become_characters() {
        let x =
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><a t=\"&#039;\">it&#039;s &gt; &quot;</a>";
        assert_eq!(
            relative_url_filter(x, "http://h"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<a t=\"'\">it's &gt; \"</a>\n"
        );
    }
}
