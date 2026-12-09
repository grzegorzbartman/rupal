//! The exception subscribers of the non-HTML request formats: how an HTTP exception (404, 403, 405, 406, ...)
//! of a request in a data format is written.
//!
//! - serialization's `DefaultExceptionSubscriber` (priority -70): a module
//!   crate registers an [`ExceptionEncoder`] for each format of its encoders
//!   (`%serializer.formats%`); the body is `['message' => <message>]`
//!   serialized in the request format, the `Content-Type` is the format's
//!   MIME type.
//! - core's `ExceptionJsonSubscriber` (priority -75): `json` without the
//!   serialization module, the same bytes (`JsonResponse`).
//! - `FinalExceptionSubscriber::on4xx()`: every other format gets the
//!   message as plain text.
//!
//! rupal-http writes the response ([`body`]) and its cache headers.

use rupal_php_compat::{PhpArray, Value};

/// An encoder of serialization's exception subscriber for one format.
#[derive(Debug)]
pub struct ExceptionEncoder {
    /// The module whose encoder it is (it must be enabled).
    pub module: &'static str,
    /// The request format (`json`, `xml`).
    pub format: &'static str,
    /// The `Content-Type` header as PHP sends it
    /// (`$request->getMimeType($format)`, Symfony's charset for `text/*`).
    pub content_type: &'static str,
    /// `$serializer->serialize($content, $format)`; `Err` with the message
    /// of an encoder exception.
    pub encode: fn(&Value) -> Result<String, String>,
}

inventory::collect!(ExceptionEncoder);

/// The registered encoder of `format` whose module is enabled.
pub fn encoder(format: &str, enabled: impl Fn(&str) -> bool) -> Option<&'static ExceptionEncoder> {
    inventory::iter::<ExceptionEncoder>
        .into_iter()
        .find(|e| e.format == format && enabled(e.module))
}

/// The body and `Content-Type` of a 4xx exception in a non-HTML request
/// format: serialization's subscriber when an enabled module registered the
/// format, `ExceptionJsonSubscriber` for `json`, else
/// `FinalExceptionSubscriber::on4xx()`. `Err` when the encoder failed (an
/// exception inside the exception subscriber: PHP's final 500).
///
/// # Errors
///
/// The message of the encoder's exception.
pub fn body(
    format: &str,
    message: &str,
    enabled: impl Fn(&str) -> bool,
) -> Result<(String, String), String> {
    let mut content = PhpArray::new();
    content.insert("message", Value::str(message));
    let content = Value::Array(content);
    if let Some(e) = encoder(format, enabled) {
        return Ok(((e.encode)(&content)?, e.content_type.to_owned()));
    }
    if format == "json" {
        return Ok((crate::json::encode(&content), "application/json".to_owned()));
    }
    Ok((
        plain_text_from_html(message),
        "text/plain; charset=utf-8".to_owned(),
    ))
}

/// `PlainTextOutput::renderFromHtml()`: `strip_tags()`, then
/// `Html::decodeEntities()`.
fn plain_text_from_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    rupal_component::html::decode_entities(&out)
}

#[cfg(test)]
mod tests {
    use super::body;

    /// `Json::encode()`'s `JSON_HEX_APOS | JSON_HEX_QUOT` escapes of `'` and `"`
    /// (written without escape sequences in the source).
    fn hex(s: &str) -> String {
        let bs = char::from(92u8);
        s.replace('\'', &format!("{bs}u0027"))
            .replace('"', &format!("{bs}u0022"))
    }

    /// `ExceptionJsonSubscriber` (`JsonResponse`): PHP's JSON flags.
    #[test]
    fn json_without_serialization() {
        let (b, ct) = body(
            "json",
            "The 'access user profiles' permission is required.",
            |_| false,
        )
        .unwrap();
        assert_eq!(
            b,
            format!(
                "{{\"message\":\"{}\"}}",
                hex(r#"The 'access user profiles' permission is required."#)
            )
        );
        assert_eq!(ct, "application/json");
        let (b, _) = body("json", "No route found for \"GET http://h/x\"", |_| false).unwrap();
        assert_eq!(
            b,
            format!(
                "{{\"message\":\"{}\"}}",
                hex(r#"No route found for "GET http:\/\/h\/x""#)
            )
        );
    }

    /// `FinalExceptionSubscriber::on4xx()` of an unhandled format.
    #[test]
    fn plain_text_of_other_formats() {
        let (b, ct) = body(
            "hal_json",
            "No route found for the specified format. Supported formats: json, xml.",
            |_| false,
        )
        .unwrap();
        assert_eq!(
            b,
            "No route found for the specified format. Supported formats: json, xml."
        );
        assert_eq!(ct, "text/plain; charset=utf-8");
        let (b, _) = body("txt", "<em>a</em> &amp; b", |_| false).unwrap();
        assert_eq!(b, "a & b");
    }
}
