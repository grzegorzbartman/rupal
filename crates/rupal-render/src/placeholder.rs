//! Placeholders: `PlaceholderGenerator` (auto-placeholdering conditions,
//! placeholder markup and token) and placeholder strategies
//! (`PlaceholderStrategyInterface`: single flush, BigPipe).

use crate::markup::{RenderString, list_value};
use crate::metadata::cacheability_of;
use crate::{Element, RenderError};
use rupal_cache::{CacheContextsManager, MaxAge};
use rupal_component::{crypt, html, url_helper};
use rupal_php_compat::{PhpArray, Value, serialize};

/// `renderer.config` `auto_placeholder_conditions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoPlaceholderConditions {
    /// `max-age`: placeholder when the max-age is not permanent and <= this.
    pub max_age: u32,
    /// `contexts`: placeholder when one of these contexts is present.
    pub contexts: Vec<String>,
    /// `tags`: placeholder when one of these tags is present.
    pub tags: Vec<String>,
}

impl Default for AutoPlaceholderConditions {
    /// The `core.services.yml` defaults: max-age 0, contexts `session`, `user`.
    fn default() -> Self {
        Self {
            max_age: 0,
            contexts: vec!["session".into(), "user".into()],
            tags: Vec::new(),
        }
    }
}

/// `PlaceholderGenerator::canCreatePlaceholder()`.
pub fn can_create_placeholder(el: &Element) -> bool {
    el.lazy_builder.is_some() && el.create_placeholder != Some(false)
}

/// `PlaceholderGenerator::shouldAutomaticallyPlaceholder()`.
pub fn should_automatically_placeholder(
    el: &Element,
    conditions: &AutoPlaceholderConditions,
    contexts: &CacheContextsManager,
) -> Result<bool, RenderError> {
    let mut cacheability = cacheability_of(el);
    if let MaxAge::Seconds(s) = cacheability.max_age
        && s <= conditions.max_age
    {
        return Ok(true);
    }
    let keys = contexts.convert_tokens_to_keys(&cacheability.contexts)?;
    cacheability.add_dependency(&keys.cacheability);
    let optimized = contexts.optimize_tokens(&cacheability.contexts)?;
    cacheability.contexts = optimized;
    Ok(cacheability
        .contexts
        .iter()
        .any(|c| conditions.contexts.contains(c))
        || cacheability
            .tags
            .iter()
            .any(|t| conditions.tags.contains(t)))
}

/// `PlaceholderGenerator::createPlaceholderTag()`.
pub fn create_placeholder_tag(tag: &str, attributes: &[(&str, String)]) -> String {
    let mut markup = format!("<{tag}");
    for (key, value) in attributes {
        if !value.is_empty() {
            markup.push_str(&format!(" {key}=\"{}\"", html::escape(value)));
        }
    }
    markup.push_str(&format!("></{tag}>"));
    markup
}

/// The placeholder render array of an element: `#lazy_builder`, `#cache`
/// (contexts and tags sorted) and `#placeholder_strategy_denylist`, in the
/// element's order, plus `#preview` from `#lazy_builder_preview`.
pub fn placeholder_render_array(el: &Element) -> PhpArray {
    let mut a = PhpArray::new();
    for name in el.property_names() {
        if !matches!(
            name.as_str(),
            "#lazy_builder" | "#cache" | "#placeholder_strategy_denylist"
        ) {
            continue;
        }
        let value = if name == "#cache" {
            el.cache.as_ref().map(|c| {
                let mut c = c.clone();
                c.sort_contexts_and_tags();
                Value::Array(c.to_php())
            })
        } else {
            el.get_prop(&name)
        };
        if let Some(v) = value {
            a.insert(name.as_str(), v);
        }
    }
    if let Some(preview) = el.props.get("#lazy_builder_preview")
        && !matches!(preview, Value::Null)
    {
        a.insert("#preview", preview.clone());
    }
    a
}

fn lazy_builder_parts(a: &PhpArray) -> (String, PhpArray) {
    let lb = a.get("#lazy_builder").and_then(Value::as_array);
    let callback = lb
        .and_then(|l| l.get(0))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let args = lb
        .and_then(|l| l.get(1))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    (callback, args)
}

/// `Crypt::hashBase64(serialize($placeholder_render_array))`.
pub fn placeholder_token(render_array: &PhpArray) -> String {
    crypt::hash_base64(&serialize(&Value::Array(render_array.clone())))
}

/// `PlaceholderGenerator::createPlaceholder()`: an element with the
/// placeholder markup and the placeholder in `#attached['placeholders']`.
pub fn create_placeholder(el: &Element) -> Element {
    let render_array = placeholder_render_array(el);
    let (callback, args) = lazy_builder_parts(&render_array);
    let markup = create_placeholder_tag(
        "drupal-render-placeholder",
        &[
            ("callback", callback),
            ("arguments", url_helper::build_query(&args)),
            ("token", placeholder_token(&render_array)),
        ],
    );
    let mut placeholders = PhpArray::new();
    placeholders.insert(markup.as_str(), Value::Array(render_array));
    let mut attached = PhpArray::new();
    attached.insert("placeholders", Value::Array(placeholders));
    Element {
        markup: Some(RenderString::markup(markup)),
        attached: Some(attached),
        ..Element::default()
    }
}

