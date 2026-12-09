//! Cache header parity: the
//! headers that the page cache, the dynamic page cache and
//! `FinishResponseSubscriber` set, captured for the first and the second
//! request of each scenario page and written as one `<stem>.headers` file
//! per page. `compare` treats a difference like an HTML difference.

use reqwest::header::HeaderMap;

/// Headers compared by value.
const BY_VALUE: [&str; 5] = [
    "x-drupal-cache",
    "x-drupal-dynamic-cache",
    "cache-control",
    "expires",
    "content-type",
];

/// Headers compared by presence: their values are request times (the
/// parity clock is not on both sites), and nginx sends the ETag weak.
const BY_PRESENCE: [&str; 2] = ["etag", "last-modified"];

/// Vary tokens that the web server adds (nginx's gzip module adds
/// `Accept-Encoding` to every response; `rupal serve` has no compression).
const WEB_SERVER_VARY: [&str; 1] = ["accept-encoding"];

/// The normalized header lines of one response: `<phase> <name>: <value>`
/// in a fixed order, with the status first.
pub fn header_lines(phase: &str, status: u16, headers: &HeaderMap) -> Vec<String> {
    let value = |name: &str| -> Vec<String> {
        headers
            .get_all(name)
            .iter()
            .map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_owned())
            .collect()
    };
    let mut lines = vec![format!("{phase} status: {status}")];
    for name in BY_VALUE {
        let values = value(name);
        let shown = if values.is_empty() {
            "(absent)".to_owned()
        } else {
            values.join(" | ")
        };
        lines.push(format!("{phase} {name}: {shown}"));
    }
    lines.push(format!("{phase} vary: {}", normalize_vary(&value("vary"))));
    for name in BY_PRESENCE {
        let shown = if headers.contains_key(name) {
            "(present)"
        } else {
            "(absent)"
        };
        lines.push(format!("{phase} {name}: {shown}"));
    }
    lines
}

/// The `Vary` tokens of all `Vary` headers without the web server's
/// tokens, in their order, case kept.
fn normalize_vary(values: &[String]) -> String {
    let tokens: Vec<&str> = values
        .iter()
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|t| !t.is_empty() && !WEB_SERVER_VARY.contains(&t.to_ascii_lowercase().as_str()))
        .collect();
    if tokens.is_empty() {
        "(absent)".to_owned()
    } else {
        tokens.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    fn map(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        h
    }

    #[test]
    fn nginx_vary_and_weak_etag_equal_rupal() {
        // PHP behind nginx (gzip) and `rupal serve` for the same cacheable page.
        let php = map(&[
            ("Cache-Control", "max-age=300, public"),
            ("Vary", "Cookie"),
            ("Vary", "Accept-Encoding"),
            ("ETag", "W/\"1767225600\""),
            ("Last-Modified", "Thu, 01 Jan 2026 00:00:00 GMT"),
            ("X-Drupal-Cache", "HIT"),
        ]);
        let rupal = map(&[
            ("cache-control", "max-age=300, public"),
            ("vary", "Cookie"),
            ("etag", "\"1767225601\""),
            ("last-modified", "Thu, 01 Jan 2026 00:00:01 GMT"),
            ("x-drupal-cache", "HIT"),
        ]);
        assert_eq!(
            header_lines("second", 200, &php),
            header_lines("second", 200, &rupal)
        );
    }

    #[test]
    fn a_failed_block_header_differs() {
        // the sub-request text of a 404 page.
        let php = map(&[(
            "X-Drupal-Dynamic-Cache",
            "UNCACHEABLE (404, sub-request: MISS)",
        )]);
        let rupal = map(&[(
            "x-drupal-dynamic-cache",
            "UNCACHEABLE (404, sub-request: UNCACHEABLE (rupal: failed block))",
        )]);
        assert_ne!(
            header_lines("first", 404, &php),
            header_lines("first", 404, &rupal)
        );
    }

    #[test]
    fn only_web_server_vary_is_absent() {
        let h = map(&[("Vary", "Accept-Encoding")]);
        assert!(header_lines("first", 200, &h).contains(&"first vary: (absent)".to_owned()));
        assert_eq!(
            normalize_vary(&["Cookie, Accept-Encoding".to_owned()]),
            "Cookie"
        );
    }
}
