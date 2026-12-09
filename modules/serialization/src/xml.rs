//! serialization's `xml` format: `Drupal\serialization\Encoder\XmlEncoder`,
//! a wrapper of Symfony 8.2's `XmlEncoder` with its default context.
//!
//! - [`encode()`]: `buildXml()` on a DOM document written by libxml2's
//!   `saveXML()` without a declared encoding: root `<response>`, numeric or
//!   invalid keys as `<item key="...">`, lists as repeated elements, `@name`
//!   attributes, `#` text, `#comment`; strings with `<`, `>` or `&` in a
//!   CDATA section (`]]>` split over two sections); `true`/`false` as
//!   `1`/`0`; floats as PHP's `(string)`; `null` and empty arrays as empty
//!   elements (`<a/>`), the empty string as `<a></a>`; non-ASCII text as
//!   character references (`&#xE9;`), raw inside CDATA.
//! - [`decode()`]: `DOMDocument::loadXML()` with `LIBXML_NONET |
//!   LIBXML_NOBLANKS` and Symfony's `parseXml()`: repeated elements become
//!   lists, single ones collapse, `<item key="k">` becomes key `k`,
//!   attributes `@name` (numeric ones cast), text beside attributes `#`,
//!   namespace declarations of the root `@xmlns...`. The parser is a small
//!   XML 1.0 parser written for this (no DTD, no external entities) that
//!   reports libxml2's message of the last error for the common errors
//!   (`Opening and ending tag mismatch`, `Premature end of data`, `Extra
//!   content at the end of the document`, `Start tag expected`, entity
//!   errors, `Input is not proper UTF-8`); rarer errors get a libxml-like
//!   message that may differ from PHP's.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// The `Content-Type` of an `xml` response (`Request::getMimeType('xml')`
/// with the charset Symfony's `Response::prepare()` adds).
pub const CONTENT_TYPE: &str = "text/xml; charset=utf-8";

/// `XmlEncoder::ROOT_NODE_NAME` default.
const ROOT: &str = "response";

// ---------------------------------------------------------------------
// Encoding.
// ---------------------------------------------------------------------

/// A DOM node of the encoder.
enum Out {
    Element {
        name: String,
        attributes: Vec<(String, String)>,
        children: Vec<Out>,
    },
    Text(String),
    CData(String),
    Comment(String),
}

impl Out {
    fn element(name: &str) -> Self {
        Self::Element {
            name: name.to_owned(),
            attributes: Vec::new(),
            children: Vec::new(),
        }
    }
}

/// An error of the encoder (PHP: `NotEncodableValueException`, a 500).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeError(pub String);

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EncodeError {}

/// `XmlEncoder::encode()` with the default context: `<?xml version="1.0"?>`,
/// a newline, the `<response>` element and a newline.
///
/// # Errors
///
/// A value that libxml2 cannot write (a control character, invalid UTF-8,
/// an object) or an invalid element name of an array value.
pub fn encode(data: &Value) -> Result<String, EncodeError> {
    let mut root = Out::element(ROOT);
    match data {
        Value::Array(a) => build_xml(&mut root, a)?,
        other => select_node_type(&mut root, other)?,
    }
    let mut out = String::from("<?xml version=\"1.0\"?>\n");
    write_node(&mut out, &root)?;
    out.push('\n');
    Ok(out)
}

