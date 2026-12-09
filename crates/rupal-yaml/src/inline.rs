//! The inline (flow) parser: Symfony `Inline::parse()` and its helpers, with
//! the flags `PARSE_EXCEPTION_ON_INVALID_TYPE | PARSE_CUSTOM_TAGS | PARSE_CONSTANT`.

use std::collections::HashMap;

use base64::Engine as _;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::YamlError;
use crate::php::{self, IntOrFloat};
use crate::tagged::tagged;

/// The most nodes (scalars and collections) that aliases (`*name`, merge
/// keys) may add to one document. Symfony has no such limit: PHP's
/// per-request `memory_limit` ends a "billion laughs" document, but one
/// `rupal serve` process serves every request (security review 2026-12
/// follow-up, S-12). A million is far above any configuration object.
pub(crate) const MAX_ALIAS_EXPANSION: usize = 1_000_000;

/// The deepest value an alias may stand for: the document's own nesting
/// limit. Without it a chain of anchors (`a2: &a2 [*a1]`, ...) builds values
/// of any depth, and recursive consumers overflow the stack.
pub(crate) const MAX_ALIAS_DEPTH: usize = MAX_NESTING_LEVEL;

/// Anchors (`&name`) and their values, with the alias expansion budget.
#[derive(Debug, Default)]
pub(crate) struct Refs {
    values: HashMap<Vec<u8>, Value>,
    /// Node counts of anchors that an alias used (memo).
    sizes: HashMap<Vec<u8>, usize>,
    /// Nodes added by aliases so far.
    expanded: usize,
}

impl Refs {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Defines (or redefines) the anchor `name`.
    pub(crate) fn insert(&mut self, name: Vec<u8>, value: Value) {
        self.sizes.remove(&name);
        self.values.insert(name, value);
    }

    /// The value of the alias `*name`, counted against
    /// [`MAX_ALIAS_EXPANSION`]; `Ok(None)` for an unknown anchor.
    pub(crate) fn resolve(&mut self, name: &[u8]) -> Result<Option<Value>> {
        let Some(value) = self.values.get(name) else {
            return Ok(None);
        };
        let size = match self.sizes.get(name) {
            Some(n) => *n,
            None => {
                let budget = MAX_ALIAS_EXPANSION.saturating_sub(self.expanded);
                let n = node_count(value, budget)?;
                self.sizes.insert(name.to_vec(), n);
                n
            }
        };
        self.expanded = self.expanded.saturating_add(size);
        if self.expanded > MAX_ALIAS_EXPANSION {
            return Err(err(format!(
                "Aliases expand to more than {MAX_ALIAS_EXPANSION} nodes."
            )));
        }
        Ok(Some(value.clone()))
    }
}

/// The nodes of `value` (iterative: no recursion on deep values); an error
/// past `budget` nodes or past [`MAX_ALIAS_DEPTH`] levels. The walk stops at
/// the budget, so it costs at most `budget + 1` steps.
fn node_count(value: &Value, budget: usize) -> Result<usize> {
    let mut n = 0usize;
    let mut stack: Vec<(&Value, usize)> = vec![(value, 0)];
    while let Some((v, depth)) = stack.pop() {
        n += 1;
        if n > budget {
            return Err(err(format!(
                "Aliases expand to more than {MAX_ALIAS_EXPANSION} nodes."
            )));
        }
        if let Value::Array(a) = v {
            if depth >= MAX_ALIAS_DEPTH {
                return Err(err(format!(
                    "An alias is deeper than the maximum nesting depth of {MAX_ALIAS_DEPTH}."
                )));
            }
            stack.extend(a.iter().map(|(_, c)| (c, depth + 1)));
        }
    }
    Ok(n)
}

type Result<T> = std::result::Result<T, YamlError>;

fn err(msg: impl Into<String>) -> YamlError {
    YamlError::parse(msg)
}

/// `Parser::DEFAULT_MAX_NESTING_LEVEL`: blocks and flow collections together.
pub(crate) const MAX_NESTING_LEVEL: usize = 128;

/// `ParserState::enterNestingLevel()`: the next level, or an error past the maximum.
pub(crate) fn enter_nesting_level(depth: usize) -> Result<usize> {
    if depth >= MAX_NESTING_LEVEL {
        return Err(err(format!(
            "Maximum nesting depth of {MAX_NESTING_LEVEL} exceeded."
        )));
    }
    Ok(depth + 1)
}

