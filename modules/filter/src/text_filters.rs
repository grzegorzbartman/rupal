//! `FilterAutoP` (`filter_autop`) and `FilterUrl` (`filter_url`): the
//! PCRE patterns of PHP on `fancy-regex` (lookbehind/lookahead). PHP's
//! non-UTF-8 `\s` is ASCII whitespace and `$` also matches before a final
//! newline; the patterns below spell both out.

use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};

/// PCRE `\s` without the `u` flag.
const WS: &str = r"[\t\n\x0B\x0C\r ]";

const BLOCK: &str = "(?:table|thead|tfoot|caption|col|colgroup|tbody|tr|td|th|div|dl|dd|dt|ul|ol|li|pre|select|option|form|map|area|blockquote|address|math|input|p|h[1-6]|fieldset|legend|hr|article|aside|details|figcaption|figure|footer|header|hgroup|menu|nav|section|summary)";

/// Patterns that did not compile (checked by a unit test).
static PATTERN_ERRORS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A constant pattern; one that does not compile never matches and is
/// recorded in [`PATTERN_ERRORS`].
fn re(pattern: &str) -> Regex {
    // The email pattern repeats a large Unicode class 254 times: raise the
    // NFA size limit of the delegated regex.
    match fancy_regex::RegexBuilder::new(pattern)
        .delegate_size_limit(256 << 20)
        .delegate_dfa_size_limit(256 << 20)
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            PATTERN_ERRORS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(format!("{pattern}: {e}"));
            match Regex::new(r"[^\s\S]") {
                Ok(r) => r,
                Err(_) => unreachable!("constant pattern"),
            }
        }
    }
}

fn replace_all(r: &Regex, text: &str, rep: &str) -> String {
    r.replace_all(text, rep).into_owned()
}

struct AutopPatterns {
    split: Regex,
    trailing_newlines: Regex,
    double_br: Regex,
    block_open: Regex,
    block_close: Regex,
    many_newlines: Regex,
    edge_newlines: Regex,
    paragraphs: Regex,
    p_li: Regex,
    p_blockquote: Regex,
    empty_p: Regex,
    p_block: Regex,
    block_p: Regex,
    newline_br: Regex,
    block_br: Regex,
    br_close: Regex,
    amp: Regex,
}

static AUTOP: LazyLock<AutopPatterns> = LazyLock::new(|| AutopPatterns {
    split: re(
        r"(?is)(<!--.*?-->|</?(?:pre|script|style|object|iframe|drupal-media|svg|!--)[^>]*>)",
    ),
    trailing_newlines: re(r"\n*(?=\n?\z)"),
    double_br: re(&format!(r"<br ?/?>{WS}*<br ?/?>")),
    block_open: re(&format!(r"(<{BLOCK}[^>]*>)")),
    block_close: re(&format!(r"(</{BLOCK}>)")),
    many_newlines: re(r"\n\n+"),
    edge_newlines: re(&format!(r"^\n|\n{WS}*\n(?=\n?\z)")),
    paragraphs: re(&format!(r"\n{WS}*\n\n?(.)")),
    p_li: re(r"<p>(<li.+?)</p>"),
    p_blockquote: re(r"(?i)<p><blockquote([^>]*)>"),
    empty_p: re(&format!(r"<p>{WS}*</p>\n?")),
    p_block: re(&format!(r"<p>{WS}*(</?{BLOCK}[^>]*>)")),
    block_p: re(&format!(r"(</?{BLOCK}[^>]*>){WS}*</p>")),
    newline_br: re(&format!(r"(?<!<br>){WS}*\n")),
    block_br: re(&format!(r"(</?{BLOCK}[^>]*>){WS}*<br>")),
    br_close: re(&format!(
        r"<br>({WS}*</?(?:p|li|div|dl|dd|dt|th|pre|td|ul|ol)>)"
    )),
    amp: re(r"&([^#])(?![A-Za-z0-9]{1,8};)"),
});

/// `preg_split($pattern, $text, -1, PREG_SPLIT_DELIM_CAPTURE)` with one
/// capturing group.
fn split_with_delimiters(r: &Regex, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut last = 0;
    for m in r.find_iter(text).flatten() {
        out.push(text[last..m.start()].to_owned());
        out.push(m.as_str().to_owned());
        last = m.end();
    }
    out.push(text[last..].to_owned());
    out
}

