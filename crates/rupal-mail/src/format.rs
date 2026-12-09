//! `MailFormatHelper::htmlToText()` and `wrapMail()`, byte-equal to PHP
//! (golden data: `tests/fixtures/mail_format.json`).
//!
//! The PCRE patterns of the PHP class are small scanners here: the
//! conditional pattern `(?(?<!^--) +\n|  +\n)` and the atomic groups have no
//! `regex` crate equivalent.

use rupal_component::url_helper::AllowedProtocols;

/// The global `$base_url` and `$base_path` (footnote URLs of root-relative
/// links).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailBase {
    /// `$base_url` (`http://example.com`, no trailing slash).
    pub base_url: String,
    /// `$base_path` (`/`).
    pub base_path: String,
}

/// The tags that `htmlToText()` supports.
pub const SUPPORTED_TAGS: &[&str] = &[
    "a",
    "em",
    "i",
    "strong",
    "b",
    "br",
    "p",
    "blockquote",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
];

/// `Settings::get('mail_line_endings', PHP_EOL)` on Linux.
const LINE_ENDINGS: &str = "\n";

/// PHP `wordwrap($text, $width, $break, $cut)` (`php_wordwrap` of
/// `ext/standard/string.c`, both branches). `width` must be > 0 when `cut`.
pub fn wordwrap(text: &[u8], width: usize, brk: &[u8], cut: bool) -> Vec<u8> {
    if text.is_empty() || brk.is_empty() {
        return text.to_vec();
    }
    let len = text.len();
    if brk.len() == 1 && !cut {
        let mut out = text.to_vec();
        let (mut laststart, mut lastspace) = (0usize, 0usize);
        for current in 0..len {
            if text[current] == brk[0] {
                laststart = current + 1;
                lastspace = current + 1;
            } else if text[current] == b' ' {
                if current - laststart >= width {
                    out[current] = brk[0];
                    laststart = current + 1;
                }
                lastspace = current;
            } else if current - laststart >= width && laststart != lastspace {
                out[lastspace] = brk[0];
                laststart = lastspace + 1;
            }
        }
        return out;
    }
    let mut out = Vec::with_capacity(len + len / width.max(1) * brk.len());
    let (mut laststart, mut lastspace) = (0usize, 0usize);
    let mut current = 0usize;
    while current < len {
        if text[current] == brk[0] && current + brk.len() < len && text[current..].starts_with(brk)
        {
            out.extend_from_slice(&text[laststart..current + brk.len()]);
            current += brk.len() - 1;
            laststart = current + 1;
            lastspace = current + 1;
        } else if text[current] == b' ' {
            if current - laststart >= width {
                out.extend_from_slice(&text[laststart..current]);
                out.extend_from_slice(brk);
                laststart = current + 1;
            }
            lastspace = current;
        } else if current - laststart >= width && cut && laststart >= lastspace {
            out.extend_from_slice(&text[laststart..current]);
            out.extend_from_slice(brk);
            laststart = current;
            lastspace = current;
        } else if current - laststart >= width && laststart < lastspace {
            out.extend_from_slice(&text[laststart..lastspace]);
            out.extend_from_slice(brk);
            lastspace += 1;
            laststart = lastspace;
        }
        current += 1;
    }
    if laststart != current {
        out.extend_from_slice(&text[laststart..current]);
    }
    out
}

/// `htmlToTextClean()`: every character but `>` becomes a space.
fn clean(indent: &[u8]) -> Vec<u8> {
    indent
        .iter()
        .map(|&c| if c == b'>' { b'>' } else { b' ' })
        .collect()
}

/// `wrapMailLine()`.
fn wrap_line(line: &[u8], soft: bool, length: usize) -> Vec<u8> {
    const MIME: &[&str] = &[
        "Content-Type",
        "Content-Transfer-Encoding",
        "Content-Disposition",
        "Content-Description",
    ];
    let is_mime = MIME
        .iter()
        .any(|h| line.starts_with(format!("{h}: ").as_bytes()));
    let mut line = line.to_vec();
    if !is_mime {
        let brk: &[u8] = if soft { b"  \n" } else { b"\n" };
        line = wordwrap(&line, 77usize.saturating_sub(length), brk, false);
    }
    let brk: &[u8] = if soft { b" \n" } else { b"\n" };
    wordwrap(&line, 996usize.saturating_sub(length), brk, true)
}

