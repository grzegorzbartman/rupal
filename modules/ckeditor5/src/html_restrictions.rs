//! `Drupal\ckeditor5\HTMLRestrictions`: parsing (`fromString()`, the
//! restrictions of a text format or filter), the set operations `diff()`,
//! `intersect()` and `merge()` with wildcard tags (`$text-container`,
//! `$any-html5-element`) and wildcard attribute names (`data-*`), and the
//! representations (`toCKEditor5ElementsArray()`,
//! `toFilterHtmlAllowedTagsString()`, `toGeneralHtmlSupportConfig()`).
//!
//! The elements are PHP arrays in PHP: tag => `FALSE` (no attributes),
//! `TRUE` (all attributes) or attribute => `TRUE` (any value), `FALSE`
//! (forbidden, only on the global `*` tag) or `[value => TRUE, ...]`. The
//! order of the entries is kept: it shows in `array_keys()` results.

use rupal_php_compat::{PhpArray, Value};

/// The restriction of one attribute: `true` (any value), `false`
/// (forbidden, only on `*`) or a list of allowed values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttrRestriction {
    /// `TRUE` / `FALSE`.
    Bool(bool),
    /// `['value' => TRUE, ...]`.
    Values(Vec<String>),
}

/// The restriction of one tag: `false` (no attributes), `true` (all
/// attributes) or attribute restrictions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagRestriction {
    /// `TRUE` / `FALSE`.
    Bool(bool),
    /// Attribute name => restriction, in order.
    Attrs(Vec<(String, AttrRestriction)>),
}

/// A set of HTML restrictions: tag => restriction, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmlRestrictions {
    /// The elements.
    pub elements: Vec<(String, TagRestriction)>,
    /// `isUnrestricted()`: the restrictions of a text format or filter
    /// without HTML restrictions (no elements).
    pub unrestricted: bool,
}

/// The wildcard tags of `HTMLRestrictions::WILDCARD_ELEMENT_METHODS`.
const WILDCARD_TAGS: &[&str] = &["$any-html5-element", "$text-container"];

/// `getTextContainerElementList()`.
const TEXT_CONTAINER: &[&str] = &["div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "pre"];

/// `array_keys(Masterminds\HTML5\Elements::$html5)` (getHtml5ElementList()).
const HTML5: &[&str] = &[
    "a",
    "abbr",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "base",
    "bdi",
    "bdo",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "command",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "kbd",
    "ins",
    "keygen",
    "label",
    "legend",
    "li",
    "link",
    "map",
    "mark",
    "menu",
    "meta",
    "meter",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "param",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
    "basefont",
    "bgsound",
    "noframes",
    "frame",
    "frameset",
    "center",
    "dir",
    "listing",
    "plaintext",
    "applet",
    "marquee",
    "isindex",
    "xmp",
    "noembed",
];

/// `isWildcardTag()`.
#[must_use]
pub fn is_wildcard_tag(tag: &str) -> bool {
    WILDCARD_TAGS.contains(&tag)
}

/// `getWildcardTags()`.
fn wildcard_tags(tag: &str) -> &'static [&'static str] {
    if tag == "$text-container" {
        TEXT_CONTAINER
    } else {
        HTML5
    }
}

/// `isWildcardAttributeName()`.
fn is_wildcard_attribute_name(name: &str) -> bool {
    name.contains('*')
}

fn get<'a, T>(list: &'a [(String, T)], key: &str) -> Option<&'a T> {
    list.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_mut<'a, T>(list: &'a mut [(String, T)], key: &str) -> Option<&'a mut T> {
    list.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `$list[$key] = $value` (in place, or appended).
fn set<T>(list: &mut Vec<(String, T)>, key: &str, value: T) {
    match get_mut(list, key) {
        Some(v) => *v = value,
        None => list.push((key.to_owned(), value)),
    }
}

/// One parsed tag: name and `(attribute, value)` pairs.
type Token = (String, Vec<(String, String)>);

