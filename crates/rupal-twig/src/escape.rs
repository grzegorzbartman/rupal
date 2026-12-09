//! Twig escaping strategies (`Twig\Runtime\EscaperRuntime::escape()`):
//! `html`, `js`, `css`, `url`, `html_attr`, `html_attr_relaxed`.

use crate::php;

/// Escapes `s` with a Twig strategy. Unknown strategies are an error
/// (Twig: `Invalid escaping strategy "x"`).
pub fn escape(s: &str, strategy: &str) -> Result<String, String> {
    Ok(match strategy {
        "html" => php::html_escape(s),
        "js" => escape_js(s),
        "css" => escape_css(s),
        "url" => raw_url_encode(s),
        "html_attr" => escape_html_attr(s, b""),
        "html_attr_relaxed" => escape_html_attr(s, b":@[]"),
        other => {
            return Err(format!(
                "Invalid escaping strategy \"{other}\" (valid ones: html, js, url, css, html_attr, html_attr_relaxed)."
            ));
        }
    })
}

/// Whether the output of the `escape(done)` filter needs no escaping for the
/// autoescape strategy `target` (`SafeAnalysisNodeVisitor`: `html_attr` is
/// also safe for `html` and `html_attr_relaxed`; `html_attr_relaxed` for `html`).
pub fn strategy_covers(done: &str, target: &str) -> bool {
    done == target
        || (done == "html_attr" && matches!(target, "html" | "html_attr_relaxed"))
        || (done == "html_attr_relaxed" && target == "html")
}

fn escape_js(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | ',' | '.' | '_' => out.push(c),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\x08' => out.push_str("\\b"),
            '\x0C' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
        }
    }
    out
}

fn escape_css(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            out.push_str(&format!("\\{:X} ", c as u32));
        }
    }
    out
}

/// PHP `rawurlencode()`.
pub fn raw_url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn escape_html_attr(s: &str, extra: &[u8]) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, ',' | '.' | '-' | '_') {
            out.push(c);
            continue;
        }
        if c.is_ascii() && extra.contains(&(c as u8)) {
            out.push(c);
            continue;
        }
        let ord = c as u32;
        // PHP checks ord() of the first byte: only ASCII controls and DEL
        // (a UTF-8 lead byte is never in 0x80..=0x9F).
        if (ord <= 0x1F && !matches!(c, '\t' | '\n' | '\r')) || ord == 0x7F {
            out.push_str("&#xFFFD;");
        } else if c.is_ascii() {
            match c {
                '"' => out.push_str("&quot;"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push_str(&format!("&#x{ord:02X};")),
            }
        } else {
            out.push_str(&format!("&#x{ord:04X};"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategies() {
        assert_eq!(
            escape_js("é ♜ 𝌆"),
            "\\u00E9\\u0020\\u265C\\u0020\\uD834\\uDF06"
        );
        assert_eq!(escape_html_attr("<br />", b""), "&lt;br&#x20;&#x2F;&gt;");
        assert_eq!(escape_css("a b"), "a\\20 b");
        assert_eq!(raw_url_encode("a b/é"), "a%20b%2F%C3%A9");
    }
}
