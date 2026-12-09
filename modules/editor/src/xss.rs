//! `Element::filterXss()` and `EditorXssFilter\Standard::filterXss()`.

use rupal_module_filter::TextFormat;
use rupal_page::PageContext;

use crate::{EditorEntity, EditorError};

/// `FilterInterface::TYPE_HTML_RESTRICTOR` filters of core
/// (`filter_html`, `filter_html_escape`).
const HTML_RESTRICTORS: &[&str] = &["filter_html", "filter_html_escape"];

/// `in_array(TYPE_HTML_RESTRICTOR, $format->getFilterTypes())`: an enabled
/// HTML restrictor filter.
#[must_use]
pub fn has_html_restrictor(format: &TextFormat) -> bool {
    format
        .filters
        .iter()
        .any(|f| f.status && HTML_RESTRICTORS.contains(&f.id.as_str()))
}

/// `Standard::getAllowedTags($format->getHtmlRestrictions())`: the tags of
/// `filter_html`'s `allowed_html` (an enabled `filter_html_escape` allows
/// none; no restrictor: none).
#[must_use]
pub fn allowed_tags(format: &TextFormat) -> Vec<String> {
    let mut tags: Option<Vec<String>> = None;
    for f in format.filters.iter().filter(|f| f.status) {
        let these: Vec<String> = match f.id.as_str() {
            "filter_html" => {
                let allowed = f
                    .settings
                    .get("allowed_html")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_default();
                rupal_module_filter::html_filter::parse_allowed_html(&allowed)
                    .tags
                    .into_iter()
                    .map(|(t, _)| t)
                    .collect()
            }
            "filter_html_escape" => Vec::new(),
            _ => continue,
        };
        // FilterFormat::getHtmlRestrictions(): the intersection of the
        // restrictors' allowed tags.
        tags = Some(match tags {
            None => these,
            Some(prev) => prev.into_iter().filter(|t| these.contains(t)).collect(),
        });
    }
    tags.unwrap_or_default()
}

/// `Element::filterXss($html, $format, $original_format)`: `Ok(None)` when
/// no filtering applies (no editor, an XSS-safe editor, or no HTML
/// restrictor on either format).
///
/// # Errors
///
/// [`EditorError`] for an unknown editor plugin, and for text with
/// `data-` attributes (`filterXssDataAttributes()` rewrites them through
/// the DOM, not ported).
pub fn filter_xss(
    ctx: &PageContext,
    html: &str,
    format: Option<&TextFormat>,
    original_format: Option<&TextFormat>,
) -> Result<Option<String>, EditorError> {
    let Some(format) = format else {
        return Ok(None);
    };
    let Some(editor) = EditorEntity::load(ctx, &format.id) else {
        return Ok(None);
    };
    let (definition, _) = crate::editor_plugin(ctx, &editor.editor)?;
    if definition.is_xss_safe {
        return Ok(None);
    }
    if !has_html_restrictor(format) {
        match original_format {
            None => return Ok(None),
            Some(original) if !has_html_restrictor(original) => return Ok(None),
            Some(_) => {}
        }
    }
    // hook_editor_xss_filter_alter(): no implementation in the ported
    // modules (Standard).
    Ok(Some(standard(ctx, html, format, original_format)?))
}

/// `Standard::filterXss($html, $format, $original_format)`.
///
/// # Errors
///
/// [`EditorError`] for text with `data-` attributes.
pub fn standard(
    ctx: &PageContext,
    html: &str,
    format: &TextFormat,
    original_format: Option<&TextFormat>,
) -> Result<String, EditorError> {
    const DANGEROUS: &[&str] = &["script", "style", "link", "embed", "object"];
    let mut allowed = allowed_tags(format);
    if let Some(original) = original_format {
        let other = allowed_tags(original);
        allowed.retain(|t| other.contains(t));
    }
    let removed: Vec<&str> = DANGEROUS
        .iter()
        .copied()
        .filter(|t| !allowed.iter().any(|a| a == t))
        .collect();
    let protocols = filter_protocols(ctx);
    let output = rupal_component::xss::filter_removing(html, &removed, &protocols);
    Ok(filter_xss_data_attributes(&output, &protocols))
}

/// `Standard::filterXssDataAttributes()`: the value of every `data-*`
/// attribute through `Xss::filterAdmin()` and `Html::escape()` (the DOM
/// serializer escapes it again, like PHP's `DOMAttr::$value`).
#[must_use]
pub fn filter_xss_data_attributes(
    html: &str,
    protocols: &rupal_component::url_helper::AllowedProtocols,
) -> String {
    if !html.to_ascii_lowercase().contains("data-") {
        return html.to_owned();
    }
    let document = rupal_component::html::load(html);
    rupal_component::html::serialize_rewriting(&document, &|_, attrs| {
        for (name, value) in attrs.iter_mut() {
            if name.starts_with("data-") {
                *value = rupal_component::html::escape(&rupal_component::xss::filter_admin(
                    value, protocols,
                ));
            }
        }
    })
}

/// `UrlHelper::setAllowedProtocols()` from `system.filter:protocols`.
fn filter_protocols(ctx: &PageContext) -> rupal_component::url_helper::AllowedProtocols {
    let list: Vec<String> = match ctx.config.value("system.filter", &["protocols"]) {
        Some(rupal_php_compat::Value::Array(p)) => p
            .iter()
            .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
            .collect(),
        _ => Vec::new(),
    };
    if list.is_empty() {
        return rupal_render::default_filter_protocols();
    }
    rupal_component::url_helper::AllowedProtocols::new(list)
}
