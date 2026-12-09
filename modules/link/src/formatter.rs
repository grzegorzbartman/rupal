//! The `link` and `link_separate` formatters and the link generator
//! (`LinkGenerator::generate()` for `#type => link`).

use rupal_php_compat::{PhpArray, Value};
use rupal_twig::php::html_escape;
use rupal_twig::{TwigEngine, Value as TwigValue};

use crate::attribute_xss::{render_attributes, sanitize_attributes};
use crate::item::LinkItem;
use crate::url::{LinkEnvironment, LinkUrl, Url, UrlError};
use rupal_field::definitions::array_union;

/// `Unicode::truncate($string, $max_length, FALSE, $add_ellipsis)`.
fn truncate(s: &str, max_length: usize, add_ellipsis: bool) -> String {
    rupal_component::unicode::truncate(
        s,
        i64::try_from(max_length).unwrap_or(i64::MAX),
        false,
        add_ellipsis,
        1,
    )
}

/// `hook_theme()` of the link module: theme hook, variables, template.
pub const THEME_HOOKS: &[(&str, &[&str], &str)] = &[(
    "link_formatter_link_separate",
    &["title", "url_title", "url"],
    "link-formatter-link-separate",
)];

/// Settings of the `link` and `link_separate` formatters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFormatterSettings {
    /// `trim_length`: `None` for an empty setting (no trimming).
    pub trim_length: Option<usize>,
    /// `url_only`
    pub url_only: bool,
    /// `url_plain`
    pub url_plain: bool,
    /// `rel` (`nofollow` or empty)
    pub rel: String,
    /// `target` (`_blank` or empty)
    pub target: String,
}

impl Default for LinkFormatterSettings {
    /// `LinkFormatter::defaultSettings()` (trim length 80).
    fn default() -> Self {
        Self {
            trim_length: Some(80),
            url_only: false,
            url_plain: false,
            rel: String::new(),
            target: String::new(),
        }
    }
}

/// `LinkFormatter::settingsSummary()`. `plugin_id` is `link` or `link_separate`.
pub fn settings_summary(plugin_id: &str, s: &LinkFormatterSettings) -> Vec<String> {
    let mut summary = Vec::new();
    match s.trim_length {
        Some(n) if n != 0 && !s.url_only && !s.url_plain => {
            summary.push(format!("Link text trimmed to {n} characters"));
        }
        _ => summary.push("Link text not trimmed".to_owned()),
    }
    if plugin_id == "link" && s.url_only {
        summary.push(if s.url_plain {
            "Show URL only as plain-text".to_owned()
        } else {
            "Show URL only".to_owned()
        });
    }
    if !s.rel.is_empty() && s.rel != "0" {
        summary.push(format!("Add rel=\"{}\"", html_escape(&s.rel)));
    }
    if !s.target.is_empty() && s.target != "0" {
        summary.push("Open link in new window".to_owned());
    }
    summary
}

/// One element that a link formatter returns for a field item.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkElement {
    /// `['#type' => 'link', '#title' => ..., '#url' => ...]`
    Link {
        /// The link text (plain text; escaped on render).
        title: String,
        /// The URL with formatter options.
        url: Url,
    },
    /// `['#plain_text' => ...]`
    PlainText(String),
    /// `['#theme' => 'link_formatter_link_separate', ...]`
    Separate {
        /// `#title`: the link text, or `None`.
        title: Option<String>,
        /// `#url_title`: the (trimmed) URL text.
        url_title: String,
        /// `#url`
        url: Url,
    },
}

/// `LinkFormatter::buildUrl()`.
pub fn build_url(item: &LinkItem, s: &LinkFormatterSettings, env: &dyn LinkEnvironment) -> Url {
    let mut url = item
        .get_url(env)
        .unwrap_or_else(|_| Url::from_route("<none>", PhpArray::new(), PhpArray::new()));
    let mut options = array_union(&item.options, &url.options);
    let mut attributes = match options.get("attributes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    if !s.rel.is_empty() && s.rel != "0" {
        attributes.insert("rel", Value::str(&s.rel));
    }
    if !s.target.is_empty() && s.target != "0" {
        attributes.insert("target", Value::str(&s.target));
    }
    if !attributes.is_empty() {
        options.insert(
            "attributes",
            Value::Array(sanitize_attributes(&attributes, &env.allowed_protocols())),
        );
    }
    url.options = options;
    url
}

