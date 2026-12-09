//! `PoStreamReader`: reads `.po` items line by line, like PHP (the same
//! state machine, the same error messages, the same recovery).

use rupal_php_compat::ArrayKey;

use super::{PoHeader, PoItem, PoValue, php_trim};

/// A syntax error that `PoStreamReader` records; the line is skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoReadError {
    pub kind: PoReadErrorKind,
    /// 1-based line number.
    pub line: usize,
}

/// The error messages of `PoStreamReader::readLine()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoReadErrorKind {
    MsgstrExpected,
    MsgidPluralExpected,
    SyntaxError,
    MsgidUnexpected,
    MsgidInvalid,
    MsgctxtUnexpected,
    MsgctxtInvalid,
    MsgstrArrUnexpected,
    MsgstrArrInvalid,
    MsgstrUnexpected,
    MsgstrInvalid,
    ContinuationExpected,
    UnexpectedString,
    EndedUnexpectedly,
}

impl PoReadError {
    /// The PHP message (`FormattableMarkup`, `%uri` in `<em class="placeholder">`).
    pub fn message(&self, uri: &str) -> String {
        use PoReadErrorKind as K;
        let text = match self.kind {
            K::MsgstrExpected => {
                "The translation stream %uri contains an error: \"msgstr\" was expected but not found on line %line."
            }
            K::MsgidPluralExpected => {
                "The translation stream %uri contains an error: \"msgid_plural\" was expected but not found on line %line."
            }
            K::SyntaxError => "The translation stream %uri contains a syntax error on line %line.",
            K::MsgidUnexpected => {
                "The translation stream %uri contains an error: \"msgid\" is unexpected on line %line."
            }
            K::MsgidInvalid => {
                "The translation stream %uri contains an error: invalid format for \"msgid\" on line %line."
            }
            K::MsgctxtUnexpected => {
                "The translation stream %uri contains an error: \"msgctxt\" is unexpected on line %line."
            }
            K::MsgctxtInvalid => {
                "The translation stream %uri contains an error: invalid format for \"msgctxt\" on line %line."
            }
            K::MsgstrArrUnexpected => {
                "The translation stream %uri contains an error: \"msgstr[]\" is unexpected on line %line."
            }
            K::MsgstrArrInvalid => {
                "The translation stream %uri contains an error: invalid format for \"msgstr[]\" on line %line."
            }
            K::MsgstrUnexpected => {
                "The translation stream %uri contains an error: \"msgstr\" is unexpected on line %line."
            }
            K::MsgstrInvalid => {
                "The translation stream %uri contains an error: invalid format for \"msgstr\" on line %line."
            }
            K::ContinuationExpected => {
                "The translation stream %uri contains an error: string continuation expected on line %line."
            }
            K::UnexpectedString => {
                "The translation stream %uri contains an error: unexpected string on line %line."
            }
            K::EndedUnexpectedly => "The translation stream %uri ended unexpectedly at line %line.",
        };
        text.replace(
            "%uri",
            &format!(
                "<em class=\"placeholder\">{}</em>",
                crate::html::escape(uri)
            ),
        )
        .replace(
            "%line",
            &format!("<em class=\"placeholder\">{}</em>", self.line),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    Comment,
    Msgctxt,
    Msgid,
    MsgidPlural,
    Msgstr,
    MsgstrArr,
}

/// A value of the item being read (`$this->currentItem['msgid']` etc.).
#[derive(Debug, Clone)]
enum Part {
    Str(Vec<u8>),
    List(Vec<(ArrayKey, Vec<u8>)>),
}

#[derive(Debug, Clone, Default)]
struct Current {
    comments: Vec<Vec<u8>>,
    msgctxt: Option<Vec<u8>>,
    msgid: Option<Part>,
    msgstr: Option<Part>,
}

/// `PoStreamReader` over the bytes of a `.po` file.
#[derive(Debug, Clone)]
pub struct PoStreamReader {
    data: Vec<u8>,
    pos: usize,
    line_number: usize,
    context: Context,
    current: Current,
    plural_index: ArrayKey,
    langcode: Option<String>,
    header: Option<PoHeader>,
    last_item: Option<PoItem>,
    finished: bool,
    errors: Vec<PoReadError>,
    /// The stream ended inside an item (PHP throws).
    failed: bool,
}

/// Where PHP's `PoStreamReader` throws (both are `TypeError`s in PHP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoStreamError {
    /// The header item (the first item) is a plural item: `trim()` of an
    /// array in `open()`.
    PluralHeader,
    /// The stream ends inside an item (after `msgid`, `msgctxt` or
    /// `msgid_plural` without `msgstr`): PHP builds the "ended unexpectedly"
    /// message without arguments, which throws.
    EndedUnexpectedly,
}

impl std::fmt::Display for PoStreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::PluralHeader => "the header item of the .po file is a plural item",
            Self::EndedUnexpectedly => "the .po file ended inside an item",
        })
    }
}

