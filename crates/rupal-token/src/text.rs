//! `PlainTextOutput::renderFromHtml()` and PHP `strip_tags()`.

/// PHP `strip_tags($s)` without allowed tags: the common states of
/// `php_strip_tags_ex()` (tags with quoted attribute values, comments,
/// `<` followed by whitespace kept as text).
pub fn strip_tags(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c != b'<' {
            out.push(c);
            i += 1;
            continue;
        }
        // '<' then whitespace (or end): literal text.
        match b.get(i + 1) {
            None => {
                i += 1;
                continue;
            }
            Some(n) if n.is_ascii_whitespace() => {
                out.push(c);
                i += 1;
                continue;
            }
            _ => {}
        }
        // Comment.
        if b[i..].starts_with(b"<!--") {
            match find(b, i + 4, b"-->") {
                Some(end) => i = end + 3,
                None => i = b.len(),
            }
            continue;
        }
        // A tag: up to the '>' outside quotes, nested '<' counted.
        let mut j = i + 1;
        let mut depth = 1usize;
        let mut quote: Option<u8> = None;
        while j < b.len() {
            let d = b[j];
            match quote {
                Some(q) if d == q => quote = None,
                Some(_) => {}
                None => match d {
                    b'"' | b'\'' => quote = Some(d),
                    b'<' => depth += 1,
                    b'>' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                },
            }
            j += 1;
        }
        i = j + 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// `PlainTextOutput::renderFromHtml()`: `Html::decodeEntities(strip_tags())`.
pub fn render_from_html(s: &str) -> String {
    rupal_component::html::decode_entities(&strip_tags(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip() {
        assert_eq!(strip_tags("<p>a <b class=\"x>\">b</b></p>"), "a b");
        assert_eq!(strip_tags("a < b <!-- c --> d"), "a < b  d");
        assert_eq!(render_from_html("Tom &amp; <em>Jerry</em>"), "Tom & Jerry");
    }
}