fn key_string(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// `buildXml()` of an array.
fn build_xml(parent: &mut Out, data: &PhpArray) -> Result<(), EncodeError> {
    for (key, value) in data.iter() {
        let name = key_string(key);
        if let Some(attribute) = name.strip_prefix('@')
            && is_element_name_valid(attribute)
        {
            let text = match value {
                Value::Null => String::new(),
                Value::Bool(b) => i64::from(*b).to_string(),
                Value::Int(i) => i.to_string(),
                Value::Float(f) => rupal_php_compat::float_to_string(*f),
                Value::String(s) => utf8(s)?.to_owned(),
                _ => {
                    return Err(EncodeError(format!(
                        "DOMElement::setAttribute(): Argument #2 ($value) must be of type string, array given ({attribute})"
                    )));
                }
            };
            if let Out::Element { attributes, .. } = parent {
                match attributes.iter_mut().find(|(n, _)| n == attribute) {
                    Some(slot) => slot.1 = text,
                    None => attributes.push((attribute.to_owned(), text)),
                }
            }
        } else if name == "#" {
            select_node_type(parent, value)?;
        } else if name == "#comment" {
            let text = match value {
                Value::String(s) => utf8(s)?.to_owned(),
                Value::Int(i) => i.to_string(),
                Value::Float(f) => rupal_php_compat::float_to_string(*f),
                Value::Bool(true) => "1".to_owned(),
                _ => String::new(),
            };
            push_child(parent, Out::Comment(text));
        } else if let Value::Array(a) = value
            && !is_numeric_key(key)
        {
            if !is_element_name_valid(&name) {
                return Err(EncodeError(format!("Invalid Character Error ({name})")));
            }
            // A list (only integer keys): one element per entry.
            if !a.is_empty() && a.iter().all(|(k, _)| matches!(k, ArrayKey::Int(_))) {
                for (_, sub) in a.iter() {
                    append_node(parent, sub, &name, None)?;
                }
            } else {
                append_node(parent, value, &name, None)?;
            }
        } else if is_numeric_key(key) || !is_element_name_valid(&name) {
            append_node(parent, value, "item", Some(name))?;
        } else {
            append_node(parent, value, &name, None)?;
        }
    }
    Ok(())
}

fn push_child(parent: &mut Out, child: Out) {
    if let Out::Element { children, .. } = parent {
        children.push(child);
    }
}

/// `appendNode()`.
fn append_node(
    parent: &mut Out,
    data: &Value,
    name: &str,
    key: Option<String>,
) -> Result<(), EncodeError> {
    let mut node = Out::element(name);
    if let (Some(k), Out::Element { attributes, .. }) = (key, &mut node) {
        attributes.push(("key".to_owned(), k));
    }
    select_node_type(&mut node, data)?;
    push_child(parent, node);
    Ok(())
}

/// `selectNodeType()`.
fn select_node_type(node: &mut Out, value: &Value) -> Result<(), EncodeError> {
    match value {
        Value::Array(a) => build_xml(node, a)?,
        Value::Null => {}
        Value::Bool(b) => push_child(node, Out::Text(i64::from(*b).to_string())),
        Value::Int(i) => push_child(node, Out::Text(i.to_string())),
        Value::Float(f) => push_child(node, Out::Text(rupal_php_compat::float_to_string(*f))),
        Value::String(s) => {
            let s = utf8(s)?;
            // `CDATA_WRAPPING_PATTERN` `/[<>&]/` (numeric strings never match).
            if s.contains(['<', '>', '&']) {
                push_child(node, Out::CData(s.to_owned()));
            } else {
                push_child(node, Out::Text(s.to_owned()));
            }
        }
        _ => {
            return Err(EncodeError(
                "An unexpected value could not be serialized: object".to_owned(),
            ));
        }
    }
    Ok(())
}

fn utf8(s: &[u8]) -> Result<&str, EncodeError> {
    std::str::from_utf8(s)
        .map_err(|_| EncodeError("DOMDocument::saveXML(): invalid character value".to_owned()))
}

/// `isElementNameValid()`: `#^[\pL_][\pL0-9._:-]*$#ui`, no space.
fn is_element_name_valid(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_')
        && chars
            .all(|c| c.is_alphabetic() || c.is_ascii_digit() || matches!(c, '.' | '_' | ':' | '-'))
}

fn is_numeric_key(key: &ArrayKey) -> bool {
    match key {
        ArrayKey::Int(_) => true,
        ArrayKey::Str(s) => is_numeric(s),
    }
}

/// PHP 8's `is_numeric()` of a string: optional leading and trailing
/// whitespace, a sign, digits with an optional fraction, an exponent.
fn is_numeric(s: &[u8]) -> bool {
    let ws = |c: &u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let start = s.iter().position(|c| !ws(c)).unwrap_or(s.len());
    let end = s.iter().rposition(|c| !ws(c)).map_or(start, |p| p + 1);
    let mut t = s.get(start..end).unwrap_or_default();
    if let [b'+' | b'-', rest @ ..] = t {
        t = rest;
    }
    let int_digits = t.iter().take_while(|c| c.is_ascii_digit()).count();
    t = &t[int_digits..];
    let mut frac_digits = 0;
    if let [b'.', rest @ ..] = t {
        frac_digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        t = &rest[frac_digits..];
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if let [b'e' | b'E', rest @ ..] = t {
        let mut r = rest;
        if let [b'+' | b'-', more @ ..] = r {
            r = more;
        }
        let exp = r.iter().take_while(|c| c.is_ascii_digit()).count();
        if exp == 0 {
            return false;
        }
        t = &r[exp..];
    }
    t.is_empty()
}

/// libxml2's `saveXML()` of a node (no formatting, no declared encoding).
fn write_node(out: &mut String, node: &Out) -> Result<(), EncodeError> {
    match node {
        Out::Element {
            name,
            attributes,
            children,
        } => {
            out.push('<');
            out.push_str(name);
            for (n, v) in attributes {
                out.push(' ');
                out.push_str(n);
                out.push_str("=\"");
                escape_attribute(out, v);
                out.push('"');
            }
            if children.is_empty() {
                out.push_str("/>");
            } else {
                out.push('>');
                for c in children {
                    write_node(out, c)?;
                }
                out.push_str("</");
                out.push_str(name);
                out.push('>');
            }
        }
        Out::Text(t) => escape_text(out, t)?,
        Out::CData(t) => {
            // xmlBufDumpCDATA: `]]>` ends one section and starts the next.
            out.push_str("<![CDATA[");
            out.push_str(&t.replace("]]>", "]]]]><![CDATA[>"));
            out.push_str("]]>");
        }
        Out::Comment(t) => {
            out.push_str("<!--");
            out.push_str(t);
            out.push_str("-->");
        }
    }
    Ok(())
}

/// `xmlEscapeEntities()` without an output encoding.
fn escape_text(out: &mut String, t: &str) -> Result<(), EncodeError> {
    for c in t.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\r' => out.push_str("&#xD;"),
            '\n' | '\t' => out.push(c),
            c if u32::from(c) < 0x20 => {
                return Err(EncodeError(
                    "DOMDocument::saveXML(): xmlEscapeEntities : char out of range".to_owned(),
                ));
            }
            c if c.is_ascii() => out.push(c),
            c => out.push_str(&format!("&#x{:X};", u32::from(c))),
        }
    }
    Ok(())
}

