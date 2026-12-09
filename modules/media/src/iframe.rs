//! The `media.oembed_iframe` route (`/media/oembed`):
//! `OEmbedIframeController::render()`.
//!
//! The `oembed` formatter points an iframe here. The controller checks
//! `iframe_domain` and the `IFrameUrlHelper` hash of the URL and the
//! maximum size, fetches the resource and answers with the
//! `media_oembed_iframe` template on its own (an `HtmlResponse`, not a
//! page): the `<css-placeholder>` becomes the CSS of `media/oembed.frame`
//! through `HtmlResponseAttachmentsProcessor`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// The body of the 400 answer (`CacheableBadRequestHttpException`).
pub const NOT_AVAILABLE: &str = "This resource is not available";

/// `\Drupal\media\Controller\OEmbedIframeController::render()`.
#[plugin(Controller, id = "Drupal\\media\\Controller\\OEmbedIframeController.render", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\media\\Controller\\OEmbedIframeController::render"),
})]
#[derive(Debug)]
pub struct OEmbedIframeController;

impl CreatePlugin<Controller> for OEmbedIframeController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for OEmbedIframeController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "OEmbedIframeController without the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(render(ctx, request))
    }
}

/// `IFrameUrlHelper::getHash()`: the HMAC of `url:max_width:max_height`
/// with the private key and the hash salt.
pub fn iframe_hash(ctx: &PageContext, url: &str, max_width: i64, max_height: i64) -> String {
    let key = format!("{}{}", ctx.config.private_key, ctx.config.hash_salt);
    rupal_component::crypt::hmac_base64(
        format!("{url}:{max_width}:{max_height}").as_bytes(),
        key.as_bytes(),
    )
}

/// PHP `hash_equals()`.
fn hash_equals(known: &str, user: &str) -> bool {
    known.len() == user.len()
        && known
            .bytes()
            .zip(user.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `InputBag::getInt()` of Symfony 8.2: a missing parameter is 0; a
/// string that `FILTER_VALIDATE_INT` refuses (`320.5`, `abc`, `05`, an
/// empty string) or an array throws `BadRequestException`: PHP answers 400
/// with its message as plain text (`FinalExceptionSubscriber`, no
/// cacheability). `Err` is that message.
fn query_int(query: &PhpArray, key: &str) -> Result<i64, String> {
    match query.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Array(_)) => Err(format!(
            "Input value \"{key}\" contains an array, but \"FILTER_REQUIRE_ARRAY\" or \"FILTER_FORCE_ARRAY\" flags were not set."
        )),
        Some(v) => rupal_typed_data::php::to_string(v)
            .and_then(|s| filter_validate_int(&s))
            .ok_or_else(|| format!("Input value \"{key}\" cannot be converted to \"int\".")),
    }
}

/// The 400 of a `BadRequestException` (plain text, not cacheable).
fn bad_request(message: &str) -> Result<ControllerResponse, PageError> {
    let mut build = PhpArray::new();
    // Plain text: the message as it is (no tags; quotes stay).
    build.insert("#markup", rupal_render::markup::markup_value(message));
    build.insert("#cache", cache(&[], &[], Some(0)));
    root(400, "text/plain; charset=utf-8", &build)
}

/// PHP's `FILTER_VALIDATE_INT` without options: surrounding whitespace is
/// trimmed, an optional sign, no leading zeros (`0` and `-0` are 0), no
/// overflow.
fn filter_validate_int(s: &str) -> Option<i64> {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0']);
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
    {
        return None;
    }
    t.parse::<i64>().ok()
}

/// `parse_url($url, PHP_URL_HOST)`, lower case.
fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next().unwrap_or_default();
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn root(
    status: u16,
    content_type: &str,
    build: &PhpArray,
) -> Result<ControllerResponse, PageError> {
    Ok(ControllerResponse::Root {
        status,
        content_type: content_type.into(),
        element: Box::new(rupal_render::Element::from_php(build)?),
    })
}

/// The 400 answer: plain text (`FinalExceptionSubscriber`), cacheable
/// with `media.settings` and `url.site` (+ `url` after the domain check).
fn not_available(contexts: &[&str]) -> Result<ControllerResponse, PageError> {
    let mut build = PhpArray::new();
    build.insert("#markup", rupal_render::markup::markup_value(NOT_AVAILABLE));
    build.insert("#cache", cache(contexts, &["config:media.settings"], None));
    root(400, "text/plain; charset=utf-8", &build)
}

