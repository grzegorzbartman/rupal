//! Normalization of HTML responses.
//!
//! Rules:
//! - Mask values that change on each request: form build IDs, form tokens,
//!   CSRF tokens in URLs, theme tokens, permission hashes.
//! - Remove cache-busting query strings from CSS and JS URLs.
//! - Mask aggregated asset file names.
//! - Sort HTML attributes. Collapse whitespace in text nodes.
//! - Sort JSON keys in `drupal-settings-json`.
//! - Do not change other text content, URLs, or status codes.

use regex::Regex;
use scraper::{Html, Node};
use serde_json::Value;
use std::sync::LazyLock;

const MASK: &str = "[masked]";

/// Input names whose `value` attribute changes on each request.
const VOLATILE_INPUTS: &[&str] = &["form_build_id", "form_token"];

/// Keys in drupalSettings whose values change between requests or installs.
/// `replace_token` is the CSRF token of a machine name element,
/// `previewCsrfToken` the session CSRF token of the CKEditor 5 media plugin.
const VOLATILE_SETTINGS_KEYS: &[&str] = &[
    "theme_token",
    "permissionsHash",
    "replace_token",
    "previewCsrfToken",
];

/// HTML elements that have no end tag.
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

static TOKEN_IN_URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"([?&](?:token|destination_token)=)[A-Za-z0-9_-]+").ok());
static ASSET_QUERY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(\.(?:css|js))\?[A-Za-z0-9=._-]*").ok());
static AGGREGATE_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"/(css|js)/(css|js)_[A-Za-z0-9_-]+\.(css|js)(\?[^\s\x22']*)?").ok()
});
static VIEW_DOM_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"js-view-dom-id-[0-9a-f]{64}").ok());
/// The random view DOM ID in the `views.ajaxViews` keys of drupalSettings.
static AJAX_VIEW_DOM_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^views_dom_id:[0-9a-f]{64}$").ok());
/// Relative times such as "5 minutes 37 seconds" or "33 seconds ago".
/// Without a fixed clock on both sides, mask these values.
static RELATIVE_TIME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\b\d+ (?:second|minute|hour|day|week|month|year|sec|min)s?(?: \d+ (?:second|minute|hour|day|week|month|year|sec|min)s?)*(?: ago)?\b").ok()
});
/// Random numeric suffixes in IDs: `admin-toolbar__scroll-wrapper-1964128177`,
/// `navigation-link--navigationcreate-2093671880` (navigation module, new on each render-cache miss).
static RANDOM_ID_SUFFIX: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"([A-Za-z_-]-)\d{6,10}\b").ok());
/// Cache-busting query strings in text, for example in `<noscript>` link tags.
static ASSET_QUERY_IN_TEXT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(\.(?:css|js))\?[a-z0-9]{6}\b").ok());
static WHITESPACE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\s+").ok());
/// A form build ID (`form-` and 43 base64url characters) and its
/// `data-drupal-selector` (lower case) inside the HTML of an AJAX command
/// (`insert` data of a BigPipe replacement).
static FORM_BUILD_ID_IN_TEXT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\bform-[A-Za-z0-9_-]{43}\b").ok());
/// The `form_token` input inside the HTML of an AJAX command.
static FORM_TOKEN_IN_TEXT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"(name="form_token" value=")[A-Za-z0-9_-]+"#).ok());

/// Masks random numeric ID suffixes (`id`, `for`, `headers`, `aria-*` values).
pub fn normalize_id(value: &str) -> String {
    match RANDOM_ID_SUFFIX.as_ref() {
        Some(re) => re.replace_all(value, "${1}[n]").into_owned(),
        None => value.to_string(),
    }
}

/// Removes cache-busting query strings from asset URLs inside text.
pub fn normalize_text_assets(text: &str) -> String {
    match ASSET_QUERY_IN_TEXT.as_ref() {
        Some(re) => re.replace_all(text, "$1").into_owned(),
        None => text.to_string(),
    }
}

/// Normalizes one URL-like attribute value.
pub fn normalize_url(value: &str) -> String {
    let mut out = value.to_string();
    if let Some(re) = TOKEN_IN_URL.as_ref() {
        out = re.replace_all(&out, format!("${{1}}{MASK}")).into_owned();
    }
    if let Some(re) = AGGREGATE_NAME.as_ref() {
        out = re.replace_all(&out, "/${1}/${2}_[hash].${3}").into_owned();
    }
    if let Some(re) = ASSET_QUERY.as_ref() {
        out = re.replace_all(&out, "$1").into_owned();
    }
    out
}