/// `Inline::parse()`. `depth` is the nesting level of the caller.
pub(crate) fn parse(value: &[u8], refs: &mut Refs, depth: usize) -> Result<Value> {
    let value = php::trim(value);
    if value.is_empty() {
        return Ok(Value::String(Vec::new()));
    }
    let mut i = 0;
    let tag = parse_tag(value, &mut i)?;
    if let Some(tag) = &tag
        && !tag.is_empty()
        && (i >= value.len() || value[i] == b'#')
    {
        if tag.starts_with(b"php/") {
            return Err(err(format!(
                "Missing value for tag \"{}\".",
                String::from_utf8_lossy(tag)
            )));
        }
        return Ok(tagged(tag, Value::String(Vec::new())));
    }
    let result = match value.get(i) {
        Some(b'[') => {
            let r = parse_sequence(value, &mut i, refs, depth)?;
            i += 1;
            r
        }
        Some(b'{') => {
            let r = parse_mapping(value, &mut i, refs, depth)?;
            i += 1;
            r
        }
        _ => parse_scalar(value, None, &mut i, true, refs)?.0,
    };
    // Some comments are allowed at the end: preg_replace('/\s*#.*$/A', '', $rest).
    let rest = php::substr(value, i);
    let ws = rest.iter().take_while(|b| php::is_pcre_space(**b)).count();
    let left: &[u8] = if rest.get(ws) == Some(&b'#') && !rest[ws..].contains(&b'\n') {
        &[]
    } else {
        rest
    };
    if !left.is_empty() && left != b"0" {
        return Err(err(format!(
            "Unexpected characters near \"{}\".",
            String::from_utf8_lossy(rest)
        )));
    }
    Ok(match tag {
        Some(tag) if !tag.is_empty() => tagged(&tag, result),
        _ => result,
    })
}

/// Removes a comment: `/(?<![ \t])[ \t]++#/` (a white space run before `#`).
pub(crate) fn strip_comment(s: &[u8]) -> &[u8] {
    let mut p = 0;
    while p < s.len() {
        if matches!(s[p], b' ' | b'\t') && (p == 0 || !matches!(s[p - 1], b' ' | b'\t')) {
            let n = php::strspn(s, b" \t", p);
            if s.get(p + n) == Some(&b'#') {
                return &s[..p];
            }
            p += n;
        } else {
            p += 1;
        }
    }
    s
}