impl std::error::Error for PoStreamError {}

impl PoStreamReader {
    /// `setURI()` + `setLangcode()` + `open()`: reads the first item as the
    /// header (it is not returned by [`Self::read_item`], as in PHP).
    pub fn open(data: Vec<u8>, langcode: Option<String>) -> Result<Self, PoStreamError> {
        let mut reader = PoStreamReader {
            data,
            pos: 0,
            line_number: 0,
            context: Context::Comment,
            current: Current::default(),
            plural_index: ArrayKey::Int(0),
            langcode,
            header: None,
            last_item: None,
            finished: false,
            errors: Vec::new(),
            failed: false,
        };
        if let Some(item) = reader.read_item()? {
            let translation = match &item.translation {
                Some(PoValue::Text(t)) => t.as_str(),
                None => "",
                Some(PoValue::List(_)) => return Err(PoStreamError::PluralHeader),
            };
            // `@date()` is only used when writing; readers keep it empty.
            let mut header = PoHeader::new(None, "");
            header.set_from_string(php_trim(translation));
            reader.header = Some(header);
        }
        Ok(reader)
    }

    /// The header read by [`Self::open`].
    pub fn header(&self) -> Option<&PoHeader> {
        self.header.as_ref()
    }

    /// The recorded errors (PHP keeps them in a protected property).
    pub fn errors(&self) -> &[PoReadError] {
        &self.errors
    }

    /// `getSeek()`: the byte offset in the file.
    pub fn seek(&self) -> usize {
        self.pos
    }

    /// `setSeek()`.
    pub fn set_seek(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
        self.finished = false;
    }

    /// `readItem()`: the next item, `None` at the end.
    pub fn read_item(&mut self) -> Result<Option<PoItem>, PoStreamError> {
        self.last_item = None;
        while !self.finished && self.last_item.is_none() {
            self.read_line();
            if self.failed {
                return Err(PoStreamError::EndedUnexpectedly);
            }
        }
        Ok(self.last_item.take())
    }

    /// `fgets()`.
    fn next_line(&mut self) -> Option<Vec<u8>> {
        if self.pos >= self.data.len() {
            return None;
        }
        let rest = &self.data[self.pos..];
        let len = rest
            .iter()
            .position(|b| *b == b'\n')
            .map_or(rest.len(), |p| p + 1);
        let line = rest[..len].to_vec();
        self.pos += len;
        Some(line)
    }

    fn error(&mut self, kind: PoReadErrorKind) {
        self.errors.push(PoReadError {
            kind,
            line: self.line_number,
        });
    }