fn cache(contexts: &[&str], tags: &[&str], max_age: Option<i64>) -> Value {
    let list = |items: &[&str]| {
        let mut a = PhpArray::new();
        for i in items {
            a.push(Value::str(i));
        }
        Value::Array(a)
    };
    let mut c = PhpArray::new();
    c.insert("contexts", list(contexts));
    c.insert("tags", list(tags));
    if let Some(age) = max_age {
        c.insert("max-age", Value::Int(age));
    }
    Value::Array(c)
}

async fn render(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let ctx = crate::media_form::media_settings_context(ctx, &conn).await;
    let allowed = ctx
        .config
        .string("media.settings", &["iframe_domain"])
        .unwrap_or_default();
    if !allowed.is_empty() {
        let host = if ctx.request.http_host.is_empty() {
            &ctx.request.host
        } else {
            &ctx.request.http_host
        };
        if url_host(&allowed) != url_host(&format!("http://{host}")) {
            return not_available(&["url.site"]);
        }
    }
    let query = &request.query;
    let url = query
        .get("url")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let (max_width, max_height) = match (
        query_int(query, "max_width"),
        query_int(query, "max_height"),
    ) {
        (Ok(w), Ok(h)) => (w, h),
        (Err(m), _) | (_, Err(m)) => return bad_request(&m),
    };
    let given = query
        .get("hash")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    if !hash_equals(&iframe_hash(&ctx, &url, max_width, max_height), &given) {
        return not_available(&["url.site", "url"]);
    }
    let contexts = ["url.site", "url"];
    let resource = crate::view::oembed_resource(&ctx, request, &url, max_width, max_height).await?;
    let Some(resource) = resource else {
        // ResourceException: an empty response that is not cached (PHP
        // also logs the exception chain; not ported).
        let mut build = PhpArray::new();
        build.insert("#markup", Value::str(""));
        build.insert(
            "#cache",
            cache(&contexts, &["config:media.settings"], Some(0)),
        );
        return root(200, "text/html; charset=utf-8", &build);
    };
    let token = rupal_component::crypt::random_bytes_base64(55);
    let mut placeholders = PhpArray::new();
    placeholders.insert(
        "styles",
        Value::str(&format!("<css-placeholder token=\"{token}\">")),
    );
    let mut library = PhpArray::new();
    library.push(Value::str("media/oembed.frame"));
    let mut attached = PhpArray::new();
    attached.insert(
        "html_response_attachment_placeholders",
        Value::Array(placeholders),
    );
    attached.insert("library", Value::Array(library));
    let mut build = PhpArray::new();
    build.insert("#theme", Value::str("media_oembed_iframe"));
    build.insert(
        "#media",
        rupal_render::markup::markup_value(resource.html.as_deref().unwrap_or_default()),
    );
    build.insert("#placeholder_token", Value::str(&token));
    build.insert("#attached", Value::Array(attached));
    // The element's `rendered` tag, the response's media.settings and
    // contexts, the resource's max-age (`cache_age`).
    build.insert(
        "#cache",
        cache(
            &contexts,
            &["config:media.settings", "rendered"],
            Some(resource.cache_age.map_or(-1, |a| a.clamp(0, 157_680_000))),
        ),
    );
    root(200, "text/html; charset=utf-8", &build)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_hash_equals() {
        assert_eq!(
            url_host("https://Media.Example.com:8080/x").as_deref(),
            Some("media.example.com")
        );
        assert_eq!(
            url_host("http://media-scratch").as_deref(),
            Some("media-scratch")
        );
        assert_eq!(url_host(""), None);
        assert!(hash_equals("abc", "abc"));
        assert!(!hash_equals("abc", "abd"));
        assert!(!hash_equals("abc", "ab"));
    }

    #[test]
    fn query_ints() {
        let mut q = PhpArray::new();
        q.insert("max_width", Value::str("320"));
        assert_eq!(query_int(&q, "max_width").unwrap(), 320);
        assert_eq!(query_int(&q, "max_height").unwrap(), 0);
        q.insert("max_height", Value::str("x"));
        assert_eq!(
            query_int(&q, "max_height").unwrap_err(),
            "Input value \"max_height\" cannot be converted to \"int\"."
        );
        // FILTER_VALIDATE_INT.
        for (input, want) in [
            (" 320\n", Some(320)),
            ("+5", Some(5)),
            ("-0", Some(0)),
            ("0", Some(0)),
            ("05", None),
            ("320.5", None),
            ("", None),
            ("1e3", None),
            ("99999999999999999999", None),
        ] {
            assert_eq!(filter_validate_int(input), want, "{input:?}");
        }
    }
}