/// The delimiters of a scalar in a flow collection.
#[derive(Clone, Copy)]
pub(crate) enum Delims {
    /// Single characters.
    Chars(&'static [u8]),
}

/// `Inline::parseScalar()`. Returns the value and whether it was quoted.
pub(crate) fn parse_scalar(
    scalar: &[u8],
    delimiters: Option<Delims>,
    i: &mut usize,
    evaluate: bool,
    refs: &mut Refs,
) -> Result<(Value, bool)> {
    if let Some(output) = parse_quoted_scalar(scalar, i)? {
        if let Some(Delims::Chars(chars)) = delimiters {
            let j = *i + php::strspn(scalar, b" \n", *i);
            match scalar.get(j) {
                None => {
                    return Err(err(format!(
                        "Unexpected end of line, expected one of \"{}\".",
                        String::from_utf8_lossy(chars)
                    )));
                }
                Some(c) if !chars.contains(c) => {
                    return Err(err(format!(
                        "Unexpected characters ({}).",
                        String::from_utf8_lossy(php::substr(scalar, *i))
                    )));
                }
                Some(_) => {}
            }
        }
        return Ok((Value::String(output), true));
    }
    let output: &[u8] = match delimiters {
        None => {
            let out = php::substr(scalar, *i);
            *i = scalar.len().max(*i);
            strip_comment(out)
        }
        Some(Delims::Chars(chars)) => {
            let mut stop = chars.to_vec();
            stop.push(b'\n');
            let length = php::strcspn(scalar, &stop, *i);
            match scalar.get(*i + length) {
                Some(c) if chars.contains(c) => {}
                _ => {
                    return Err(err(format!(
                        "Malformed inline YAML string: \"{}\".",
                        String::from_utf8_lossy(scalar)
                    )));
                }
            }
            let out = php::trim(&scalar[*i..*i + length]);
            *i += length;
            out
        }
    };
    if let Some(&c) = output.first()
        && matches!(c, b'@' | b'`' | b'|' | b'>' | b'%')
    {
        return Err(err(format!(
            "The reserved indicator \"{}\" cannot start a plain scalar; you need to quote the scalar.",
            char::from(c)
        )));
    }
    if evaluate {
        Ok((evaluate_scalar(output, refs)?, false))
    } else {
        Ok((Value::String(output.to_vec()), false))
    }
}

/// Matches `Inline::REGEX_QUOTED_STRING` at `i`. Returns the end (after the closing quote).
fn match_quoted(s: &[u8], i: usize) -> Option<usize> {
    let quote = *s.get(i)?;
    let mut p = i + 1;
    if quote == b'"' {
        while p < s.len() {
            match s[p] {
                b'"' => return Some(p + 1),
                // `\\.`: `.` does not match "\n".
                b'\\' => {
                    if s.get(p + 1).is_none_or(|c| *c == b'\n') {
                        return None;
                    }
                    p += 2;
                }
                _ => p += 1,
            }
        }
        None
    } else {
        while p < s.len() {
            if s[p] == b'\'' {
                if s.get(p + 1) == Some(&b'\'') {
                    p += 2;
                    continue;
                }
                return Some(p + 1);
            }
            p += 1;
        }
        None
    }
}

/// `Inline::parseQuotedScalar()`.
pub(crate) fn parse_quoted_scalar(scalar: &[u8], i: &mut usize) -> Result<Option<Vec<u8>>> {
    let Some(&quote) = scalar.get(*i).filter(|c| matches!(**c, b'"' | b'\'')) else {
        return Ok(None);
    };
    let Some(end) = match_quoted(scalar, *i) else {
        return Err(err(format!(
            "Malformed inline YAML string: \"{}\".",
            String::from_utf8_lossy(php::substr(scalar, *i))
        )));
    };
    let inner = &scalar[*i + 1..end - 1];
    let output = if quote == b'"' {
        unescape_double_quoted(inner)?
    } else {
        unescape_single_quoted(inner)
    };
    *i = end;
    Ok(Some(output))
}

/// `Unescaper::unescapeSingleQuotedString()`.
fn unescape_single_quoted(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut p = 0;
    while p < s.len() {
        out.push(s[p]);
        p += if s[p] == b'\'' && s.get(p + 1) == Some(&b'\'') {
            2
        } else {
            1
        };
    }
    out
}

/// `Unescaper::utf8chr()`.
fn utf8chr(c: u32, out: &mut Vec<u8>) {
    let c = c % 0x20_0000;
    // The shifts and masks keep each value below 0x100.
    #[allow(clippy::cast_possible_truncation)]
    let b = |v: u32| v as u8;
    if c < 0x80 {
        out.push(b(c));
    } else if c < 0x800 {
        out.extend_from_slice(&[b(0xC0 | c >> 6), b(0x80 | (c & 0x3F))]);
    } else if c < 0x10000 {
        out.extend_from_slice(&[
            b(0xE0 | c >> 12),
            b(0x80 | (c >> 6 & 0x3F)),
            b(0x80 | (c & 0x3F)),
        ]);
    } else {
        out.extend_from_slice(&[
            b(0xF0 | c >> 18),
            b(0x80 | (c >> 12 & 0x3F)),
            b(0x80 | (c >> 6 & 0x3F)),
            b(0x80 | (c & 0x3F)),
        ]);
    }
}

fn hex_value(s: &[u8]) -> Option<u32> {
    std::str::from_utf8(s)
        .ok()
        .filter(|t| t.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|t| u32::from_str_radix(t, 16).ok())
}

/// `Unescaper::unescapeDoubleQuotedString()`.
fn unescape_double_quoted(s: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len());
    let mut p = 0;
    while p < s.len() {
        if s[p] != b'\\' {
            out.push(s[p]);
            p += 1;
            continue;
        }
        let Some(&c) = s.get(p + 1) else {
            out.push(b'\\');
            break;
        };
        let fixed: Option<&[u8]> = match c {
            b'0' => Some(b"\x00"),
            b'a' => Some(b"\x07"),
            b'b' => Some(b"\x08"),
            b't' | b'\t' => Some(b"\t"),
            b'n' => Some(b"\n"),
            b'v' => Some(b"\x0b"),
            b'f' => Some(b"\x0c"),
            b'r' => Some(b"\r"),
            b'e' => Some(b"\x1b"),
            b' ' => Some(b" "),
            b'"' => Some(b"\""),
            b'/' => Some(b"/"),
            b'\\' => Some(b"\\"),
            b'N' => Some("\u{85}".as_bytes()),
            b'_' => Some("\u{a0}".as_bytes()),
            b'L' => Some("\u{2028}".as_bytes()),
            b'P' => Some("\u{2029}".as_bytes()),
            _ => None,
        };
        if let Some(f) = fixed {
            out.extend_from_slice(f);
            p += 2;
            continue;
        }
        let width = match c {
            b'x' => 2,
            b'u' => 4,
            b'U' => 8,
            _ => 0,
        };
        if width > 0 {
            match s.get(p + 2..p + 2 + width).and_then(hex_value) {
                Some(v) => {
                    utf8chr(v, &mut out);
                    p += 2 + width;
                }
                // Too few hex digits: the regex matches `\x` alone and PHP
                // `hexdec(substr('\x', 2))` is 0, so the escape is a NUL byte.
                None => {
                    out.push(0);
                    p += 2;
                }
            }
            continue;
        }
        if c == b'\n' {
            // `.` does not match "\n": the backslash stays.
            out.push(b'\\');
            p += 1;
            continue;
        }
        let ch_len = utf8_len(c);
        return Err(err(format!(
            "Found unknown escape character \"\\{}\".",
            String::from_utf8_lossy(s.get(p + 1..p + 1 + ch_len).unwrap_or(&[]))
        )));
    }
    Ok(out)
}