/// `xmlBufAttrSerializeTxtContent()` without an output encoding.
fn escape_attribute(out: &mut String, t: &str) {
    for c in t.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c if c.is_ascii() => out.push(c),
            c => out.push_str(&format!("&#x{:X};", u32::from(c))),
        }
    }
}

// ---------------------------------------------------------------------
// Decoding.
// ---------------------------------------------------------------------

/// A DOM node of the decoder.
#[derive(Debug)]
enum Node {
    Element(Element),
    Text(String),
    CData(String),
    /// A comment or a processing instruction (ignored by the decoder, but
    /// counted in `childNodes`).
    Ignored,
}

#[derive(Debug, Default)]
struct Element {
    name: String,
    line: usize,
    attributes: Vec<(String, String)>,
    /// `xmlns` / `xmlns:<prefix>` declarations: (attribute name, URI).
    namespaces: Vec<(String, String)>,
    children: Vec<Node>,
}

/// `XmlEncoder::decode()` with the default context.
///
/// # Errors
///
/// The message of Symfony's `NotEncodableValueException` (a 400 in REST):
/// `Invalid XML data, it cannot be empty.`, libxml2's message of the last
/// parse error (with its trailing newline), `Document types are not
/// allowed.`
pub fn decode(input: &[u8]) -> Result<Value, String> {
    let trimmed = input
        .iter()
        .filter(|c| !matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b))
        .count();
    if trimmed == 0 {
        return Err("Invalid XML data, it cannot be empty.".to_owned());
    }
    let text = match std::str::from_utf8(input) {
        Ok(t) => t,
        Err(e) => {
            let bytes: Vec<String> = input[e.valid_up_to()..]
                .iter()
                .take(4)
                .map(|b| format!("0x{b:02X}"))
                .collect();
            return Err(format!(
                "Input is not proper UTF-8, indicate encoding !\nBytes: {}\n",
                bytes.join(" ")
            ));
        }
    };
    let (root, doctype) = Parser::new(text).document()?;
    if doctype {
        return Err("Document types are not allowed.".to_owned());
    }
    if !root.children.is_empty() {
        let root = Node::Element(root);
        let data = parse_xml(&root)?;
        return Ok(match (data, &root) {
            (Value::Array(mut a), Node::Element(e)) => {
                add_namespaces(&mut a, e);
                Value::Array(a)
            }
            (other, _) => other,
        });
    }
    if root.attributes.is_empty() {
        return Ok(Value::str(""));
    }
    let mut data = attributes(&root);
    data.insert("#", Value::str(""));
    add_namespaces(&mut data, &root);
    Ok(Value::Array(data))
}

/// `addXmlNamespaces()`: the root's declarations, last declared first.
fn add_namespaces(data: &mut PhpArray, root: &Element) {
    for (name, uri) in root.namespaces.iter().rev() {
        data.insert(format!("@{name}").as_str(), Value::str(uri));
    }
}

/// `parseXmlAttributes()` with `TYPE_CAST_ATTRIBUTES`.
fn attributes(e: &Element) -> PhpArray {
    let mut data = PhpArray::new();
    for (name, value) in &e.attributes {
        let key = format!("@{name}");
        let b = value.as_bytes();
        let keep = !is_numeric(b) || (b.len() > 1 && b[0] == b'0' && b[1] != b'.');
        let v = if keep {
            Value::str(value)
        } else if let Some(i) = filter_int(value) {
            Value::Int(i)
        } else {
            Value::Float(value.trim().parse().unwrap_or(0.0))
        };
        data.insert(key.as_str(), v);
    }
    data
}

/// `filter_var($v, FILTER_VALIDATE_INT)`.
fn filter_int(v: &str) -> Option<i64> {
    let t = v.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0']);
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    let canonical = digits == "0"
        || (digits.starts_with(|c: char| ('1'..='9').contains(&c))
            && digits.chars().all(|c| c.is_ascii_digit()));
    if !canonical {
        return None;
    }
    t.strip_prefix('+').unwrap_or(t).parse().ok()
}

/// `parseXml()`.
fn parse_xml(node: &Node) -> Result<Value, String> {
    let (data, value) = match node {
        Node::Element(e) => (attributes(e), parse_xml_value(e)?),
        Node::Text(t) | Node::CData(t) => (PhpArray::new(), Value::str(t)),
        Node::Ignored => (PhpArray::new(), Value::str("")),
    };
    if data.is_empty() {
        return Ok(value);
    }
    let mut data = data;
    match value {
        Value::Array(v) => {
            for (k, x) in v.iter() {
                data.insert(k.clone(), x.clone());
            }
        }
        other => data.insert("#", other),
    }
    Ok(Value::Array(data))
}

