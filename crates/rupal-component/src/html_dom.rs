//! `Html::load()`, `Html::serialize()`, `Html::normalize()` and
//! `Html::transformRootRelativeUrlsToAbsolute()`.
//!
//! PHP parses with `masterminds/html5` and serializes with
//! `HtmlSerializerRules` (a subclass of masterminds `OutputRules`). Rupal
//! parses with html5ever (through `scraper`, which follows the HTML5 tree
//! construction algorithm) and ports the serializer rules. masterminds is not
//! a full HTML5 tree builder, so the parse trees differ for malformed input
//! (see `docs/guides/component-utility.md`); the serializer rules are the
//! same.

use ego_tree::NodeRef;
use scraper::Node;

/// A parsed HTML document (`Html::load()`).
#[derive(Debug, Clone)]
pub struct HtmlDocument(scraper::Html);

/// `Html::load()`: parses an HTML fragment as the content of `<body>`.
///
/// Scripting is off, as in masterminds: `<noscript>` content is parsed as
/// HTML, not as raw text.
pub fn load(html: &str) -> HtmlDocument {
    use html5ever::tendril::TendrilSink;
    let opts = html5ever::ParseOpts {
        tree_builder: html5ever::tree_builder::TreeBuilderOpts {
            scripting_enabled: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let sink = scraper::HtmlTreeSink::new(scraper::Html::new_document());
    HtmlDocument(html5ever::parse_document(sink, opts).one(format!("<body>{html}")))
}

/// `Html::serialize()`: the HTML of the children of `<body>`.
pub fn serialize(document: &HtmlDocument) -> String {
    serialize_with(document, &|_, value| value.to_owned())
}

/// `Html::normalize()`: [`load`] then [`serialize`].
pub fn normalize(html: &str) -> String {
    serialize(&load(html))
}

/// The attributes that `transformRootRelativeUrlsToAbsolute()` rewrites
/// (`Html::$uriAttributes`).
const URI_ATTRIBUTES: &[&str] = &[
    "href",
    "poster",
    "src",
    "cite",
    "data",
    "action",
    "formaction",
    "srcset",
    "about",
];

/// `Html::transformRootRelativeUrlsToAbsolute()`: prefixes root-relative URLs
/// (`/x`, not `//x`) in URI attributes and in each `srcset` candidate with
/// `scheme_and_host`.
pub fn transform_root_relative_urls_to_absolute(html: &str, scheme_and_host: &str) -> String {
    let document = load(html);
    serialize_with(&document, &|name, value| {
        if !URI_ATTRIBUTES.contains(&name) {
            return value.to_owned();
        }
        let mut value = if value.starts_with('/') && !value.starts_with("//") {
            format!("{scheme_and_host}{value}")
        } else {
            value.to_owned()
        };
        if name == "srcset" {
            // explode(','), trim, array_filter (drops "" and "0"), prefix,
            // implode(', ').
            let candidates: Vec<String> = value
                .split(',')
                .map(|c| {
                    c.trim_matches(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B'))
                })
                .filter(|c| !c.is_empty() && *c != "0")
                .map(|c| {
                    // `$s[1]` of a one-character string is "" (with a warning).
                    if c.starts_with('/') && c.as_bytes().get(1) != Some(&b'/') {
                        format!("{scheme_and_host}{c}")
                    } else {
                        c.to_owned()
                    }
                })
                .collect();
            value = candidates.join(", ");
        }
        value
    })
}

/// Rewrites an attribute value: `(local name, value) -> value`.
type AttrMap<'a> = dyn Fn(&str, &str) -> String + 'a;

/// Rewrites the attributes of an element: `(tag name, [(name, value)])`,
/// in document order (`DOMElement::setAttribute()`: an attribute that
/// exists keeps its place, a new one is appended).
pub type ElementMap<'a> = dyn Fn(&str, &mut Vec<(String, String)>) + 'a;

/// `Html::serialize()` of a document after `rewrite` changed the attributes
/// of its elements (the filters that change `<img>` attributes:
/// `editor_file_reference`, `filter_html_image_secure`,
/// `filter_image_lazy_load`).
pub fn serialize_rewriting(document: &HtmlDocument, rewrite: &ElementMap<'_>) -> String {
    serialize_inner(document, &|_, value| value.to_owned(), Some(rewrite))
}

/// The elements of a document in document order: (tag name, [(attribute,
/// value)]) without namespaced attributes (`DOMXPath` queries on them).
pub fn elements(document: &HtmlDocument) -> Vec<(String, Vec<(String, String)>)> {
    let mut out = Vec::new();
    for node in document.0.tree.root().descendants() {
        if let Node::Element(e) = node.value() {
            let attrs = e
                .attrs
                .iter()
                .filter(|(q, _)| q.prefix.is_none())
                .map(|(q, v)| (q.local.to_string(), v.to_string()))
                .collect();
            out.push((e.name().to_owned(), attrs));
        }
    }
    out
}

fn serialize_with(document: &HtmlDocument, attr_map: &AttrMap<'_>) -> String {
    serialize_inner(document, attr_map, None)
}

fn serialize_inner(
    document: &HtmlDocument,
    attr_map: &AttrMap<'_>,
    rewrite: Option<&ElementMap<'_>>,
) -> String {
    serialize_nodes(&convert_body(document, attr_map, rewrite))
}

/// A node of a loaded fragment that a filter can change (a `DOMNode` of
/// `Html::load()`), for the filters that move elements (`filter_caption`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomNode {
    /// An element.
    Element(DomElement),
    /// A text node (decoded).
    Text(String),
    /// A comment.
    Comment(String),
}

/// An element of a [`DomNode`] tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomElement {
    /// The tag name (lowercase for HTML elements).
    pub name: String,
    /// The attributes in document order: (qualified name, decoded value).
    pub attrs: Vec<(String, String)>,
    /// The child nodes.
    pub children: Vec<DomNode>,
}

impl DomElement {
    /// `DOMElement::getAttribute()` (`None`: no such attribute).
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// `DOMElement::setAttribute()`: an attribute that exists keeps its
    /// place, a new one is appended.
    pub fn set_attr(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|(n, _)| n == name) {
            Some((_, v)) => value.clone_into(v),
            None => self.attrs.push((name.to_owned(), value.to_owned())),
        }
    }

    /// `DOMElement::removeAttribute()`.
    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|(n, _)| n != name);
    }
}