    fn read_line(&mut self) {
        use PoReadErrorKind as K;
        let raw = self.next_line();
        self.finished = raw.is_none();
        let at_end = raw.is_none();
        if let Some(mut line) = raw {
            if self.line_number == 0 {
                line = replace_all(&line, b"\xEF\xBB\xBF", b"");
                self.plural_index = ArrayKey::Int(0);
            }
            self.line_number += 1;
            let line = replace_all(&line, b"\\\n", b"");
            let line = trim(&line).to_vec();
            if line.starts_with(b"#") {
                match self.context {
                    Context::Comment => self.current.comments.push(line[1..].to_vec()),
                    Context::Msgstr | Context::MsgstrArr => {
                        self.finish_item();
                        self.current.comments.push(line[1..].to_vec());
                        self.context = Context::Comment;
                    }
                    _ => self.error(K::MsgstrExpected),
                }
                return;
            } else if line.starts_with(b"msgid_plural") {
                if self.context != Context::Msgid {
                    return self.error(K::MsgidPluralExpected);
                }
                let Some(quoted) = parse_quoted(trim(&line[12..])) else {
                    return self.error(K::SyntaxError);
                };
                let list = match self.current.msgid.take() {
                    Some(Part::Str(s)) => vec![(ArrayKey::Int(0), s)],
                    Some(Part::List(l)) => l,
                    None => Vec::new(),
                };
                let mut list = list;
                push_list(&mut list, quoted);
                self.current.msgid = Some(Part::List(list));
                self.context = Context::MsgidPlural;
                return;
            } else if line.starts_with(b"msgid") {
                match self.context {
                    Context::Msgstr | Context::MsgstrArr => self.finish_item(),
                    Context::Msgid => return self.error(K::MsgidUnexpected),
                    _ => {}
                }
                let Some(quoted) = parse_quoted(trim(&line[5..])) else {
                    return self.error(K::MsgidInvalid);
                };
                self.current.msgid = Some(Part::Str(quoted));
                self.context = Context::Msgid;
                return;
            } else if line.starts_with(b"msgctxt") {
                match self.context {
                    Context::Msgstr | Context::MsgstrArr => self.finish_item(),
                    _ if self
                        .current
                        .msgctxt
                        .as_deref()
                        .is_some_and(|c| !(c.is_empty() || c == b"0")) =>
                    {
                        return self.error(K::MsgctxtUnexpected);
                    }
                    _ => {}
                }
                let Some(quoted) = parse_quoted(trim(&line[7..])) else {
                    return self.error(K::MsgctxtInvalid);
                };
                self.current.msgctxt = Some(quoted);
                self.context = Context::Msgctxt;
                return;
            } else if line.starts_with(b"msgstr[") {
                if !matches!(
                    self.context,
                    Context::Msgid | Context::Msgctxt | Context::MsgidPlural | Context::MsgstrArr
                ) {
                    return self.error(K::MsgstrArrUnexpected);
                }
                let Some(close) = line.iter().position(|b| *b == b']') else {
                    return self.error(K::MsgstrArrInvalid);
                };
                // `substr($from_bracket, 1, strpos($from_bracket, ']') - 1)`.
                self.plural_index = ArrayKey::php(&line[7..close]);
                let after_space = line
                    .iter()
                    .position(|b| *b == b' ')
                    .map_or(&[][..], |p| &line[p..]);
                let Some(quoted) = parse_quoted(trim(after_space)) else {
                    return self.error(K::MsgstrArrInvalid);
                };
                let mut list = match self.current.msgstr.take() {
                    Some(Part::List(l)) => l,
                    _ => Vec::new(),
                };
                set_list(&mut list, self.plural_index.clone(), quoted);
                self.current.msgstr = Some(Part::List(list));
                self.context = Context::MsgstrArr;
                return;
            } else if line.starts_with(b"msgstr") {
                if !matches!(self.context, Context::Msgid | Context::Msgctxt) {
                    return self.error(K::MsgstrUnexpected);
                }
                let Some(quoted) = parse_quoted(trim(&line[6..])) else {
                    return self.error(K::MsgstrInvalid);
                };
                self.current.msgstr = Some(Part::Str(quoted));
                self.context = Context::Msgstr;
                return;
            } else if !line.is_empty() {
                let Some(quoted) = parse_quoted(&line) else {
                    return self.error(K::ContinuationExpected);
                };
                match self.context {
                    Context::Msgid | Context::MsgidPlural => match &mut self.current.msgid {
                        Some(Part::List(l)) => {
                            // `$msgid[count($msgid) - 1] .= $quoted`.
                            let last = ArrayKey::Int(l.len() as i64 - 1);
                            append_list(l, last, &quoted);
                        }
                        Some(Part::Str(s)) => s.extend_from_slice(&quoted),
                        None => self.current.msgid = Some(Part::Str(quoted)),
                    },
                    Context::Msgctxt => self
                        .current
                        .msgctxt
                        .get_or_insert_with(Vec::new)
                        .extend_from_slice(&quoted),
                    Context::Msgstr => match &mut self.current.msgstr {
                        Some(Part::Str(s)) => s.extend_from_slice(&quoted),
                        _ => self.current.msgstr = Some(Part::Str(quoted)),
                    },
                    Context::MsgstrArr => {
                        let index = self.plural_index.clone();
                        match &mut self.current.msgstr {
                            Some(Part::List(l)) => append_list(l, index, &quoted),
                            _ => self.current.msgstr = Some(Part::List(vec![(index, quoted)])),
                        }
                    }
                    Context::Comment => self.error(K::UnexpectedString),
                }
                return;
            }
        }
        // End of stream, or an empty line.
        match self.context {
            Context::Msgstr | Context::MsgstrArr => self.finish_item(),
            Context::Comment => {}
            _ if at_end => self.failed = true,
            _ => self.error(K::EndedUnexpectedly),
        }
    }

    /// `setItemFromArray($this->currentItem)` and reset the current item.
    fn finish_item(&mut self) {
        let current = std::mem::take(&mut self.current);
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        let comment = shorten_comments(current.comments);
        let (translation, plural) = match current.msgstr {
            Some(Part::List(mut l)) => {
                sort_keys(&mut l);
                (
                    Some(PoValue::List(
                        l.into_iter().map(|(k, v)| (k, text(v))).collect(),
                    )),
                    true,
                )
            }
            Some(Part::Str(s)) => (Some(PoValue::Text(text(s))), false),
            None => (None, false),
        };
        let source = current.msgid.map(|m| match m {
            Part::Str(s) => PoValue::Text(text(s)),
            Part::List(l) => PoValue::List(l.into_iter().map(|(k, v)| (k, text(v))).collect()),
        });
        self.last_item = Some(PoItem {
            langcode: self.langcode.clone(),
            context: current.msgctxt.map(text).unwrap_or_default(),
            source,
            translation,
            plural,
            comment: Some(text(comment)),
        });
        self.context = Context::Comment;
    }
}

