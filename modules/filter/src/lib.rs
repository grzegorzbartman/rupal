//! Rupal port of the Drupal core module `filter`, view part (milestone M2, `docs/guides/modules/node.md`).
//!
//! - [`TextFormat`]: `filter.format.*` config, the filter order of
//!   `FilterPluginCollection::sortHelper()`.
//! - [`process_text`]: `ProcessedText::preRenderText()` (the `processed_text`
//!   element): prepare and process of the enabled filters.
//! - The filters of the core formats `basic_html`, `restricted_html`,
//!   `full_html`, `plain_text` ([`apply_filter`]): `filter_html`,
//!   `filter_htmlcorrector`, `filter_html_escape`, `filter_align`,
//!   `filter_caption`, `filter_html_image_secure`,
//!   `filter_image_lazy_load`, `editor_file_reference`, `filter_autop`,
//!   `filter_url`. The image filters need the site facts of [`FilterEnv`]
//!   ; without them, and for a caption
//!   that PHP cannot apply, a filter fails as not implemented. Align and
//!   caption: [`dom_filters`] (revision 2).

rupal_hook::module!("filter");

pub mod admin;
pub mod dom_filters;
pub mod format_form;
pub mod help;
pub mod hook_theme;
pub mod html_filter;
pub mod image_filters;
pub mod text_filters;
pub mod updates;

pub use image_filters::{EditorFile, FilterEnv};

