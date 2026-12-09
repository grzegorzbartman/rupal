//! `CssOptimizer` (`asset.css.optimizer`): the regex-based CSS minifier of
//! Drupal 12.0.0-rc1, with `@import` inlining and `url()` rewriting, and the
//! `@import` hoisting of `CssCollectionOptimizerLazy::optimizeGroup()`.
//!
//! The patterns are PHP's (PCRE without the `u` flag): `\s` is the ASCII
//! class `[\t\n\x0B\x0C\r ]`. Patterns with lookahead use `fancy-regex`
//! (backtracking, as PCRE). Files that are not UTF-8 are read lossily.

use std::path::Path;
use std::sync::LazyLock;

use rupal_php_compat::{PhpArray, Value};

/// PCRE `\s` without the `u` flag.
const S: &str = r"[\t\n\x0B\x0C\r ]";
const DOUBLE_QUOT: &str = r#""[^"\\]*(?:\\.[^"\\]*)*""#;
const SINGLE_QUOT: &str = r"'[^'\\]*(?:\\.[^'\\]*)*'";

fn re(pattern: &str) -> Option<regex::Regex> {
    regex::Regex::new(pattern).ok()
}

fn fancy(pattern: &str) -> Option<fancy_regex::Regex> {
    fancy_regex::Regex::new(pattern).ok()
}

/// `clean()`: `/^@charset\s+['"](\S*?)\b['"];/i`.
static CHARSET_CLEAN: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?i)\A@charset{S}+['"]([^\t\n\x0B\x0C\r ]*?)\b['"];"#
    ))
});
/// `loadFile()`: `/^@charset "([^"]+)";/`.
static CHARSET: LazyLock<Option<regex::Regex>> = LazyLock::new(|| re(r#"\A@charset "([^"]+)";"#));
static COMMENTS: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    re(&format!(
        r"(?s)({DOUBLE_QUOT}|{SINGLE_QUOT})|/\*[^*]*\*+(?:[^/*][^*]*\*+)*/"
    ))
});
static WHITESPACE: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    re(&format!(
        r"(?s)({DOUBLE_QUOT}|{SINGLE_QUOT})|{S}*([@{{}};,]){S}*|{S}+([\)])|([\(:]){S}+"
    ))
});
static IMPORT: LazyLock<Option<fancy_regex::Regex>> = LazyLock::new(|| {
    fancy(&format!(
        r#"@import{S}*(?:url\({S}*)?['"]?(?![a-z]+:)(?!//)([^'"\()]+)['"]?{S}*\)?{S}*;"#
    ))
});
static NESTED_URL: LazyLock<Option<fancy_regex::Regex>> = LazyLock::new(|| {
    fancy(&format!(
        r#"(?i)url\({S}*(['"]?)(?![a-z]+:|/+)([^'")]+)(['"]?){S}*\)"#
    ))
});
static URL: LazyLock<Option<fancy_regex::Regex>> = LazyLock::new(|| {
    fancy(&format!(
        r#"(?i)url\({S}*['"]?(?![a-z]+:|/+|#|%23)([^'")]+)['"]?{S}*\)"#
    ))
});
static DOT_DOT: LazyLock<Option<fancy_regex::Regex>> =
    LazyLock::new(|| fancy(r"(^|/)(?!\.\./)([^/]+)/\.\./"));
/// `optimizeGroup()`: `@import` rules move to the top (flags `iU`).
static HOIST: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    re(&format!(
        r#"(?iU)@import{S}*(?:'(?:\\'|.)*'|"(?:\\"|.)*"|url\({S}*(?:\\[\)'"]|[^'")])*{S}*\)|url\({S}*'(?:'|.)*'{S}*\)|url\({S}*"(?:"|.)*"{S}*\)).*;"#
    ))
});

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_component::php::to_php_string)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// `CssOptimizer::optimize()` of one file asset (`processFile()`).
pub(crate) fn optimize(asset: &PhpArray, docroot: &Path) -> Vec<u8> {
    let data = text(asset.get("data"));
    let mut contents = load_file(&data, "", docroot);
    let media = asset.get("media");
    let is = |m: &str| media.and_then(Value::as_str) == Some(m);
    if !is("print") && !is("all") {
        contents = format!("@media {}{{{contents}}}\n", text(media));
    }
    contents = clean(&contents);
    let base = match data.rfind('/') {
        Some(i) => format!("{}/", &data[..i]),
        None => "/".to_owned(),
    };
    match URL.as_ref() {
        Some(re) => re
            .replace_all(&contents, |c: &fancy_regex::Captures<'_, str>| {
                rewrite_file_uri(&base, c.get(1).map_or("", |m| m.as_str()))
            })
            .into_owned()
            .into_bytes(),
        None => contents.into_bytes(),
    }
}

/// `clean()`.
fn clean(contents: &str) -> String {
    match CHARSET_CLEAN.as_ref() {
        Some(re) => re.replace(contents, "").into_owned(),
        None => contents.to_owned(),
    }
}

/// PHP `dirname()` of a relative path.
fn dirname(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) => "/".to_owned(),
        Some(i) => trimmed[..i].trim_end_matches('/').to_owned(),
        None => ".".to_owned(),
    }
}