/// `FilterAutoP::process()`.
pub fn autop(text: &str) -> String {
    let p = &*AUTOP;
    let chunks = split_with_delimiters(&p.split, text);
    let mut ignore = false;
    let mut ignore_tag = String::new();
    let mut output = String::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let mut chunk = chunk.clone();
        if i % 2 == 1 {
            if chunk.starts_with("<!--") {
                output.push_str(&chunk);
                continue;
            }
            let open = chunk.as_bytes().get(1) != Some(&b'/');
            let rest = &chunk[if open { 1 } else { 2 }..];
            let tag = rest.split([' ', '>']).next().unwrap_or_default().to_owned();
            if !ignore {
                if open {
                    ignore = true;
                    ignore_tag = tag;
                }
            } else if !open && ignore_tag == tag {
                ignore = false;
                ignore_tag.clear();
            }
        } else if !ignore {
            chunk = replace_all(&p.trailing_newlines, &chunk, "") + "\n\n";
            chunk = replace_all(&p.double_br, &chunk, "\n\n");
            chunk = replace_all(&p.block_open, &chunk, "\n$1");
            chunk = replace_all(&p.block_close, &chunk, "$1\n\n");
            chunk = replace_all(&p.many_newlines, &chunk, "\n\n");
            chunk = replace_all(&p.edge_newlines, &chunk, "");
            chunk = format!(
                "<p>{}</p>\n",
                replace_all(&p.paragraphs, &chunk, "</p>\n<p>$1")
            );
            chunk = replace_all(&p.p_li, &chunk, "$1");
            chunk = replace_all(&p.p_blockquote, &chunk, "<blockquote$1><p>");
            chunk = chunk.replace("</blockquote></p>", "</p></blockquote>");
            chunk = replace_all(&p.empty_p, &chunk, "");
            chunk = replace_all(&p.p_block, &chunk, "$1");
            chunk = replace_all(&p.block_p, &chunk, "$1");
            chunk = replace_all(&p.newline_br, &chunk, "<br>\n");
            chunk = replace_all(&p.block_br, &chunk, "$1");
            chunk = replace_all(&p.br_close, &chunk, "$1");
            chunk = replace_all(&p.amp, &chunk, "&amp;$1");
        }
        output.push_str(&chunk);
    }
    output
}

/// `filter_protocols` of `core.services.yml`.
const FILTER_PROTOCOLS: &[&str] = &[
    "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
    "webcal", "rtsp",
];

struct UrlPatterns {
    full: Regex,
    email: Regex,
    partial: Regex,
    comment: Regex,
    comment_placeholder: Regex,
    tags: Regex,
    ignore_open: Regex,
}

static URL: LazyLock<UrlPatterns> = LazyLock::new(|| {
    let protocols = format!("{}:(?://)?", FILTER_PROTOCOLS.join(":(?://)?|"));
    let path_chars = r"[\p{L}\p{M}\p{N}!\*';:=\+,\.\$/%#\[\]\-_~@&]";
    let balanced = format!(r"\({path_chars}+\)");
    let ending = format!(r"[\p{{L}}\p{{M}}\p{{N}}:_+~#=/]|(?:{balanced})");
    let query_chars = r"[a-zA-Z0-9!?\*'@\(\);:&=\+\$/%#\[\]\-_\.,~|]";
    let query_ending = r"[a-zA-Z0-9_&=#/]";
    let path =
        format!(r"(?:(?:{path_chars}*(?:{balanced}{path_chars}*)*{ending})|(?:@{path_chars}+/))");
    let domain = r"(?:[\p{L}\p{M}\p{N}._+-]+\.)?[\p{L}\p{M}]{2,64}\b";
    let email_domain = r"(?:[\p{L}\p{M}\p{N}._+-]+\.)+[\p{L}\p{M}]{2,64}\b";
    let ip = r"(?:[0-9]{1,3}\.){3}[0-9]{1,3}";
    let auth = r"[\p{L}\p{M}\p{N}:%_+*~#?&=.,/;-]+@";
    let trail = format!(r"({path}*)?(\?{query_chars}*{query_ending})?");
    let url = format!(r"(?:{auth})?(?:{domain}|{ip})/?(?:{trail})?");
    UrlPatterns {
        full: re(&format!(r"((?:{protocols})(?:{url}))")),
        email: re(&format!(
            r"([\p{{L}}\p{{M}}\p{{N}}._+-]{{1,254}}@(?:{email_domain}))"
        )),
        partial: re(&format!(r"(www\.(?:{domain})/?(?:{trail})?)")),
        comment: re(r"(?s)<!--(.*?)-->"),
        comment_placeholder: re(r"<!--(.*?)-->"),
        tags: re(r"(?is)(<.+?>)"),
        ignore_open: re(r"(?i)<(a|script|style|code|pre)(?:\s|>)"),
    }
});

