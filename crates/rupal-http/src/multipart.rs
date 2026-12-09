//! `multipart/form-data` request bodies (PHP's `rfc1867.c`): form fields go into `$_POST` with PHP's variable rules, files into
//! `$_FILES` (here [`UploadedFiles`]) with PHP's error codes and limits.
//!
//! Limits are the `php.ini` values of [`UploadLimits`]:
//! - a body larger than `post_max_size` is not read at all: PHP warns
//!   "PHP Request Startup: POST Content-Length of N bytes exceeds the limit of
//!   M bytes" and leaves `$_POST` and `$_FILES` empty, so Drupal renders the
//!   form as if it was not submitted (the caller checks this, see
//!   [`exceeds_post_max_size`]);
//! - a file larger than `upload_max_filesize` gets `UPLOAD_ERR_INI_SIZE`;
//! - a file larger than a preceding `MAX_FILE_SIZE` field gets
//!   `UPLOAD_ERR_FORM_SIZE`;
//! - an empty file input (`filename=""`) gets `UPLOAD_ERR_NO_FILE`;
//! - files after the first `max_file_uploads` are dropped (with a warning).

use rupal_file::uploaded::{UploadError, UploadedFile, UploadedFiles};
use rupal_kernel::UploadLimits;
use rupal_php_compat::{PhpArray, Value};
use std::path::Path;

/// A file part of the body, before it is written to a temporary file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePart {
    /// The form field name (`files[user_picture_0]`).
    pub name: Vec<u8>,
    /// The file name without directories.
    pub filename: String,
    /// The part's `Content-Type` (empty when missing).
    pub content_type: String,
    /// The content; empty unless `error` is [`UploadError::Ok`].
    pub data: Vec<u8>,
    /// The PHP error code.
    pub error: UploadError,
}

/// A parsed body.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Multipart {
    /// `$_POST`.
    pub post: PhpArray,
    /// The file parts in body order.
    pub files: Vec<FilePart>,
    /// PHP warnings (logged by the caller).
    pub warnings: Vec<String>,
}

/// `boundary=` of a `multipart/form-data` content type.
pub fn boundary(content_type: &str) -> Option<String> {
    let (mime, params) = content_type.split_once(';')?;
    if !mime.trim().eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    params.split(';').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("boundary") {
            return None;
        }
        let v = v.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|x| x.strip_suffix('"'))
            .unwrap_or(v);
        (!v.is_empty()).then(|| v.to_owned())
    })
}

/// PHP's check before it reads a POST body: `Content-Length` over a
/// non-zero `post_max_size`.
pub fn exceeds_post_max_size(content_length: Option<u64>, limits: &UploadLimits) -> bool {
    limits.post_max_size > 0 && content_length.is_some_and(|n| n > limits.post_max_size)
}

/// The warning text of PHP for a body over `post_max_size`.
pub fn post_max_size_warning(content_length: u64, limits: &UploadLimits) -> String {
    format!(
        "PHP Request Startup: POST Content-Length of {content_length} bytes exceeds the limit of {} bytes",
        limits.post_max_size
    )
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// `Content-Disposition` parameters (`name`, `filename`), quoted or not.
fn disposition_params(value: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    // Skip the disposition type.
    while i < bytes.len() && bytes[i] != b';' {
        i += 1;
    }
    while i < bytes.len() {
        // Skip `;` and spaces.
        while i < bytes.len() && (bytes[i] == b';' || bytes[i].is_ascii_whitespace()) {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b';' {
            i += 1;
        }
        let key = value[start..i].trim().to_ascii_lowercase();
        if i >= bytes.len() || bytes[i] == b';' {
            continue;
        }
        i += 1; // '='
        let mut v = Vec::new();
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                // `\"` inside a quoted value (php_ap_getword_conf()).
                if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'"') {
                    i += 1;
                }
                v.push(bytes[i]);
                i += 1;
            }
            i += 1;
        } else {
            while i < bytes.len() && bytes[i] != b';' {
                v.push(bytes[i]);
                i += 1;
            }
        }
        out.push((key, String::from_utf8_lossy(&v).trim().to_owned()));
    }
    out
}