/// The children of `<body>` of a loaded document as an owned tree.
#[must_use]
pub fn body_nodes(document: &HtmlDocument) -> Vec<DomNode> {
    convert_body(document, &|_, value| value.to_owned(), None)
}

fn convert_body(
    document: &HtmlDocument,
    attr_map: &AttrMap<'_>,
    rewrite: Option<&ElementMap<'_>>,
) -> Vec<DomNode> {
    document
        .0
        .tree
        .root()
        .descendants()
        .find(|n| matches!(n.value(), Node::Element(e) if e.name() == "body"))
        .map(|body| {
            body.children()
                .filter_map(|c| convert(c, attr_map, rewrite))
                .collect()
        })
        .unwrap_or_default()
}

fn convert(
    node: NodeRef<'_, Node>,
    attr_map: &AttrMap<'_>,
    rewrite: Option<&ElementMap<'_>>,
) -> Option<DomNode> {
    match node.value() {
        Node::Element(e) => {
            let name = e.name();
            let mut attrs: Vec<(String, String)> = e
                .attrs
                .iter()
                .map(|(qname, value)| match &qname.prefix {
                    Some(prefix) => (format!("{prefix}:{}", qname.local), value.to_string()),
                    None => (qname.local.to_string(), attr_map(&qname.local, value)),
                })
                .collect();
            if let Some(rewrite) = rewrite {
                rewrite(name, &mut attrs);
            }
            Some(DomNode::Element(DomElement {
                name: name.to_owned(),
                attrs,
                children: node
                    .children()
                    .filter_map(|c| convert(c, attr_map, rewrite))
                    .collect(),
            }))
        }
        Node::Text(t) => Some(DomNode::Text(t.to_string())),
        Node::Comment(c) => Some(DomNode::Comment(c.to_string())),
        // Doctype, processing instructions, document nodes: not in <body>.
        _ => None,
    }
}

