//! The big_pipe module in the page pipeline:
//! the placeholder strategy chain of a request with a session, the no-JS
//! placeholders, and the embedded AJAX responses of a `BigPipeResponse`.
//!
//! PHP: `core/modules/big_pipe/src/Render/{BigPipe,BigPipeResponse,
//! Placeholder/BigPipeStrategy}.php`, `ChainedPlaceholderStrategy`,
//! `CachedStrategy`, `AjaxResponseAttachmentsProcessor`.

use std::sync::Arc;

use futures::stream::{self, Stream};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
#[cfg(feature = "drupal-themes")]
use rupal_render::ajax::{AjaxCommand, AjaxResponse};
use rupal_render::placeholder::{BigPipeRequest, BigPipeStrategy, PlaceholderStrategy};
use rupal_render::{Element, RenderCache, RenderError, RenderString, Renderer};

use crate::context::PageContext;

/// `CachedStrategy::processPlaceholders()` (priority 100, the first
/// strategy of the chain): the placeholders whose render arrays are in the
/// render cache are replaced by the cached render arrays, which the single
/// flush strategy renders into the page (PHP streams
/// a placeholder with BigPipe only on a render cache miss). Returns the keys of the replaced placeholders.
///
/// `processNestedPlaceholders()`: placeholders inside a cached render array
/// are looked up too. PHP passes `...array_merge($sets)` to a method with
/// one parameter, so only the first cached array with nested placeholders
/// is processed; Rupal does the same.
///
/// # Errors
///
/// Render cache errors.
pub async fn cached_strategy(
    cache: &RenderCache,
    placeholders: &mut PhpArray,
) -> Result<Vec<ArrayKey>, RenderError> {
    let mut cached = cache.get_multiple(placeholders).await?;
    if cached.is_empty() {
        return Ok(Vec::new());
    }
    process_nested(cache, &mut cached).await?;
    let keys: Vec<ArrayKey> = cached.iter().map(|(k, _)| k.clone()).collect();
    for (k, v) in cached.iter() {
        placeholders.insert(k.clone(), v.clone());
    }
    Ok(keys)
}

fn nested_placeholders(v: &Value) -> Option<&PhpArray> {
    v.get("#attached")?
        .get("placeholders")?
        .as_array()
        .filter(|p| !p.is_empty())
}

fn process_nested<'a>(
    cache: &'a RenderCache,
    placeholders: &'a mut PhpArray,
) -> futures::future::BoxFuture<'a, Result<(), RenderError>> {
    Box::pin(async move {
        let Some(first) = placeholders
            .iter()
            .find_map(|(_, v)| nested_placeholders(v))
            .cloned()
        else {
            return Ok(());
        };
        let mut cached = cache.get_multiple(&first).await?;
        if cached.is_empty() {
            return Ok(());
        }
        process_nested(cache, &mut cached).await?;
        for (_, v) in placeholders.iter_mut() {
            if nested_placeholders(v).is_none() {
                continue;
            }
            // array_replace($placeholder['#attached']['placeholders'], $cached)
            if let Value::Array(el) = v
                && let Some(Value::Array(attached)) = el.get_mut("#attached")
                && let Some(Value::Array(p)) = attached.get_mut("placeholders")
            {
                for (k, c) in cached.iter() {
                    p.insert(k.clone(), c.clone());
                }
            }
        }
        Ok(())
    })
}

/// `ChainedPlaceholderStrategy::processPlaceholders()` after
/// [`cached_strategy`]: `BigPipeStrategy` for the placeholders that the
/// cached strategy did not replace (`cached`), then `SingleFlushStrategy`.
/// The render arrays of the placeholders that BigPipe handles are replaced
/// by BigPipe's replacement render arrays (same keys, same order).
pub fn process_placeholders(
    placeholders: &mut PhpArray,
    cached: &[ArrayKey],
    request: BigPipeRequest,
) {
    if !request.applies() {
        return;
    }
    let mut candidates = PhpArray::new();
    for (k, v) in placeholders.iter() {
        if v.as_array().is_some() && !cached.contains(k) {
            candidates.insert(k.clone(), v.clone());
        }
    }
    let processed = BigPipeStrategy::new(request).process_placeholders(&candidates);
    for (k, v) in processed.iter() {
        placeholders.insert(k.clone(), v.clone());
    }
}

/// The JS placeholders of a `BigPipeResponse`, rendered and sent after the
/// page (`BigPipe::sendPlaceholders()`).
#[derive(Clone)]
pub struct BigPipeStream {
    pub(crate) renderer: Arc<Renderer>,
    pub(crate) ctx: Arc<PageContext>,
    /// The asset side of a Drupal theme (`None` in a Rupal theme).
    #[cfg(feature = "drupal-themes")]
    pub(crate) legacy: Option<Arc<crate::legacy_theme::LegacyAssets>>,
    /// (HTML-escaped placeholder ID, placeholder render array) in page
    /// order (`getPlaceholderOrder()`).
    pub(crate) placeholders: Vec<(String, PhpArray)>,
    /// The libraries of the page (`setAlreadyLoadedLibraries()`).
    pub(crate) loaded: Vec<String>,
}

impl std::fmt::Debug for BigPipeStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BigPipeStream")
            .field(
                "placeholders",
                &self.placeholders.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            )
            .field("loaded", &self.loaded)
            .finish()
    }
}

/// The response of a page with BigPipe placeholders (`BigPipeResponse`).
#[derive(Debug, Clone)]
pub struct BigPipeResponse {
    /// The page up to (without) its last `</body>`, with the no-JS
    /// placeholders replaced.
    pub pre_body: String,
    /// `</body>` and the rest of the page.
    pub post_body: String,
    /// The JS placeholders (none: only no-JS placeholders; the response is
    /// still a `BigPipeResponse` with its headers).
    pub stream: BigPipeStream,
}

