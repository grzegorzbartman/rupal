//! Port of `Drupal\Component\Utility\Unicode`.
//!
//! Drupal 12 has no `Unicode::strlen()`, `strtoupper()`, `substr()` or MIME
//! header helpers any more (core uses `mb_*` directly). In Rust, `mb_strlen()`
//! is `s.chars().count()`, `mb_strtoupper()` is [`str::to_uppercase`] and
//! `mb_strtolower()` is [`str::to_lowercase`] (full case mapping, final sigma).
//!
//! Text functions take `&str`: invalid UTF-8 is rejected at the boundary.
//! Functions that PHP uses on raw bytes ([`validate_utf8`], [`truncate_bytes`],
//! [`encoding_from_bom`], [`convert_to_utf8`]) take `&[u8]`.

use std::cmp::Ordering;

/// True if `c` is in `Unicode::PREG_CLASS_WORD_BOUNDARY`.
pub fn is_word_boundary(c: char) -> bool {
    let cp = u32::from(c);
    WORD_BOUNDARY
        .binary_search_by(|&(lo, hi)| {
            if hi < cp {
                Ordering::Less
            } else if lo > cp {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// `Unicode::encodingFromBOM()`: the encoding named by a byte order mark.
///
/// The PHP map is checked in order, so `FF FE 00 00` gives `UTF-16LE`.
pub fn encoding_from_bom(data: &[u8]) -> Option<&'static str> {
    const BOMS: &[(&[u8], &str)] = &[
        (b"\xEF\xBB\xBF", "UTF-8"),
        (b"\xFE\xFF", "UTF-16BE"),
        (b"\xFF\xFE", "UTF-16LE"),
        (b"\x00\x00\xFE\xFF", "UTF-32BE"),
        (b"\xFF\xFE\x00\x00", "UTF-32LE"),
        (b"\x2B\x2F\x76\x38", "UTF-7"),
        (b"\x2B\x2F\x76\x39", "UTF-7"),
        (b"\x2B\x2F\x76\x2B", "UTF-7"),
        (b"\x2B\x2F\x76\x2F", "UTF-7"),
        (b"\x2B\x2F\x76\x38\x2D", "UTF-7"),
    ];
    BOMS.iter()
        .find(|(bom, _)| data.starts_with(bom))
        .map(|(_, enc)| *enc)
}

/// Windows-1252 bytes 0x80..=0x9F (`None`: not defined, glibc iconv fails).
const WINDOWS_1252_HIGH: [Option<char>; 32] = [
    Some('€'),
    None,
    Some('‚'),
    Some('ƒ'),
    Some('„'),
    Some('…'),
    Some('†'),
    Some('‡'),
    Some('ˆ'),
    Some('‰'),
    Some('Š'),
    Some('‹'),
    Some('Œ'),
    None,
    Some('Ž'),
    None,
    None,
    Some('‘'),
    Some('’'),
    Some('“'),
    Some('”'),
    Some('•'),
    Some('–'),
    Some('—'),
    Some('˜'),
    Some('™'),
    Some('š'),
    Some('›'),
    Some('œ'),
    None,
    Some('ž'),
    Some('Ÿ'),
];

/// `Unicode::convertToUtf8()` (`iconv($encoding, 'utf-8', $data)`) for the
/// single-byte encodings Rupal needs: `UTF-8`, `ASCII`/`US-ASCII`,
/// `ISO-8859-1`/`Latin1`, `ISO-8859-15` and `Windows-1252`/`CP1252`.
/// `None` where PHP returns false (invalid input) and for other encodings.
pub fn convert_to_utf8(data: &[u8], encoding: &str) -> Option<String> {
    let enc = encoding.to_ascii_uppercase();
    match enc.as_str() {
        "UTF-8" | "UTF8" => String::from_utf8(data.to_vec()).ok(),
        "ASCII" | "US-ASCII" => data
            .is_ascii()
            .then(|| String::from_utf8_lossy(data).into_owned()),
        "ISO-8859-1" | "LATIN1" | "ISO8859-1" => {
            Some(data.iter().map(|b| char::from(*b)).collect())
        }
        "ISO-8859-15" | "LATIN9" | "ISO8859-15" => Some(
            data.iter()
                .map(|b| match b {
                    0xA4 => '€',
                    0xA6 => 'Š',
                    0xA8 => 'š',
                    0xB4 => 'Ž',
                    0xB8 => 'ž',
                    0xBC => 'Œ',
                    0xBD => 'œ',
                    0xBE => 'Ÿ',
                    b => char::from(*b),
                })
                .collect(),
        ),
        "WINDOWS-1252" | "CP1252" => data
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => WINDOWS_1252_HIGH[usize::from(b - 0x80)],
                b => Some(char::from(b)),
            })
            .collect(),
        _ => None,
    }
}

/// `Unicode::truncateBytes()`: at most `len` bytes, cut at a UTF-8 character start.
pub fn truncate_bytes(string: &[u8], len: usize) -> &[u8] {
    if string.len() <= len {
        return string;
    }
    let is_continuation = |b: u8| (0x80..0xC0).contains(&b);
    if !is_continuation(string[len]) {
        return &string[..len];
    }
    // Scan backwards to the beginning of the byte sequence. PHP's loop stops
    // at the lead byte and cuts before it.
    let mut i = len;
    while i > 0 {
        i -= 1;
        if !is_continuation(string[i]) {
            return &string[..i];
        }
    }
    // Only continuation bytes: PHP ends with `substr($string, 0, -1)`.
    &string[..string.len() - 1]
}

/// `mb_strtoupper()` of the first character plus the rest.
pub fn ucfirst(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `mb_strtolower()` of the first character plus the rest.
pub fn lcfirst(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => {
            // `mb_strtolower()` of one character: no final-sigma context.
            let lower = first.to_string().to_lowercase();
            lower + chars.as_str()
        }
        None => String::new(),
    }
}

/// `Unicode::ucwords()`: uppercases the first character of each word.
/// A word starts at the start of the text or after a word boundary character.
pub fn ucwords(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_boundary = true;
    for c in text.chars() {
        let boundary = is_word_boundary(c);
        if prev_boundary && !boundary {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        prev_boundary = boundary;
    }
    out
}

/// PCRE rejects `{n,m}` with a bound above 65535: `preg_match()` fails.
const PCRE_MAX_REPEAT: usize = 65535;

/// `Unicode::truncate()`: at most `max_length` characters, optionally at a
/// word boundary and with an ellipsis (`…`) that counts in the length.
pub fn truncate(
    string: &str,
    max_length: i64,
    wordsafe: bool,
    add_ellipsis: bool,
    min_wordsafe_length: i64,
) -> String {
    let to_usize = |n: i64| usize::try_from(n.max(0)).unwrap_or(usize::MAX);
    let mut max_length = to_usize(max_length);
    let min_wordsafe_length = to_usize(min_wordsafe_length);
    let chars: Vec<(usize, char)> = string.char_indices().collect();
    if chars.len() <= max_length {
        return string.to_owned();
    }
    let ellipsis = if add_ellipsis && max_length > 0 {
        "…"
    } else {
        ""
    };
    if !ellipsis.is_empty() {
        max_length -= 1;
    }
    let wordsafe = wordsafe && max_length > min_wordsafe_length;
    let byte_end = |n: usize| chars.get(n).map_or(string.len(), |(i, _)| *i);
    let mut cut = max_length;
    if wordsafe && max_length <= PCRE_MAX_REPEAT {
        // '/^(.{min,max})[WORD_BOUNDARY]/us': the longest prefix.
        if let Some(k) = (min_wordsafe_length..=max_length)
            .rev()
            .find(|&k| chars.get(k).is_some_and(|(_, c)| is_word_boundary(*c)))
        {
            cut = k;
        }
    }
    let mut out = string[..byte_end(cut)].to_owned();
    if add_ellipsis {
        // Remove trailing periods before the ellipsis.
        let trimmed = out.trim_end_matches('.').len();
        out.truncate(trimmed);
        out.push_str(ellipsis);
    }
    out
}

/// `Unicode::strcasecmp()`: `strcmp()` of the `mb_strtoupper()` forms.
pub fn strcasecmp(str1: &str, str2: &str) -> Ordering {
    str1.to_uppercase()
        .as_bytes()
        .cmp(str2.to_uppercase().as_bytes())
}

/// `Unicode::validateUtf8()`: true for valid UTF-8 (no surrogates, no
/// overlong forms, nothing above U+10FFFF), and for the empty string.
pub fn validate_utf8(text: &[u8]) -> bool {
    std::str::from_utf8(text).is_ok()
}

/// `Unicode::PREG_CLASS_WORD_BOUNDARY` as sorted, inclusive code point ranges.
const WORD_BOUNDARY: &[(u32, u32)] = &[
    (0x0, 0x2F),
    (0x3A, 0x40),
    (0x5B, 0x60),
    (0x7B, 0xA9),
    (0xAB, 0xB1),
    (0xB4, 0xB4),
    (0xB6, 0xB8),
    (0xBB, 0xBB),
    (0xBF, 0xBF),
    (0xD7, 0xD7),
    (0xF7, 0xF7),
    (0x2C2, 0x2C5),
    (0x2D2, 0x2DF),
    (0x2E5, 0x2EB),
    (0x2ED, 0x2ED),
    (0x2EF, 0x2FF),
    (0x375, 0x375),
    (0x37E, 0x385),
    (0x387, 0x387),
    (0x3F6, 0x3F6),
    (0x482, 0x482),
    (0x55A, 0x55F),
    (0x589, 0x58A),
    (0x5BE, 0x5BE),
    (0x5C0, 0x5C0),
    (0x5C3, 0x5C3),
    (0x5C6, 0x5C6),
    (0x5F3, 0x60F),
    (0x61B, 0x61F),
    (0x66A, 0x66D),
    (0x6D4, 0x6D4),
    (0x6DD, 0x6DD),
    (0x6E9, 0x6E9),
    (0x6FD, 0x6FE),
    (0x700, 0x70F),
    (0x7F6, 0x7F9),
    (0x830, 0x83E),
    (0x964, 0x965),
    (0x970, 0x970),
    (0x9F2, 0x9F3),
    (0x9FA, 0x9FB),
    (0xAF1, 0xAF1),
    (0xB70, 0xB70),
    (0xBF3, 0xBFA),
    (0xC7F, 0xC7F),
    (0xCF1, 0xCF2),
    (0xD79, 0xD79),
    (0xDF4, 0xDF4),
    (0xE3F, 0xE3F),
    (0xE4F, 0xE4F),
    (0xE5A, 0xE5B),
    (0xF01, 0xF17),
    (0xF1A, 0xF1F),
    (0xF34, 0xF34),
    (0xF36, 0xF36),
    (0xF38, 0xF38),
    (0xF3A, 0xF3D),
    (0xF85, 0xF85),
    (0xFBE, 0xFC5),
    (0xFC7, 0xFD8),
    (0x104A, 0x104F),
    (0x109E, 0x109F),
    (0x10FB, 0x10FB),
    (0x1360, 0x1368),
    (0x1390, 0x1399),
    (0x1400, 0x1400),
    (0x166D, 0x166E),
    (0x1680, 0x1680),
    (0x169B, 0x169C),
    (0x16EB, 0x16ED),
    (0x1735, 0x1736),
    (0x17B4, 0x17B5),
    (0x17D4, 0x17D6),
    (0x17D8, 0x17DB),
    (0x1800, 0x180A),
    (0x180E, 0x180E),
    (0x1940, 0x1945),
    (0x19DE, 0x19FF),
    (0x1A1E, 0x1A1F),
    (0x1AA0, 0x1AA6),
    (0x1AA8, 0x1AAD),
    (0x1B5A, 0x1B6A),
    (0x1B74, 0x1B7C),
    (0x1C3B, 0x1C3F),
    (0x1C7E, 0x1C7F),
    (0x1CD3, 0x1CD3),
    (0x1FBD, 0x1FBD),
    (0x1FBF, 0x1FC1),
    (0x1FCD, 0x1FCF),
    (0x1FDD, 0x1FDF),
    (0x1FED, 0x1FEF),
    (0x1FFD, 0x206F),
    (0x207A, 0x207E),
    (0x208A, 0x208E),
    (0x20A0, 0x20B8),
    (0x2100, 0x2101),
    (0x2103, 0x2106),
    (0x2108, 0x2109),
    (0x2114, 0x2114),
    (0x2116, 0x2118),
    (0x211E, 0x2123),
    (0x2125, 0x2125),
    (0x2127, 0x2127),
    (0x2129, 0x2129),
    (0x212E, 0x212E),
    (0x213A, 0x213B),
    (0x2140, 0x2144),
    (0x214A, 0x214D),
    (0x214F, 0x214F),
    (0x2190, 0x244A),
    (0x249C, 0x24E9),
    (0x2500, 0x2775),
    (0x2794, 0x2B59),
    (0x2CE5, 0x2CEA),
    (0x2CF9, 0x2CFC),
    (0x2CFE, 0x2CFF),
    (0x2E00, 0x2E2E),
    (0x2E30, 0x3004),
    (0x3008, 0x3020),
    (0x3030, 0x3030),
    (0x3036, 0x3037),
    (0x303D, 0x303F),
    (0x309B, 0x309C),
    (0x30A0, 0x30A0),
    (0x30FB, 0x30FB),
    (0x3190, 0x3191),
    (0x3196, 0x319F),
    (0x31C0, 0x31E3),
    (0x3200, 0x321E),
    (0x322A, 0x3250),
    (0x3260, 0x327F),
    (0x328A, 0x32B0),
    (0x32C0, 0x33FF),
    (0x4DC0, 0x4DFF),
    (0xA490, 0xA4C6),
    (0xA4FE, 0xA4FF),
    (0xA60D, 0xA60F),
    (0xA673, 0xA673),
    (0xA67E, 0xA67E),
    (0xA6F2, 0xA716),
    (0xA720, 0xA721),
    (0xA789, 0xA78A),
    (0xA828, 0xA82B),
    (0xA836, 0xA839),
    (0xA874, 0xA877),
    (0xA8CE, 0xA8CF),
    (0xA8F8, 0xA8FA),
    (0xA92E, 0xA92F),
    (0xA95F, 0xA95F),
    (0xA9C1, 0xA9CD),
    (0xA9DE, 0xA9DF),
    (0xAA5C, 0xAA5F),
    (0xAA77, 0xAA79),
    (0xAADE, 0xAADF),
    (0xABEB, 0xABEB),
    (0xE000, 0xF8FF),
    (0xFB29, 0xFB29),
    (0xFD3E, 0xFD3F),
    (0xFDFC, 0xFDFD),
    (0xFE10, 0xFE19),
    (0xFE30, 0xFE6B),
    (0xFEFF, 0xFF0F),
    (0xFF1A, 0xFF20),
    (0xFF3B, 0xFF40),
    (0xFF5B, 0xFF65),
    (0xFFE0, 0xFFFD),
];