fn collapse_whitespace(text: &str) -> String {
    match WHITESPACE.as_ref() {
        Some(re) => re.replace_all(text, " ").into_owned(),
        None => text.to_string(),
    }
}

fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(text: &str) -> String {
    escape_text(text).replace('"', "&quot;")
}

/// Masks volatile keys in a JSON value and returns it with sorted keys.
pub fn normalize_settings_json(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let old = std::mem::take(map);
            for (key, mut child) in old {
                if VOLATILE_SETTINGS_KEYS.contains(&key.as_str()) || key == "view_dom_id" {
                    child = Value::String(MASK.to_string());
                } else if key == "libraries" {
                    if let Value::String(s) = &child {
                        child = Value::String(decode_libraries(s));
                    }
                } else {
                    normalize_settings_json(&mut child);
                }
                let key = match AJAX_VIEW_DOM_ID.as_ref() {
                    Some(re) if re.is_match(&key) => format!("views_dom_id:{MASK}"),
                    _ => key,
                };
                // Keys can hold placeholder IDs with CSRF tokens (BigPipe).
                map.insert(normalize_url(&key), child);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(normalize_settings_json),
        Value::String(s) => {
            *s = normalize_url(s);
            if let Some(re) = FORM_BUILD_ID_IN_TEXT.as_ref() {
                *s = re.replace_all(s, format!("form-{MASK}")).into_owned();
            }
            if let Some(re) = FORM_TOKEN_IN_TEXT.as_ref() {
                *s = re.replace_all(s, format!("${{1}}{MASK}")).into_owned();
            }
        }
        _ => {}
    }
}