/// `$list[] = $value`.
fn push_list(list: &mut Vec<(ArrayKey, Vec<u8>)>, value: Vec<u8>) {
    let next = list
        .iter()
        .filter_map(|(k, _)| match k {
            ArrayKey::Int(i) => Some(*i),
            ArrayKey::Str(_) => None,
        })
        .max()
        .map_or(0, |m| m + 1);
    list.push((ArrayKey::Int(next), value));
}

/// `$list[$key] = $value`.
fn set_list(list: &mut Vec<(ArrayKey, Vec<u8>)>, key: ArrayKey, value: Vec<u8>) {
    match list.iter_mut().find(|(k, _)| *k == key) {
        Some((_, v)) => *v = value,
        None => list.push((key, value)),
    }
}

/// `$list[$key] .= $value` (an undefined key starts empty).
fn append_list(list: &mut Vec<(ArrayKey, Vec<u8>)>, key: ArrayKey, value: &[u8]) {
    match list.iter_mut().find(|(k, _)| *k == key) {
        Some((_, v)) => v.extend_from_slice(value),
        None => list.push((key, value.to_vec())),
    }
}

/// `ksort()` with PHP 8 key comparison (stable).
fn sort_keys(list: &mut [(ArrayKey, Vec<u8>)]) {
    list.sort_by(|(a, _), (b, _)| match (a, b) {
        (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
        _ => {
            let (x, y) = (a.to_php_string(), b.to_php_string());
            // A numeric string compares with an int as a number.
            let num = |s: &[u8]| {
                std::str::from_utf8(s)
                    .ok()
                    .and_then(|t| t.trim().parse::<f64>().ok())
            };
            match (num(&x), num(&y)) {
                (Some(p), Some(q)) => p.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal),
                _ => x.cmp(&y),
            }
        }
    });
}

/// PHP `trim()` on bytes.
fn trim(s: &[u8]) -> &[u8] {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b);
    let start = s.iter().take_while(|b| ws(b)).count();
    let end = s.len() - s[start..].iter().rev().take_while(|b| ws(b)).count();
    &s[start..end]
}

fn replace_all(s: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    super::replace_bytes(s, from, to)
}

/// `PoStreamReader::parseQuoted()`.
fn parse_quoted(s: &[u8]) -> Option<Vec<u8>> {
    let first = s.first().copied();
    let last = s.last().copied();
    if first != last {
        return None;
    }
    let inner = if s.len() >= 2 {
        &s[1..s.len() - 1]
    } else {
        &[][..]
    };
    match first {
        Some(b'"') => Some(stripcslashes(inner)),
        Some(b'\'') => Some(inner.to_vec()),
        _ => None,
    }
}

/// PHP `stripcslashes()`.
fn stripcslashes(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'\\' && i + 1 < s.len() {
            i += 1;
            let c = s[i];
            let simple = match c {
                b'n' => Some(b'\n'),
                b'r' => Some(b'\r'),
                b'a' => Some(0x07),
                b't' => Some(b'\t'),
                b'v' => Some(0x0b),
                b'b' => Some(0x08),
                b'f' => Some(0x0c),
                b'\\' => Some(b'\\'),
                _ => None,
            };
            if let Some(b) = simple {
                out.push(b);
                i += 1;
                continue;
            }
            if c == b'x' && s.get(i + 1).is_some_and(u8::is_ascii_hexdigit) {
                let len = if s.get(i + 2).is_some_and(u8::is_ascii_hexdigit) {
                    2
                } else {
                    1
                };
                let hex = std::str::from_utf8(&s[i + 1..i + 1 + len]).unwrap_or("0");
                out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
                i += 1 + len;
                continue;
            }
            let octal = s[i..]
                .iter()
                .take(3)
                .take_while(|b| (b'0'..=b'7').contains(b))
                .count();
            if octal > 0 {
                let oct = std::str::from_utf8(&s[i..i + octal]).unwrap_or("0");
                // `(char) strtol(...)`: keep the low byte.
                out.push((u32::from_str_radix(oct, 8).unwrap_or(0) & 0xff) as u8);
                i += octal;
            } else {
                out.push(c);
                i += 1;
            }
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// `PoStreamReader::shortenComments()`: comments joined with `", "` up to
/// about 130 bytes, each without its first character.
fn shorten_comments(comments: Vec<Vec<u8>>) -> Vec<u8> {
    let mut comm: Vec<u8> = Vec::new();
    for c in comments {
        if comm.len() >= 130 {
            break;
        }
        comm.extend_from_slice(c.get(1..).unwrap_or_default());
        comm.extend_from_slice(b", ");
    }
    // `substr($comm, 0, -2)`.
    let cut = comm.len().saturating_sub(2);
    trim(&comm[..cut]).to_vec()
}
