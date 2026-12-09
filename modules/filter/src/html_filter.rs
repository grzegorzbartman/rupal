//! `FilterHtml` (`filter_html`): `getHTMLRestrictions()` of the
//! `allowed_html` setting, `Xss::filter()` with the allowed tags, and
//! `filterAttributes()` (allowed attributes and attribute values per tag,
//! the global `lang`/`dir` attributes), then `Html::serialize()` and
//! `trim()`.

use std::collections::BTreeMap;

use rupal_php_compat::{PhpArray, Value};

/// The allowed values of one attribute: any value, or a list of values
/// (`<ol type="1 A">`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllowedValues {
    /// Any value.
    Any,
    /// Only these values (space-separated tokens are checked one by one).
    Only(Vec<String>),
}

/// The restrictions of `allowed_html`: tag => attribute (or `prefix-*`) =>
/// values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmlRestrictions {
    /// Allowed tags in setting order.
    pub tags: Vec<(String, BTreeMap<String, AllowedValues>)>,
}

/// Parses `allowed_html` (`<a href hreflang> <ol start type="1 A">`).
pub fn parse_allowed_html(allowed: &str) -> HtmlRestrictions {
    let mut out = HtmlRestrictions::default();
    let mut rest = allowed;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let inner = &rest[start + 1..start + end];
        rest = &rest[start + end + 1..];
        let inner = inner.trim().trim_end_matches('/').trim();
        let (tag, attrs) = inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
        let tag = tag.to_lowercase();
        if tag.is_empty() {
            continue;
        }
        let mut map = BTreeMap::new();
        let mut a = attrs.trim();
        while !a.is_empty() {
            let name_end = a
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(a.len());
            let name = a[..name_end].to_lowercase();
            a = a[name_end..].trim_start();
            let mut values = AllowedValues::Any;
            if let Some(v) = a.strip_prefix('=') {
                let v = v.trim_start();
                let (value, after) = match v.chars().next() {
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
                values = AllowedValues::Only(value.split_whitespace().map(str::to_owned).collect());
                a = after.trim_start();
            }
            if !name.is_empty() {
                map.insert(name, values);
            }
        }
        match out.tags.iter_mut().find(|(t, _)| *t == tag) {
            Some((_, m)) => m.extend(map),
            None => out.tags.push((tag, map)),
        }
    }
    out
}

/// The global attributes of `getHTMLRestrictions()` (`*`).
fn global_allowed(name: &str) -> Option<AllowedValues> {
    match name {
        "lang" => Some(AllowedValues::Any),
        "dir" => Some(AllowedValues::Only(vec!["ltr".into(), "rtl".into()])),
        _ => None,
    }
}

fn allowed_for(attrs: &BTreeMap<String, AllowedValues>, name: &str) -> Option<AllowedValues> {
    if let Some(v) = attrs.get(name) {
        return Some(v.clone());
    }
    for (pattern, v) in attrs {
        if let Some(prefix) = pattern.strip_suffix('*')
            && name.starts_with(prefix)
        {
            return Some(v.clone());
        }
    }
    global_allowed(name)
}

/// Rewrites the attributes of each start tag of `html` (the output of
/// `Xss::filter()`: `name="value"` attributes).
fn filter_attributes(html: &str, r: &HtmlRestrictions) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        rest = &rest[lt..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag_src = &rest[..=gt];
        rest = &rest[gt + 1..];
        let body = &tag_src[1..tag_src.len() - 1];
        if body.starts_with('/') || body.starts_with('!') {
            out.push_str(tag_src);
            continue;
        }
        let self_closing = body.trim_end().ends_with('/');
        let body = body.trim_end().trim_end_matches('/');
        let (name, attr_src) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        let lname = name.to_lowercase();
        let Some((_, allowed)) = r.tags.iter().find(|(t, _)| *t == lname) else {
            out.push_str(tag_src);
            continue;
        };
        let mut kept: Vec<(String, Option<String>)> = Vec::new();
        let mut a = attr_src.trim();
        while !a.is_empty() {
            let name_end = a
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(a.len());
            let aname = a[..name_end].to_lowercase();
            a = a[name_end..].trim_start();
            let mut value = None;
            if let Some(v) = a.strip_prefix('=') {
                let v = v.trim_start();
                let (val, after) = match v.chars().next() {
                    Some(q @ ('"' | '\'')) => {
                        let b = &v[1..];
                        let close = b.find(q).unwrap_or(b.len());
                        (&b[..close], b.get(close + 1..).unwrap_or(""))
                    }
                    _ => {
                        let e = v.find(char::is_whitespace).unwrap_or(v.len());
                        (&v[..e], &v[e..])
                    }
                };
                value = Some(val.to_owned());
                a = after.trim_start();
            }
            match allowed_for(allowed, &aname) {
                Some(AllowedValues::Any) => kept.push((aname, value)),
                Some(AllowedValues::Only(list)) => {
                    let v = value.unwrap_or_default();
                    let tokens: Vec<&str> = v
                        .split_whitespace()
                        .filter(|t| list.iter().any(|l| l == t))
                        .collect();
                    if !tokens.is_empty() {
                        kept.push((aname, Some(tokens.join(" "))));
                    }
                }
                None => {}
            }
        }
        out.push('<');
        out.push_str(name);
        for (k, v) in kept {
            out.push(' ');
            out.push_str(&k);
            if let Some(v) = v {
                out.push_str("=\"");
                out.push_str(&v);
                out.push('"');
            }
        }
        if self_closing {
            out.push_str(" /");
        }
        out.push('>');
    }
    out.push_str(rest);
    out
}

/// `FilterHtml::process()`, with `filter_html_nofollow` (`rel="nofollow"`
/// on every `<a>`). `None` is kept for settings that are not ported (none
/// left).
pub fn filter_html(text: &str, settings: &PhpArray) -> Option<String> {
    let nofollow = settings
        .get("filter_html_nofollow")
        .is_some_and(rupal_typed_data::php::to_bool);
    let allowed = match settings.get("allowed_html") {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        _ => String::new(),
    };
    let r = parse_allowed_html(&allowed);
    let tags: Vec<&str> = r.tags.iter().map(|(t, _)| t.as_str()).collect();
    let filtered = rupal_component::xss::filter(
        text,
        Some(&tags),
        &rupal_component::url_helper::AllowedProtocols::default(),
    );
    let attributes = filter_attributes(&filtered, &r);
    let document = rupal_component::html::load(&attributes);
    let html = rupal_component::html::serialize_rewriting(&document, &|name, attrs| {
        if !nofollow || name != "a" {
            return;
        }
        match attrs.iter_mut().find(|(n, _)| n == "rel") {
            Some((_, v)) => "nofollow".clone_into(v),
            None => attrs.push(("rel".into(), "nofollow".into())),
        }
    });
    Some(html.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_allowed_html() {
        let r = parse_allowed_html("<a hreflang href> <ol start type=\"1 A\"> <p> <h2 id>");
        assert_eq!(r.tags.len(), 4);
        assert_eq!(
            r.tags[1].1.get("type"),
            Some(&AllowedValues::Only(vec!["1".into(), "A".into()]))
        );
    }

    #[test]
    fn removes_attributes() {
        let r = parse_allowed_html("<p> <a href>");
        assert_eq!(
            filter_attributes(
                "<p class=\"x\" lang=\"en\">a <a href=\"/x\" title=\"t\">b</a></p>",
                &r
            ),
            "<p lang=\"en\">a <a href=\"/x\">b</a></p>"
        );
    }
}
