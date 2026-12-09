//! Upload filename sanitization and basic file validation.
//!
//! - [`sanitize_filename`]: the `FileUploadSanitizeNameEvent` listeners of
//!   Drupal 12 in their order: `FileEventSubscriber::ensureValidUtf8Filename`
//!   (file module), `FileEventSubscriber::sanitizeFilename` (`file.settings`
//!   `filename_sanitization`) and `SecurityFileUploadEventSubscriber::sanitizeName`
//!   (system module: unsafe characters, dot files, `.php` → `.php_.txt`).
//! - [`validate`]: the constraints `FileExtension`, `FileSizeLimit`,
//!   `FileNameLength` with the PHP messages.
//! - [`format_size`]: `ByteSizeMarkup::create()` (untranslated).

use crate::file_system::INSECURE_EXTENSIONS;
use crate::php;
use rupal_component::html::escape;
use std::sync::LazyLock;

/// `FileUploadHandler::DEFAULT_EXTENSIONS`.
pub const DEFAULT_EXTENSIONS: &str = "jpg jpeg gif png txt doc xls pdf ppt pps odt ods odp";

/// `file.settings:filename_sanitization`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilenameSanitization {
    /// `transliterate`.
    pub transliterate: bool,
    /// `replace_whitespace`.
    pub replace_whitespace: bool,
    /// `replace_non_alphanumeric` (only with `transliterate`).
    pub replace_non_alphanumeric: bool,
    /// `deduplicate_separators`.
    pub deduplicate_separators: bool,
    /// `lowercase`.
    pub lowercase: bool,
    /// `replacement_character`.
    pub replacement_character: String,
}

impl Default for FilenameSanitization {
    /// The values of `file.settings.yml`.
    fn default() -> Self {
        Self {
            transliterate: false,
            replace_whitespace: false,
            replace_non_alphanumeric: false,
            deduplicate_separators: false,
            lowercase: false,
            replacement_character: "-".to_owned(),
        }
    }
}

/// The configuration that the sanitization reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SanitizeConfig {
    /// `file.settings:filename_sanitization`.
    pub filename_sanitization: FilenameSanitization,
    /// `system.file:allow_insecure_uploads`.
    pub allow_insecure_uploads: bool,
}

/// The result of [`sanitize_filename`] (`FileUploadSanitizeNameEvent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedFilename {
    /// `getFilename()`.
    pub filename: String,
    /// `isSecurityRename()`: the system listener changed the name.
    pub security_rename: bool,
}

/// An error of [`sanitize_filename`] (PHP `\InvalidArgumentException` of
/// `setFilename()`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("$filename must be a filename with no path information, \"{0}\" provided")]
pub struct FilenameHasPath(pub String);

/// A transliteration function: (text, unknown character) → ASCII text.
/// The caller picks the language (`TYPE_CONTENT` language in PHP).
pub type Transliterate<'a> = &'a dyn Fn(&str, &str) -> String;

/// `FileEventSubscriber::ensureValidUtf8Filename()`: invalid UTF-8
/// sequences become the replacement character. Rust uses one replacement per
/// maximal invalid subpart; PHP `mb_convert_encoding()` can differ for some
/// sequences.
pub fn ensure_valid_utf8(filename: &[u8], replacement: &str) -> String {
    match std::str::from_utf8(filename) {
        Ok(s) => s.to_owned(),
        Err(_) => String::from_utf8_lossy(filename).replace('\u{FFFD}', replacement),
    }
}

/// [`sanitize_filename`] for a name that can be invalid UTF-8 (the name of
/// an upload as the client sent it): [`ensure_valid_utf8`] with the
/// configured replacement character first.
pub fn sanitize_filename_bytes(
    filename: &[u8],
    extensions: &str,
    config: &SanitizeConfig,
    transliterate: Option<Transliterate<'_>>,
) -> Result<SanitizedFilename, FilenameHasPath> {
    let name = ensure_valid_utf8(
        filename,
        &config.filename_sanitization.replacement_character,
    );
    sanitize_filename(&name, extensions, config, transliterate)
}

