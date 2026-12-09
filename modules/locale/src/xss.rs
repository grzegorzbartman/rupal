//! `LocaleXss::stringIsSafe()`.

use rupal_component::{html, url_helper::AllowedProtocols, xss};

/// The tags a translation may hold.
const ALLOWED: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "b",
    "bdo",
    "big",
    "blockquote",
    "br",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "dfn",
    "dl",
    "dt",
    "em",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "ins",
    "kbd",
    "li",
    "ol",
    "p",
    "pre",
    "q",
    "samp",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "ul",
    "var",
    "wbr",
];

/// `LocaleXss::stringIsSafe($string)`: tokens (`[node:title]`) and
/// `<front>` are removed, then the string must survive `Xss::filter()` with
/// the translation tags (compared after entity decoding).
#[must_use]
pub fn string_is_safe(string: &str) -> bool {
    let tokens = regex::Regex::new(r"(?i)\[[a-z0-9_-]+(:[a-z0-9_-]+)+\]");
    let s = match &tokens {
        Ok(re) => re.replace_all(string, "").into_owned(),
        Err(_) => string.to_owned(),
    };
    let s = s.replace("<front>", "");
    html::decode_entities(&s)
        == html::decode_entities(&xss::filter(
            &s,
            Some(ALLOWED),
            &AllowedProtocols::default(),
        ))
}

#[cfg(test)]
mod tests {
    use super::string_is_safe;

    #[test]
    fn like_locale_string_is_safe_test() {
        assert!(string_is_safe("Hello <em>world</em>"));
        assert!(string_is_safe("<a href=\"[site:url]\">Site</a>"));
        assert!(string_is_safe("Go <front>"));
        assert!(!string_is_safe("Unsicher <script>alert(1)</script>"));
        assert!(!string_is_safe("<img src=x onerror=alert(1)>"));
        assert!(!string_is_safe("<a href=\"javascript:alert(1)\">x</a>"));
    }
}