fn utf8_len(first: u8) -> usize {
    match first {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}

/// `Inline::parseAnchor()`.
fn parse_anchor(value: &[u8], i: &mut usize) -> Option<Vec<u8>> {
    if value.get(*i) != Some(&b'&') {
        return None;
    }
    let n = php::strcspn(value, b" \t,[]{}\n", *i + 1);
    if n == 0 {
        return None;
    }
    let name = value[*i + 1..*i + 1 + n].to_vec();
    *i += 1 + n;
    *i += value[*i..]
        .iter()
        .take_while(|b| php::is_pcre_space(**b))
        .count();
    Some(name)
}

/// `Inline::parseTag()`. `Some(empty)` is the non-specific tag `!`.
fn parse_tag(value: &[u8], i: &mut usize) -> Result<Option<Vec<u8>>> {
    if value.get(*i) != Some(&b'!') {
        return Ok(None);
    }
    let tag_len = php::strcspn(value, b" \t\n[]{},", *i + 1);
    let tag = &value[*i + 1..*i + 1 + tag_len];
    let mut next = *i + tag_len + 1;
    next += php::strspn(value, b" ", next);
    if tag.is_empty()
        && value
            .get(next)
            .is_none_or(|c| matches!(c, b']' | b'}' | b','))
    {
        return Err(err(
            "Using the unquoted scalar value \"!\" is not supported. You must quote it.",
        ));
    }
    if !tag.is_empty()
        && value.get(next).is_none_or(|c| !matches!(c, b'[' | b'{'))
        && (tag[0] == b'!'
            || [&b"str"[..], b"php/const", b"php/enum", b"php/object"].contains(&tag))
    {
        // Handled by evaluate_scalar().
        return Ok(None);
    }
    *i = next;
    if tag.first() == Some(&b'!') {
        return Err(err(format!(
            "The built-in tag \"!{}\" is not implemented.",
            String::from_utf8_lossy(tag)
        )));
    }
    Ok(Some(tag.to_vec()))
}

/// `Inline::parseSequence()`. `i` is at `[`; on return it is at `]`.
fn parse_sequence(sequence: &[u8], i: &mut usize, refs: &mut Refs, depth: usize) -> Result<Value> {
    let depth = enter_nesting_level(depth)?;
    let mut output = PhpArray::new();
    let len = sequence.len();
    *i += 1;
    #[derive(PartialEq)]
    enum Last {
        None,
        Separator,
        Value,
    }
    let mut last = Last::None;
    while *i < len {
        let c = sequence[*i];
        if c == b']' {
            return Ok(Value::Array(output));
        }
        if c == b',' || c == b' ' {
            if c == b',' && last != Last::Value {
                let _ = output.push(Value::Null); // list append; i64::MAX overflow is not reachable for YAML lists
            } else if c == b',' {
                last = Last::Separator;
            }
            *i += 1;
            continue;
        }
        let mut tag = parse_tag(sequence, i)?;
        let anchor = parse_anchor(sequence, i);
        if anchor.is_some() && tag.is_none() {
            tag = parse_tag(sequence, i)?;
        }
        if let Some(anchor) = &anchor
            && sequence.get(*i).is_none_or(|c| matches!(c, b',' | b']'))
        {
            refs.insert(anchor.clone(), Value::Null);
            let value = match &tag {
                Some(t) if !t.is_empty() => tagged(t, Value::Null),
                _ => Value::Null,
            };
            let _ = output.push(value); // list append; i64::MAX overflow is not reachable for YAML lists
            last = Last::Value;
            continue;
        }
        if *i >= len {
            break;
        }
        let mut value = match sequence[*i] {
            b'[' => parse_sequence(sequence, i, refs, depth)?,
            b'{' => parse_mapping(sequence, i, refs, depth)?,
            _ => {
                let evaluate = tag.is_none();
                let offset = *i;
                let (value, quoted) =
                    parse_scalar(sequence, Some(Delims::Chars(b",]")), i, evaluate, refs)?;
                let value = match value {
                    Value::String(s) if !quoted && php::contains(&s, b": ") => {
                        // An embedded mapping: `[a: b, c]`.
                        let mut v = b"{".to_vec();
                        v.extend_from_slice(&s);
                        let end = find_embedded_mapping_end(sequence, offset);
                        if *i < end {
                            v.extend_from_slice(&sequence[*i..end]);
                            *i = end;
                        }
                        v.push(b'}');
                        let mut pos = 0;
                        parse_mapping(&v, &mut pos, refs, depth)?
                    }
                    v => v,
                };
                *i -= 1;
                value
            }
        };
        if let Some(anchor) = anchor {
            refs.insert(anchor, value.clone());
        }
        if let Some(t) = &tag
            && !t.is_empty()
        {
            value = tagged(t, value);
        }
        let _ = output.push(value); // list append; i64::MAX overflow is not reachable for YAML lists
        last = Last::Value;
        *i += 1;
    }
    Err(err(format!(
        "Malformed inline YAML string: \"{}\".",
        String::from_utf8_lossy(sequence)
    )))
}

/// `Inline::findEmbeddedMappingEnd()`: the offset of the `,` or `]` that ends it.
fn find_embedded_mapping_end(s: &[u8], mut i: usize) -> usize {
    let mut closing: Vec<u8> = Vec::new();
    let len = s.len();
    let mut start = i;
    while i < len {
        match s[i] {
            b'[' => {
                closing.push(b']');
                i += 1;
                start = i;
            }
            b'{' => {
                closing.push(b'}');
                i += 1;
                start = i;
            }
            b',' => {
                if closing.is_empty() {
                    return i;
                }
                i += 1;
                start = i;
            }
            c @ (b']' | b'}') => {
                if closing.pop() != Some(c) {
                    return i;
                }
                i += 1;
                start = i;
            }
            b'"' | b'\'' | b'&' | b'*' => {
                let end = i;
                i = start;
                while i <= end && i < len {
                    i = next_token_end(s, i);
                }
            }
            _ => i += php::strcspn(s, b",[]{}\"'&*", i),
        }
    }
    len
}

/// One token of `findEmbeddedMappingEnd()`, or its fallback when no token matches.
fn next_token_end(s: &[u8], i: usize) -> usize {
    let len = s.len();
    match s[i] {
        b' ' | b'\t' | b':' => i + php::strspn(s, b" \t:", i),
        b'"' => match match_quoted(s, i) {
            Some(end) => end,
            None => {
                let mut p = i;
                loop {
                    p += 1;
                    if p >= len || s[p] == b'"' {
                        break;
                    }
                    if s[p] == b'\\' {
                        p += 1;
                    }
                }
                p + 1
            }
        },
        b'\'' => match s[i + 1..].iter().position(|c| *c == b'\'') {
            Some(p) => i + 1 + p + 1,
            None => len + 1,
        },
        b'&' | b'*' => i + 1 + php::strcspn(s, b" \t,[]{}", i + 1),
        b',' | b'[' | b']' | b'{' | b'}' => i + php::strcspn(s, b",:[]{}", i).max(1),
        _ => i + 1 + php::strcspn(s, b":,[]{}", i + 1),
    }
}

fn insert_entry(
    output: &mut PhpArray,
    key: &ArrayKey,
    value: Value,
    allow_overwrite: bool,
) -> Result<()> {
    let exists_non_null = output.get(key.clone()).is_some_and(|v| *v != Value::Null);
    if allow_overwrite || !exists_non_null {
        output.insert(key.clone(), value);
        Ok(())
    } else {
        Err(err(format!(
            "Duplicate key \"{}\" detected.",
            key_text(key)
        )))
    }
}

fn key_text(key: &ArrayKey) -> String {
    match key {
        ArrayKey::Int(n) => n.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

/// `$output += $value` (array union).
pub(crate) fn array_union(output: &mut PhpArray, value: &PhpArray) {
    for (k, v) in value.iter() {
        if output.get(k.clone()).is_none() {
            output.insert(k.clone(), v.clone());
        }
    }
}

/// `Inline::parseMapping()`. `i` is at `{`; on return it is at `}`.
fn parse_mapping(mapping: &[u8], i: &mut usize, refs: &mut Refs, depth: usize) -> Result<Value> {
    let depth = enter_nesting_level(depth)?;
    let mut output = PhpArray::new();
    let len = mapping.len();
    *i += 1;
    let mut allow_overwrite = false;
    'outer: while *i < len {
        match mapping[*i] {
            b' ' | b',' | b'\n' => {
                *i += 1;
                continue;
            }
            b'}' => return Ok(Value::Array(output)),
            _ => {}
        }
        let key_anchor = parse_anchor(mapping, i);
        if *i >= len {
            break;
        }
        let c = mapping[*i];
        if c == b'['
            || c == b'{'
            || (c == b'?' && matches!(mapping.get(*i + 1), Some(b' ' | b'\t')))
        {
            return Err(err("Complex mappings are not supported."));
        }
        let offset_before = *i;
        let is_key_quoted = matches!(c, b'"' | b'\'');
        let rest = &mapping[*i..];
        if rest.starts_with(b"!php/const ") || rest.starts_with(b"!php/enum ") {
            return Err(err(
                "PHP constants and enums are not supported in Rupal YAML.",
            ));
        }
        let (key, _) = parse_scalar(mapping, Some(Delims::Chars(b":")), i, false, refs)?;
        let Value::String(key) = key else {
            return Err(err("Missing mapping key."));
        };
        if offset_before == *i {
            return Err(err("Missing mapping key."));
        }
        if !is_key_quoted && key.contains(&b',') {
            return Err(err(format!(
                "Malformed inline YAML string: \"{}\".",
                String::from_utf8_lossy(mapping)
            )));
        }
        let is_key_evaluated = !is_key_quoted && key.starts_with(b"*");
        let array_key = if is_key_evaluated {
            match evaluate_scalar(&key, refs)? {
                Value::String(s) => php::array_key(&s),
                Value::Int(n) => ArrayKey::Int(n),
                _ => {
                    return Err(err(
                        "Non-string keys are not supported. Quote your evaluable mapping keys instead.",
                    ));
                }
            }
        } else {
            php::array_key(&key)
        };
        let Some(colon) = mapping[*i..].iter().position(|b| *b == b':') else {
            break;
        };
        *i += colon;
        if !is_key_quoted && !is_key_evaluated {
            let evaluated = evaluate_scalar(&key, refs)?;
            let same = matches!(&evaluated, Value::String(s) if *s == key);
            if !key.is_empty()
                && !same
                && (!matches!(evaluated, Value::String(_)) || key[0] == b'!')
                && !matches!(evaluated, Value::Int(_))
            {
                return Err(err(
                    "Implicit casting of incompatible mapping keys to strings is not supported. Quote your evaluable mapping keys instead.",
                ));
            }
        }
        if !is_key_quoted
            && mapping
                .get(*i + 1)
                .is_none_or(|c| !matches!(c, b' ' | b',' | b'[' | b']' | b'{' | b'}' | b'\n'))
        {
            return Err(err(
                "Colons must be followed by a space or an indication character (i.e. \" \", \",\", \"[\", \"]\", \"{\", \"}\").",
            ));
        }
        if let Some(a) = key_anchor {
            refs.insert(a, Value::String(key.clone()));
        }
        let is_merge_key = !is_key_quoted && !is_key_evaluated && key == b"<<";
        if is_merge_key {
            allow_overwrite = true;
        }
        while *i < len {
            if matches!(mapping[*i], b':' | b' ' | b'\n') {
                *i += 1;
                continue;
            }
            let mut tag = parse_tag(mapping, i)?;
            let anchor = parse_anchor(mapping, i);
            if anchor.is_some() && tag.is_none() {
                tag = parse_tag(mapping, i)?;
            }
            let wrap = |v: Value| match &tag {
                Some(t) => tagged(t, v),
                None => v,
            };
            if let Some(anchor) = &anchor
                && mapping
                    .get(*i)
                    .is_none_or(|c| matches!(c, b',' | b'}' | b'\n'))
            {
                refs.insert(anchor.clone(), Value::Null);
                if !is_merge_key {
                    insert_entry(&mut output, &array_key, wrap(Value::Null), allow_overwrite)?;
                }
                continue 'outer;
            }
            if *i >= len {
                break;
            }
            let value = match mapping[*i] {
                b'[' => parse_sequence(mapping, i, refs, depth)?,
                b'{' => parse_mapping(mapping, i, refs, depth)?,
                _ => {
                    let (v, _) = parse_scalar(
                        mapping,
                        Some(Delims::Chars(b",}\n")),
                        i,
                        tag.is_none(),
                        refs,
                    )?;
                    *i -= 1;
                    v
                }
            };
            if let Some(anchor) = anchor {
                refs.insert(anchor, value.clone());
            }
            if is_merge_key {
                match &value {
                    Value::Array(a) if mapping[*i] == b']' => {
                        for (_, item) in a.iter() {
                            let Value::Array(item) = item else {
                                return Err(err("Merge items must be arrays."));
                            };
                            array_union(&mut output, item);
                        }
                    }
                    Value::Array(a) => array_union(&mut output, a),
                    _ => {
                        return Err(err(
                            "YAML merge keys used with a scalar value instead of an array.",
                        ));
                    }
                }
            } else {
                insert_entry(&mut output, &array_key, wrap(value), allow_overwrite)?;
            }
            *i += 1;
            continue 'outer;
        }
        break;
    }
    Err(err(format!(
        "Malformed inline YAML string: \"{}\".",
        String::from_utf8_lossy(mapping)
    )))
}

/// `Inline::evaluateScalar()`.
pub(crate) fn evaluate_scalar(scalar: &[u8], refs: &mut Refs) -> Result<Value> {
    let scalar = php::trim(scalar);
    if let Some(name) = scalar.strip_prefix(b"*") {
        let name = strip_comment(name);
        if name.is_empty() {
            return Err(err("A reference must contain at least one character."));
        }
        return refs.resolve(name)?.ok_or_else(|| {
            err(format!(
                "Reference \"{}\" does not exist.",
                String::from_utf8_lossy(name)
            ))
        });
    }
    let lower = scalar.to_ascii_lowercase();
    if lower == b"null" || scalar.is_empty() || scalar == b"~" {
        return Ok(Value::Null);
    }
    if lower == b"true" {
        return Ok(Value::Bool(true));
    }
    if lower == b"false" {
        return Ok(Value::Bool(false));
    }
    if scalar[0] == b'!' {
        return evaluate_builtin_tag(scalar);
    }
    // ^(?:\+|-)?0o(?P<value>[0-7_]++)$
    let unsigned = scalar
        .strip_prefix(b"+")
        .or_else(|| scalar.strip_prefix(b"-"))
        .unwrap_or(scalar);
    if let Some(oct) = unsigned.strip_prefix(b"0o")
        && !oct.is_empty()
        && oct.iter().all(|b| (b'0'..=b'7').contains(b) || *b == b'_')
    {
        let v = php::base_dec(oct, 8);
        let neg = scalar[0] == b'-';
        return Ok(match v {
            IntOrFloat::Int(n) => Value::Int(if neg { -n } else { n }),
            IntOrFloat::Float(f) => Value::Float(if neg { -f } else { f }),
        });
    }
    if matches!(scalar[0], b'+' | b'-' | b'.') || scalar[0].is_ascii_digit() {
        return evaluate_numeric(scalar);
    }
    Ok(Value::String(scalar.to_vec()))
}

fn evaluate_numeric(scalar: &[u8]) -> Result<Value> {
    let mut s = scalar.to_vec();
    // ^[+-]?[0-9][0-9_]*$
    let unsigned = s
        .strip_prefix(b"+")
        .or_else(|| s.strip_prefix(b"-"))
        .unwrap_or(&s);
    if unsigned.first().is_some_and(u8::is_ascii_digit)
        && unsigned.iter().all(|b| b.is_ascii_digit() || *b == b'_')
    {
        s.retain(|b| *b != b'_');
        if s[0] == b'+' {
            s.remove(0);
        }
    }
    let digits = s.strip_prefix(b"-").unwrap_or(&s);
    if php::ctype_digit(&s) || (s[0] == b'-' && php::ctype_digit(digits)) {
        let parsed = std::str::from_utf8(&s)
            .ok()
            .and_then(|t| t.parse::<i64>().ok());
        return Ok(match parsed {
            Some(n) if n.to_string().as_bytes() == s.as_slice() => Value::Int(n),
            _ => Value::String(s),
        });
    }
    let is_hex = s
        .strip_prefix(b"0x")
        .is_some_and(|h| !h.is_empty() && h.iter().all(|b| b.is_ascii_hexdigit() || *b == b'_'));
    if php::is_numeric(&s) || is_hex {
        s.retain(|b| *b != b'_');
        if s.starts_with(b"0x") {
            return Ok(match php::base_dec(&s[2..], 16) {
                IntOrFloat::Int(n) => Value::Int(n),
                IntOrFloat::Float(f) => Value::Float(f),
            });
        }
        return Ok(Value::Float(php::to_float(&s)));
    }
    let lower = s.to_ascii_lowercase();
    match lower.as_slice() {
        b".inf" => return Ok(Value::Float(f64::INFINITY)),
        b".nan" => return Ok(Value::Float(f64::NAN)),
        b"-.inf" => return Ok(Value::Float(f64::NEG_INFINITY)),
        _ => {}
    }
    // ^(-|\+)?[0-9][0-9_]*(\.[0-9_]+)?$
    let unsigned = s
        .strip_prefix(b"+")
        .or_else(|| s.strip_prefix(b"-"))
        .unwrap_or(&s);
    if unsigned.first().is_some_and(u8::is_ascii_digit) {
        let int_len = unsigned
            .iter()
            .take_while(|b| b.is_ascii_digit() || **b == b'_')
            .count();
        let rest = &unsigned[int_len..];
        let ok = rest.is_empty()
            || rest.strip_prefix(b".").is_some_and(|f| {
                !f.is_empty() && f.iter().all(|b| b.is_ascii_digit() || *b == b'_')
            });
        if ok {
            let mut t = s.clone();
            t.retain(|b| *b != b'_');
            return Ok(Value::Float(php::to_float(&t)));
        }
    }
    if let Some(ts) = php::match_timestamp(&s) {
        // Some dates that the regex accepts are not valid dates.
        let Some((unix, micro)) = ts.unix() else {
            return Err(err(format!(
                "The date \"{}\" could not be parsed as it is an invalid date.",
                String::from_utf8_lossy(&s)
            )));
        };
        if micro != 0 {
            // $time->format('U') + $time->format('u') / 1e6
            #[allow(clippy::cast_precision_loss)]
            return Ok(Value::Float(unix as f64 + micro as f64 / 1e6));
        }
        return Ok(Value::Int(unix));
    }
    Ok(Value::String(s))
}

fn evaluate_builtin_tag(scalar: &[u8]) -> Result<Value> {
    if scalar == b"!!str" || scalar == b"!!binary" {
        return Ok(Value::String(Vec::new()));
    }
    if let Some(s) = scalar.strip_prefix(b"!!str ") {
        let mut i = 0;
        return Ok(Value::String(
            parse_quoted_scalar(s, &mut i)?.unwrap_or_else(|| s.to_vec()),
        ));
    }
    if let Some(s) = scalar.strip_prefix(b"! ") {
        return Ok(Value::String(s.to_vec()));
    }
    if scalar.starts_with(b"!php/object") {
        return Err(err(
            "Object support when parsing a YAML file has been disabled.",
        ));
    }
    if scalar.starts_with(b"!php/const") || scalar.starts_with(b"!php/enum") {
        return Err(err(format!(
            "PHP constants and enums are not supported in Rupal YAML: \"{}\".",
            String::from_utf8_lossy(scalar)
        )));
    }
    if scalar == b"!!null" {
        return Ok(Value::Null);
    }
    if let Some(v) = scalar.strip_prefix(b"!!null ") {
        let v = parse_tagged_value(v)?;
        return if [&b""[..], b"~", b"null", b"Null", b"NULL"].contains(&v.as_slice()) {
            Ok(Value::Null)
        } else {
            Err(invalid_tag_value("!!null", &v))
        };
    }
    if let Some(v) = scalar.strip_prefix(b"!!bool ") {
        let v = parse_tagged_value(v)?;
        return match v.as_slice() {
            b"true" | b"True" | b"TRUE" => Ok(Value::Bool(true)),
            b"false" | b"False" | b"FALSE" => Ok(Value::Bool(false)),
            _ => Err(invalid_tag_value("!!bool", &v)),
        };
    }
    if let Some(v) = scalar.strip_prefix(b"!!int ") {
        return resolve_tagged_int(&parse_tagged_value(v)?);
    }
    if let Some(v) = scalar.strip_prefix(b"!!float ") {
        return resolve_tagged_float(&parse_tagged_value(v)?);
    }
    if let Some(v) = scalar.strip_prefix(b"!!binary ") {
        return evaluate_binary_scalar(v);
    }
    Err(err(format!(
        "The string \"{}\" could not be parsed as it uses an unsupported built-in tag.",
        String::from_utf8_lossy(scalar)
    )))
}

fn invalid_tag_value(tag: &str, v: &[u8]) -> YamlError {
    err(format!(
        "The value \"{}\" is not a valid \"{tag}\" value.",
        String::from_utf8_lossy(v)
    ))
}

/// `Inline::parseTaggedValue()`.
fn parse_tagged_value(v: &[u8]) -> Result<Vec<u8>> {
    let mut i = 0;
    match parse_quoted_scalar(v, &mut i)? {
        None => Ok(v.to_vec()),
        Some(_) if i != v.len() => Err(err(format!(
            "Unexpected characters near \"{}\".",
            String::from_utf8_lossy(&v[i..])
        ))),
        Some(u) => Ok(u),
    }
}

/// `Inline::resolveTaggedInt()`.
pub(crate) fn resolve_tagged_int(v: &[u8]) -> Result<Value> {
    let out_of_range = || {
        err(format!(
            "The integer \"{}\" is out of range.",
            String::from_utf8_lossy(v)
        ))
    };
    let based = |digits: &[u8], base: u32| match php::base_dec(digits, base) {
        IntOrFloat::Int(n) => Ok(Value::Int(n)),
        IntOrFloat::Float(_) => Err(out_of_range()),
    };
    if let Some(o) = v.strip_prefix(b"0o")
        && !o.is_empty()
        && o.iter().all(|b| (b'0'..=b'7').contains(b))
    {
        return based(o, 8);
    }
    if let Some(h) = v.strip_prefix(b"0x")
        && !h.is_empty()
        && h.iter().all(u8::is_ascii_hexdigit)
    {
        return based(h, 16);
    }
    let digits = v
        .strip_prefix(b"+")
        .or_else(|| v.strip_prefix(b"-"))
        .unwrap_or(v);
    if php::ctype_digit(digits) {
        let t = std::str::from_utf8(v).unwrap_or("");
        return t
            .trim_start_matches('+')
            .parse::<i64>()
            .map(Value::Int)
            .map_err(|_| out_of_range());
    }
    Err(invalid_tag_value("!!int", v))
}

/// `Inline::resolveTaggedFloat()`.
pub(crate) fn resolve_tagged_float(v: &[u8]) -> Result<Value> {
    // ^[+-]?(?:\.[0-9]++|[0-9]++(?:\.[0-9]*+)?)(?:[eE][+-]?[0-9]++)?$
    let t = v
        .strip_prefix(b"+")
        .or_else(|| v.strip_prefix(b"-"))
        .unwrap_or(v);
    let mut p = 0;
    let int_len = php::strspn(t, b"0123456789", 0);
    let mut ok = false;
    if int_len > 0 {
        p = int_len;
        ok = true;
        if t.get(p) == Some(&b'.') {
            p += 1 + php::strspn(t, b"0123456789", p + 1);
        }
    } else if t.first() == Some(&b'.') {
        let n = php::strspn(t, b"0123456789", 1);
        ok = n > 0;
        p = 1 + n;
    }
    if ok && matches!(t.get(p), Some(b'e' | b'E')) {
        let mut q = p + 1;
        if matches!(t.get(q), Some(b'+' | b'-')) {
            q += 1;
        }
        let n = php::strspn(t, b"0123456789", q);
        if n > 0 {
            p = q + n;
        } else {
            ok = false;
        }
    }
    if ok && p == t.len() {
        return Ok(Value::Float(php::to_float(v)));
    }
    match v {
        b".inf" | b".Inf" | b".INF" | b"+.inf" | b"+.Inf" | b"+.INF" => {
            Ok(Value::Float(f64::INFINITY))
        }
        b"-.inf" | b"-.Inf" | b"-.INF" => Ok(Value::Float(f64::NEG_INFINITY)),
        b".nan" | b".NaN" | b".NAN" => Ok(Value::Float(f64::NAN)),
        _ => Err(invalid_tag_value("!!float", v)),
    }
}

/// `Inline::evaluateBinaryScalar()`.
pub(crate) fn evaluate_binary_scalar(scalar: &[u8]) -> Result<Value> {
    let data: Vec<u8> = scalar
        .iter()
        .copied()
        .filter(|b| !php::is_pcre_space(*b))
        .collect();
    if data.is_empty() {
        return Ok(Value::String(Vec::new()));
    }
    // self::parseScalar($data): plain or quoted.
    let mut i = 0;
    let data = match parse_quoted_scalar(&data, &mut i)? {
        Some(u) => u,
        None => strip_comment(&data).to_vec(),
    };
    if data.is_empty() {
        return Ok(Value::String(Vec::new()));
    }
    if data.len() % 4 != 0 {
        return Err(err(format!(
            "The normalized base64 encoded data (data without whitespace characters) length must be a multiple of four ({} bytes given).",
            data.len()
        )));
    }
    base64::engine::general_purpose::STANDARD
        .decode(&data)
        .map(Value::String)
        .map_err(|_| {
            err(format!(
                "The base64 encoded data ({}) contains invalid characters.",
                String::from_utf8_lossy(&data)
            ))
        })
}