/// `PlaceholderStrategyInterface::processPlaceholders()`: returns the
/// replacement render arrays for the placeholders this strategy handles.
pub trait PlaceholderStrategy: Send + Sync + std::fmt::Debug {
    /// The class name used in `#placeholder_strategy_denylist`.
    fn id(&self) -> &str;
    /// Replacements, keyed by placeholder.
    fn process_placeholders(&self, placeholders: &PhpArray) -> PhpArray;
}

/// `SingleFlushStrategy`: returns the placeholders unchanged (they are
/// rendered and replaced before the response is sent).
#[derive(Debug, Clone, Copy, Default)]
pub struct SingleFlushStrategy;

impl PlaceholderStrategy for SingleFlushStrategy {
    fn id(&self) -> &str {
        "Drupal\\Core\\Render\\Placeholder\\SingleFlushStrategy"
    }

    fn process_placeholders(&self, placeholders: &PhpArray) -> PhpArray {
        placeholders.clone()
    }
}

/// The BigPipe strategy class name (for `#placeholder_strategy_denylist`).
pub const BIG_PIPE_STRATEGY: &str = "Drupal\\big_pipe\\Render\\Placeholder\\BigPipeStrategy";

/// `BigPipeStrategy::generateBigPipePlaceholderId()`.
pub fn big_pipe_placeholder_id(original_placeholder: &str, render_array: &PhpArray) -> String {
    if render_array.get("#lazy_builder").is_none() {
        return html::get_id(original_placeholder);
    }
    let mut a = render_array.clone();
    if let Some(Value::Array(cache)) = a.get_mut("#cache") {
        for key in ["contexts", "tags"] {
            if let Some(Value::Array(list)) = cache.get_mut(key) {
                let mut items: Vec<String> = list
                    .iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect();
                items.sort();
                *list = match list_value(&items) {
                    Value::Array(x) => x,
                    _ => PhpArray::new(),
                };
            }
        }
    }
    let (callback, args) = lazy_builder_parts(&a);
    let token = placeholder_token(&a);
    let mut q = PhpArray::new();
    q.insert("callback", Value::str(&callback));
    q.insert("args", Value::Array(args));
    q.insert("token", Value::str(&token));
    url_helper::build_query(&q)
}

/// The `big_pipe_nojs` cookie (`BigPipeStrategy::NOJS_COOKIE`).
pub const NOJS_COOKIE: &str = "big_pipe_nojs";

/// The request facts that `BigPipeStrategy::processPlaceholders()` reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BigPipeRequest {
    /// The request is a sub-request (`getParentRequest()`).
    pub sub_request: bool,
    /// `$request->isMethodCacheable()` (GET, HEAD).
    pub method_cacheable: bool,
    /// The route has the option `_no_big_pipe`.
    pub no_big_pipe_route: bool,
    /// `SessionConfiguration::hasSession()`: the request has the session
    /// cookie.
    pub has_session: bool,
    /// The request has the `big_pipe_nojs` cookie.
    pub nojs_cookie: bool,
}

impl BigPipeRequest {
    /// Whether BigPipe handles placeholders of this request at all (the
    /// checks of `processPlaceholders()` before `doProcessPlaceholders()`).
    #[must_use]
    pub fn applies(&self) -> bool {
        !self.sub_request && self.method_cacheable && !self.no_big_pipe_route && self.has_session
    }
}

/// `BigPipeStrategy` (big_pipe module): JS placeholders
/// (`<span data-big-pipe-placeholder-id>` with an interface preview),
/// no-JS placeholders (`big_pipe_nojs` cookie) and attribute-safe no-JS
/// placeholders (placeholders that are not HTML, or that `Html::normalize()`
/// changes: they can be in attribute values).
#[derive(Debug, Clone, Copy, Default)]
pub struct BigPipeStrategy {
    /// The request facts.
    pub request: BigPipeRequest,
}

impl BigPipeStrategy {
    /// The strategy for a request.
    #[must_use]
    pub fn new(request: BigPipeRequest) -> Self {
        Self { request }
    }
}

/// `BigPipeStrategy::placeholderIsAttributeSafe()`.
#[must_use]
pub fn placeholder_is_attribute_safe(placeholder: &str) -> bool {
    !placeholder.starts_with('<') || placeholder != html::normalize(placeholder)
}

fn session_cache(contexts: &[&str]) -> Value {
    let mut cache = PhpArray::new();
    cache.insert("max-age", Value::Int(0));
    cache.insert("contexts", list_value(contexts));
    Value::Array(cache)
}