/// PHP `empty($item->title)`.
fn title_of(item: &LinkItem) -> Option<&str> {
    item.title.as_deref().filter(|t| !t.is_empty() && *t != "0")
}

/// `LinkFormatter::viewElements()` for one item.
pub fn view_link(
    item: &LinkItem,
    s: &LinkFormatterSettings,
    env: &dyn LinkEnvironment,
) -> Result<LinkElement, UrlError> {
    let url = build_url(item, s, env);
    let mut link_title = url.to_url_string(env)?;
    if !s.url_only
        && let Some(t) = title_of(item)
    {
        link_title = env.replace_tokens(t);
    }
    if let Some(n) = s.trim_length.filter(|n| *n != 0)
        && !s.url_plain
        && !s.url_only
    {
        link_title = truncate(&link_title, n, true);
    }
    if s.url_only && s.url_plain {
        return Ok(LinkElement::PlainText(link_title));
    }
    Ok(LinkElement::Link {
        title: link_title,
        url,
    })
}

/// `LinkSeparateFormatter::viewElements()` for one item.
pub fn view_link_separate(
    item: &LinkItem,
    s: &LinkFormatterSettings,
    env: &dyn LinkEnvironment,
) -> Result<LinkElement, UrlError> {
    let url = build_url(item, s, env);
    let mut url_title = url.to_url_string(env)?;
    // The link text is the URL, or the title (unless url_only), and NULL
    // when the item has no title.
    let mut link_title = title_of(item).map(|t| {
        if s.url_only {
            url_title.clone()
        } else {
            env.replace_tokens(t)
        }
    });
    if let Some(n) = s.trim_length.filter(|n| *n != 0) {
        link_title = link_title.map(|t| truncate(&t, n, true));
        url_title = truncate(&url_title, n, true);
    }
    Ok(LinkElement::Separate {
        title: link_title,
        url_title,
        url,
    })
}

/// `LinkGenerator::generate($text, $url)` with plain text.
pub fn generate_link(text: &str, url: &Url, env: &dyn LinkEnvironment) -> Result<String, UrlError> {
    let mut attrs = PhpArray::new();
    attrs.insert("href", Value::str(""));
    if let Some(Value::Array(a)) = url.options.get("attributes") {
        attrs = array_union(&attrs, a);
    }
    let text = html_escape(text);
    let routed = url.route_name();
    let (tag, attrs) = match routed {
        Some("<nolink>") => ("span", without(&attrs, &["href", "hreflang"])),
        Some("<button>") => {
            let mut a = without(&attrs, &["href", "hreflang"]);
            a.insert("type", Value::str("button"));
            ("button", a)
        }
        _ => {
            let mut a = attrs;
            a.insert("href", Value::str(&url.to_url_string(env)?));
            ("a", a)
        }
    };
    Ok(format!(
        "<{tag}{}>{text}</{tag}>",
        render_attributes(&attrs)
    ))
}

fn without(a: &PhpArray, names: &[&str]) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in a.iter() {
        let skip = matches!(k, rupal_php_compat::ArrayKey::Str(s) if names.iter().any(|n| n.as_bytes() == s.as_slice()));
        if !skip {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// Renders one element to HTML. `link_separate` renders the template named
/// `template` with `engine` (the active theme's template of the
/// `link_formatter_link_separate` hook; the crate ships none).
pub fn render_element(
    element: &LinkElement,
    env: &dyn LinkEnvironment,
    engine: &TwigEngine,
    template: &str,
) -> Result<String, RenderError> {
    match element {
        LinkElement::PlainText(t) => Ok(html_escape(t)),
        LinkElement::Link { title, url } => Ok(generate_link(title, url, env)?),
        LinkElement::Separate {
            title,
            url_title,
            url,
        } => {
            // LinkThemeHooks::preprocessLinkFormatterLinkSeparate()
            let link = generate_link(url_title, url, env)?;
            let ctx = TwigValue::from_pairs([
                (
                    "title",
                    title.clone().map_or(TwigValue::from(()), TwigValue::from),
                ),
                ("url_title", TwigValue::from(url_title.clone())),
                ("link", TwigValue::from_safe_string(link)),
            ]);
            engine
                .render(template, ctx)
                .map_err(|e| RenderError::Template(e.to_string()))
        }
    }
}

/// Rendering errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    /// The URL could not be generated.
    #[error(transparent)]
    Url(#[from] UrlError),
    /// The template failed.
    #[error("template: {0}")]
    Template(String),
}