/// `preg_replace('/(?(?<!^--) +\n|  +\n)/m', "\n", $text)`: trailing
/// spaces end a line, except one space after a `--` signature marker.
fn remove_trailing_spaces(t: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        if t[i] == b' ' {
            let after_sig = i >= 2 && &t[i - 2..i] == b"--" && (i == 2 || t[i - 3] == b'\n');
            let min = if after_sig { 2 } else { 1 };
            let mut j = i;
            while j < t.len() && t[j] == b' ' {
                j += 1;
            }
            if j - i >= min && j < t.len() && t[j] == b'\n' {
                out.push(b'\n');
                i = j + 1;
                continue;
            }
        }
        out.push(t[i]);
        i += 1;
    }
    out
}

/// The start offsets of lines for PCRE `^` with `/m`: 0 and after each
/// newline that is not the last byte.
fn line_starts(t: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, &c) in t.iter().enumerate() {
        if c == b'\n' && i + 1 < t.len() {
            starts.push(i + 1);
        }
    }
    starts
}

/// `MailFormatHelper::wrapMail($text, $indent)` on bytes.
pub fn wrap_mail_bytes(text: &[u8], indent: &[u8]) -> Vec<u8> {
    let text: Vec<u8> = text.iter().copied().filter(|&c| c != b'\r').collect();
    let clean_indent = clean(indent);
    let soft = !clean_indent.contains(&b' ');
    let mut text = if text.contains(&b'\n') {
        let t = remove_trailing_spaces(&text);
        let lines: Vec<Vec<u8>> = t
            .split(|&c| c == b'\n')
            .map(|l| wrap_line(l, soft, indent.len()))
            .collect();
        lines.join(&b'\n')
    } else {
        wrap_line(&text, soft, indent.len())
    };
    // preg_replace('/^ +\n/m', "\n", $text)
    {
        let mut out = Vec::with_capacity(text.len());
        let starts = line_starts(&text);
        let mut i = 0;
        while i < text.len() {
            if starts.binary_search(&i).is_ok() && text[i] == b' ' {
                let mut j = i;
                while j < text.len() && text[j] == b' ' {
                    j += 1;
                }
                if j < text.len() && text[j] == b'\n' {
                    out.push(b'\n');
                    i = j + 1;
                    continue;
                }
            }
            out.push(text[i]);
            i += 1;
        }
        text = out;
    }
    // preg_replace('/^(>| |From)/m', ' $1', $text)
    let starts = line_starts(&text);
    let mut stuffed = Vec::with_capacity(text.len() + 8);
    for (i, &c) in text.iter().enumerate() {
        if starts.binary_search(&i).is_ok()
            && (c == b'>' || c == b' ' || text[i..].starts_with(b"From"))
        {
            stuffed.push(b' ');
        }
        stuffed.push(c);
    }
    // $indent . substr(preg_replace('/^/m', $clean_indent, $text), strlen($indent))
    let starts = line_starts(&stuffed);
    let mut indented = Vec::with_capacity(stuffed.len() + starts.len() * clean_indent.len());
    for (i, &c) in stuffed.iter().enumerate() {
        if starts.binary_search(&i).is_ok() {
            indented.extend_from_slice(&clean_indent);
        }
        indented.push(c);
    }
    if stuffed.is_empty() {
        indented.extend_from_slice(&clean_indent);
    }
    let mut out = indent.to_vec();
    out.extend_from_slice(indented.get(indent.len()..).unwrap_or_default());
    out
}

/// `MailFormatHelper::wrapMail($text, $indent)`.
pub fn wrap_mail(text: &str, indent: &str) -> String {
    String::from_utf8_lossy(&wrap_mail_bytes(text.as_bytes(), indent.as_bytes())).into_owned()
}

/// Replaces `<em>`, `</i class=...>` (or `strong`/`b`) tags with `mark`:
/// `!</?(em|i)((?> +)[^>]*)?>!i`.
fn replace_inline(s: &str, names: &[&str], mark: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        if b[i] == b'<' {
            let mut j = i + 1;
            if b.get(j) == Some(&b'/') {
                j += 1;
            }
            let mut matched = None;
            for name in names {
                let n = name.len();
                if b.len() >= j + n && b[j..j + n].eq_ignore_ascii_case(name.as_bytes()) {
                    let k = j + n;
                    if b.get(k) == Some(&b'>') {
                        matched = Some(k + 1);
                    } else if b.get(k) == Some(&b' ') {
                        // Atomic spaces, then [^>]* and '>'.
                        let mut m = k;
                        while m < b.len() && b[m] != b'>' {
                            m += 1;
                        }
                        if m < b.len() {
                            matched = Some(m + 1);
                        }
                    }
                    if matched.is_some() {
                        break;
                    }
                }
            }
            if let Some(end) = matched {
                out.push_str(&s[copied..i]);
                out.push_str(mark);
                i = end;
                copied = end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&s[copied..]);
    out
}

fn find_ci(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| p + from)
}