fn has_scheme(path: &str) -> bool {
    path.split_once("://").is_some_and(|(s, _)| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// `loadFile()`: `parent_base` is the base path of the importing file
/// (empty for the top-level file).
fn load_file(file: &str, parent_base: &str, docroot: &Path) -> String {
    let file = if !parent_base.is_empty() && !has_scheme(file) {
        format!("{parent_base}/{file}")
    } else {
        file.to_owned()
    };
    let base = dirname(&file);
    let Ok(bytes) = std::fs::read(docroot.join(&file)) else {
        return String::new();
    };
    // `if ($contents = file_get_contents(...))`: '' and '0' are false.
    if bytes.is_empty() || bytes == b"0" {
        return String::new();
    }
    let contents = if let Some(encoding) = rupal_component::unicode::encoding_from_bom(&bytes) {
        // Convert, then drop the BOM character (mb_substr(..., 1)).
        let converted = rupal_component::unicode::convert_to_utf8(&bytes, encoding)
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
        converted.chars().skip(1).collect()
    } else {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match CHARSET.as_ref().and_then(|re| re.captures(&text)) {
            Some(c) if !matches!(c.get(1).map(|m| m.as_str()), Some("utf-8" | "UTF-8")) => {
                let skip = c.get(0).map_or(0, |m| m.end());
                let charset = c.get(1).map_or("", |m| m.as_str());
                rupal_component::unicode::convert_to_utf8(&bytes[skip..], charset)
                    .unwrap_or_default()
            }
            _ => text,
        }
    };
    process_css(&contents, &base, docroot)
}

/// `processCss($contents, TRUE)`.
pub(crate) fn process_css(contents: &str, base: &str, docroot: &Path) -> String {
    let mut contents = clean(contents);
    if let Some(re) = COMMENTS.as_ref() {
        contents = re.replace_all(&contents, "${1}").into_owned();
    }
    if let Some(re) = WHITESPACE.as_ref() {
        contents = re.replace_all(&contents, "${1}${2}${3}${4}").into_owned();
    }
    let mut contents = contents
        .trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B'))
        .to_owned();
    contents.push('\n');
    match IMPORT.as_ref() {
        Some(re) => re
            .replace_all(&contents, |c: &fancy_regex::Captures<'_, str>| {
                load_nested_file(c.get(1).map_or("", |m| m.as_str()), base, docroot)
            })
            .into_owned(),
        None => contents,
    }
}

/// `loadNestedFile()`.
fn load_nested_file(filename: &str, base: &str, docroot: &Path) -> String {
    let file = load_file(filename, base, docroot);
    let directory = dirname(filename);
    let directory = if directory == "." {
        String::new()
    } else {
        format!("{directory}/")
    };
    match NESTED_URL.as_ref() {
        Some(re) => re
            .replace_all(&file, |c: &fancy_regex::Captures<'_, str>| {
                let g = |i: usize| c.get(i).map_or("", |m| m.as_str());
                format!("url({}{directory}{}{})", g(1), g(2), g(3))
            })
            .into_owned(),
        None => file,
    }
}

/// `rewriteFileURI()`.
pub(crate) fn rewrite_file_uri(base: &str, path: &str) -> String {
    let mut path = format!("{base}{path}");
    if let Some(re) = DOT_DOT.as_ref() {
        loop {
            let next = re.replace_all(&path, "${1}").into_owned();
            if next == path {
                break;
            }
            path = next;
        }
    }
    format!("url({})", generate_string(&path))
}

/// `file_url_generator->generateString()` of a path below the docroot.
pub(crate) fn generate_string(uri: &str) -> String {
    if has_scheme(uri) || uri.starts_with("//") || uri.starts_with('/') {
        return uri.to_owned();
    }
    let parsed = rupal_component::url_helper::parse(uri);
    let mut out = format!(
        "/{}",
        rupal_component::url_helper::encode_path(parsed.path.as_deref().unwrap_or_default())
    );
    if !parsed.query.is_empty() {
        out.push('?');
        out.push_str(&rupal_component::url_helper::build_query(&parsed.query));
    }
    if !parsed.fragment.is_empty() {
        out.push('#');
        out.push_str(&parsed.fragment);
    }
    out
}

/// The `@import` hoisting of `CssCollectionOptimizerLazy::optimizeGroup()`.
pub(crate) fn hoist_imports(data: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(data);
    let Some(re) = HOIST.as_ref() else {
        return data.to_vec();
    };
    let imports: Vec<&str> = re.find_iter(&text).map(|m| m.as_str()).collect();
    if imports.is_empty() {
        return data.to_vec();
    }
    let rest = re.replace_all(&text, "");
    let mut out = imports.concat();
    out.push('\n');
    out.push_str(&rest);
    out.into_bytes()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn regexes_compile() {
        assert!(CHARSET_CLEAN.is_some());
        assert!(CHARSET.is_some());
        assert!(COMMENTS.is_some());
        assert!(WHITESPACE.is_some());
        assert!(IMPORT.is_some());
        assert!(NESTED_URL.is_some());
        assert!(URL.is_some());
        assert!(DOT_DOT.is_some());
        assert!(HOIST.is_some());
    }

    #[test]
    fn minifies_like_php() {
        let out = process_css(
            "/* c */\na {\n  color : red ;\n  content: \"a  /* b */\";\n}\n@media (min-width: 1px) and (x) {\n  b:hover { x: y }\n}\n",
            "core",
            Path::new("/nonexistent"),
        );
        assert_eq!(
            out,
            "a{color :red;content:\"a  /* b */\";}@media (min-width:1px) and (x){b:hover{x:y}}\n"
        );
    }

    #[test]
    fn rewrites_urls() {
        assert_eq!(
            rewrite_file_uri("core/themes/x/css/", "../images/a b.svg"),
            "url(/core/themes/x/images/a%20b.svg)"
        );
        assert_eq!(dirname("a.css"), ".");
        assert_eq!(dirname("core/a/b.css"), "core/a");
    }
}