use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_page::{PageConfig, PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::{Element, RenderError};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "filter";

/// `ProcessedText::preRenderText()`.
pub const PRE_RENDER_TEXT: &str = "Drupal\\filter\\Element\\ProcessedText::preRenderText";

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// One filter of a format.
#[derive(Debug, Clone)]
pub struct FilterConfig {
    /// The plugin ID.
    pub id: String,
    /// The provider module.
    pub provider: String,
    /// `status`.
    pub status: bool,
    /// `weight`.
    pub weight: i64,
    /// `settings`.
    pub settings: PhpArray,
}

/// A text format (`filter.format.<id>`).
#[derive(Debug, Clone)]
pub struct TextFormat {
    /// `format`.
    pub id: String,
    /// `status`.
    pub status: bool,
    /// The filters in processing order.
    pub filters: Vec<FilterConfig>,
}

impl TextFormat {
    /// The format from its config object.
    pub fn from_config(data: &PhpArray) -> Self {
        let mut filters: Vec<FilterConfig> = match data.get("filters") {
            Some(Value::Array(f)) => f
                .iter()
                .filter_map(|(k, v)| match v {
                    Value::Array(f) => Some(FilterConfig {
                        id: String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        provider: text(f.get("provider")),
                        status: f.get("status").is_some_and(rupal_typed_data::php::to_bool),
                        weight: f
                            .get("weight")
                            .and_then(rupal_typed_data::php::to_string)
                            .and_then(|w| w.parse().ok())
                            .unwrap_or(0),
                        settings: match f.get("settings") {
                            Some(Value::Array(s)) => s.clone(),
                            _ => PhpArray::new(),
                        },
                    }),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        // FilterPluginCollection::sortHelper(): enabled first, weight,
        // provider (natural, case-insensitive), then the plugin ID.
        filters.sort_by(|a, b| {
            b.status
                .cmp(&a.status)
                .then(a.weight.cmp(&b.weight))
                .then_with(|| a.provider.to_lowercase().cmp(&b.provider.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
        Self {
            id: text(data.get("format")),
            status: data
                .get("status")
                .is_some_and(rupal_typed_data::php::to_bool),
            filters,
        }
    }
}

/// A filter that Rupal cannot run on this text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("filter {0}")]
pub struct FilterNotPorted(pub String);

/// `FilterInterface::getType()` of the HTML restrictor filters (never
/// skipped by `#filter_types_to_skip`).
fn is_html_restrictor(id: &str) -> bool {
    matches!(id, "filter_html" | "filter_html_escape")
}

/// `FilterInterface::process()` of one filter.
///
/// # Errors
///
/// [`FilterNotPorted`] for filters (or inputs) that are not ported.
pub fn apply_filter(filter: &FilterConfig, text: &str) -> Result<String, FilterNotPorted> {
    apply_filter_in(filter, text, &FilterEnv::default()).map(|(t, _)| t)
}

/// `FilterInterface::process()` of one filter with the site facts of the
/// image filters: the text and the cache tags of the result.
///
/// # Errors
///
/// [`FilterNotPorted`] for filters (or inputs) that are not ported, and
/// for the image filters without the facts they need.
pub fn apply_filter_in(
    filter: &FilterConfig,
    text: &str,
    env: &FilterEnv,
) -> Result<(String, Vec<String>), FilterNotPorted> {
    let not_ported = || FilterNotPorted(filter.id.clone());
    let contains_ci = |needle: &str| text.to_lowercase().contains(needle);
    match filter.id.as_str() {
        "filter_html_image_secure" if contains_ci("<img") => {
            let is_image = |b: &[u8]| rupal_file::image_info::image_info(b).is_some();
            return image_filters::html_image_secure(text, env, &is_image)
                .map(|t| (t, Vec::new()))
                .ok_or_else(not_ported);
        }
        "filter_image_lazy_load" => return Ok((image_filters::image_lazy_load(text), Vec::new())),
        "editor_file_reference" => {
            return image_filters::editor_file_reference(text, env).ok_or_else(not_ported);
        }
        _ => {}
    }
    Ok((
        match filter.id.as_str() {
            "filter_html" => {
                html_filter::filter_html(text, &filter.settings).ok_or_else(not_ported)?
            }
            "filter_htmlcorrector" => rupal_component::html::normalize(text),
            "filter_html_escape" => rupal_component::html::escape(text),
            "filter_autop" => text_filters::autop(text),
            "filter_url" => {
                let length = filter
                    .settings
                    .get("filter_url_length")
                    .and_then(rupal_typed_data::php::to_string)
                    .filter(|l| !l.is_empty())
                    .map(|l| l.parse::<i64>().map_err(|_| not_ported()))
                    .transpose()?;
                text_filters::url(text, length)
            }
            "filter_align" => dom_filters::align(text),
            "filter_caption" => dom_filters::caption(text).ok_or_else(not_ported)?,
            // _filter_html_image_secure_process() loads and serializes the DOM.
            "filter_html_image_secure" if !contains_ci("<img") => {
                rupal_component::html::normalize(text)
            }
            // MediaEmbed::process(): no `<drupal-media>` element, no change.
            "media_embed" if !contains_ci("<drupal-media") => text.to_owned(),
            "filter_null" => String::new(),
            _ => return Err(not_ported()),
        },
        Vec::new(),
    ))
}

/// `ProcessedText::preRenderText()`: the filtered text of `text` in format
/// `format` (`None`: the format does not exist or is disabled; PHP prints
/// nothing).
///
/// # Errors
///
/// [`FilterNotPorted`].
pub fn process_text(
    config: &PageConfig,
    format: Option<&str>,
    text: &str,
    skip: &[String],
) -> Result<Option<(String, String)>, FilterNotPorted> {
    Ok(
        process_text_in(config, format, text, skip, &FilterEnv::default())?
            .map(|(t, mut tags)| (t, tags.remove(0))),
    )
}

/// [`process_text`] with the site facts of the image filters: the text and
/// the cache tags (the format's first, then the filters').
///
/// # Errors
///
/// [`FilterNotPorted`].
pub fn process_text_in(
    config: &PageConfig,
    format: Option<&str>,
    text: &str,
    skip: &[String],
    env: &FilterEnv,
) -> Result<Option<(String, Vec<String>)>, FilterNotPorted> {
    let format_id = match format {
        Some(f) if !f.is_empty() => f.to_owned(),
        _ => config
            .string("filter.settings", &["fallback_format"])
            .unwrap_or_else(|| "plain_text".into()),
    };
    let Some(data) = config.get(&format!("filter.format.{format_id}")) else {
        return Ok(None);
    };
    let format = TextFormat::from_config(data);
    if !format.status {
        return Ok(None);
    }
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut tags = vec![format!("config:filter.format.{format_id}")];
    // prepare(): no ported filter changes the text in prepare().
    for f in &format.filters {
        // `#filter_types_to_skip` (filter types) is not ported: see process_text().
        let skipped = !is_html_restrictor(&f.id) && !skip.is_empty();
        if !f.status || skipped {
            continue;
        }
        let (filtered, filter_tags) = apply_filter_in(f, &text, env)?;
        text = filtered;
        for t in filter_tags {
            if !tags.contains(&t) {
                tags.push(t);
            }
        }
    }
    Ok(Some((text, tags)))
}

/// The site facts of the image filters for a `processed_text` element: the
/// base path, the site root, the request's host and the files of the
/// element's `#rupal_editor_files` (preloaded by the formatter's caller).
fn filter_env(el: &Element, ctx: &PageContext) -> FilterEnv {
    let host = if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    };
    // The public files' URL prefix and directory (`public://`).
    let public_files = rupal_kernel::RequestContext::with(|c| c.settings.clone()).and_then(|s| {
        let wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            &s,
            ctx.site_root.clone(),
        );
        let url_ctx = rupal_file::stream_wrapper::UrlContext::new("http://localhost");
        let url = rupal_file::url::FileUrlGenerator::new(&wrappers, &url_ctx)
            .generate_string("public://x")
            .ok()?;
        let prefix = url.strip_suffix('x')?.to_owned();
        Some((prefix, wrappers.realpath("public://")?))
    });
    FilterEnv {
        base_path: "/".into(),
        site_root: Some(ctx.site_root.clone()),
        public_files,
        error_icon: rupal_template::asset_url("rupal_base", image_filters::ERROR_ICON),
        scheme_and_host: (!host.is_empty()).then(|| format!("http://{host}")),
        files: el
            .get_prop("#rupal_editor_files")
            .and_then(|v| FilterEnv::files_from_value(&v)),
    }
}

fn pre_render_text(mut el: Element, ctx: &PageContext) -> Result<Element, RenderError> {
    let format = el
        .get_prop("#format")
        .and_then(|v| rupal_typed_data::php::to_string(&v));
    let source = el
        .get_prop("#text")
        .and_then(|v| rupal_typed_data::php::to_string(&v))
        .unwrap_or_default();
    let skip: Vec<String> = match el.get_prop("#filter_types_to_skip") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| text(Some(v))).collect(),
        _ => Vec::new(),
    };
    let env = filter_env(&el, ctx);
    match process_text_in(&ctx.config, format.as_deref(), &source, &skip, &env) {
        Ok(Some((markup, new_tags))) => {
            el.markup = Some(rupal_render::RenderString::markup(markup));
            let tags = el.cache_mut().tags.get_or_insert_with(Vec::new);
            for tag in new_tags {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
        }
        Ok(None) => el.markup = Some(rupal_render::RenderString::markup("")),
        Err(e) => {
            return Err(RenderError::Callback {
                name: PRE_RENDER_TEXT.into(),
                message: format!("{}{e}", rupal_page::error::NOT_IMPLEMENTED_MARK),
            });
        }
    }
    Ok(el)
}

/// `TextSummary::generate($text, $format, $size)`: the summary of filtered
/// text. A `<!--break-->` delimiter wins; else the text is cut at `size`
/// characters and then back to the last paragraph end, line break or
/// sentence end (in that order of preference); `filter_html` or
/// `filter_htmlcorrector` normalize the result. A format that does not
/// exist gives an empty summary.
#[must_use]
pub fn text_summary(config: &PageConfig, text: &str, format: Option<&str>, size: i64) -> String {
    let delimiter = text.find("<!--break-->");
    if size == 0 && delimiter.is_none() {
        return text.to_owned();
    }
    if let Some(d) = delimiter {
        return text[..d].to_owned();
    }
    let format = match format {
        Some(f) => match config.get(&format!("filter.format.{f}")) {
            Some(data) => Some(TextFormat::from_config(data)),
            None => return String::new(),
        },
        None => None,
    };
    if i64::try_from(text.chars().count()).unwrap_or(i64::MAX) <= size {
        return text.to_owned();
    }
    let enabled = |id: &str| {
        format
            .as_ref()
            .is_some_and(|f| f.filters.iter().any(|x| x.id == id && x.status))
    };
    let summary = rupal_component::unicode::truncate(text, size, false, false, 1);
    let bytes = summary.as_bytes();
    let max_right_pos = bytes.len();
    let mut min_right_pos = max_right_pos;
    let mut line_breaks: Vec<(&str, usize)> = vec![("<br />", 6), ("<br>", 4)];
    if enabled("filter_autop") {
        line_breaks.push(("\n", 1));
    }
    let groups: [Vec<(&str, usize)>; 3] = [
        vec![("</p>", 0)],
        line_breaks,
        vec![
            (".&nbsp;", 6),
            (". ", 1),
            ("! ", 1),
            ("? ", 1),
            ("\u{3002}", 0),
            ("\u{61f} ", 1),
        ],
    ];
    let mut out = summary.clone();
    for points in &groups {
        for (point, offset) in points {
            // strpos(strrev($summary), strrev($point)): the distance from
            // the end of the summary to the end of the point's last match.
            if let Some(start) = summary.rfind(point) {
                let right_pos = max_right_pos - (start + point.len());
                min_right_pos = min_right_pos.min(right_pos + offset);
            }
        }
        if min_right_pos != max_right_pos {
            if min_right_pos != 0 {
                let end = max_right_pos.saturating_sub(min_right_pos);
                out = String::from_utf8_lossy(&bytes[..end]).into_owned();
            }
            break;
        }
    }
    if enabled("filter_html") || enabled("filter_htmlcorrector") {
        out = rupal_component::html::normalize(&out);
    }
    out
}

/// `TextTrimmedFormatter::preRenderSummary()`: the processed text's markup
/// cut to `#text_summary_trim_length` characters ([`text_summary`]).
fn pre_render_summary(mut el: Element, ctx: &PageContext) -> Element {
    let format = el
        .get_prop("#format")
        .and_then(|v| rupal_typed_data::php::to_string(&v));
    let size = el
        .get_prop("#text_summary_trim_length")
        .map_or(600, |v| rupal_typed_data::php::to_int(&v));
    let markup = el
        .markup
        .as_ref()
        .map(|m| m.as_str().to_owned())
        .unwrap_or_default();
    let summary = text_summary(&ctx.config, &markup, format.as_deref(), size);
    el.markup = Some(rupal_render::RenderString::markup(summary));
    el
}

/// Registers the `processed_text` element type and its pre-render.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx = std::sync::Arc::clone(args.ctx);
    let mut info = PhpArray::new();
    info.insert("#text", Value::str(""));
    info.insert("#format", Value::Null);
    info.insert("#filter_types_to_skip", Value::Array(PhpArray::new()));
    info.insert("#langcode", Value::str(""));
    let mut pre = PhpArray::new();
    pre.push(Value::str(PRE_RENDER_TEXT));
    info.insert("#pre_render", Value::Array(pre));
    args.element_info.register("processed_text", info);
    // FilterThemeHooks::preprocessFilterGuidelines(): `format` is
    // `['id' => .., 'label' => ..]` (rupal-form's text_format element); the
    // tips list is not ported (each format's `filter_tips` renders without
    // items).
    args.preprocess.register(
        "Drupal\\filter\\Hook\\FilterThemeHooks:preprocessFilterGuidelines",
        |v, _| {
            let format = match v.get("format") {
                Some(Value::Array(f)) => f.clone(),
                _ => PhpArray::new(),
            };
            let id = format.get("id").cloned().unwrap_or(Value::Null);
            let label = format.get("label").cloned().unwrap_or(Value::Null);
            let mut one = PhpArray::new();
            let label_text = rupal_typed_data::php::to_string(&label).unwrap_or_default();
            one.insert(label_text.as_str(), Value::Array(PhpArray::new()));
            let mut tips = PhpArray::new();
            tips.insert("#theme", Value::str("filter_tips"));
            tips.insert("#tips", Value::Array(one));
            v.insert("tips", Value::Array(tips));
            let mut attrs = match v.get("attributes") {
                Some(Value::Array(a)) => a.clone(),
                Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
                None => PhpArray::new(),
            };
            attrs.insert("data-drupal-format-id", id);
            v.insert("attributes", rupal_theme::values::attribute_value(attrs));
        },
    );
    args.preprocess.register(
        "Drupal\\filter\\Hook\\FilterThemeHooks:preprocessTextFormatWrapper",
        |v, _| {
            let mut attrs = match v.get("attributes") {
                Some(Value::Array(a)) => a.clone(),
                Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
                None => PhpArray::new(),
            };
            let described = attrs.remove("aria-describedby");
            v.insert("aria_description", Value::Bool(described.is_some()));
            if let Some(d) = described {
                attrs.insert("id", d);
            }
            v.insert("attributes", rupal_theme::values::attribute_value(attrs));
        },
    );
    let summary_ctx = std::sync::Arc::clone(&ctx);
    args.callbacks
        .pre_render(PRE_RENDER_TEXT, move |el, _| pre_render_text(el, &ctx));
    args.callbacks
        .pre_render(rupal_field::formatter::PRE_RENDER_SUMMARY, move |el, _| {
            Ok(pre_render_summary(el, &summary_ctx))
        });
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("filter", include_str!("../default_config/filter.yml"));

#[cfg(test)]
mod tests {
    use super::*;

    fn config(formats: &[(&str, &[&str])]) -> PageConfig {
        let mut config = PageConfig::default();
        for (id, filters) in formats {
            let mut list = PhpArray::new();
            for f in *filters {
                let mut filter = PhpArray::new();
                filter.insert("status", Value::Bool(true));
                filter.insert("provider", Value::str("filter"));
                list.insert(*f, Value::Array(filter));
            }
            let mut data = PhpArray::new();
            data.insert("format", Value::str(id));
            data.insert("status", Value::Bool(true));
            data.insert("filters", Value::Array(list));
            config.objects.insert(format!("filter.format.{id}"), data);
        }
        config
    }

    /// The expected summaries come from PHP 8.3 running
    /// `TextSummary::generate()`'s algorithm (without `Html::normalize()`).
    #[test]
    fn text_summary_cuts_at_paragraphs_line_breaks_and_sentences() {
        let c = config(&[("plain", &[]), ("autop", &["filter_autop"])]);
        let s = |text: &str, format: &str, size: i64| text_summary(&c, text, Some(format), size);
        assert_eq!(
            s(
                "<p>One two three.</p>\n<p>Four five six seven eight nine.</p>",
                "plain",
                40
            ),
            "<p>One two three.</p>"
        );
        assert_eq!(
            s(
                "First sentence here. Second sentence is longer than the limit allows",
                "plain",
                40
            ),
            "First sentence here."
        );
        let lines = "Line one\nline two is long enough to be cut somewhere";
        assert_eq!(s(lines, "autop", 30), "Line one");
        assert_eq!(s(lines, "plain", 30), "Line one\nline two is long enou");
        assert_eq!(s("Kurz.<!--break-->Rest", "plain", 2), "Kurz.");
        assert_eq!(
            s("Nobreakpointsatallinthistextwhichislong", "plain", 10),
            "Nobreakpoi"
        );
        assert_eq!(
            s("Grüße aus Köln. Schöne Grüße noch einmal", "plain", 22),
            "Grüße aus Köln."
        );
        // A short text, size 0: the whole text; an unknown format: nothing.
        assert_eq!(s("Short.", "plain", 600), "Short.");
        assert_eq!(
            s("Long enough. To cut.", "plain", 0),
            "Long enough. To cut."
        );
        assert_eq!(s("Long enough. To cut.", "missing", 5), "");
        assert_eq!(
            text_summary(&c, "Long enough. To cut.", None, 14),
            "Long enough."
        );
    }

    #[test]
    fn text_summary_normalizes_with_the_html_filter() {
        let c = config(&[("basic", &["filter_html"])]);
        let summary = text_summary(
            &c,
            "<p>An open paragraph that goes on and on",
            Some("basic"),
            20,
        );
        assert_eq!(summary, "<p>An open paragraph</p>");
    }

    #[test]
    fn media_embed_without_drupal_media_keeps_the_text() {
        let f = FilterConfig {
            id: "media_embed".into(),
            provider: "media".into(),
            status: true,
            weight: 100,
            settings: PhpArray::new(),
        };
        let text = "<p class=\"text-align-center\">Explore recipes</p>";
        assert_eq!(apply_filter(&f, text).as_deref(), Ok(text));
        assert!(apply_filter(&f, "<drupal-media data-entity-uuid=\"x\"></drupal-media>").is_err());
    }
}