fn node_name(n: &Node) -> &str {
    match n {
        Node::Element(e) => &e.name,
        Node::Text(_) => "#text",
        Node::CData(_) => "#cdata-section",
        Node::Ignored => "#comment",
    }
}

/// `parseXmlValue()` of an element.
fn parse_xml_value(e: &Element) -> Result<Value, String> {
    match e.children.as_slice() {
        [] => return Ok(Value::str("")),
        [Node::Text(t) | Node::CData(t)] => return Ok(Value::str(t)),
        _ => {}
    }
    let mut value = PhpArray::new();
    for child in &e.children {
        if matches!(child, Node::Ignored) {
            continue;
        }
        let val = parse_xml(child)?;
        let keyed = match (&val, child) {
            (Value::Array(a), Node::Element(c)) if c.name == "item" => a
                .get("@key")
                .filter(|k| !matches!(k, Value::Null))
                .and_then(array_key),
            _ => None,
        };
        if let Some(key) = keyed {
            let v = match &val {
                Value::Array(a)
                    if a.len() == 2 && a.get("#").is_some_and(|v| !matches!(v, Value::Null)) =>
                {
                    a.get("#").cloned().unwrap_or(Value::Null)
                }
                _ => val,
            };
            value.insert(key, v);
        } else {
            let name = node_name(child);
            match value.get_mut(name) {
                None | Some(Value::Null) => {
                    let mut list = PhpArray::new();
                    list.push(val);
                    value.insert(name, Value::Array(list));
                }
                Some(Value::Array(list)) => {
                    list.push(val);
                }
                Some(_) => return Err("[] operator not supported for strings".to_owned()),
            }
        }
    }
    // Without AS_COLLECTION: a list of one value is the value.
    for (_, v) in value.iter_mut() {
        let single = match &*v {
            Value::Array(a) if a.len() == 1 => a.iter().next().map(|(_, first)| first.clone()),
            _ => None,
        };
        if let Some(first) = single {
            *v = first;
        }
    }
    Ok(Value::Array(value))
}

/// A PHP array key of a value (`$value[$val['@key']]`).
fn array_key(v: &Value) -> Option<ArrayKey> {
    match v {
        Value::Int(i) => Some(ArrayKey::Int(*i)),
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => Some(ArrayKey::Int(f.trunc() as i64)),
        Value::Bool(b) => Some(ArrayKey::Int(i64::from(*b))),
        Value::String(s) => Some(ArrayKey::php(s)),
        _ => None,
    }
}

impl Node {
    fn is_text(&self) -> bool {
        matches!(self, Self::Text(_))
    }
}