/// `BigPipeStrategy::createBigPipeJsPlaceholder()`.
pub fn create_big_pipe_js_placeholder(
    original_placeholder: &str,
    render_array: &PhpArray,
) -> PhpArray {
    let id = big_pipe_placeholder_id(original_placeholder, render_array);
    let mut render_array = render_array.clone();
    let mut preview = PhpArray::new();
    if let Some(Value::Array(lb)) = render_array.get("#lazy_builder").cloned() {
        preview.insert("#theme", Value::str("big_pipe_interface_preview"));
        preview.insert("#callback", lb.get(0).cloned().unwrap_or(Value::Null));
        preview.insert("#arguments", lb.get(1).cloned().unwrap_or(Value::Null));
        if let Some(p) = render_array.remove("#preview") {
            preview.insert("#preview", p);
        }
    }
    let escaped = html::escape(&id);
    let mut settings_ids = PhpArray::new();
    settings_ids.insert(id.as_str(), Value::Bool(true));
    let mut settings = PhpArray::new();
    settings.insert("bigPipePlaceholderIds", Value::Array(settings_ids));
    let mut bp = PhpArray::new();
    bp.insert(escaped.as_str(), Value::Array(render_array));
    let mut attached = PhpArray::new();
    attached.insert("library", list_value(&["big_pipe/big_pipe"]));
    attached.insert("drupalSettings", Value::Array(settings));
    attached.insert("big_pipe_placeholders", Value::Array(bp));
    let mut out = PhpArray::new();
    out.insert(
        "#prefix",
        Value::str(&format!(
            "<span data-big-pipe-placeholder-id=\"{escaped}\">"
        )),
    );
    out.insert("interface_preview", Value::Array(preview));
    out.insert("#suffix", Value::str("</span>"));
    out.insert("#cache", session_cache(&["session.exists"]));
    out.insert("#attached", Value::Array(attached));
    out
}

/// `BigPipeStrategy::createBigPipeNoJsPlaceholder()`.
pub fn create_big_pipe_nojs_placeholder(
    original_placeholder: &str,
    render_array: &PhpArray,
    attribute_safe: bool,
) -> PhpArray {
    let markup = if attribute_safe {
        format!(
            "big_pipe_nojs_placeholder_attribute_safe:{}",
            html::escape(original_placeholder)
        )
    } else {
        format!(
            "<span data-big-pipe-nojs-placeholder-id=\"{}\"></span>",
            html::escape(&big_pipe_placeholder_id(original_placeholder, render_array))
        )
    };
    let mut nojs = PhpArray::new();
    nojs.insert(markup.as_str(), Value::Array(render_array.clone()));
    let mut attached = PhpArray::new();
    attached.insert("big_pipe_nojs_placeholders", Value::Array(nojs));
    let mut out = PhpArray::new();
    out.insert("#markup", crate::markup::markup_value(&markup));
    out.insert("#cache", session_cache(&["session.exists"]));
    out.insert("#attached", Value::Array(attached));
    out
}

impl PlaceholderStrategy for BigPipeStrategy {
    fn id(&self) -> &str {
        BIG_PIPE_STRATEGY
    }

    /// `processPlaceholders()`: nothing for sub-requests, uncacheable
    /// methods, `_no_big_pipe` routes and requests without a session;
    /// placeholders that deny BigPipe (`#placeholder_strategy_denylist`)
    /// are left to the next strategy.
    fn process_placeholders(&self, placeholders: &PhpArray) -> PhpArray {
        let mut out = PhpArray::new();
        if !self.request.applies() {
            return out;
        }
        for (k, v) in placeholders.iter() {
            let Some(render_array) = v.as_array() else {
                continue;
            };
            let denied = render_array
                .get("#placeholder_strategy_denylist")
                .and_then(Value::as_array)
                .is_some_and(|d| d.contains_key(BIG_PIPE_STRATEGY));
            if denied {
                continue;
            }
            let placeholder = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let replacement = if placeholder_is_attribute_safe(&placeholder) {
                create_big_pipe_nojs_placeholder(&placeholder, render_array, true)
            } else {
                let mut r = if self.request.nojs_cookie {
                    create_big_pipe_nojs_placeholder(&placeholder, render_array, false)
                } else {
                    create_big_pipe_js_placeholder(&placeholder, render_array)
                };
                if let Some(Value::Array(cache)) = r.get_mut("#cache")
                    && let Some(Value::Array(contexts)) = cache.get_mut("contexts")
                {
                    contexts.push(Value::str(&format!("cookies:{NOJS_COOKIE}")));
                }
                r
            };
            out.insert(k.clone(), Value::Array(replacement));
        }
        out
    }
}

/// `ChainedPlaceholderStrategy`: the first strategy that handles a
/// placeholder wins; the rest go to the next strategy.
pub fn process_placeholders_chained(
    strategies: &[&dyn PlaceholderStrategy],
    placeholders: &PhpArray,
) -> PhpArray {
    let mut remaining = placeholders.clone();
    let mut out = PhpArray::new();
    for s in strategies {
        if remaining.is_empty() {
            break;
        }
        let processed = s.process_placeholders(&remaining);
        for (k, v) in processed.iter() {
            out.insert(k.clone(), v.clone());
            remaining.remove(k.clone());
        }
    }
    out
}