/// `php_ap_basename()`: the part after the last `/` or `\`.
fn basename(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// Parses a body (the caller checked `post_max_size`).
pub fn parse(body: &[u8], boundary: &str, limits: &UploadLimits) -> Multipart {
    let mut out = Multipart::default();
    let delim = format!("--{boundary}");
    let Some(first) = find(body, delim.as_bytes(), 0) else {
        out.warnings
            .push("Missing boundary in multipart/form-data POST data".into());
        return out;
    };
    let next_delim = format!("\r\n--{boundary}");
    let mut pos = first + delim.len();
    let mut max_file_size: Option<u64> = None;
    let mut file_count = 0usize;
    // rfc1867.c: `if (++count <= PG(max_input_vars) ...)` registers a field;
    // later fields are dropped, the parse goes on (files still count).
    let mut var_count = 0usize;
    loop {
        // `--` after a delimiter ends the body.
        if body.get(pos..pos + 2) == Some(b"--") {
            break;
        }
        // The rest of the delimiter line.
        let Some(eol) = find(body, b"\r\n", pos) else {
            break;
        };
        let headers_start = eol + 2;
        let Some(headers_end) = find(body, b"\r\n\r\n", headers_start).or_else(|| {
            // A part without headers.
            (body.get(headers_start..headers_start + 2) == Some(b"\r\n")).then_some(headers_start)
        }) else {
            out.warnings.push("Malformed multipart POST data".into());
            break;
        };
        let headers = String::from_utf8_lossy(&body[headers_start..headers_end]).into_owned();
        let content_start = (headers_end + 4).min(body.len());
        let (content, after) = match find(body, next_delim.as_bytes(), content_start) {
            Some(end) => (&body[content_start..end], end + next_delim.len()),
            None => {
                // No closing delimiter: PHP drops the unterminated part.
                break;
            }
        };
        pos = after;
        let mut name = None;
        let mut filename = None;
        let mut content_type = String::new();
        for line in headers.split("\r\n") {
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let k = k.trim();
            if k.eq_ignore_ascii_case("content-disposition") {
                for (pk, pv) in disposition_params(v) {
                    match pk.as_str() {
                        "name" => name = Some(pv),
                        "filename" => filename = Some(pv),
                        _ => {}
                    }
                }
            } else if k.eq_ignore_ascii_case("content-type") {
                content_type = v.trim().to_owned();
            }
        }
        let Some(name) = name.filter(|n| !n.is_empty()) else {
            continue;
        };
        match filename {
            None => {
                var_count += 1;
                let max = rupal_component::php::MAX_INPUT_VARS;
                if var_count <= max {
                    rupal_component::php::register_variable(
                        &mut out.post,
                        name.as_bytes(),
                        Value::String(content.to_vec()),
                    );
                } else if var_count == max + 1 {
                    out.warnings.push(format!(
                        "Input variables exceeded {max}. To increase the limit change max_input_vars in php.ini."
                    ));
                }
                if name == "MAX_FILE_SIZE" {
                    max_file_size = std::str::from_utf8(content)
                        .ok()
                        .and_then(|t| t.trim().parse().ok());
                }
            }
            Some(filename) => {
                if file_count >= limits.max_file_uploads {
                    out.warnings
                        .push("Maximum number of allowable file uploads has been exceeded".into());
                    continue;
                }
                file_count += 1;
                let filename = basename(&filename).to_owned();
                let size = u64::try_from(content.len()).unwrap_or(u64::MAX);
                let error = if filename.is_empty() {
                    UploadError::NoFile
                } else if size > limits.upload_max_filesize {
                    UploadError::IniSize
                } else if max_file_size.is_some_and(|m| size > m) {
                    UploadError::FormSize
                } else {
                    UploadError::Ok
                };
                out.files.push(FilePart {
                    name: name.into_bytes(),
                    filename,
                    content_type: if error == UploadError::NoFile {
                        String::new()
                    } else {
                        content_type
                    },
                    data: if error == UploadError::Ok {
                        content.to_vec()
                    } else {
                        Vec::new()
                    },
                    error,
                });
            }
        }
    }
    out
}

/// Writes the file parts to temporary files in `dir` (`php` + 6 random
/// characters, mode 0600 like PHP) and returns the request's files.
pub fn store(parts: Vec<FilePart>, dir: &Path) -> UploadedFiles {
    use rand::Rng;
    let mut files = UploadedFiles::new();
    for part in parts {
        let mut error = part.error;
        let mut tmp_path = None;
        if error == UploadError::Ok {
            let suffix: String = rand::thread_rng()
                .sample_iter(&rand::distributions::Alphanumeric)
                .take(6)
                .map(char::from)
                .collect();
            let path = dir.join(format!("php{suffix}"));
            match write_private(&path, &part.data) {
                Ok(()) => tmp_path = Some(path),
                Err(_) => error = UploadError::CantWrite,
            }
        }
        let size = if error == UploadError::Ok {
            u64::try_from(part.data.len()).unwrap_or(u64::MAX)
        } else {
            0
        };
        files.add(
            &part.name,
            UploadedFile {
                original_name: part.filename,
                client_mime_type: part.content_type,
                tmp_path,
                size,
                error,
            },
        );
    }
    files
}

fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(data)
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        f.write_all(data)
    }
}