/// The XML parser (a subset of libxml2's behavior, see the module docs).
struct Parser<'a> {
    s: &'a str,
    pos: usize,
    /// Line counting: the line of `line_pos`.
    line: usize,
    line_pos: usize,
    /// The last error (libxml2 continues after most errors; Symfony reports
    /// `libxml_get_last_error()`).
    error: Option<String>,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        let s = s.strip_prefix('\u{FEFF}').unwrap_or(s);
        Self {
            s,
            pos: 0,
            line: 1,
            line_pos: 0,
            error: None,
        }
    }

    fn rest(&self) -> &'a str {
        self.s.get(self.pos..).unwrap_or_default()
    }

    fn at(&self, p: &str) -> bool {
        self.rest().starts_with(p)
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn line_at(&mut self, pos: usize) -> usize {
        if pos >= self.line_pos {
            self.line += self
                .s
                .get(self.line_pos..pos)
                .unwrap_or_default()
                .matches('\n')
                .count();
            self.line_pos = pos;
        }
        self.line
    }

    fn skip_ws(&mut self) {
        let n = self
            .rest()
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
            .count();
        self.pos += n;
    }

    /// Skips past `end`; `false` at the end of the input.
    fn skip_past(&mut self, end: &str) -> bool {
        match self.rest().find(end) {
            Some(i) => {
                self.pos += i + end.len();
                true
            }
            None => {
                self.pos = self.s.len();
                false
            }
        }
    }

    fn name(&mut self) -> Option<&'a str> {
        let rest = self.rest();
        let mut end = 0;
        for (i, c) in rest.char_indices() {
            let ok = if i == 0 {
                is_name_start(c)
            } else {
                is_name_char(c)
            };
            if !ok {
                break;
            }
            end = i + c.len_utf8();
        }
        if end == 0 {
            return None;
        }
        self.pos += end;
        rest.get(..end)
    }

    /// Comments, processing instructions and whitespace outside the root;
    /// `true` when a DOCTYPE was seen.
    fn misc(&mut self, allow_doctype: bool) -> Result<bool, String> {
        let mut doctype = false;
        loop {
            self.skip_ws();
            if self.at("<!--") {
                if !self.skip_past("-->") {
                    return Err("Comment not terminated\n".to_owned());
                }
            } else if self.at("<?") {
                if !self.skip_past("?>") {
                    return Err("ParsePI: PI xml never end ...\n".to_owned());
                }
            } else if allow_doctype && self.at("<!DOCTYPE") {
                doctype = true;
                self.skip_doctype();
            } else {
                return Ok(doctype);
            }
        }
    }

    fn skip_doctype(&mut self) {
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        for (i, c) in self.rest().char_indices() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '[') => depth += 1,
                (None, ']') => depth = depth.saturating_sub(1),
                (None, '>') if depth == 0 => {
                    self.pos += i + 1;
                    return;
                }
                _ => {}
            }
        }
        self.pos = self.s.len();
    }

    /// The document: its root element and whether it had a DOCTYPE.
    fn document(mut self) -> Result<(Element, bool), String> {
        if self
            .s
            .strip_prefix("<?xml")
            .is_some_and(|r| r.starts_with([' ', '\t', '\n', '\r', '?']))
            && !self.skip_past("?>")
        {
            return Err("parsing XML declaration: '?>' expected\n".to_owned());
        }
        let doctype = self.misc(true)?;
        if !self.at("<") || self.at("<!") || self.at("<?") {
            return Err("Start tag expected, '<' not found\n".to_owned());
        }
        let root = self.element()?;
        if self.misc(false).is_err() || self.pos < self.s.len() {
            return Err("Extra content at the end of the document\n".to_owned());
        }
        match self.error {
            Some(e) => Err(e),
            None => Ok((root, doctype)),
        }
    }

    /// A start tag at `<`: the element, and whether it was empty (`/>`).
    fn start_tag(&mut self, root: bool) -> Result<(Element, bool), String> {
        let tag_pos = self.pos;
        self.pos += 1;
        let Some(name) = self.name() else {
            return Err("StartTag: invalid element name\n".to_owned());
        };
        let line = self.line_at(tag_pos);
        // libxml2 goes on after the error; its last error is about the
        // start tag (nested) or the rest of the document (root).
        let fail = || {
            if root {
                "Extra content at the end of the document\n".to_owned()
            } else {
                format!("Couldn't find end of Start Tag {name} line {line}\n")
            }
        };
        let mut element = Element {
            name: name.to_owned(),
            line,
            ..Element::default()
        };
        loop {
            let before = self.pos;
            self.skip_ws();
            if self.at("/>") {
                self.pos += 2;
                return Ok((element, true));
            }
            if self.at(">") {
                self.pos += 1;
                return Ok((element, false));
            }
            if self.pos == before {
                return Err(fail());
            }
            let Some(attribute) = self.name() else {
                return Err(fail());
            };
            self.skip_ws();
            if !self.at("=") {
                return Err(fail());
            }
            self.pos += 1;
            self.skip_ws();
            let Some(quote) = self.peek().filter(|c| matches!(c, '"' | '\'')) else {
                return Err(fail());
            };
            self.pos += 1;
            let Some(end) = self.rest().find(quote) else {
                return Err(fail());
            };
            let raw = &self.rest()[..end];
            self.pos += end + 1;
            if raw.contains('<') {
                return Err(fail());
            }
            let mut value = String::new();
            self.references(raw, &mut value, true);
            if attribute == "xmlns" || attribute.starts_with("xmlns:") {
                element.namespaces.push((attribute.to_owned(), value));
            } else if element.attributes.iter().any(|(n, _)| n == attribute) {
                self.error = Some(format!("Attribute {attribute} redefined\n"));
            } else {
                element.attributes.push((attribute.to_owned(), value));
            }
        }
    }

    /// Text with references: line ends normalized, `&...;` resolved; an
    /// attribute value also turns whitespace into spaces.
    fn references(&mut self, raw: &str, out: &mut String, attribute: bool) {
        let raw = raw.replace("\r\n", "\n").replace('\r', "\n");
        let mut rest = raw.as_str();
        while let Some(i) = rest.find('&') {
            push_text(out, &rest[..i], attribute);
            rest = &rest[i + 1..];
            if let Some(r) = rest.strip_prefix('#') {
                let (digits, radix) = match r.strip_prefix('x') {
                    Some(h) => (h, 16),
                    None => (r, 10),
                };
                let n = digits.find(';').and_then(|e| {
                    u32::from_str_radix(&digits[..e], radix)
                        .ok()
                        .map(|v| (e, v))
                });
                match n.and_then(|(e, v)| {
                    char::from_u32(v)
                        .filter(|c| is_xml_char(*c))
                        .map(|c| (e, c))
                }) {
                    Some((e, c)) => {
                        out.push(c);
                        rest = &digits[e + 1..];
                    }
                    None => {
                        self.error = Some(if radix == 16 {
                            "CharRef: invalid hexadecimal value\n".to_owned()
                        } else {
                            "CharRef: invalid decimal value\n".to_owned()
                        });
                        let skip = digits.find(';').map_or(digits.len(), |e| e + 1);
                        rest = &digits[skip..];
                    }
                }
                continue;
            }
            let len = rest
                .char_indices()
                .take_while(|(i, c)| {
                    if *i == 0 {
                        is_name_start(*c)
                    } else {
                        is_name_char(*c)
                    }
                })
                .map(|(i, c)| i + c.len_utf8())
                .last()
                .unwrap_or(0);
            if len == 0 {
                self.error = Some("xmlParseEntityRef: no name\n".to_owned());
                continue;
            }
            let name = &rest[..len];
            let Some(after) = rest[len..].strip_prefix(';') else {
                self.error = Some("EntityRef: expecting ';'\n".to_owned());
                rest = &rest[len..];
                continue;
            };
            match name {
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "amp" => out.push('&'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                other => self.error = Some(format!("Entity '{other}' not defined\n")),
            }
            rest = after;
        }
        push_text(out, rest, attribute);
    }

    /// The element at `<` (iterative over its descendants).
    fn element(&mut self) -> Result<Element, String> {
        let (root, empty) = self.start_tag(true)?;
        if empty {
            return Ok(root);
        }
        let mut stack: Vec<Element> = vec![root];
        loop {
            let Some(top) = stack.last_mut() else {
                return Err("Extra content at the end of the document\n".to_owned());
            };
            if self.pos >= self.s.len() {
                return Err(format!(
                    "Premature end of data in tag {} line {}\n",
                    top.name, top.line
                ));
            }
            if self.at("</") {
                self.pos += 2;
                let name = self.name().unwrap_or_default().to_owned();
                self.skip_ws();
                if self.at(">") {
                    self.pos += 1;
                } else {
                    self.error = Some("expected '>'\n".to_owned());
                }
                let Some(done) = stack.pop() else {
                    continue;
                };
                if done.name != name {
                    self.error = Some(format!(
                        "Opening and ending tag mismatch: {} line {} and {name}\n",
                        done.name, done.line
                    ));
                }
                match stack.last_mut() {
                    Some(parent) => parent.children.push(Node::Element(done)),
                    None => return Ok(done),
                }
            } else if self.at("<!--") {
                if !self.skip_past("-->") {
                    continue;
                }
                top.children.push(Node::Ignored);
            } else if self.at("<![CDATA[") {
                self.pos += 9;
                let Some(end) = self.rest().find("]]>") else {
                    self.pos = self.s.len();
                    continue;
                };
                let text = self.rest()[..end].replace("\r\n", "\n").replace('\r', "\n");
                self.pos += end + 3;
                top.children.push(Node::CData(text));
            } else if self.at("<?") {
                if !self.skip_past("?>") {
                    continue;
                }
                top.children.push(Node::Ignored);
            } else if self.at("<") {
                if self.rest()[1..].starts_with(is_name_start) {
                    let (child, empty) = self.start_tag(false)?;
                    if empty {
                        top.children.push(Node::Element(child));
                    } else {
                        stack.push(child);
                    }
                } else {
                    return Err("StartTag: invalid element name\n".to_owned());
                }
            } else {
                // Character data up to the next markup.
                let rest = self.rest();
                let end = rest.find('<').unwrap_or(rest.len());
                let raw = &rest[..end];
                self.pos += end;
                if raw.contains("]]>") {
                    self.error = Some("Sequence ']]>' not allowed in content\n".to_owned());
                }
                if let Some(c) = raw
                    .chars()
                    .find(|c| u32::from(*c) < 0x20 && !matches!(c, '\t' | '\n' | '\r'))
                {
                    self.error = Some(format!("PCDATA invalid Char value {}\n", u32::from(c)));
                }
                let blank = raw
                    .bytes()
                    .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
                let top = stack.last_mut().ok_or_else(String::new)?;
                // LIBXML_NOBLANKS (`areBlanks()`): whitespace before markup
                // is dropped unless it is the element's only content or
                // follows or starts its text.
                if blank
                    && self.at("<")
                    && !(top.children.is_empty() && self.at("</"))
                    && !top.children.last().is_some_and(Node::is_text)
                    && !top.children.first().is_some_and(Node::is_text)
                {
                    continue;
                }
                let mut text = String::new();
                self.references(raw, &mut text, false);
                match top.children.last_mut() {
                    Some(Node::Text(t)) => t.push_str(&text),
                    _ => top.children.push(Node::Text(text)),
                }
            }
        }
    }
}