/// The tags of an elements string (`<a href hreflang> <ol type="1 A">`):
/// (tag, [(attribute, value)]) in source order, names lowercased, like the
/// HTML5 tokenizer of `FilterHtml::getHTMLRestrictions()` (text modes off;
/// a `<` not followed by a letter is text; the first of duplicate
/// attributes wins). `<*` and `<$name` start the global and wildcard tags
/// (`HTMLRestrictions::fromString()` replaces them before parsing).
fn tokenize(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let first = after.chars().next();
        let starts_tag = first.is_some_and(|c| c.is_ascii_alphabetic() || c == '*' || c == '$');
        if !starts_tag {
            rest = after;
            continue;
        }
        let Some(end) = after.find('>') else {
            break;
        };
        let inner = &after[..end];
        rest = &after[end + 1..];
        let name_end = inner
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(inner.len());
        let tag = inner[..name_end].to_lowercase();
        let mut a = &inner[name_end..];
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            a = a.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
            if a.is_empty() {
                break;
            }
            // An attribute name runs to whitespace, `/`, `>` or `=` (a
            // leading `=` is part of the name).
            let name_end = a
                .char_indices()
                .find(|(i, c)| c.is_whitespace() || *c == '/' || (*c == '=' && *i > 0))
                .map_or(a.len(), |(i, _)| i);
            let name = a[..name_end].to_lowercase();
            a = a[name_end..].trim_start();
            let mut value = String::new();
            if let Some(v) = a.strip_prefix('=') {
                let v = v.trim_start();
                let (val, after) = match v.chars().next() {
                    Some(q @ ('"' | '\'')) => {
                        let body = &v[1..];
                        let close = body.find(q).unwrap_or(body.len());
                        (&body[..close], body.get(close + 1..).unwrap_or(""))
                    }
                    _ => {
                        let e = v.find(char::is_whitespace).unwrap_or(v.len());
                        (&v[..e], &v[e..])
                    }
                };
                value = val.to_owned();
                a = after;
            }
            if !name.is_empty() && !attrs.iter().any(|(n, _)| *n == name) {
                attrs.push((name, value));
            }
        }
        out.push((tag, attrs));
    }
    out
}

/// `FilterHtml::getHTMLRestrictions()['allowed']` of an `allowed_html`
/// string (without its `*` entry: `fromString()` unsets it), with
/// `fromString()`'s `['*' => TRUE]` attributes as `TRUE`.
fn parse_elements(s: &str) -> Vec<(String, TagRestriction)> {
    let mut elements: Vec<(String, TagRestriction)> = Vec::new();
    for (tag, attrs) in tokenize(s) {
        if matches!(get(&elements, &tag), Some(TagRestriction::Bool(true))) {
            continue;
        }
        if !attrs.is_empty() {
            if !matches!(get(&elements, &tag), Some(TagRestriction::Attrs(_))) {
                set(&mut elements, &tag, TagRestriction::Attrs(Vec::new()));
            }
            let Some(TagRestriction::Attrs(list)) = get_mut(&mut elements, &tag) else {
                continue;
            };
            for (name, value) in attrs {
                if matches!(get(list, &name), Some(AttrRestriction::Bool(true))) {
                    continue;
                }
                let values: Vec<String> = value
                    .split_whitespace()
                    .filter(|v| *v != "*")
                    .map(str::to_owned)
                    .collect();
                if values.is_empty() {
                    set(list, &name, AttrRestriction::Bool(true));
                } else {
                    match get_mut(list, &name) {
                        Some(AttrRestriction::Values(existing)) => {
                            for v in values {
                                if !existing.contains(&v) {
                                    existing.push(v);
                                }
                            }
                        }
                        Some(r) => *r = AttrRestriction::Values(dedup(values)),
                        None => list.push((name, AttrRestriction::Values(dedup(values)))),
                    }
                }
            }
        }
        let empty = match get(&elements, &tag) {
            None => true,
            Some(TagRestriction::Attrs(l)) => l.is_empty(),
            Some(TagRestriction::Bool(b)) => !b,
        };
        if empty {
            set(&mut elements, &tag, TagRestriction::Bool(false));
        }
    }
    for (_, t) in &mut elements {
        if let TagRestriction::Attrs(list) = t
            && matches!(get(list, "*"), Some(AttrRestriction::Bool(true)))
        {
            *t = TagRestriction::Bool(true);
        }
    }
    elements
}