/// Decodes `ajaxPageState.libraries` (Drupal `UrlHelper::compressQueryParameter`:
/// zlib, then base64url without padding) and returns the sorted library list.
/// Returns the input when it is not compressed. The decoded list starts with
/// `[zlib] ` so that a page that sends the list uncompressed differs.
pub fn decode_libraries(value: &str) -> String {
    use base64::Engine;
    use std::io::Read;
    let Ok(bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(value) else {
        return value.to_string();
    };
    let mut text = String::new();
    if flate2::read::ZlibDecoder::new(bytes.as_slice())
        .read_to_string(&mut text)
        .is_err()
    {
        return value.to_string();
    }
    let mut libs: Vec<&str> = text.split(',').collect();
    libs.sort_unstable();
    format!("[zlib] {}", libs.join(","))
}

/// Normalizes a full HTML document. The output is stable text for diffs.
pub fn normalize_html(input: &str) -> String {
    let doc = Html::parse_document(input);
    let mut out = String::with_capacity(input.len());
    write_children(doc.tree.root(), &mut out, false);
    out
}

fn write_children(node: ego_tree::NodeRef<'_, Node>, out: &mut String, raw_text: bool) {
    for child in node.children() {
        write_node(child, out, raw_text);
    }
}

fn write_node(node: ego_tree::NodeRef<'_, Node>, out: &mut String, raw_text: bool) {
    match node.value() {
        Node::Doctype(d) => {
            out.push_str("<!DOCTYPE ");
            out.push_str(&d.name);
            out.push_str(">\n");
        }
        Node::Text(text) => {
            if raw_text {
                out.push_str(text);
            } else {
                let collapsed = collapse_whitespace(text);
                if !collapsed.trim().is_empty() {
                    let text = match RELATIVE_TIME.as_ref() {
                        Some(re) => re
                            .replace_all(collapsed.trim(), "[relative-time]")
                            .into_owned(),
                        None => collapsed.trim().to_string(),
                    };
                    out.push_str(&escape_text(&normalize_text_assets(&text)));
                    out.push('\n');
                }
            }
        }
        Node::Element(el) => {
            let name = el.name();
            let mut attrs: Vec<(String, String)> = el
                .attrs()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            attrs.sort();
            let input_name = el.attr("name").unwrap_or_default();
            for (key, value) in attrs.iter_mut() {
                if name == "input"
                    && VOLATILE_INPUTS.contains(&input_name)
                    && (key == "value"
                        || (key == "data-drupal-selector" && input_name == "form_build_id"))
                {
                    *value = MASK.to_string();
                } else if key == "class" {
                    if let Some(re) = VIEW_DOM_ID.as_ref() {
                        *value = re
                            .replace_all(value, "js-view-dom-id-[masked]")
                            .into_owned();
                    }
                } else if matches!(
                    key.as_str(),
                    "href"
                        | "src"
                        | "action"
                        | "data-src"
                        | "data-big-pipe-placeholder-id"
                        | "data-big-pipe-nojs-placeholder-id"
                        | "data-big-pipe-replacement-for-placeholder-with-id"
                ) {
                    *value = normalize_url(value);
                } else if matches!(key.as_str(), "id" | "for" | "headers")
                    || key.starts_with("aria-")
                {
                    *value = normalize_id(value);
                }
            }
            out.push('<');
            out.push_str(name);
            for (key, value) in &attrs {
                out.push(' ');
                out.push_str(key);
                out.push_str("=\"");
                out.push_str(&escape_attr(value));
                out.push('"');
            }
            out.push_str(">\n");
            if VOID_ELEMENTS.contains(&name) {
                return;
            }
            // The settings JSON, and the AJAX commands of a BigPipe
            // replacement (`settings` commands carry CSRF tokens in URLs,
            // e.g. the CKEditor 5 image upload URL of a comment form).
            let is_settings = name == "script"
                && (el.attr("data-drupal-selector") == Some("drupal-settings-json")
                    || el.attr("type") == Some("application/vnd.drupal-ajax"));
            if is_settings {
                let raw: String = node
                    .children()
                    .filter_map(|c| c.value().as_text().map(|t| t.to_string()))
                    .collect();
                match serde_json::from_str::<Value>(&raw) {
                    Ok(mut json) => {
                        normalize_settings_json(&mut json);
                        out.push_str(
                            &serde_json::to_string_pretty(&json).unwrap_or_else(|_| raw.clone()),
                        );
                    }
                    Err(_) => out.push_str(&raw),
                }
                out.push('\n');
            } else {
                let raw = matches!(name, "script" | "style" | "pre" | "textarea");
                write_children(node, out, raw);
                if raw {
                    out.push('\n');
                }
            }
            out.push_str("</");
            out.push_str(name);
            out.push_str(">\n");
        }
        // Comments are not part of the compared output. The document and
        // fragment nodes only hold children.
        Node::Comment(_) | Node::ProcessingInstruction(_) => {}
        Node::Document | Node::Fragment => write_children(node, out, raw_text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_form_build_id_and_token() {
        let html = r#"<form><input type="hidden" name="form_build_id" value="form-abc123"><input name="form_token" value="xyz"></form>"#;
        let out = normalize_html(html);
        assert!(out.contains(r#"name="form_build_id" type="hidden" value="[masked]""#));
        assert!(out.contains(r#"name="form_token" value="[masked]""#));
        assert!(!out.contains("abc123"));
    }

    #[test]
    fn sorts_attributes() {
        let a = normalize_html(r#"<div id="x" class="a b"></div>"#);
        let b = normalize_html(r#"<div class="a b" id="x"></div>"#);
        assert_eq!(a, b);
    }

    #[test]
    fn strips_cache_busting_query_and_aggregate_hash() {
        assert_eq!(
            normalize_url("/core/misc/drupal.js?v=12.0.0"),
            "/core/misc/drupal.js"
        );
        assert_eq!(
            normalize_url("/sites/default/files/css/css_AbC-12_x.css?delta=0&language=en"),
            "/sites/default/files/css/css_[hash].css"
        );
        assert_eq!(
            normalize_url("/user/1/cancel?token=AbCd_12-x"),
            "/user/1/cancel?token=[masked]"
        );
    }

    #[test]
    fn masks_settings_json() {
        let html = r#"<script type="application/json" data-drupal-selector="drupal-settings-json">{"b":1,"ajaxPageState":{"theme_token":"T1","theme":"stark"},"user":{"permissionsHash":"h"}}</script>"#;
        let out = normalize_html(html);
        assert!(out.contains(r#""theme_token": "[masked]""#));
        assert!(out.contains(r#""permissionsHash": "[masked]""#));
        assert!(out.contains(r#""theme": "stark""#));
    }

    #[test]
    fn decodes_compressed_libraries() {
        use base64::Engine;
        use std::io::Write;
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"system/base,core/drupal").unwrap();
        let compressed =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(enc.finish().unwrap());
        assert_eq!(
            decode_libraries(&compressed),
            "[zlib] core/drupal,system/base"
        );
        assert_eq!(decode_libraries("core/drupal"), "core/drupal");
    }

    #[test]
    fn masks_view_dom_id_and_relative_time() {
        let out = normalize_html(&format!(
            r#"<div class="view js-view-dom-id-{}"><span>5 minutes 37 seconds</span><span>33 seconds ago</span></div>"#,
            "a".repeat(64)
        ));
        assert!(out.contains("js-view-dom-id-[masked]"));
        assert!(out.contains("[relative-time]\n</span>"));
        assert!(!out.contains("37 seconds"));
    }

    #[test]
    fn masks_ajax_view_dom_ids_in_settings() {
        let id = "b".repeat(64);
        let html = format!(
            r#"<script type="application/json" data-drupal-selector="drupal-settings-json">{{"views":{{"ajaxViews":{{"views_dom_id:{id}":{{"view_dom_id":"{id}","view_name":"media_library"}}}}}}}}</script>"#
        );
        let out = normalize_html(&html);
        assert!(out.contains(r#""views_dom_id:[masked]""#));
        assert!(out.contains(r#""view_dom_id": "[masked]""#));
        assert!(!out.contains(&id));
    }

    #[test]
    fn masks_random_id_suffixes_and_text_asset_queries() {
        let out = normalize_html(
            r#"<nav aria-labelledby="admin-toolbar__scroll-wrapper-1964128177"><h2 id="admin-toolbar__scroll-wrapper-1964128177">x</h2><li id="navigation-link--navigationcreate-2093671880"></li><li id="navigation-link--1498071889"></li><noscript><link rel="stylesheet" href="/a.css?tpefjp" /></noscript><p id="edit-field-1">y</p></nav>"#,
        );
        assert!(out.contains(r#"aria-labelledby="admin-toolbar__scroll-wrapper-[n]""#));
        assert!(out.contains(r#"id="navigation-link--navigationcreate-[n]""#));
        assert!(out.contains(r#"id="navigation-link--[n]""#));
        assert!(out.contains("/a.css\""));
        assert!(!out.contains("tpefjp"));
        assert!(out.contains(r#"id="edit-field-1""#));
    }

    #[test]
    fn masks_tokens_in_big_pipe_replacement_commands() {
        let page = |token: &str| {
            format!(
                r#"<script type="application/vnd.drupal-ajax" data-big-pipe-replacement-for-placeholder-with-id="x">[{{"command":"settings","settings":{{"u":"\/ckeditor5\/upload-image\/basic_html?token={token}"}},"merge":true}}]</script>"#
            )
        };
        let a = normalize_html(&page("AbC_1"));
        assert_eq!(a, normalize_html(&page("XyZ-2")));
        assert!(a.contains("token=[masked]"), "{a}");
        let form = |id: &str| {
            format!(
                r#"<script type="application/vnd.drupal-ajax">[{{"command":"insert","data":"<input data-drupal-selector=\"{}\" name=\"form_build_id\" value=\"{id}\"><input name=\"form_token\" value=\"{id}\">"}}]</script>"#,
                id.to_lowercase().replace('_', "-")
            )
        };
        let b = normalize_html(&form("form-q13Rz4fzQHzfElLMIgYFClpFar65tSImyDtezw2y8lI"));
        assert_eq!(
            b,
            normalize_html(&form("form-OnUg4SpOqmyHVuZiSnKrLSHHWOCdMkfeRE_io9dldGc"))
        );
    }

    #[test]
    fn masks_big_pipe_placeholder_tokens() {
        let out = normalize_html(
            r#"<span data-big-pipe-placeholder-id="callback=a&amp;args%5B0%5D&amp;token=AbC_1"></span>"#,
        );
        assert!(out.contains("token=[masked]"), "{out}");
        assert!(!out.contains("AbC_1"));
    }

    #[test]
    fn collapses_whitespace_but_keeps_text() {
        let a = normalize_html("<p>Hello\n   world</p>");
        assert!(a.contains("Hello world"));
    }
}