/// Dispatches the sanitization listeners for an uploaded `filename` with
/// the allowed `extensions` (space separated; empty: all). `transliterate`
/// is used when `filename_sanitization.transliterate` is on (for example
/// `rupal_component::transliteration::transliterate` with the content language);
/// `None` leaves the text unchanged.
pub fn sanitize_filename(
    filename: &str,
    extensions: &str,
    config: &SanitizeConfig,
    transliterate: Option<Transliterate<'_>>,
) -> Result<SanitizedFilename, FilenameHasPath> {
    let allowed: Vec<String> = if extensions.is_empty() {
        Vec::new()
    } else {
        let mut list: Vec<String> = Vec::new();
        for e in extensions
            .to_ascii_lowercase()
            .trim_matches(PHP_TRIM)
            .split(' ')
        {
            if !list.iter().any(|x| x == e) {
                list.push(e.to_owned());
            }
        }
        list
    };
    let mut current = check_no_path(filename.to_owned())?;
    current = check_no_path(file_sanitize(
        &current,
        &config.filename_sanitization,
        transliterate,
    ))?;
    let mut security_rename = false;
    security_sanitize(
        &mut current,
        &mut security_rename,
        &allowed,
        config.allow_insecure_uploads,
    )?;
    Ok(SanitizedFilename {
        filename: current,
        security_rename,
    })
}

/// PHP `trim()` default characters.
const PHP_TRIM: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

fn check_no_path(filename: String) -> Result<String, FilenameHasPath> {
    if php::dirname(&filename) != "." {
        return Err(FilenameHasPath(filename));
    }
    Ok(filename)
}

/// `pathinfo($f, PATHINFO_EXTENSION)` and `PATHINFO_FILENAME`.
fn pathinfo(name: &str) -> (&str, Option<&str>) {
    let base = php::basename(name);
    match base.rfind('.') {
        Some(i) => (&base[..i], Some(&base[i + 1..])),
        None => (base, None),
    }
}

fn re(pattern: &str) -> Option<regex::Regex> {
    regex::Regex::new(pattern).ok()
}

static WHITESPACE: LazyLock<Option<regex::Regex>> = LazyLock::new(|| re(r"\s"));
static NON_ALNUM: LazyLock<Option<regex::Regex>> = LazyLock::new(|| re(r"[^0-9A-Za-z_.\-]"));
static DUP_SAME: LazyLock<Option<regex::Regex>> = LazyLock::new(|| re(r"__+|\.\.+|--+"));
// PHP: '/(_|\.|\-)[(_|\.|\-)]+/u' – the class also holds '(', '|' and ')'.
static DUP_MIXED: LazyLock<Option<regex::Regex>> = LazyLock::new(|| re(r"[_.\-][(_|.\-)]+"));
static INSECURE_CHARACTERS: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| re(r#"[\p{Cc}\p{Cf}`$;|&<>(){}\[\]!*?~^'"\\/:#%]"#));
static EXTENSION_LIKE: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| re(r"^[a-zA-Z]{2,5}[0-9]?\n?\z"));

fn replace_all(re: &LazyLock<Option<regex::Regex>>, s: &str, with: &str) -> String {
    match re.as_ref() {
        Some(re) => re.replace_all(s, regex::NoExpand(with)).into_owned(),
        None => s.to_owned(),
    }
}

/// `FileEventSubscriber::sanitizeFilename()`.
fn file_sanitize(
    name: &str,
    settings: &FilenameSanitization,
    transliterate: Option<Transliterate<'_>>,
) -> String {
    let (mut filename, extension) = match pathinfo(name) {
        (base, Some(ext)) if !ext.is_empty() => (base.to_owned(), format!(".{ext}")),
        _ => (name.to_owned(), String::new()),
    };
    let replacement = settings.replacement_character.as_str();
    let mut alphanumeric = settings.replace_non_alphanumeric;
    if settings.transliterate {
        let t = match transliterate {
            Some(f) => f(&filename, replacement),
            None => filename.clone(),
        };
        if t.chars().count() > 0 {
            filename = t;
        } else {
            alphanumeric = true;
        }
    }
    if settings.replace_whitespace {
        filename = replace_all(&WHITESPACE, filename.trim_matches(PHP_TRIM), replacement);
    }
    if settings.transliterate && alphanumeric {
        filename = replace_all(&NON_ALNUM, &filename, replacement);
    }
    if settings.deduplicate_separators {
        filename = replace_all(&DUP_SAME, &filename, replacement);
        filename = replace_all(&DUP_MIXED, &filename, replacement);
        if !replacement.is_empty() {
            let quoted = regex::escape(replacement);
            if let Ok(collapse) = regex::Regex::new(&format!("{quoted}[{quoted}]*")) {
                filename = collapse
                    .replace_all(&filename, regex::NoExpand(replacement))
                    .into_owned();
            }
            let chars: Vec<char> = replacement.chars().collect();
            filename = filename.trim_end_matches(chars.as_slice()).to_owned();
        }
        if !extension.is_empty() {
            filename = filename.trim_end_matches('.').to_owned();
        }
    }
    if settings.lowercase {
        filename = filename.to_lowercase();
    }
    filename + &extension
}

