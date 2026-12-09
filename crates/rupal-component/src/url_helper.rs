//! Port of `Drupal\Component\Utility\UrlHelper`.
//!
//! PHP keeps the allowed protocols in a static property
//! (`UrlHelper::setAllowedProtocols()`). Rupal passes an explicit
//! [`AllowedProtocols`] value. Query arrays are [`PhpArray`].

use std::io::Write;
use std::sync::LazyLock;

use base64::Engine;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use regex::bytes::Regex;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::html;
use crate::php;

/// The protocols that [`strip_dangerous_protocols`] keeps.
///
/// Entries are compared with the ASCII-lowercased protocol of the URI, as in
/// PHP: an entry with uppercase letters never matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedProtocols(Vec<String>);

impl AllowedProtocols {
    /// A list of protocols, for example from the `system.filter:protocols` config.
    pub fn new<I, S>(protocols: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self(protocols.into_iter().map(Into::into).collect())
    }

    /// `UrlHelper::getAllowedProtocols()`.
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }

    fn allows(&self, protocol: &str) -> bool {
        self.0.iter().any(|p| p == protocol)
    }
}

impl Default for AllowedProtocols {
    /// The PHP default before `setAllowedProtocols()`: `http`, `https`.
    fn default() -> Self {
        Self::new(["http", "https"])
    }
}

/// `UrlHelper::buildQuery()`: a query string from a (nested) query array.
pub fn build_query(query: &PhpArray) -> String {
    build_query_with_parent(query, "")
}

/// PHP `$parent ? ... : ...`: the strings `""` and `"0"` are false.
fn truthy(s: &str) -> bool {
    !s.is_empty() && s != "0"
}

fn build_query_with_parent(query: &PhpArray, parent: &str) -> String {
    let mut params = Vec::with_capacity(query.len());
    for (key, value) in query.iter() {
        let key_bytes = key.to_php_string();
        let key = if truthy(parent) {
            let mut bracketed = b"[".to_vec();
            bracketed.extend_from_slice(&key_bytes);
            bracketed.push(b']');
            format!("{parent}{}", php::rawurlencode(&bracketed))
        } else {
            php::rawurlencode(&key_bytes)
        };
        match value {
            Value::Array(child) => params.push(build_query_with_parent(child, &key)),
            Value::Null => params.push(key),
            other => {
                let text = php::to_php_string(other).unwrap_or_default();
                params.push(format!(
                    "{key}={}",
                    php::rawurlencode(&text).replace("%2F", "/")
                ));
            }
        }
    }
    params.join("&")
}

/// `UrlHelper::compressQueryParameter()`: zlib (`gzcompress()`, level 6),
/// then base64url without padding.
pub fn compress_query_parameter(data: &[u8]) -> String {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing to a Vec cannot fail.
    let compressed = encoder
        .write_all(data)
        .and_then(|()| encoder.finish())
        .unwrap_or_default();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(compressed)
}

/// The `$max_length` that `uncompressQueryParameter()` passes to `gzuncompress()`.
const GZUNCOMPRESS_LIMIT: usize = 10000;

/// `UrlHelper::uncompressQueryParameter()`: the inverse of
/// [`compress_query_parameter`]. Returns the input bytes unchanged when the
/// input is not valid compressed data or inflates to more than 10000 bytes.
pub fn uncompress_query_parameter(compressed: &str) -> Vec<u8> {
    let standard = compressed.replace('-', "+").replace('_', "/");
    let bytes = php_base64_decode(standard.as_bytes());
    match zlib_inflate(&bytes, GZUNCOMPRESS_LIMIT) {
        Some(out) => out,
        None => compressed.as_bytes().to_vec(),
    }
}

/// PHP `base64_decode($s)` (not strict): skips `=` and bytes outside the
/// alphabet, drops incomplete bits at the end.
fn php_base64_decode(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &b in s {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    out
}

/// `gzuncompress($data, $max_length)` (`php_zlib_inflate_rounds()` in
/// `ext/zlib/zlib.c`). `None` where PHP returns false.
///
/// PHP inflates in at most 100 rounds. The buffer starts at
/// `min($max_length, strlen($data))` bytes and grows by 1/8 + 1 per round;
/// `$max_length` is checked only before a round, against the bytes already
/// written. zlib fills each buffer before it starts the next round, so the
/// data is accepted when it ends within the last round that may start. The
/// result can be a little longer than `max_length` (10001 bytes pass with a
/// limit of 10000).
fn zlib_inflate(data: &[u8], max_length: usize) -> Option<Vec<u8>> {
    let mut allowed = if max_length > 0 && max_length < data.len() {
        max_length
    } else {
        data.len()
    };
    for _round in 1..100 {
        if allowed >= max_length {
            break;
        }
        allowed += (allowed >> 3) + 1;
    }
    let mut z = flate2::Decompress::new(true);
    // Room past `allowed` so that a longer stream is seen as too long, not as
    // a full buffer.
    let mut out = Vec::with_capacity(allowed + 64);
    let status = z
        .decompress_vec(data, &mut out, flate2::FlushDecompress::Finish)
        .ok()?;
    match status {
        flate2::Status::StreamEnd if out.len() <= allowed => Some(out),
        _ => None,
    }
}

/// `UrlHelper::filterQueryParameters()`: removes the keys in `exclude`
/// (`a[b]` notation for nested keys).
pub fn filter_query_parameters(query: &PhpArray, exclude: &[&str]) -> PhpArray {
    // PHP flips `$exclude` (values become keys) when `$parent` is false, and
    // `$parent` "0" is false: a nested call can flip it back. Keep the PHP
    // array shape to reproduce that.
    let exclude: Vec<(ArrayKey, ArrayKey)> = exclude
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                ArrayKey::Int(i64::try_from(i).unwrap_or(i64::MAX)),
                ArrayKey::str(s),
            )
        })
        .collect();
    filter_query_with_parent(query, exclude, "")
}