/// `$a[$v] = TRUE` for each value: later duplicates are no-ops.
fn dedup(values: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in values {
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// `array_filter()` of an attribute restriction (truthy: `TRUE` or a
/// non-empty value list).
fn attr_truthy(r: &AttrRestriction) -> bool {
    match r {
        AttrRestriction::Bool(b) => *b,
        AttrRestriction::Values(v) => !v.is_empty(),
    }
}

/// `getRegExForWildCardAttributeName($name)` as a matcher of
/// `/^name-with-.*-for-*$/`.
pub fn wildcard_matcher(name: &str) -> impl Fn(&str) -> bool {
    let parts: Vec<String> = name.split('*').map(str::to_owned).collect();
    move |candidate: &str| {
        let mut rest = candidate;
        for (i, part) in parts.iter().enumerate() {
            if i == 0 {
                let Some(r) = rest.strip_prefix(part.as_str()) else {
                    return false;
                };
                rest = r;
            } else if i == parts.len() - 1 {
                return rest.len() >= part.len() && rest.ends_with(part.as_str());
            } else {
                let Some(pos) = rest.find(part.as_str()) else {
                    return false;
                };
                rest = &rest[pos + part.len()..];
            }
        }
        true
    }
}

/// `getRegExForWildCardAttributeName()`: `/^data-.*$/`.
#[must_use]
pub fn wildcard_pattern(name: &str) -> String {
    format!("/^{}$/", name.replace('*', ".*"))
}

impl HtmlRestrictions {
    /// `new HTMLRestrictions($elements)`: the elements, with the attributes
    /// that the global `*` tag allows removed from the other tags.
    #[must_use]
    pub fn new(elements: Vec<(String, TagRestriction)>) -> Self {
        let mut out = Self {
            elements: elements.clone(),
            unrestricted: false,
        };
        let global_allowed: Vec<(String, AttrRestriction)> = match get(&elements, "*") {
            Some(TagRestriction::Attrs(list)) => list
                .iter()
                .filter(|(_, r)| attr_truthy(r))
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        if elements.len() >= 2 && !global_allowed.is_empty() {
            let original: Vec<(String, TagRestriction)> =
                elements.iter().filter(|(t, _)| t != "*").cloned().collect();
            let global: Vec<(String, TagRestriction)> = original
                .iter()
                .map(|(t, _)| (t.clone(), TagRestriction::Attrs(global_allowed.clone())))
                .collect();
            let net = Self::new(original).do_diff(&Self::new(global)).elements;
            for (tag, restriction) in &mut out.elements {
                if tag == "*" {
                    continue;
                }
                *restriction = get(&net, tag)
                    .cloned()
                    .unwrap_or(TagRestriction::Bool(false));
            }
        }
        out
    }

    /// `HTMLRestrictions::emptySet()`.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// `HTMLRestrictions::unrestricted()`.
    #[must_use]
    pub fn unrestricted() -> Self {
        Self {
            elements: Vec::new(),
            unrestricted: true,
        }
    }

    /// `isUnrestricted()`.
    #[must_use]
    pub fn is_unrestricted(&self) -> bool {
        self.unrestricted
    }

    /// `HTMLRestrictions::fromString()`.
    #[must_use]
    pub fn from_string(s: &str) -> Self {
        Self::new(parse_elements(s))
    }

    /// `fromObjectWithHtmlRestrictions()` of a filter or text format whose
    /// `getHTMLRestrictions()['allowed']` is `allowed` (`None`: `FALSE`, no
    /// restrictions).
    #[must_use]
    pub fn from_allowed(allowed: Option<Vec<(String, TagRestriction)>>) -> Self {
        let Some(mut allowed) = allowed else {
            return Self::unrestricted();
        };
        for (_, t) in &mut allowed {
            if let TagRestriction::Attrs(list) = t
                && matches!(get(list, "*"), Some(AttrRestriction::Bool(true)))
            {
                *t = TagRestriction::Bool(true);
            }
        }
        if let Some(conflict) = Self::elements_overriding_globally_disallowed(&allowed) {
            for (tag, attrs) in conflict {
                let TagRestriction::Attrs(names) = attrs else {
                    continue;
                };
                if let Some(TagRestriction::Attrs(list)) = get_mut(&mut allowed, &tag) {
                    list.retain(|(n, _)| get(&names, n).is_none());
                    if list.is_empty() {
                        set(&mut allowed, &tag, TagRestriction::Bool(false));
                    }
                }
            }
        }
        Self::new(allowed)
    }

    /// `findElementsOverridingGloballyDisallowedAttributes()`: the elements
    /// that allow an attribute the global `*` tag forbids.
    fn elements_overriding_globally_disallowed(
        elements: &[(String, TagRestriction)],
    ) -> Option<Vec<(String, TagRestriction)>> {
        let disallowed: Vec<String> = match get(elements, "*") {
            Some(TagRestriction::Attrs(list)) => list
                .iter()
                .filter(|(_, r)| *r == AttrRestriction::Bool(false))
                .map(|(n, _)| n.clone())
                .collect(),
            _ => Vec::new(),
        };
        if disallowed.is_empty() {
            return None;
        }
        let with_attrs: Vec<(String, TagRestriction)> = elements
            .iter()
            .filter(|(t, r)| t != "*" && matches!(r, TagRestriction::Attrs(_)))
            .cloned()
            .collect();
        if with_attrs.is_empty() {
            return None;
        }
        let conflicting: Vec<(String, TagRestriction)> = with_attrs
            .iter()
            .map(|(t, _)| {
                (
                    t.clone(),
                    TagRestriction::Attrs(
                        disallowed
                            .iter()
                            .map(|n| (n.clone(), AttrRestriction::Bool(true)))
                            .collect(),
                    ),
                )
            })
            .collect();
        let conflict = Self::new(with_attrs).intersect(&Self::new(conflicting));
        let found: Vec<(String, TagRestriction)> = conflict
            .allowed_elements(true)
            .into_iter()
            .filter(|(_, r)| *r != TagRestriction::Bool(false))
            .collect();
        (!found.is_empty()).then_some(found)
    }

    /// `allowsNothing()`.
    #[must_use]
    pub fn allows_nothing(&self) -> bool {
        self.elements.is_empty()
            || (self.elements.len() == 1
                && self.elements[0].0 == "*"
                && match &self.elements[0].1 {
                    TagRestriction::Bool(b) => !b,
                    TagRestriction::Attrs(l) => !l.iter().any(|(_, r)| attr_truthy(r)),
                })
    }

    /// True when a wildcard tag (`$text-container`, ...) is present.
    #[must_use]
    pub fn has_wildcards(&self) -> bool {
        self.elements.iter().any(|(t, _)| is_wildcard_tag(t))
    }

    /// `getWildcardSubset()`.
    #[must_use]
    pub fn wildcard_subset(&self) -> Self {
        Self::new(
            self.elements
                .iter()
                .filter(|(t, _)| is_wildcard_tag(t))
                .cloned()
                .collect(),
        )
    }

    /// `getConcreteSubset()`.
    #[must_use]
    pub fn concrete_subset(&self) -> Self {
        Self::new(
            self.elements
                .iter()
                .filter(|(t, _)| !is_wildcard_tag(t))
                .cloned()
                .collect(),
        )
    }

    /// `getPlainTagsSubset()`: the tags without attributes.
    #[must_use]
    pub fn plain_tags_subset(&self) -> Self {
        Self::new(
            self.elements
                .iter()
                .filter(|(_, r)| *r == TagRestriction::Bool(false))
                .cloned()
                .collect(),
        )
    }

    /// `extractPlainTagsSubset()`.
    #[must_use]
    pub fn extract_plain_tags_subset(&self) -> Self {
        Self::new(
            self.concrete_subset()
                .allowed_elements(true)
                .into_iter()
                .filter(|(t, _)| t != "*")
                .map(|(t, _)| (t, TagRestriction::Bool(false)))
                .collect(),
        )
    }

    /// `getAllowedElements($resolve_wildcards)`.
    #[must_use]
    pub fn allowed_elements(&self, resolve_wildcards: bool) -> Vec<(String, TagRestriction)> {
        if resolve_wildcards {
            self.resolve_wildcards().elements
        } else {
            self.elements.clone()
        }
    }

    /// `resolveWildcards()`.
    fn resolve_wildcards(&self) -> Self {
        let mut naive: Vec<(String, TagRestriction)> = Vec::new();
        for (tag, config) in &self.elements {
            if !is_wildcard_tag(tag) {
                continue;
            }
            for t in wildcard_tags(tag) {
                if get(&self.elements, t).is_some() {
                    set(&mut naive, t, config.clone());
                }
            }
        }
        self.merge(&Self::new(naive))
            .do_diff(&self.wildcard_subset())
    }

    /// `applyOperation()`: the operation on the wildcard subsets and on the
    /// resolved concrete restrictions.
    fn apply(&self, other: &Self, op: fn(&Self, &Self) -> Self) -> Self {
        let a_wildcard = self.wildcard_subset();
        let b_wildcard = other.wildcard_subset();
        let wildcard_result = op(&a_wildcard, &b_wildcard);
        if a_wildcard.elements.len() == self.elements.len()
            && b_wildcard.elements.len() == other.elements.len()
        {
            return wildcard_result;
        }
        let concrete_result = op(&self.resolve_wildcards(), &other.resolve_wildcards());
        let mut elements = concrete_result.elements;
        for (tag, r) in wildcard_result.elements {
            if get(&elements, &tag).is_none() {
                elements.push((tag, r));
            }
        }
        Self::new(elements)
    }

    /// `diff($other)`.
    #[must_use]
    pub fn diff(&self, other: &Self) -> Self {
        self.apply(other, Self::do_diff)
    }

    /// `intersect($other)`.
    #[must_use]
    pub fn intersect(&self, other: &Self) -> Self {
        self.apply(other, Self::do_intersect)
    }

    /// `doDiff()`.
    fn do_diff(&self, other: &Self) -> Self {
        let mut diff: Vec<(String, TagRestriction)> = Vec::new();
        for (tag, value) in &self.elements {
            let theirs = get(&other.elements, tag);
            // DiffArray::diffAssocRecursive().
            let d = match (value, theirs) {
                (TagRestriction::Attrs(a), Some(TagRestriction::Attrs(b))) => {
                    let nd = diff_attrs(a, b);
                    if nd.is_empty() {
                        continue;
                    }
                    TagRestriction::Attrs(nd)
                }
                (TagRestriction::Attrs(_), _) => value.clone(),
                (TagRestriction::Bool(_), Some(t)) if t == value => continue,
                (TagRestriction::Bool(_), _) => value.clone(),
            };
            // The array_filter() callback.
            let keep = match theirs {
                None => true,
                Some(t) => match &d {
                    TagRestriction::Bool(false) => false,
                    TagRestriction::Bool(true) => true,
                    TagRestriction::Attrs(_) => *t != TagRestriction::Bool(true),
                },
            };
            if keep {
                diff.push((tag.clone(), d));
            }
        }
        let mut out: Vec<(String, TagRestriction)> = Vec::new();
        for (tag, config) in diff {
            let (TagRestriction::Attrs(mut list), Some(TagRestriction::Attrs(theirs))) =
                (config.clone(), get(&other.elements, &tag))
            else {
                out.push((tag, config));
                continue;
            };
            for (wildcard, restriction) in
                theirs.iter().filter(|(n, _)| is_wildcard_attribute_name(n))
            {
                let matches = wildcard_matcher(wildcard);
                list.retain(|(n, r)| !(r == restriction && matches(n)));
            }
            list.retain(|(n, r)| {
                !(matches!(r, AttrRestriction::Values(_))
                    && matches!(get(theirs, n), Some(AttrRestriction::Bool(true))))
            });
            if !list.is_empty() {
                out.push((tag, TagRestriction::Attrs(list)));
            }
        }
        Self::new(out)
    }

    /// `doIntersect()`.
    fn do_intersect(&self, other: &Self) -> Self {
        let mut intersection: Vec<(String, TagRestriction)> = Vec::new();
        for (tag, mine) in &self.elements {
            let Some(theirs) = get(&other.elements, tag) else {
                continue;
            };
            let r = match (mine, theirs) {
                (TagRestriction::Bool(false), _) | (_, TagRestriction::Bool(false)) => {
                    TagRestriction::Bool(false)
                }
                (TagRestriction::Bool(true), TagRestriction::Bool(true)) => {
                    TagRestriction::Bool(true)
                }
                (TagRestriction::Bool(true), t) | (t, TagRestriction::Bool(true)) => t.clone(),
                (TagRestriction::Attrs(a), TagRestriction::Attrs(b)) => {
                    let mut list: Vec<(String, AttrRestriction)> = Vec::new();
                    for (attr, x) in a {
                        let Some(y) = get(b, attr) else { continue };
                        let v = match (x, y) {
                            (AttrRestriction::Bool(true), AttrRestriction::Bool(true)) => {
                                AttrRestriction::Bool(true)
                            }
                            (AttrRestriction::Bool(true), v) | (v, AttrRestriction::Bool(true)) => {
                                v.clone()
                            }
                            (AttrRestriction::Bool(false), _)
                            | (_, AttrRestriction::Bool(false)) => AttrRestriction::Bool(false),
                            (AttrRestriction::Values(vx), AttrRestriction::Values(vy)) => {
                                let common: Vec<String> =
                                    vx.iter().filter(|v| vy.contains(v)).cloned().collect();
                                if common.is_empty() {
                                    continue;
                                }
                                AttrRestriction::Values(common)
                            }
                        };
                        list.push((attr.clone(), v));
                    }
                    if list.is_empty() {
                        if tag == "*" {
                            continue;
                        }
                        TagRestriction::Bool(false)
                    } else {
                        TagRestriction::Attrs(list)
                    }
                }
            };
            intersection.push((tag.clone(), r));
        }
        for (tag, config) in &mut intersection {
            let (Some(TagRestriction::Attrs(mine)), Some(TagRestriction::Attrs(theirs))) =
                (get(&self.elements, tag), get(&other.elements, tag))
            else {
                continue;
            };
            let other_wildcards: Vec<&String> = theirs
                .iter()
                .map(|(n, _)| n)
                .filter(|n| is_wildcard_attribute_name(n))
                .collect();
            let this_wildcards: Vec<&String> = mine
                .iter()
                .map(|(n, _)| n)
                .filter(|n| is_wildcard_attribute_name(n))
                .collect();
            let mut to_analyze: Vec<&String> = other_wildcards
                .iter()
                .filter(|n| !this_wildcards.contains(n))
                .copied()
                .collect();
            to_analyze.extend(
                this_wildcards
                    .iter()
                    .filter(|n| !other_wildcards.contains(n))
                    .copied(),
            );
            for wildcard in to_analyze {
                let other_has = get(theirs, wildcard).is_some();
                let (wildcard_list, concrete_list) = if other_has {
                    (theirs, mine)
                } else {
                    (mine, theirs)
                };
                let Some(restriction) = get(wildcard_list, wildcard) else {
                    continue;
                };
                let matches = wildcard_matcher(wildcard);
                for (name, r) in concrete_list {
                    if r == restriction && matches(name) {
                        let mut list = match config.clone() {
                            TagRestriction::Attrs(l) => l,
                            _ => Vec::new(),
                        };
                        set(&mut list, name, r.clone());
                        *config = TagRestriction::Attrs(list);
                    }
                }
            }
        }
        Self::new(intersection)
    }

    /// `merge($other)` (`mergeAllowedElementsLevel()`, then the attributes
    /// that a wildcard attribute name on the same tag covers are removed).
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut out: Vec<(String, TagRestriction)> = Vec::new();
        for (tag, a) in &self.elements {
            let merged = match get(&other.elements, tag) {
                Some(b) => merge_tag(a, b),
                None => a.clone(),
            };
            out.push((tag.clone(), merged));
        }
        for (tag, b) in &other.elements {
            if get(&out, tag).is_none() {
                out.push((tag.clone(), b.clone()));
            }
        }
        for (_, t) in &mut out {
            if let TagRestriction::Attrs(list) = t {
                let wildcards: Vec<(String, AttrRestriction)> = list
                    .iter()
                    .filter(|(n, _)| is_wildcard_attribute_name(n))
                    .cloned()
                    .collect();
                for (w, wr) in wildcards {
                    let matches = wildcard_matcher(&w);
                    list.retain(|(n, r)| *n == w || !(r == &wr && matches(n)));
                }
            }
        }
        Self::new(out)
    }

    /// `toCKEditor5ElementsArray()`.
    #[must_use]
    pub fn to_ckeditor5_elements_array(&self) -> Vec<String> {
        let mut readable = Vec::new();
        for (tag, attrs) in &self.elements {
            let mut attribute_string = String::new();
            let mut any_allowed = matches!(attrs, TagRestriction::Bool(true));
            if let TagRestriction::Attrs(list) = attrs {
                for (name, r) in list {
                    match r {
                        AttrRestriction::Values(v) => {
                            any_allowed = true;
                            attribute_string.push_str(&format!("{name}=\"{}\" ", v.join(" ")));
                        }
                        AttrRestriction::Bool(false) => {}
                        AttrRestriction::Bool(true) => {
                            any_allowed = true;
                            attribute_string.push_str(&format!("{name} "));
                        }
                    }
                }
            }
            if tag == "*" && !any_allowed {
                continue;
            }
            let attribute_string = attribute_string.trim();
            if attribute_string.is_empty() {
                readable.push(format!("<{tag}>"));
            } else {
                readable.push(format!("<{tag} {attribute_string}>"));
            }
        }
        readable.sort();
        readable
    }

    /// `toFilterHtmlAllowedTagsString()`.
    #[must_use]
    pub fn to_filter_html_allowed_tags_string(&self) -> String {
        let concrete = self.resolve_wildcards();
        Self::new(
            concrete
                .elements
                .into_iter()
                .filter(|(tag, _)| tag != "*")
                .collect(),
        )
        .to_ckeditor5_elements_array()
        .join(" ")
    }

    /// `toGeneralHtmlSupportConfig()`.
    #[must_use]
    pub fn to_general_html_support_config(&self) -> PhpArray {
        let mut allowed = PhpArray::new();
        for (tag, attrs) in self.resolve_wildcards().allowed_elements(true) {
            let mut to_allow = PhpArray::new();
            to_allow.insert("name", Value::str(&tag));
            if let TagRestriction::Attrs(list) = attrs {
                let mut attributes = PhpArray::new();
                for (name, r) in list {
                    if name == "style" {
                        continue;
                    }
                    let value = match r {
                        AttrRestriction::Bool(b) => Value::Bool(b),
                        AttrRestriction::Values(v) => {
                            let mut regexp = PhpArray::new();
                            let alternatives: Vec<String> =
                                v.iter().map(|x| x.replace('*', ".*")).collect();
                            regexp.insert(
                                "pattern",
                                Value::str(&format!("/^({})$/", alternatives.join("|"))),
                            );
                            let mut wrap = PhpArray::new();
                            wrap.insert("regexp", Value::Array(regexp));
                            Value::Array(wrap)
                        }
                    };
                    if name == "class" {
                        to_allow.insert("classes", value);
                        continue;
                    }
                    let mut attribute = PhpArray::new();
                    if name.contains('*') {
                        let mut regexp = PhpArray::new();
                        regexp.insert("pattern", Value::str(&wildcard_pattern(&name)));
                        let mut wrap = PhpArray::new();
                        wrap.insert("regexp", Value::Array(regexp));
                        attribute.insert("key", Value::Array(wrap));
                    } else {
                        attribute.insert("key", Value::str(&name));
                    }
                    attribute.insert("value", value);
                    attributes.push(Value::Array(attribute));
                }
                if !attributes.is_empty() {
                    to_allow.insert("attributes", Value::Array(attributes));
                }
            }
            allowed.push(Value::Array(to_allow));
        }
        allowed
    }

    /// The tag names (`array_keys(getAllowedElements(FALSE))`).
    #[must_use]
    pub fn tags(&self) -> Vec<String> {
        self.elements.iter().map(|(t, _)| t.clone()).collect()
    }

    /// The restriction of `tag` (`getAllowedElements(FALSE)[$tag]`).
    #[must_use]
    pub fn get(&self, tag: &str) -> Option<&TagRestriction> {
        get(&self.elements, tag)
    }
}

/// `diffAssocRecursive()` of two attribute lists.
fn diff_attrs(
    a: &[(String, AttrRestriction)],
    b: &[(String, AttrRestriction)],
) -> Vec<(String, AttrRestriction)> {
    let mut out = Vec::new();
    for (name, r) in a {
        match (r, get(b, name)) {
            (AttrRestriction::Values(x), Some(AttrRestriction::Values(y))) => {
                let rest: Vec<String> = x.iter().filter(|v| !y.contains(v)).cloned().collect();
                if !rest.is_empty() {
                    out.push((name.clone(), AttrRestriction::Values(rest)));
                }
            }
            (AttrRestriction::Values(_), _) => out.push((name.clone(), r.clone())),
            (AttrRestriction::Bool(_), Some(theirs)) if theirs == r => {}
            (AttrRestriction::Bool(_), _) => out.push((name.clone(), r.clone())),
        }
    }
    out
}

fn merge_attr(a: &AttrRestriction, b: &AttrRestriction) -> AttrRestriction {
    match (a, b) {
        (AttrRestriction::Bool(x), AttrRestriction::Bool(y)) => AttrRestriction::Bool(*x || *y),
        (AttrRestriction::Bool(x), other) => {
            if *x {
                a.clone()
            } else {
                other.clone()
            }
        }
        (other, AttrRestriction::Bool(y)) => {
            if *y {
                b.clone()
            } else {
                other.clone()
            }
        }
        (AttrRestriction::Values(x), AttrRestriction::Values(y)) => {
            let mut v = x.clone();
            for item in y {
                if !v.contains(item) {
                    v.push(item.clone());
                }
            }
            AttrRestriction::Values(v)
        }
    }
}

fn merge_tag(a: &TagRestriction, b: &TagRestriction) -> TagRestriction {
    match (a, b) {
        (TagRestriction::Bool(x), TagRestriction::Bool(y)) => TagRestriction::Bool(*x || *y),
        (TagRestriction::Bool(x), other) => {
            if *x {
                a.clone()
            } else {
                other.clone()
            }
        }
        (other, TagRestriction::Bool(y)) => {
            if *y {
                b.clone()
            } else {
                other.clone()
            }
        }
        (TagRestriction::Attrs(x), TagRestriction::Attrs(y)) => {
            let mut out: Vec<(String, AttrRestriction)> = Vec::new();
            for (n, r) in x {
                let merged = match get(y, n) {
                    Some(r2) => merge_attr(r, r2),
                    None => r.clone(),
                };
                out.push((n.clone(), merged));
            }
            for (n, r) in y {
                if get(&out, n).is_none() {
                    out.push((n.clone(), r.clone()));
                }
            }
            TagRestriction::Attrs(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(r: &HtmlRestrictions) -> String {
        r.to_ckeditor5_elements_array().join(" ")
    }

    #[test]
    fn parses_and_converts() {
        let r = HtmlRestrictions::from_string(
            "<a hreflang> <blockquote cite> <cite> <ol type=\"1 A\">",
        );
        assert_eq!(
            r.to_ckeditor5_elements_array(),
            vec![
                "<a hreflang>",
                "<blockquote cite>",
                "<cite>",
                "<ol type=\"1 A\">"
            ]
        );
        let ghs = r.to_general_html_support_config();
        assert_eq!(ghs.len(), 4);
        // A `<` that does not start a tag is text.
        assert!(HtmlRestrictions::from_string("<1a> < p>").allows_nothing());
    }

    #[test]
    fn merge_unions_attributes() {
        let a = HtmlRestrictions::from_string("<a href>");
        let b = HtmlRestrictions::from_string("<a hreflang> <p>");
        let m = a.merge(&b);
        assert_eq!(
            m.to_ckeditor5_elements_array(),
            vec!["<a href hreflang>", "<p>"]
        );
        assert!(HtmlRestrictions::from_string("<$text-container class>").has_wildcards());
    }

    // The cases of Drupal's HTMLRestrictionsTest::providerOperands() that the
    // CKEditor 5 constraints rely on.
    #[test]
    fn diff_and_intersect() {
        let r = HtmlRestrictions::from_string;
        assert_eq!(
            s(&r("<a href hreflang>").diff(&r("<a href>"))),
            "<a hreflang>"
        );
        assert!(r("<a href>").diff(&r("<a href hreflang>")).allows_nothing());
        assert!(r("<p>").diff(&r("<p class>")).allows_nothing());
        assert_eq!(s(&r("<p class>").diff(&r("<p>"))), "<p class>");
        assert_eq!(
            s(&r("<ol type=\"1 A I\">").diff(&r("<ol type=\"1\">"))),
            "<ol type=\"A I\">"
        );
        assert!(r("<ol type=\"1\">").diff(&r("<ol type>")).allows_nothing());
        assert_eq!(
            s(&r("<a href hreflang> <p>").intersect(&r("<a href> <br>"))),
            "<a href>"
        );
        assert_eq!(s(&r("<p>").intersect(&r("<p class>"))), "<p>");
        // Wildcard attribute names.
        assert!(
            r("<img data-foo>")
                .diff(&r("<img data-*>"))
                .allows_nothing()
        );
        assert_eq!(
            s(&r("<img data-*>").intersect(&r("<img data-foo>"))),
            "<img data-foo>"
        );
        // Wildcard tags resolve to the concrete tags of the other operand.
        let text_container = r("<$text-container class=\"text-align-left\">");
        assert_eq!(
            s(&r("<p class=\"text-align-left\">").diff(&text_container.merge(&r("<p>")))),
            ""
        );
        assert_eq!(
            text_container
                .merge(&r("<p> <h2>"))
                .to_filter_html_allowed_tags_string(),
            "<h2 class=\"text-align-left\"> <p class=\"text-align-left\">"
        );
    }

    #[test]
    fn global_attributes_are_netted() {
        let mut elements = HtmlRestrictions::from_string("<p lang> <a href lang>").elements;
        elements.push((
            "*".into(),
            TagRestriction::Attrs(vec![
                ("lang".into(), AttrRestriction::Bool(true)),
                ("style".into(), AttrRestriction::Bool(false)),
            ]),
        ));
        let r = HtmlRestrictions::new(elements);
        assert_eq!(s(&r), "<* lang> <a href> <p>");
    }
}