/// Deletes the temporary files that are still there at the end of the
/// request (PHP deletes uploaded files that were not moved).
pub fn cleanup(files: &UploadedFiles) {
    for f in files.all() {
        if let Some(p) = &f.tmp_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::ArrayKey;

    const B: &str = "----WebKitFormBoundaryAbC123";

    /// A part: name, optional (file name, content type), content.
    type Part<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

    fn body(parts: &[Part<'_>]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, file, data) in parts {
            out.extend_from_slice(format!("--{B}\r\n").as_bytes());
            match file {
                Some((filename, ct)) => out.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {ct}\r\n\r\n"
                    )
                    .as_bytes(),
                ),
                None => out.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                ),
            }
            out.extend_from_slice(data);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(format!("--{B}--\r\n").as_bytes());
        out
    }

    fn limits() -> UploadLimits {
        UploadLimits {
            upload_max_filesize: 100,
            post_max_size: 1000,
            max_file_uploads: 2,
        }
    }

    fn post_str(p: &PhpArray, path: &[&str]) -> Option<String> {
        let mut v = p.get(ArrayKey::php(path[0].as_bytes()))?;
        for k in &path[1..] {
            v = v.as_array()?.get(ArrayKey::php(k.as_bytes()))?;
        }
        match v {
            Value::String(b) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        }
    }

    #[test]
    fn boundary_of_content_type() {
        assert_eq!(
            boundary(&format!("multipart/form-data; boundary={B}")).as_deref(),
            Some(B)
        );
        assert_eq!(
            boundary("multipart/form-data; charset=utf-8; boundary=\"a b\"").as_deref(),
            Some("a b")
        );
        assert_eq!(boundary("application/x-www-form-urlencoded"), None);
        assert_eq!(boundary("multipart/form-data"), None);
    }

    #[test]
    fn fields_and_files_with_php_names() {
        let b = body(&[
            ("form_id", None, b"user_form"),
            ("user_picture[0][fids]", None, b""),
            (
                "files[user_picture_0]",
                Some(("C:\\pics\\a.png", "image/png")),
                b"\x89PNG\r\n--x",
            ),
            ("timezone", None, b"Europe/Berlin"),
            ("roles[authenticated]", None, b"authenticated"),
            ("a.b", None, b"line1\r\nline2"),
        ]);
        let m = parse(&b, B, &limits());
        assert_eq!(
            post_str(&m.post, &["form_id"]).as_deref(),
            Some("user_form")
        );
        assert_eq!(
            post_str(&m.post, &["user_picture", "0", "fids"]).as_deref(),
            Some("")
        );
        assert_eq!(
            post_str(&m.post, &["timezone"]).as_deref(),
            Some("Europe/Berlin")
        );
        assert_eq!(
            post_str(&m.post, &["roles", "authenticated"]).as_deref(),
            Some("authenticated")
        );
        // Values are not url-decoded and keep CRLF; `.` in names becomes `_`.
        assert_eq!(
            post_str(&m.post, &["a_b"]).as_deref(),
            Some("line1\r\nline2")
        );
        assert_eq!(m.files.len(), 1);
        let f = &m.files[0];
        assert_eq!(f.name, b"files[user_picture_0]");
        assert_eq!(f.filename, "a.png");
        assert_eq!(f.content_type, "image/png");
        // The content may contain CRLF and dashes.
        assert_eq!(f.data, b"\x89PNG\r\n--x");
        assert_eq!(f.error, UploadError::Ok);
    }

    #[test]
    fn empty_file_input_is_no_file() {
        let b = body(&[(
            "files[user_picture_0]",
            Some(("", "application/octet-stream")),
            b"",
        )]);
        let m = parse(&b, B, &limits());
        assert_eq!(m.files[0].error, UploadError::NoFile);
        assert_eq!(m.files[0].content_type, "");
        let dir = tempfile::tempdir().unwrap();
        let files = store(m.files, dir.path());
        assert!(files.get(&["files", "user_picture_0"]).is_none());
        assert_eq!(files.all().len(), 1);
    }

    #[test]
    fn size_limits_and_max_file_uploads() {
        let big = vec![b'x'; 101];
        let b = body(&[
            ("files[a]", Some(("a.txt", "text/plain")), &big),
            ("MAX_FILE_SIZE", None, b"10"),
            ("files[b]", Some(("b.txt", "text/plain")), b"12345678901"),
            ("files[c]", Some(("c.txt", "text/plain")), b"c"),
        ]);
        let m = parse(&b, B, &limits());
        assert_eq!(m.files[0].error, UploadError::IniSize);
        assert!(m.files[0].data.is_empty());
        assert_eq!(m.files[1].error, UploadError::FormSize);
        // max_file_uploads = 2: the third file is dropped with a warning.
        assert_eq!(m.files.len(), 2);
        assert_eq!(
            m.warnings,
            vec!["Maximum number of allowable file uploads has been exceeded".to_owned()]
        );
    }

    #[test]
    fn post_max_size_is_checked_before_reading() {
        let l = limits();
        assert!(exceeds_post_max_size(Some(1001), &l));
        assert!(!exceeds_post_max_size(Some(1000), &l));
        assert!(!exceeds_post_max_size(None, &l));
        let unlimited = UploadLimits {
            post_max_size: 0,
            ..l
        };
        assert!(!exceeds_post_max_size(Some(u64::MAX), &unlimited));
        assert_eq!(
            post_max_size_warning(
                105_000_037,
                &UploadLimits {
                    post_max_size: 104_857_600,
                    ..l
                }
            ),
            "PHP Request Startup: POST Content-Length of 105000037 bytes exceeds the limit of 104857600 bytes"
        );
    }

    #[test]
    fn store_writes_private_temporary_files_and_cleanup_deletes_them() {
        let b = body(&[(
            "files[user_picture_0]",
            Some(("a.png", "image/png")),
            b"abc",
        )]);
        let m = parse(&b, B, &limits());
        let dir = tempfile::tempdir().unwrap();
        let files = store(m.files, dir.path());
        let f = files.get(&["files", "user_picture_0"]).unwrap();
        let p = f.tmp_path.clone().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"abc");
        assert!(p.file_name().unwrap().to_str().unwrap().starts_with("php"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert_eq!(f.size, 3);
        cleanup(&files);
        assert!(!p.exists());
    }

    // PHP 8.5.13 with `-d max_input_vars=1000` registers 1000 of 1003 fields
    // and logs one warning.
    #[test]
    fn max_input_vars_limits_fields_not_files() {
        let names: Vec<String> = (1..=1003).map(|i| format!("m{i}")).collect();
        let mut parts: Vec<Part<'_>> = names
            .iter()
            .map(|n| (n.as_str(), None, &b"1"[..]))
            .collect();
        parts.push(("f", Some(("a.txt", "text/plain")), b"x"));
        let m = parse(&body(&parts), B, &limits());
        assert_eq!(m.post.len(), 1000);
        assert!(post_str(&m.post, &["m1000"]).is_some());
        assert!(post_str(&m.post, &["m1001"]).is_none());
        assert_eq!(m.files.len(), 1);
        assert_eq!(m.warnings.len(), 1);
    }

    #[test]
    fn missing_boundary_and_unterminated_part() {
        let m = parse(b"garbage", B, &limits());
        assert!(m.post.is_empty());
        assert_eq!(m.warnings.len(), 1);
        let mut b = body(&[("a", None, b"1")]);
        b.extend_from_slice(
            format!("--{B}\r\nContent-Disposition: form-data; name=\"b\"\r\n\r\n2").as_bytes(),
        );
        // The body ended with `--B--` already: the trailing garbage is ignored.
        let m = parse(&b, B, &limits());
        assert_eq!(post_str(&m.post, &["a"]).as_deref(), Some("1"));
        assert!(post_str(&m.post, &["b"]).is_none());
    }
}
