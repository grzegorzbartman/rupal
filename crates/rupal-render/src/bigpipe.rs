//! BigPipe streaming, compatible with Drupal's `big_pipe.js`.
//!
//! Drupal sends the page skeleton first. The skeleton contains
//! `<span data-big-pipe-placeholder-id="ID"></span>` for each placeholder.
//! Then it sends `START_SIGNAL`, one embedded AJAX response for each
//! placeholder, `STOP_SIGNAL`, and the rest of the page (`</body></html>`).
//!
//! Difference to PHP: PHP renders the placeholders one after another, in page
//! order. Rupal runs all lazy builders at the same time and sends each
//! replacement when it is ready. `big_pipe.js` accepts replacements in any order.

use bytes::Bytes;
use futures::stream::{self, FuturesUnordered, Stream, StreamExt};
use serde::Serialize;
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;

/// Same value as `BigPipe::START_SIGNAL` in PHP.
pub const START_SIGNAL: &str =
    r#"<script type="application/vnd.drupal-ajax" data-big-pipe-event="start"></script>"#;
/// Same value as `BigPipe::STOP_SIGNAL` in PHP.
pub const STOP_SIGNAL: &str =
    r#"<script type="application/vnd.drupal-ajax" data-big-pipe-event="stop"></script>"#;

/// A lazy builder: an async function that returns HTML.
pub type LazyBuilder = Pin<Box<dyn Future<Output = String> + Send>>;

/// One BigPipe placeholder.
pub struct Placeholder {
    /// The placeholder ID, as in `data-big-pipe-placeholder-id`.
    pub id: String,
    /// The builder that makes the replacement HTML.
    pub builder: LazyBuilder,
}

impl std::fmt::Debug for Placeholder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Placeholder").field("id", &self.id).finish()
    }
}

impl Placeholder {
    /// Makes a placeholder from an ID and an async builder.
    pub fn new(
        id: impl Into<String>,
        builder: impl Future<Output = String> + Send + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            builder: Box::pin(builder),
        }
    }

    /// The HTML that the skeleton contains in place of the content.
    pub fn skeleton_markup(&self) -> String {
        format!(
            r#"<span data-big-pipe-placeholder-id="{}"></span>"#,
            escape_attr(&self.id)
        )
    }
}

/// The AJAX `insert` command with method `replaceWith` (PHP `ReplaceCommand`).
#[derive(Debug, Serialize)]
struct ReplaceCommand<'a> {
    command: &'static str,
    method: &'static str,
    selector: String,
    data: &'a str,
    settings: Option<()>,
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Makes the embedded AJAX response for one placeholder.
pub fn replacement_chunk(id: &str, html: &str) -> String {
    let command = ReplaceCommand {
        command: "insert",
        method: "replaceWith",
        selector: format!(r#"[data-big-pipe-placeholder-id="{id}"]"#),
        data: html,
        settings: None,
    };
    // A JSON array of plain strings cannot fail to serialize.
    let json = serde_json::to_string(&[command]).unwrap_or_else(|_| "[]".to_string());
    // `</script>` in the JSON would end the script element early.
    let json = json.replace("</", "<\\/");
    format!(
        "<script type=\"application/vnd.drupal-ajax\" data-big-pipe-replacement-for-placeholder-with-id=\"{}\">\n{json}\n</script>",
        escape_attr(id)
    )
}

/// `BigPipe::getPlaceholderOrder()`: the (HTML-escaped) IDs of the
/// `<span data-big-pipe-placeholder-id="...">` elements in page order,
/// without duplicates.
#[must_use]
pub fn placeholder_order(html: &str) -> Vec<String> {
    const OPEN: &str = "<span data-big-pipe-placeholder-id=\"";
    let mut out: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find(OPEN) {
        rest = &rest[i + OPEN.len()..];
        let Some(end) = rest.find('"') else { break };
        let id = &rest[..end];
        // `([^"]*)">`: the attribute value is followed by `>`.
        if rest[end..].starts_with("\">") && !out.iter().any(|x| x == id) {
            out.push(id.to_owned());
        }
        rest = &rest[end..];
    }
    out
}

/// One embedded AJAX response of `BigPipe::sendPlaceholders()`: the
/// `<script>` element for the placeholder with the (HTML-escaped) ID
/// `placeholder_id` around the JSON of the AJAX response.
#[must_use]
pub fn replacement_script(placeholder_id: &str, json: &str) -> String {
    format!(
        "<script type=\"application/vnd.drupal-ajax\" data-big-pipe-replacement-for-placeholder-with-id=\"{placeholder_id}\">\n{json}\n</script>"
    )
}

/// Splits a page at its last `</body>` (`BigPipe::sendContent()`):
/// `(pre_body, post_body)` without the `</body>` itself.
#[must_use]
pub fn split_body(content: &str) -> (String, String) {
    match content.rfind("</body>") {
        Some(i) => (
            content[..i].to_owned(),
            content[i + "</body>".len()..].to_owned(),
        ),
        None => (String::new(), content.to_owned()),
    }
}

/// `BigPipe::sendContent()` as a stream: the page up to `</body>`
/// (`pre_body`, no-JS placeholders already replaced), then, when
/// `has_placeholders`, the start signal, the embedded AJAX responses
/// (`replacements`, in the order they come) and the stop signal, then
/// `post` (`</body></html>`). Same chunks as PHP's `sendChunk()` calls.
pub fn stream<S>(
    pre_body: String,
    replacements: S,
    has_placeholders: bool,
    post: String,
) -> impl Stream<Item = Result<Bytes, Infallible>> + Send
where
    S: Stream<Item = String> + Send,
{
    let (start, stop) = if has_placeholders {
        (
            Some(format!("\n{START_SIGNAL}\n")),
            Some(format!("\n{STOP_SIGNAL}\n")),
        )
    } else {
        (None, None)
    };
    stream::iter([pre_body])
        .chain(stream::iter(start))
        .chain(replacements)
        .chain(stream::iter(stop.into_iter().chain([post])))
        .filter(|s| futures::future::ready(!s.is_empty()))
        .map(|s| Ok(Bytes::from(s)))
}

/// The stream of a BigPipe response from async builders (spike S5): each
/// builder's HTML becomes an `insert`/`replaceWith` command, sent in
/// completion order.
pub fn stream_builders(
    pre_body: String,
    placeholders: Vec<Placeholder>,
    post_body: String,
) -> impl Stream<Item = Result<Bytes, Infallible>> + Send {
    let has = !placeholders.is_empty();
    let pending: FuturesUnordered<_> = placeholders
        .into_iter()
        .map(|p| async move {
            let html = p.builder.await;
            replacement_chunk(&p.id, &html)
        })
        .collect();
    stream(pre_body, pending, has, post_body)
}

/// Makes an axum response body that streams the page (spike S5).
pub fn body(
    pre_body: String,
    placeholders: Vec<Placeholder>,
    post_body: String,
) -> axum::body::Body {
    axum::body::Body::from_stream(stream_builders(pre_body, placeholders, post_body))
}