fn array_flip(a: &[(ArrayKey, ArrayKey)]) -> Vec<(ArrayKey, ArrayKey)> {
    let mut out: Vec<(ArrayKey, ArrayKey)> = Vec::with_capacity(a.len());
    for (k, v) in a {
        let new_key = match v {
            ArrayKey::Str(s) => ArrayKey::php(s),
            ArrayKey::Int(i) => ArrayKey::Int(*i),
        };
        match out.iter_mut().find(|(nk, _)| *nk == new_key) {
            Some(slot) => slot.1 = k.clone(),
            None => out.push((new_key, k.clone())),
        }
    }
    out
}

fn filter_query_with_parent(
    query: &PhpArray,
    exclude: Vec<(ArrayKey, ArrayKey)>,
    parent: &str,
) -> PhpArray {
    if exclude.is_empty() {
        return query.clone();
    }
    let exclude = if truthy(parent) {
        exclude
    } else {
        array_flip(&exclude)
    };
    let mut params = PhpArray::new();
    for (key, value) in query.iter() {
        let key_text = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        let string_key = if truthy(parent) {
            ArrayKey::php(format!("{parent}[{key_text}]").as_bytes())
        } else {
            key.clone()
        };
        if exclude.iter().any(|(k, _)| *k == string_key) {
            continue;
        }
        let string_key_text = String::from_utf8_lossy(&string_key.to_php_string()).into_owned();
        match value {
            Value::Array(child) => params.insert(
                key.clone(),
                Value::Array(filter_query_with_parent(
                    child,
                    exclude.clone(),
                    &string_key_text,
                )),
            ),
            other => params.insert(key.clone(), other.clone()),
        }
    }
    params
}

/// The result of [`parse`].
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedUrl {
    /// The path (the full URL before `?` for external URLs). `None` for an
    /// external URL without a path, like `http://`.
    pub path: Option<String>,
    /// The query parameters (PHP `parse_str()`).
    pub query: PhpArray,
    /// The fragment, or an empty string.
    pub fragment: String,
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `UrlHelper::parse()`: splits a URL into path, query and fragment.
pub fn parse(url: &str) -> ParsedUrl {
    let mut out = ParsedUrl {
        path: None,
        query: PhpArray::new(),
        fragment: String::new(),
    };
    let scheme = url.find("://");
    let query = url.find('?');
    let fragment = url.find('#');
    let external = match scheme {
        Some(s) => query.is_none_or(|q| s < q) && fragment.is_none_or(|f| s < f),
        None => false,
    };
    if external {
        let mut rest = url;
        if let Some((before, frag)) = url.split_once('#') {
            rest = before;
            out.fragment = frag.to_owned();
        }
        let (before_query, query) = match rest.split_once('?') {
            Some((b, q)) => (b, Some(q)),
            None => (rest, None),
        };
        let path = before_query.split_once("://").map_or("", |(_, p)| p);
        if !path.is_empty() {
            out.path = Some(before_query.to_owned());
        }
        if let Some(q) = query {
            out.query = php::parse_str(q.as_bytes());
        }
    } else {
        // parse_url() does not support relative URLs: make it absolute.
        let absolute = format!("https://example.com/{url}");
        if let Some(parts) = php::parse_url(absolute.as_bytes()) {
            let path = parts.path.unwrap_or_default();
            out.path = Some(lossy(path.get(1..).unwrap_or_default()));
            if let Some(q) = parts.query {
                out.query = php::parse_str(&q);
            }
            if let Some(f) = parts.fragment {
                out.fragment = lossy(&f);
            }
        }
    }
    out
}

/// `UrlHelper::encodePath()`: `rawurlencode()`, but keeps `/`.
pub fn encode_path(path: &str) -> String {
    php::rawurlencode(path.as_bytes()).replace("%2F", "/")
}

/// `^\p{C}`: a leading control, format, unassigned, private-use or
/// surrogate character.
fn starts_with_other(s: &str) -> bool {
    static RE: LazyLock<Option<regex::Regex>> = LazyLock::new(|| regex::Regex::new(r"^\p{C}").ok());
    RE.as_ref().is_some_and(|re| re.is_match(s))
}

/// `UrlHelper::isExternal()`.
pub fn is_external(path: &str, protocols: &AllowedProtocols) -> bool {
    let colon = path.find(':');
    let path = path.replace('\\', "/");
    if path.starts_with("//") || starts_with_other(&path) {
        return true;
    }
    match colon {
        Some(c) => {
            !path[..c].contains(['/', '?', '#'])
                && strip_dangerous_protocols(&path, protocols) == path
        }
        None => false,
    }
}

/// The error of [`external_is_local`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotAbsoluteUrl;

impl std::fmt::Display for NotAbsoluteUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("A path was passed when a fully qualified domain was expected.")
    }
}