/// `SecurityFileUploadEventSubscriber::sanitizeName()`.
fn security_sanitize(
    current: &mut String,
    security_rename: &mut bool,
    allowed: &[String],
    allow_insecure: bool,
) -> Result<(), FilenameHasPath> {
    let mut filename = current.trim_matches('.').replace('\0', "");
    filename = replace_all(&INSECURE_CHARACTERS, &filename, "_");
    filename = filename.trim_start_matches('-').to_owned();
    if filename.is_empty() || filename.starts_with('.') {
        filename = format!("unnamed{filename}");
    }
    if filename != *current {
        *current = check_no_path(filename.clone())?;
        *security_rename = true;
    }
    let mut parts: Vec<String> = filename.split('.').map(str::to_owned).collect();
    let mut out = parts.remove(0);
    let mut final_extension = parts.pop().unwrap_or_default();
    let in_allowed = |e: &str| allowed.iter().any(|a| a == &e.to_ascii_lowercase());
    if !allowed.is_empty() && !in_allowed(&final_extension) {
        return Ok(());
    }
    if !allow_insecure
        && INSECURE_EXTENSIONS.contains(&final_extension.to_ascii_lowercase().as_str())
    {
        if allowed.is_empty() || allowed.iter().any(|a| a == "txt") {
            parts.push(std::mem::replace(&mut final_extension, "txt".to_owned()));
        } else {
            return Ok(());
        }
    }
    let munge_everything = parts
        .iter()
        .any(|p| INSECURE_EXTENSIONS.contains(&p.to_ascii_lowercase().as_str()));
    for part in &parts {
        out.push('.');
        out.push_str(part);
        if munge_everything
            || (!allowed.is_empty()
                && !in_allowed(part)
                && EXTENSION_LIKE.as_ref().is_some_and(|re| re.is_match(part)))
        {
            out.push('_');
        }
    }
    if !final_extension.is_empty() {
        out.push('.');
        out.push_str(&final_extension);
    }
    if out != *current {
        *current = check_no_path(out)?;
        *security_rename = true;
    }
    Ok(())
}

/// A file to validate (the fields of a `File` entity that the constraints read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCandidate {
    /// `getFilename()`.
    pub filename: String,
    /// `getFileUri()`.
    pub uri: String,
    /// `getSize()` in bytes.
    pub size: u64,
    /// `isTemporary()` (status 0): the extension check reads the file name,
    /// else the URI.
    pub temporary: bool,
    /// `isNew()`.
    pub new: bool,
    /// Bytes used by the files of the current user (`spaceUsed()`), for the
    /// user quota.
    pub space_used: u64,
}

/// A file validation constraint (`FileValidator::validate()` validators).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileConstraint {
    /// `FileExtension`: space-separated allowed extensions.
    Extension(String),
    /// `FileSizeLimit`: `fileLimit` and `userLimit` in bytes (0: no limit).
    SizeLimit {
        /// Maximum size of this file.
        file_limit: u64,
        /// Maximum disk space of the user.
        user_limit: u64,
    },
    /// `FileNameLength`: maximum length in characters (default 240).
    NameLength(usize),
}

fn placeholder(text: &str) -> String {
    format!("<em class=\"placeholder\">{}</em>", escape(text))
}

/// `FileValidator::validate()` for the given constraints, in order: the
/// violation messages (HTML, untranslated).
pub fn validate(file: &FileCandidate, constraints: &[FileConstraint]) -> Vec<String> {
    let mut messages = Vec::new();
    for c in constraints {
        match c {
            FileConstraint::Extension(extensions) => {
                let subject = if file.temporary {
                    &file.filename
                } else {
                    &file.uri
                };
                if !extension_matches(subject, extensions) {
                    messages.push(format!(
                        "Only files with the following extensions are allowed: {}.",
                        placeholder(extensions)
                    ));
                }
            }
            FileConstraint::SizeLimit {
                file_limit,
                user_limit,
            } => {
                if file.new && *file_limit > 0 && file.size > *file_limit {
                    messages.push(format!(
                        "The file is {} exceeding the maximum file size of {}.",
                        placeholder(&format_size(file.size as f64)),
                        placeholder(&format_size(*file_limit as f64))
                    ));
                }
                if *user_limit > 0 && file.space_used + file.size > *user_limit {
                    messages.push(format!(
                        "The file is {} which would exceed your disk quota of {}.",
                        placeholder(&format_size(file.size as f64)),
                        placeholder(&format_size(*user_limit as f64))
                    ));
                }
            }
            FileConstraint::NameLength(max) => {
                if file.filename.is_empty() {
                    messages
                        .push("The file's name is empty. Enter a name for the file.".to_owned());
                }
                if file.filename.chars().count() > *max {
                    messages.push(format!(
                        "The file's name exceeds the {} characters limit. Rename the file and try again.",
                        placeholder(&max.to_string())
                    ));
                }
            }
        }
    }
    messages
}