/// `preg_replace_callback('@(<a[^>]+?href="([^"]*)"[^>]*?>([^<]*)</a>)@i', ...)`
/// with `htmlToMailUrls()`: link text plus `[n]`, the URLs in order.
fn replace_links(s: &str, base: &MailBase, urls: &mut Vec<String>) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut copied = 0;
    while i + 2 <= b.len() {
        if b[i] == b'<'
            && b[i + 1].eq_ignore_ascii_case(&b'a')
            && let Some((end, url, label)) = match_link(b, i)
        {
            {
                out.push_str(&s[copied..i]);
                let url = String::from_utf8_lossy(url).into_owned();
                let absolute = match url.find("://") {
                    Some(p) if p > 0 => url,
                    _ => match url.strip_prefix(base.base_path.as_str()) {
                        Some(rest) if !base.base_path.is_empty() => {
                            format!("{}/{rest}", base.base_url)
                        }
                        _ => url,
                    },
                };
                urls.push(absolute);
                let label: Vec<u8> = label
                    .iter()
                    .copied()
                    .filter(|&c| c != b'\n' && c != b'\r')
                    .collect();
                out.push_str(&String::from_utf8_lossy(&label));
                out.push_str(&format!(" [{}]", urls.len()));
                i = end;
                copied = end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&s[copied..]);
    out
}

/// One link match at `i` (`<a` already checked): end offset, URL, label.
fn match_link(b: &[u8], i: usize) -> Option<(usize, &[u8], &[u8])> {
    // `[^>]+?` before `href="`: at least one byte, no '>'.
    let first_gt = b[i + 2..]
        .iter()
        .position(|&c| c == b'>')
        .map(|p| p + i + 2);
    let limit = first_gt.unwrap_or(b.len());
    let mut from = i + 3;
    while let Some(h) = find_ci(b, from, b"href=\"") {
        if h >= limit {
            return None;
        }
        let v = h + 6;
        let q = v + b[v..].iter().position(|&c| c == b'"')?;
        // `[^>]*?>`
        let gt = q + 1 + b[q + 1..].iter().position(|&c| c == b'>')?;
        let lt = gt
            + 1
            + b[gt + 1..]
                .iter()
                .position(|&c| c == b'<')
                .unwrap_or(b.len() - gt - 1);
        if b.len() >= lt + 4 && b[lt..lt + 4].eq_ignore_ascii_case(b"</a>") {
            return Some((lt + 4, &b[v..q], &b[gt + 1..lt]));
        }
        from = h + 1;
    }
    None
}

/// `htmlToTextPad()`.
fn pad(text: &[u8], pad: u8, prefix: &[u8]) -> Vec<u8> {
    let text = &text[..text.len().saturating_sub(1)];
    let p: i64 = text
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(-1, |p| i64::try_from(p).unwrap_or(0));
    let len = i64::try_from(text.len()).unwrap_or(0);
    let prefix_len = i64::try_from(prefix.len()).unwrap_or(0);
    let n = (79 - (len - p) - prefix_len).max(0);
    let mut out = text.to_vec();
    out.extend_from_slice(prefix);
    out.extend(std::iter::repeat_n(pad, usize::try_from(n).unwrap_or(0)));
    out.push(b'\n');
    out
}

/// PHP `trim()` characters.
fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// The list markers of `htmlToText()`: `*` or the next number.
#[derive(Debug, Clone, Copy)]
enum ListMarker {
    Bullet,
    Number(i64),
}

/// `MailFormatHelper::htmlToText($string, $allowed_tags)`.
pub fn html_to_text(
    string: &str,
    allowed_tags: Option<&[&str]>,
    base: &MailBase,
    protocols: &AllowedProtocols,
) -> String {
    let allowed: Vec<&str> = match allowed_tags {
        Some(list) => SUPPORTED_TAGS
            .iter()
            .copied()
            .filter(|t| list.contains(t))
            .collect(),
        None => SUPPORTED_TAGS.to_vec(),
    };
    let filtered = rupal_component::xss::filter(string, Some(&allowed), protocols);
    let mut s = rupal_component::html::normalize(&filtered);
    s = replace_inline(&s, &["em", "i"], "/");
    s = replace_inline(&s, &["strong", "b"], "*");
    let mut urls = Vec::new();
    s = replace_links(&s, base, &mut urls);
    let mut footnotes = String::new();
    if !urls.is_empty() {
        footnotes.push('\n');
        for (i, url) in urls.iter().enumerate() {
            footnotes.push_str(&format!("[{}] {url}\n", i + 1));
        }
    }

    let mut output: Vec<u8> = Vec::new();
    let mut indent: Vec<Vec<u8>> = Vec::new();
    let mut lists: Vec<ListMarker> = Vec::new();
    for (is_tag, value) in split_tags(&s) {
        let mut chunk: Option<String> = None;
        if is_tag {
            let lower = value.to_ascii_lowercase();
            let tagname = lower.split(' ').next().unwrap_or_default();
            match tagname {
                "ul" => lists.insert(0, ListMarker::Bullet),
                "ol" => lists.insert(0, ListMarker::Number(1)),
                "/ul" | "/ol" => {
                    if !lists.is_empty() {
                        lists.remove(0);
                    }
                    chunk = Some(String::new());
                }
                "blockquote" => indent.push(if lists.is_empty() {
                    b">".to_vec()
                } else {
                    b" \"".to_vec()
                }),
                "li" => {
                    let marker = match lists.first_mut() {
                        Some(ListMarker::Number(n)) => {
                            let m = format!(" {n}) ");
                            *n += 1;
                            m
                        }
                        _ => " * ".to_owned(),
                    };
                    indent.push(marker.into_bytes());
                }
                "dd" => indent.push(b"    ".to_vec()),
                "h3" => indent.push(b".... ".to_vec()),
                "h4" => indent.push(b".. ".to_vec()),
                "/blockquote" | "/li" | "/dd" => {
                    if tagname == "/blockquote" && !lists.is_empty() {
                        let keep = output
                            .iter()
                            .rposition(|c| !matches!(c, b'>' | b' ' | b'\n'))
                            .map_or(0, |p| p + 1);
                        output.truncate(keep);
                        output.extend_from_slice(b"\"\n");
                        chunk = Some(String::new());
                    }
                    indent.pop();
                }
                "/h3" | "/h4" | "/h5" | "/h6" => {
                    if matches!(tagname, "/h3" | "/h4") {
                        indent.pop();
                    }
                    chunk = Some(String::new());
                }
                "h1" => indent.push(b"======== ".to_vec()),
                "h2" => indent.push(b"-------- ".to_vec()),
                "/h1" | "/h2" => {
                    output = pad(&output, if tagname == "/h1" { b'=' } else { b'-' }, b" ");
                    indent.pop();
                    chunk = Some(String::new());
                }
                "hr" => {
                    output.extend_from_slice(&wrap_mail_bytes(b"", &indent.concat()));
                    output.push(b'\n');
                    output = pad(&output, b'-', b"");
                }
                "/p" | "/dl" => chunk = Some(String::new()),
                _ => {}
            }
        } else {
            let decoded = rupal_component::html::decode_entities(value);
            let v = php_trim(&decoded);
            if !v.is_empty() {
                chunk = Some(v.to_owned());
            }
        }
        if let Some(chunk) = chunk {
            output.extend_from_slice(&wrap_mail_bytes(chunk.as_bytes(), &indent.concat()));
            output.extend_from_slice(LINE_ENDINGS.as_bytes());
            indent = indent.iter().map(|i| clean(i)).collect();
        }
    }
    let mut text = String::from_utf8_lossy(&output).into_owned();
    text.push_str(&footnotes);
    text
}

/// `preg_split('/<([^>]+?)>/', $s, -1, PREG_SPLIT_DELIM_CAPTURE)`: text and
/// tag contents, alternating, starting and ending with text.
fn split_tags(s: &str) -> Vec<(bool, &str)> {
    let b = s.as_bytes();
    let mut parts = Vec::new();
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if b[i] == b'<'
            && let Some(p) = b[i + 1..].iter().position(|&c| c == b'>')
            && p > 0
        {
            let gt = i + 1 + p;
            parts.push((false, &s[last..i]));
            parts.push((true, &s[i + 1..gt]));
            i = gt + 1;
            last = i;
            continue;
        }
        i += 1;
    }
    parts.push((false, &s[last..]));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wordwrap_like_php() {
        assert_eq!(
            wordwrap(b"The quick brown fox", 10, b"\n", false),
            b"The quick\nbrown fox"
        );
        assert_eq!(
            wordwrap(b"A very long woooooooooooord.", 8, b"\n", true),
            b"A very\nlong\nwooooooo\nooooord."
        );
        assert_eq!(
            wordwrap(b"A very long woooooooooooord.", 8, b"  \n", false),
            b"A very  \nlong  \nwoooooooooooord."
        );
    }
}
