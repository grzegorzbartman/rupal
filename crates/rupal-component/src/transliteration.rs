//! Port of `Drupal\Component\Transliteration\PhpTransliteration`.
//!
//! The tables are Rupal data in `transliteration_data.rs` (generic tables per
//! 256-code-point bank, and the language overrides `da`, `de`, `eo`, `kg`,
//! `uk`), drafted once from Drupal's tables.
//!
//! `hook_transliteration_overrides_alter()` (the `Core` subclass) is not part
//! of the component; it belongs to the service that wraps this one.

use std::collections::HashMap;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::transliteration_data::{GENERIC, OVERRIDES};

/// `PhpTransliteration::$fixTransliterateForRemoveDiacritics`.
const FIX_FOR_REMOVE_DIACRITICS: [(&str, &str); 4] =
    [("AE", "Æ"), ("ae", "æ"), ("ZH", "Ʒ"), ("zh", "ʒ")];

/// Generic tables: bank (`code >> 8`) → 256 entries (`None`: no mapping).
fn generic() -> &'static HashMap<u32, Vec<Option<&'static str>>> {
    static TABLE: OnceLock<HashMap<u32, Vec<Option<&'static str>>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        GENERIC
            .iter()
            .map(|(bank, data)| {
                let entries = data
                    .split('\u{1f}')
                    .map(|e| if e == "\u{1e}" { None } else { Some(e) })
                    .collect();
                (*bank, entries)
            })
            .collect()
    })
}

/// `lookupReplacement()`: the generic mapping of a code point.
fn lookup(code: u32) -> Option<&'static str> {
    generic()
        .get(&(code >> 8))
        .and_then(|bank| bank.get((code & 0xff) as usize).copied().flatten())
}

/// The language override of a code point. PHP includes `data/<langcode>.php`
/// and reads `$overrides[$langcode]`, so only an exact langcode matches.
fn language_override(langcode: &str, code: u32) -> Option<&'static str> {
    let (_, map) = OVERRIDES.iter().find(|(l, _)| *l == langcode)?;
    map.binary_search_by_key(&code, |(c, _)| *c)
        .ok()
        .map(|i| map[i].1)
}

/// `replace()`: one code point.
fn replace(code: u32, langcode: &str, unknown_character: &str, out: &mut String) {
    if code < 0x80 {
        // ASCII is kept; overrides of ASCII code points (`eo` 0x18/0x19,
        // `uk` 0x27) never apply, as in PHP.
        if let Some(c) = char::from_u32(code) {
            out.push(c);
        }
        return;
    }
    let s = language_override(langcode, code)
        .or_else(|| lookup(code))
        .unwrap_or(unknown_character);
    out.push_str(s);
}

/// `PhpTransliteration::transliterate($string, $langcode, $unknown_character, $max_length)`.
///
/// `max_length` is in bytes of the result; a character whose replacement
/// does not fit ends the result (it is not cut).
pub fn transliterate(
    string: &str,
    langcode: &str,
    unknown_character: &str,
    max_length: Option<usize>,
) -> String {
    let mut result = String::new();
    let mut length = 0usize;
    let mut buf = String::new();
    for c in string.chars() {
        buf.clear();
        replace(u32::from(c), langcode, unknown_character, &mut buf);
        if let Some(max) = max_length {
            length += buf.len();
            if length > max {
                return result;
            }
        }
        result.push_str(&buf);
    }
    result
}

/// [`transliterate`] for a byte string that may not be valid UTF-8.
///
/// Like PHP, each invalid byte sequence (each maximal invalid subpart, as
/// `mb_convert_encoding($s, 'UTF-8', 'UTF-8')` replaces it) becomes
/// `unknown_character` first; then the whole string is transliterated, so a
/// non-ASCII unknown character is itself transliterated (`'Ö'` → `"O"`).
/// Question marks of the input stay question marks.
pub fn transliterate_bytes(
    string: &[u8],
    langcode: &str,
    unknown_character: &str,
    max_length: Option<usize>,
) -> String {
    let valid = match std::str::from_utf8(string) {
        Ok(s) => return transliterate(s, langcode, unknown_character, max_length),
        Err(_) => String::from_utf8_lossy(string),
    };
    // PHP: '?' → sha256 hash, invalid → '?', '?' → unknown, hash → '?'.
    // For a unique hash this is: invalid → unknown, '?' kept. The hash is
    // computed as PHP does, so that the rare case "input contains its own
    // hash" also matches.
    let converted = if unknown_character != "?" {
        let hash = if string.contains(&b'?') {
            Some(hex(&Sha256::digest(string)))
        } else {
            None
        };
        let mut s = valid.into_owned();
        if let Some(h) = &hash {
            // Only the '?' of the input (not the U+FFFD) are hashed.
            s = s.replace('?', h);
        }
        s = s.replace('\u{FFFD}', "?");
        s = s.replace('?', unknown_character);
        if let Some(h) = &hash {
            s = s.replace(h.as_str(), "?");
        }
        s
    } else {
        valid.replace('\u{FFFD}', "?")
    };
    transliterate(&converted, langcode, unknown_character, max_length)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `PhpTransliteration::removeDiacritics($string)`: replaces accented Latin
/// letters (U+00C0–U+017E, U+01CD–U+024F, with exclusions) by their base
/// letter when the generic table maps them to one ASCII letter (`AE`, `ae`,
/// `ZH`, `zh` become `Æ`, `æ`, `Ʒ`, `ʒ`).
pub fn remove_diacritics(string: &str) -> String {
    const EXCLUSIONS_1: [u32; 7] = [0x00d0, 0x00d7, 0x00f0, 0x00f7, 0x0138, 0x014a, 0x014b];
    const EXCLUSIONS_2: [u32; 9] = [
        0x01dd, 0x01f7, 0x021c, 0x021d, 0x0220, 0x0221, 0x0241, 0x0242, 0x0245,
    ];
    let mut result = String::with_capacity(string.len());
    for c in string.chars() {
        let code = u32::from(c);
        let range1 = code > 0x00bf && code < 0x017f && !EXCLUSIONS_1.contains(&code);
        let range2 = code > 0x01cc && code < 0x0250 && !EXCLUSIONS_2.contains(&code);
        if range1 || range2 {
            // PHP looks up with the unknown character 'xyz' (3 bytes: kept).
            if let Some(to_add) = lookup(code) {
                if to_add.len() == 1 {
                    result.push_str(to_add);
                    continue;
                }
                if let Some((_, fixed)) =
                    FIX_FOR_REMOVE_DIACRITICS.iter().find(|(k, _)| *k == to_add)
                {
                    result.push_str(fixed);
                    continue;
                }
            }
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_complete() {
        assert!(generic().values().all(|b| b.len() == 256));
        assert_eq!(OVERRIDES.len(), 5);
    }

    #[test]
    fn examples() {
        assert_eq!(
            transliterate("Ä Ö Ü Å Ø äöüåøhello", "de", "?", None),
            "Ae Oe Ue A O aeoeueaohello"
        );
        assert_eq!(
            transliterate("Ä Ö Ü Å Ø äöüåøhello", "de", "?", Some(18)),
            "Ae Oe Ue A O aeoe"
        );
        assert_eq!(
            transliterate_bytes(b"\x80ello World?", "en", "\u{d6}", None),
            "Oello World?"
        );
        assert_eq!(remove_diacritics("Ĳ ǅ Æ ț"), "Ĳ ǅ Æ t");
    }
}