impl std::error::Error for NotAbsoluteUrl {}

/// PHP `empty()` for a string: `""` and `"0"`.
fn empty(s: Option<&[u8]>) -> bool {
    matches!(s, None | Some(b"") | Some(b"0"))
}

/// `UrlHelper::externalIsLocal()`: whether `url` points into `base_url`.
/// PHP throws `InvalidArgumentException` where this returns [`NotAbsoluteUrl`].
pub fn external_is_local(url: &str, base_url: &str) -> Result<bool, NotAbsoluteUrl> {
    let url = url.replace('\\', "/");
    if starts_with_other(&url) {
        return Ok(false);
    }
    let url_parts = php::parse_url(url.as_bytes()).unwrap_or_default();
    let base_parts = php::parse_url(base_url.as_bytes()).unwrap_or_default();
    if empty(base_parts.host.as_deref()) || empty(url_parts.host.as_deref()) {
        return Err(NotAbsoluteUrl);
    }
    let url_host = url_parts.host.unwrap_or_default();
    let base_host = base_parts.host.unwrap_or_default();
    let same_host = php::loose_str_eq(&url_host, &base_host);
    match (url_parts.path, base_parts.path) {
        (Some(path), Some(base_path)) => Ok(same_host
            && path.len() >= base_path.len()
            && path[..base_path.len()].eq_ignore_ascii_case(&base_path)),
        (_, base_path) => Ok(base_path.is_none_or(|p| p == b"/") && same_host),
    }
}

/// `UrlHelper::filterBadProtocol()`: decodes entities, strips dangerous
/// protocols, escapes for HTML.
pub fn filter_bad_protocol(string: &str, protocols: &AllowedProtocols) -> String {
    let decoded = html::decode_entities(string);
    html::escape(&strip_dangerous_protocols(&decoded, protocols))
}

/// `UrlHelper::stripDangerousProtocols()`: removes protocols that are not in
/// `protocols`, repeatedly (`javascript:javascript:x` gives `x`).
pub fn strip_dangerous_protocols(uri: &str, protocols: &AllowedProtocols) -> String {
    let mut uri = uri;
    loop {
        let before = uri;
        if let Some(colon) = uri.find(':')
            && colon > 0
        {
            let protocol = &uri[..colon];
            if protocol.contains(['/', '?', '#']) {
                break;
            }
            if !protocols.allows(&protocol.to_ascii_lowercase()) {
                uri = &uri[colon + 1..];
            }
        }
        if before == uri {
            break;
        }
    }
    uri.to_owned()
}

static VALID_RELATIVE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i-u)\A(?:[\w#!:.?+=&@$'~*,;/()\[\]\-]|%[0-9a-f]{2})+\z").ok());

static VALID_ABSOLUTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i-u)\A(?:ftp|https?|feed)://",
        r"(?:(?:(?:[\w.\-+!$&'()*+,;=]|%[0-9a-f]{2})+:)*(?:[\w.\-+%!$&'()*+,;=]|%[0-9a-f]{2})+@)?",
        r"(?:(?:[a-z0-9\-.]|%[0-9a-f]{2})+|(?:\[(?:[0-9a-f]{0,4}:)*(?:[0-9a-f]{0,4})\]))",
        r"(?::[0-9]+)?",
        r"(?:[/|?](?:[\w#!:.?+=&@$'~*,;/()\[\]\-]|%[0-9a-f]{2})*)?\z",
    ))
    .ok()
});

/// `UrlHelper::isValid()`: checks the characters of a URL (not its existence).
pub fn is_valid(url: &str, absolute: bool) -> bool {
    // PCRE `$` also matches before a final newline; the patterns cannot match
    // a newline, so test the URL without one final "\n" against `\z`.
    let subject = url.strip_suffix('\n').unwrap_or(url).as_bytes();
    let re = if absolute {
        &VALID_ABSOLUTE
    } else {
        &VALID_RELATIVE
    };
    re.as_ref().is_some_and(|re| re.is_match(subject))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regexes_compile() {
        assert!(VALID_RELATIVE.is_some());
        assert!(VALID_ABSOLUTE.is_some());
        assert!(is_valid("http://example.com/x?y=1", true));
    }

    #[test]
    fn base64_is_lenient() {
        assert_eq!(php_base64_decode(b"YW!J=j"), b"abc");
    }

    #[test]
    fn compress_round_trip() {
        let c = compress_query_parameter(b"core/drupal,system/base");
        assert_eq!(uncompress_query_parameter(&c), b"core/drupal,system/base");
    }
}