fn push_text(out: &mut String, s: &str, attribute: bool) {
    if attribute {
        out.extend(
            s.chars()
                .map(|c| if matches!(c, '\t' | '\n') { ' ' } else { c }),
        );
    } else {
        out.push_str(s);
    }
}

fn is_xml_char(c: char) -> bool {
    matches!(u32::from(c), 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic()
        || matches!(c, '_' | ':')
        || (u32::from(c) >= 0xC0 && !matches!(c, '\u{D7}' | '\u{F7}'))
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || matches!(c, '-' | '.' | '\u{B7}')
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn arr(entries: &[(&str, Value)]) -> Value {
        let mut a = PhpArray::new();
        for (k, v) in entries {
            a.insert(*k, v.clone());
        }
        Value::Array(a)
    }

    fn list(values: &[Value]) -> Value {
        let mut a = PhpArray::new();
        for v in values {
            a.push(v.clone());
        }
        Value::Array(a)
    }

    fn s(v: &str) -> Value {
        Value::str(v)
    }

    /// Golden output of Symfony 8.2's `XmlEncoder::encode()` on PHP 8.5
    /// (the reference site's web container, 2026-12-06).
    #[test]
    fn encode_matches_symfony() {
        let mut t = PhpArray::new();
        t.insert(5, s("a"));
        t.insert(7, s("b"));
        let mut u = PhpArray::new();
        u.insert(0, s("a"));
        u.insert("x", s("b"));
        let data = arr(&[
            ("a", s("héllo ü €")),
            ("b", s("x\r\ny\tz")),
            ("c", s("a ]]> b <")),
            ("d", Value::Bool(true)),
            ("e", Value::Bool(false)),
            ("f", Value::Null),
            ("g", Value::Float(1.5)),
            ("h", Value::Float(1.0)),
            ("i", list(&[])),
            ("j", list(&[Value::Int(1), Value::Int(2)])),
            ("k", arr(&[("x", list(&[]))])),
            ("0a", s("num")),
            ("a b", s("sp")),
            ("l", s("quote\" '")),
            ("m", Value::Float(0.1 + 0.2)),
            ("n", Value::Float(1e20)),
            ("o", Value::Float(-0.0)),
            ("q", s("12")),
            ("r", s(" 1")),
            (
                "s",
                list(&[arr(&[("v", Value::Int(1))]), arr(&[("v", Value::Int(2))])]),
            ),
            ("t", Value::Array(t)),
            ("u", Value::Array(u)),
            ("é", s("k")),
            ("w", s("\u{1F600}")),
            ("y", s("a>b")),
            ("z", s("c&d é")),
        ]);
        assert_eq!(
            encode(&data).unwrap(),
            "<?xml version=\"1.0\"?>\n<response><a>h&#xE9;llo &#xFC; &#x20AC;</a><b>x&#xD;\ny\tz</b><c><![CDATA[a ]]]]><![CDATA[> b <]]></c><d>1</d><e>0</e><f/><g>1.5</g><h>1</h><i/><j>1</j><j>2</j><k><x/></k><item key=\"0a\">num</item><item key=\"a b\">sp</item><l>quote\" '</l><m>0.3</m><n>1.0E+20</n><o>-0</o><q>12</q><r> 1</r><s><v>1</v></s><s><v>2</v></s><t>a</t><t>b</t><u><item key=\"0\">a</item><x>b</x></u><é>k</é><w>&#x1F600;</w><y><![CDATA[a>b]]></y><z><![CDATA[c&d é]]></z></response>\n"
        );
        assert_eq!(
            encode(&s("scalar")).unwrap(),
            "<?xml version=\"1.0\"?>\n<response>scalar</response>\n"
        );
        assert_eq!(
            encode(&list(&[])).unwrap(),
            "<?xml version=\"1.0\"?>\n<response/>\n"
        );
        assert_eq!(
            encode(&list(&[arr(&[("a", Value::Int(1))]), s("b")])).unwrap(),
            "<?xml version=\"1.0\"?>\n<response><item key=\"0\"><a>1</a></item><item key=\"1\">b</item></response>\n"
        );
        assert!(encode(&arr(&[("p", s("ctl\u{1}x"))])).is_err());
        let data = arr(&[
            ("a", s("")),
            (
                "b",
                arr(&[("x y", s("q\"<>&\r\n\té")), ("z", Value::Int(1))]),
            ),
            ("c", arr(&[("@at", s("v\"<&é\n")), ("#", s("text"))])),
            ("d", arr(&[("#comment", s("cm"))])),
            (
                "e",
                arr(&[("@t", Value::Bool(true)), ("@f", Value::Float(1.5))]),
            ),
        ]);
        assert_eq!(
            encode(&data).unwrap(),
            "<?xml version=\"1.0\"?>\n<response><a></a><b><item key=\"x y\"><![CDATA[q\"<>&\r\n\té]]></item><z>1</z></b><c at=\"v&quot;&lt;&amp;&#xE9;&#10;\">text</c><d><!--cm--></d><e t=\"1\" f=\"1.5\"/></response>\n"
        );
    }

    /// Golden results of Symfony 8.2's `XmlEncoder::decode()` (PHP 8.5,
    /// libxml2 of the reference site's web container).
    #[test]
    fn decode_matches_symfony() {
        let mut b = PhpArray::new();
        b.insert(0, s("x"));
        b.insert("k", s("y"));
        assert_eq!(
            decode(b"<response><a>1</a><a>2</a><b><item key=\"0\">x</item><item key=\"k\">y</item></b><c at=\"5\" bt=\"05\" ct=\"1.5\" dt=\"abc\"><d>t</d></c><e at=\"1\">v</e><f/><g></g><h> </h><i>a<!-- c -->b</i></response>").unwrap(),
            arr(&[
                ("a", list(&[s("1"), s("2")])),
                ("b", Value::Array(b)),
                (
                    "c",
                    arr(&[
                        ("@at", Value::Int(5)),
                        ("@bt", s("05")),
                        ("@ct", Value::Float(1.5)),
                        ("@dt", s("abc")),
                        ("d", s("t")),
                    ])
                ),
                ("e", arr(&[("@at", Value::Int(1)), ("#", s("v"))])),
                ("f", s("")),
                ("g", s("")),
                ("h", s(" ")),
                ("i", arr(&[("#text", list(&[s("a"), s("b")]))])),
            ])
        );
        assert_eq!(
            decode(b"<response>\n  <a>\n    <b>x</b>\n  </a>\n  <c> x </c>\n</response>").unwrap(),
            arr(&[("a", arr(&[("b", s("x"))])), ("c", s(" x "))])
        );
        let mut items = PhpArray::new();
        items.insert(0, arr(&[("@key", Value::Int(0)), ("a", s("1"))]));
        items.insert(1, s(""));
        items.insert(2, s("z"));
        items.insert("x", arr(&[("@key", s("x")), ("q", s("1")), ("r", s("2"))]));
        assert_eq!(
            decode(b"<response><item key=\"0\"><a>1</a></item><item key=\"1\"/><item key=\"2\">z</item><item key=\"x\"><q>1</q><r>2</r></item></response>").unwrap(),
            Value::Array(items)
        );
        assert_eq!(
            decode(b"<response xmlns=\"urn:x\" xmlns:p=\"urn:p\"><p:a>1</p:a></response>").unwrap(),
            arr(&[
                ("p:a", s("1")),
                ("@xmlns:p", s("urn:p")),
                ("@xmlns", s("urn:x"))
            ])
        );
        assert_eq!(
            decode(b"<response a=\"1\"/>").unwrap(),
            arr(&[("@a", Value::Int(1)), ("#", s(""))])
        );
        assert_eq!(decode(b"<response/>").unwrap(), s(""));
        assert_eq!(
            decode(b"<?xml version=\"1.0\"?><!-- c --><response><a>&lt;&amp;&#233;&#x41;</a><b><![CDATA[<p>]]></b><c>x<![CDATA[y]]></c></response>").unwrap(),
            arr(&[
                ("a", s("<&éA")),
                ("b", s("<p>")),
                ("c", arr(&[("#text", s("x")), ("#cdata-section", s("y"))])),
            ])
        );
        assert_eq!(
            decode(b"<response><a><b>1</b></a><a><b>2</b><b>3</b></a></response>").unwrap(),
            arr(&[(
                "a",
                list(&[
                    arr(&[("b", s("1"))]),
                    arr(&[("b", list(&[s("2"), s("3")]))])
                ])
            )])
        );
        assert_eq!(decode("\u{FEFF}<a>x</a>".as_bytes()).unwrap(), s("x"));
    }

    /// libxml2's message of the last error, as Symfony reports it.
    #[test]
    fn decode_errors_match_libxml() {
        let cases: &[(&[u8], &str)] = &[
            (
                b"<a><b></c></a>",
                "Opening and ending tag mismatch: b line 1 and c\n",
            ),
            (b"<a><b>&foo;</b></a>", "Entity 'foo' not defined\n"),
            (b"<a><b>& x</b></a>", "xmlParseEntityRef: no name\n"),
            (b"<a><b>&amp</b></a>", "EntityRef: expecting ';'\n"),
            (b"<a b=1></a>", "Extra content at the end of the document\n"),
            (b"<a b=\"1\" b=\"2\"></a>", "Attribute b redefined\n"),
            (b"<a><1/></a>", "StartTag: invalid element name\n"),
            (b"<a>]]></a>", "Sequence ']]>' not allowed in content\n"),
            (b"<a><b></a>", "Premature end of data in tag a line 1\n"),
            (b"<a></a></b>", "Extra content at the end of the document\n"),
            (
                b"<?xml version=\"1.0\"?>",
                "Start tag expected, '<' not found\n",
            ),
            (b"<!-- only -->", "Start tag expected, '<' not found\n"),
            (
                b"<a><![CDATA[x</a>",
                "Premature end of data in tag a line 1\n",
            ),
            (b"<a><!-- x</a>", "Premature end of data in tag a line 1\n"),
            (
                b"<a b=\"<\"/>",
                "Extra content at the end of the document\n",
            ),
            (
                b"<a>\xff</a>",
                "Input is not proper UTF-8, indicate encoding !\nBytes: 0xFF 0x3C 0x2F 0x61\n",
            ),
            (b"not xml", "Start tag expected, '<' not found\n"),
            (b"   ", "Invalid XML data, it cannot be empty."),
            (
                b"<response><type>article</type><title><value>X</title></response>",
                "Premature end of data in tag response line 1\n",
            ),
            (
                b"<response><type>article",
                "Premature end of data in tag type line 1\n",
            ),
            (
                b"<response><type>article</type></response><x/>",
                "Extra content at the end of the document\n",
            ),
            (
                b"<!DOCTYPE r><r><type>article</type></r>",
                "Document types are not allowed.",
            ),
        ];
        for (input, message) in cases {
            assert_eq!(
                decode(input).unwrap_err(),
                *message,
                "{}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn numeric() {
        for yes in ["1", " 1", "1 ", "-1.5", ".5", "1.", "1e3", "+2E-2"] {
            assert!(is_numeric(yes.as_bytes()), "{yes}");
        }
        for no in ["", ".", "a", "1a", "0x1A", "1e", "e3", "- 1"] {
            assert!(!is_numeric(no.as_bytes()), "{no}");
        }
    }
}