impl BigPipeResponse {
    /// `BigPipeResponse::populateBasedOnOriginalHtmlResponse()`: the headers
    /// that BigPipe sets (`setPrivate()` is already the default
    /// `Cache-Control` of a response with a session).
    #[must_use]
    pub fn headers() -> [(&'static str, &'static str); 2] {
        [
            ("Surrogate-Control", "no-store, content=\"BigPipe/1.0\""),
            ("X-Accel-Buffering", "no"),
        ]
    }

    /// Whether the start and stop signals are sent (JS placeholders exist).
    #[must_use]
    pub fn has_placeholders(&self) -> bool {
        !self.stream.placeholders.is_empty()
    }

    /// Whether Drupal's start and stop signals are sent: JS placeholders
    /// exist and the theme is not a Rupal theme (whose client, `bigpipe.js`,
    /// needs no signal).
    #[must_use]
    pub fn sends_signals(&self) -> bool {
        self.has_placeholders() && !rupal_template::is_rupal_theme(&self.stream.ctx.theme)
    }
}

impl BigPipeStream {
    /// The embedded AJAX responses (`<script type="application/vnd.drupal-ajax"
    /// data-big-pipe-replacement-for-placeholder-with-id="...">`), one per
    /// placeholder, rendered one after another in page order like PHP's
    /// fibers without suspension. A placeholder that fails is left out
    /// (PHP: `trigger_error()` and `continue`).
    pub fn replacements(self) -> impl Stream<Item = String> + Send + 'static {
        stream::unfold((self, 0usize), |(mut s, i)| async move {
            let (id, render_array) = s.placeholders.get(i).cloned()?;
            let chunk = s.render_one(&id, render_array).await.unwrap_or_default();
            Some((chunk, (s, i + 1)))
        })
    }

    async fn render_one(&mut self, id: &str, render_array: PhpArray) -> Option<String> {
        let mut el = Element::new();
        el.markup = Some(RenderString::markup(id.to_owned()));
        let mut placeholders = PhpArray::new();
        placeholders.insert(id, Value::Array(render_array));
        let mut attached = PhpArray::new();
        attached.insert("placeholders", Value::Array(placeholders));
        el.attached = Some(attached);
        let el = match self.renderer.render_placeholder(id, el).await {
            Ok(el) => el,
            Err(e) => {
                // A failing placeholder is not silent:
                // a log line, and in a Rupal theme a marker where its output
                // would be (`route-crawl.js` counts it).
                eprintln!("rupal: BigPipe placeholder failed: {e} ({id})");
                return rupal_template::is_rupal_theme(&self.ctx.theme)
                    .then(|| rupal_bigpipe_template(id, &failed_marker(&e.to_string())));
            }
        };
        let markup = el
            .markup
            .as_ref()
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        // A Rupal theme: the
        // markup in a `<template>` that the theme's `bigpipe.js` swaps in.
        // No commands, no assets: the theme's own CSS and JS are loaded.
        #[cfg(feature = "drupal-themes")]
        if let Some(legacy) = self
            .legacy
            .clone()
            .filter(|_| !rupal_template::is_rupal_theme(&self.ctx.theme))
        {
            return self.legacy_replacement(&legacy, id, markup, el.attached.unwrap_or_default());
        }
        Some(rupal_bigpipe_template(id, &markup))
    }

    /// The embedded AJAX response of a placeholder of a Drupal theme.
    #[cfg(feature = "drupal-themes")]
    fn legacy_replacement(
        &mut self,
        legacy: &crate::legacy_theme::LegacyAssets,
        id: &str,
        markup: String,
        attached: PhpArray,
    ) -> Option<String> {
        // ReplaceCommand: the selector uses the decoded ID (querySelector
        // decodes entities in attribute values).
        let mut response = AjaxResponse::new();
        response.add_command(
            AjaxCommand::replace(
                Some(&format!(
                    "[data-big-pipe-placeholder-id=\"{}\"]",
                    rupal_component::html::decode_entities(id)
                )),
                markup,
            ),
            false,
        );
        response.attachments = attached;
        // AjaxResponseAttachmentsProcessor with the page's libraries as
        // `ajax_page_state` (BigPipe's fake request): settings and the
        // aggregated assets of the new libraries.
        let assets = legacy.ajax_assets(&self.ctx);
        let libraries = assets
            .build_attachments_commands(&mut response, &self.loaded)
            .ok()?;
        for l in libraries {
            if !self.loaded.contains(&l) {
                self.loaded.push(l);
            }
        }
        let json = crate::ajax::encode(&response);
        Some(rupal_render::bigpipe::replacement_script(id, &json))
    }
}

/// The replacement of the placeholder `id` (HTML-escaped, as in the page)
/// for a Rupal theme: `<template data-r-bigpipe="id">markup</template>`.
#[must_use]
pub fn rupal_bigpipe_template(id: &str, markup: &str) -> String {
    format!("<template data-r-bigpipe=\"{id}\">{markup}</template>\n")
}

/// The markup of a placeholder whose render failed in a Rupal theme: an
/// HTML comment `<!-- rupal: placeholder failed: <error> -->` (the page
/// keeps its 200; the comment shows where the output is missing).
#[must_use]
pub fn failed_marker(error: &str) -> String {
    let text = error.replace("--", "- -").replace('>', "&gt;");
    format!("<!-- rupal: placeholder failed: {text} -->")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_marker_is_one_comment() {
        let m = failed_marker("not implemented: a --> b -- c");
        assert_eq!(
            m,
            "<!-- rupal: placeholder failed: not implemented: a - -&gt; b - - c -->"
        );
        assert_eq!(m.matches("-->").count(), 1);
    }
}