fn trim_url(url: &str, length: Option<i64>) -> String {
    match length {
        Some(l) => rupal_component::unicode::truncate(url, l, false, true, 1),
        None => url.to_owned(),
    }
}

fn link(href_prefix: &str, raw: &str, length: Option<i64>) -> String {
    let url = rupal_component::html::decode_entities(raw);
    let caption = rupal_component::html::escape(&trim_url(&url, length));
    format!(
        "<a href=\"{href_prefix}{}\">{caption}</a>",
        rupal_component::html::escape(&url)
    )
}

fn sha256_hex(data: &str) -> String {
    use sha2::Digest;
    let d = sha2::Sha256::digest(data.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// `FilterUrl::process()` with `filter_url_length` (`None`: no trimming).
pub fn url(text: &str, length: Option<i64>) -> String {
    let p = &*URL;
    let saved = text.to_owned();
    let mut text = text.to_owned();
    let tasks: [(&Regex, &str); 3] = [
        (&p.full, ""),
        (&p.email, "mailto:"),
        (&p.partial, "http://"),
    ];
    for (pattern, prefix) in tasks {
        let mut comments: Vec<(String, String)> = Vec::new();
        text = p
            .comment
            .replace_all(&text, |c: &Captures<'_, str>| {
                let content = c.get(1).map_or("", |m| m.as_str()).to_owned();
                let hash = sha256_hex(&content);
                comments.push((hash.clone(), content));
                format!("<!-- {hash} -->")
            })
            .into_owned();
        let chunks = split_with_delimiters(&p.tags, &text);
        let mut open_tag = String::new();
        let mut out = String::new();
        for (i, chunk) in chunks.iter().enumerate() {
            if i % 2 == 0 {
                if open_tag.is_empty() {
                    let replaced = pattern.replace_all(chunk, |c: &Captures<'_, str>| {
                        // Full and partial links use group 1, emails group 0
                        // (the same text here).
                        let raw = c.get(1).map_or("", |m| m.as_str());
                        link(prefix, raw, length)
                    });
                    out.push_str(&replaced);
                } else {
                    out.push_str(chunk);
                }
            } else {
                if open_tag.is_empty() {
                    if let Ok(Some(c)) = p.ignore_open.captures(chunk) {
                        open_tag = c.get(1).map_or("", |m| m.as_str()).to_owned();
                    }
                } else if chunk
                    .to_lowercase()
                    .contains(&format!("</{}>", open_tag.to_lowercase()))
                {
                    open_tag.clear();
                }
                out.push_str(chunk);
            }
        }
        text = p
            .comment_placeholder
            .replace_all(&out, |c: &Captures<'_, str>| {
                let hash = c.get(1).map_or("", |m| m.as_str()).trim().to_owned();
                let content = comments
                    .iter()
                    .find(|(h, _)| *h == hash)
                    .map(|(_, c)| c.clone())
                    .unwrap_or_default();
                format!("<!--{content}-->")
            })
            .into_owned();
    }
    if text.is_empty() { saved } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        let _ = (&*AUTOP, &*URL);
        let errors = PATTERN_ERRORS.lock().unwrap().clone();
        assert!(errors.is_empty(), "{errors:?}");
    }

    #[test]
    fn autop_paragraphs() {
        assert_eq!(autop("a\nb\n\nc"), "<p>a<br>\nb</p>\n<p>c</p>\n");
    }

    #[test]
    fn url_links() {
        assert_eq!(
            url("see www.example.com now", Some(72)),
            "see <a href=\"http://www.example.com\">www.example.com</a> now"
        );
    }
}
