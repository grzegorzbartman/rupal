//! PHP path functions with PHP behavior on Unix (`dirname()`, `basename()`).

/// PHP `dirname()` (one level, `/` separator).
pub fn dirname(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let b = path.as_bytes();
    let mut end = b.len();
    while end > 0 && b[end - 1] == b'/' {
        end -= 1;
    }
    if end == 0 {
        return "/".to_owned();
    }
    while end > 0 && b[end - 1] != b'/' {
        end -= 1;
    }
    if end == 0 {
        return ".".to_owned();
    }
    while end > 0 && b[end - 1] == b'/' {
        end -= 1;
    }
    if end == 0 {
        return "/".to_owned();
    }
    path[..end].to_owned()
}

/// PHP `basename()` without suffix: the part after the last `/`, trailing
/// slashes removed.
pub fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(i) => &trimmed[i + 1..],
        None => trimmed,
    }
}

/// [`basename`] for bytes.
pub fn basename_bytes(path: &[u8]) -> &[u8] {
    let mut end = path.len();
    while end > 0 && path[end - 1] == b'/' {
        end -= 1;
    }
    let trimmed = &path[..end];
    match trimmed.iter().rposition(|&b| b == b'/') {
        Some(i) => &trimmed[i + 1..],
        None => trimmed,
    }
}

/// PHP `trim($s, $chars)` for ASCII characters.
pub fn trim_chars<'a>(s: &'a str, chars: &[char]) -> &'a str {
    s.trim_matches(|c| chars.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirname_is_php_dirname() {
        for (input, out) in [
            ("", ""),
            ("/", "/"),
            ("//", "/"),
            ("a", "."),
            ("a/", "."),
            ("/a", "/"),
            ("/a/", "/"),
            ("a/b", "a"),
            ("a//b//", "a"),
            ("/var/x/y", "/var/x"),
            ("a\\b", "."),
        ] {
            assert_eq!(dirname(input), out, "{input}");
        }
    }

    #[test]
    fn basename_is_php_basename() {
        for (input, out) in [
            ("", ""),
            ("/", ""),
            ("a/b/", "b"),
            ("public://", "public:"),
            ("x.txt", "x.txt"),
        ] {
            assert_eq!(basename(input), out, "{input}");
        }
    }
}