/// `Html::serialize()` of the children of `<body>`.
#[must_use]
pub fn serialize_nodes(nodes: &[DomNode]) -> String {
    let mut out = String::new();
    let mut serializer = Serializer {
        out: &mut out,
        in_foreign: false,
    };
    for child in nodes {
        serializer.node(child, None);
    }
    // Normalize all newlines.
    out.replace("\r\n", "\n").replace('\r', "\n")
}

/// `DOMNode::C14N()` (canonical XML, without comments) of a node of a
/// loaded document: attributes sorted by name (those without a namespace
/// prefix first), an end tag for every element, the XML escapes.
#[must_use]
pub fn c14n(node: &DomNode) -> String {
    let mut out = String::new();
    c14n_into(&mut out, node);
    out
}

fn c14n_into(out: &mut String, node: &DomNode) {
    match node {
        DomNode::Text(t) => {
            for c in t.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '\r' => out.push_str("&#xD;"),
                    c => out.push(c),
                }
            }
        }
        DomNode::Comment(_) => {}
        DomNode::Element(e) => {
            out.push('<');
            out.push_str(&e.name);
            let mut attrs: Vec<&(String, String)> = e.attrs.iter().collect();
            attrs.sort_by(|a, b| {
                a.0.contains(':')
                    .cmp(&b.0.contains(':'))
                    .then_with(|| a.0.cmp(&b.0))
            });
            for (name, value) in attrs {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                for c in value.chars() {
                    match c {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '"' => out.push_str("&quot;"),
                        '\t' => out.push_str("&#x9;"),
                        '\n' => out.push_str("&#xA;"),
                        '\r' => out.push_str("&#xD;"),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            out.push('>');
            for child in &e.children {
                c14n_into(out, child);
            }
            out.push_str("</");
            out.push_str(&e.name);
            out.push('>');
        }
    }
}

/// masterminds `Elements::VOID_TAG`.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "command", "embed", "hr", "img", "input", "keygen", "link",
    "meta", "param", "source", "track", "wbr", "basefont", "bgsound", "frame", "isindex",
];

/// masterminds `Elements::TEXT_RAW`.
const TEXT_RAW: &[&str] = &["iframe", "script", "style", "noframes", "noembed"];

struct Serializer<'a> {
    out: &'a mut String,
    /// In SVG or MathML (`OutputRules::IM_IN_SVG` / `IM_IN_MATHML`).
    in_foreign: bool,
}

impl Serializer<'_> {
    fn node(&mut self, node: &DomNode, parent: Option<&str>) {
        match node {
            DomNode::Element(e) => self.element(e),
            DomNode::Text(t) => {
                if parent.is_some_and(|p| TEXT_RAW.contains(&p)) {
                    self.out.push_str(t);
                } else {
                    escape_into(self.out, t, false);
                }
            }
            DomNode::Comment(c) => {
                self.out.push_str("<!--");
                self.out.push_str(c);
                self.out.push_str("-->");
            }
        }
    }

    fn element(&mut self, e: &DomElement) {
        let name = e.name.as_str();
        let was_foreign = self.in_foreign;
        if name == "svg" || name == "math" {
            self.in_foreign = true;
        }
        let has_children = !e.children.is_empty();
        self.out.push('<');
        self.out.push_str(name);
        for (qname, value) in &e.attrs {
            self.out.push(' ');
            self.out.push_str(qname);
            // masterminds writes `name` alone for an empty value: its list of
            // non-boolean attributes needs the HTML namespace, which Drupal
            // disables (`disable_html_ns`).
            if !value.is_empty() {
                self.out.push_str("=\"");
                escape_into(self.out, value, true);
                self.out.push('"');
            }
        }
        let self_closed = self.in_foreign && !has_children;
        if self_closed {
            self.out.push_str(" />");
        } else {
            self.out.push('>');
        }
        for child in &e.children {
            self.node(child, Some(name));
        }
        if name == "svg" || name == "math" {
            self.in_foreign = was_foreign;
        }
        if !self_closed && !VOID_TAGS.contains(&name) && (!self.in_foreign || has_children) {
            self.out.push_str("</");
            self.out.push_str(name);
            self.out.push('>');
        }
    }
}

/// `HtmlSerializerRules::escape()`: text escapes `< > &` and NBSP; attribute
/// values escape `" &`, NBSP and (Drupal) `< >`.
fn escape_into(out: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\u{A0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}