/// The `FileExtension` check: `/\.(ext1|ext2)$/i` (`preg_quote()`d
/// extensions; several spaces are one separator; `$` also matches before a
/// final newline, like PCRE).
pub fn extension_matches(subject: &str, extensions: &str) -> bool {
    let mut alternatives = String::new();
    let mut in_spaces = false;
    for c in extensions.chars() {
        if c == ' ' {
            if !in_spaces {
                alternatives.push('|');
            }
            in_spaces = true;
        } else {
            in_spaces = false;
            alternatives.push_str(&regex::escape(&c.to_string()));
        }
    }
    let pattern = format!(r"(?i-u)\.({alternatives})\n?\z");
    regex::bytes::Regex::new(&pattern).is_ok_and(|re| re.is_match(subject.as_bytes()))
}

/// `Bytes::toNumber()`: a size with an optional unit (`2 MB`, `1 KB` =
/// 1024); 0 for an empty or unreadable size.
#[must_use]
pub fn bytes_to_number(size: &str) -> u64 {
    let unit: String = size
        .chars()
        .filter(|c| "bkmgtpezy".contains(c.to_ascii_lowercase()))
        .collect();
    let number: String = size
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let value: f64 = number.parse().unwrap_or(0.0);
    let power = unit
        .chars()
        .next()
        .and_then(|u| "bkmgtpezy".find(u.to_ascii_lowercase()))
        .unwrap_or(0);
    let exp = i32::try_from(power).unwrap_or(0);
    let n = (value * 1024f64.powi(exp)).round();
    if n.is_finite() && n > 0.0 {
        // A non-negative whole number here.
        format!("{n:.0}").parse().unwrap_or(u64::MAX)
    } else {
        0
    }
}

/// `ByteSizeMarkup::create($size)` (English): `1 byte`, `2 bytes`,
/// `1.5 KB`, ... `YB`.
pub fn format_size(size: f64) -> String {
    let absolute = size.abs();
    if absolute < 1024.0 {
        let count = php_float_string(size);
        return if size == 1.0 {
            format!("{count} byte")
        } else {
            format!("{count} bytes")
        };
    }
    let sign = absolute / size;
    let mut value = absolute;
    let mut rounded = absolute;
    let mut unit = "KB";
    for u in ["KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"] {
        unit = u;
        value /= 1024.0;
        rounded = php_round_2(value);
        if rounded < 1024.0 {
            break;
        }
    }
    format!("{} {unit}", php_float_string(rounded * sign))
}

/// PHP 8.4+ `round($value, 2)`: rounds the shortest decimal form of the
/// value half away from zero (so `round(1.005, 2)` is 1.01).
fn php_round_2(value: f64) -> f64 {
    let text = format!("{value}");
    let Some((int, frac)) = text.split_once('.') else {
        return value;
    };
    if frac.len() <= 2 || text.contains('e') {
        return value;
    }
    let digits = format!("{int}{}", &frac[..2]);
    let Ok(mut n) = digits.trim_start_matches('-').parse::<u128>() else {
        return value;
    };
    if frac.as_bytes()[2] >= b'5' {
        n += 1;
    }
    let rounded = n as f64 / 100.0;
    if value < 0.0 { -rounded } else { rounded }
}

/// `(string) $float` with `precision = 14` for the values of
/// [`format_size`] (whole numbers without `.0`).
fn php_float_string(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    let text = format!("{value}");
    // Shortest form; values here have at most 2 decimals and < 1e15.
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_2_rounds_half_up_on_the_decimal_form() {
        assert_eq!(php_round_2(1.005), 1.01);
        assert_eq!(php_round_2(0.285), 0.29);
        assert_eq!(php_round_2(976.5625), 976.56);
        assert_eq!(php_round_2(1.0048828125), 1.0);
    }

    #[test]
    fn extension_regex_is_php_like() {
        assert!(extension_matches("a.TXT", "txt png"));
        assert!(extension_matches("a.c++", "c++ h"));
        assert!(!extension_matches("a.txt.php", "txt png"));
        assert!(extension_matches("a.txt\n", "txt"));
        assert!(!extension_matches("a.x", ""));
        assert!(extension_matches("a.", ""));
    }
}
