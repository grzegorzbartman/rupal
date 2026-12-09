//! The block parser: a port of Symfony `Parser` (YAML 8.2).
//!
//! The PHP parser works line by line and parses each nested block with a new
//! parser on the text of that block. This port keeps that structure, so that
//! the edge cases (indentation, empty lines, comments, block scalars) behave
//! the same. The in-place block reading of Symfony (an optimization for big
//! files) is not ported: nested blocks are always copied as text.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::YamlError;
use crate::inline::{self, Refs, array_union, strip_comment};
use crate::php;
use crate::tagged::tagged;

type Result<T> = std::result::Result<T, YamlError>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Context {
    Sequence,
    Mapping,
}

/// One parser for one block of lines.
struct Parser {
    lines: Vec<Vec<u8>>,
    current_line_nb: isize,
    current_line: Vec<u8>,
    /// The line number of the first line in the whole document.
    offset: usize,
    total_number_of_lines: Option<usize>,
    refs_being_parsed: Vec<Vec<u8>>,
    depth: usize,
}

use crate::inline::MAX_NESTING_LEVEL;

/// Parses a YAML document (`Parser::parse()`).
pub(crate) fn parse(input: &[u8]) -> Result<Value> {
    if std::str::from_utf8(input).is_err() {
        return Err(YamlError::parse(
            "The YAML value does not appear to be valid UTF-8.",
        ));
    }
    let mut refs = Refs::new();
    let mut parser = Parser::new(0, None, Vec::new(), 0);
    parser.do_parse(input, &mut refs)
}

fn indentation(line: &[u8]) -> usize {
    php::strspn(line, b" ", 0)
}

/// `Parser::isUnIndentedCollectionItem()`.
fn is_unindented_collection_item(line: &[u8]) -> bool {
    php::rtrim(line) == b"-" || line.starts_with(b"- ")
}

/// `$data[] = $value`.
fn push(data: &mut PhpArray, value: Value) {
    let _ = data.push(value); // list append; i64::MAX overflow is not reachable for YAML lists
}

/// `TAG_PATTERN`: `![\w!.\/:-]+`. Returns the length of the tag (with `!`).
fn match_tag(s: &[u8]) -> Option<usize> {
    if s.first() != Some(&b'!') {
        return None;
    }
    let n = s[1..]
        .iter()
        .take_while(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'!' | b'.' | b'/' | b':' | b'-')
        })
        .count();
    (n > 0).then_some(n + 1)
}

/// A block scalar header: separator, modifiers and tag.
struct BlockHeader {
    tag: Vec<u8>,
    separator: u8,
    modifiers: Vec<u8>,
}

/// `^(?:TAG_PATTERN[ \t]+)?BLOCK_SCALAR_HEADER_PATTERN$` (or with a required tag).
fn match_block_scalar_header(s: &[u8], tag_required: bool) -> Option<BlockHeader> {
    let s = s.strip_suffix(b"\n").unwrap_or(s);
    let mut i = 0;
    let mut tag = Vec::new();
    if let Some(n) = match_tag(s) {
        let ws = php::strspn(s, b" \t", n);
        if ws > 0 {
            tag = s[..n].to_vec();
            i = n + ws;
        }
    }
    if tag_required && tag.is_empty() {
        return None;
    }
    let separator = *s.get(i).filter(|c| matches!(c, b'|' | b'>'))?;
    i += 1;
    // (?P<modifiers>\+|\-|\d+|\+\d+|\-\d+|\d+\+|\d+\-)?
    let start = i;
    let rest = &s[i..];
    let digits = |t: &[u8]| php::strspn(t, b"0123456789", 0);
    let m = match rest.first() {
        Some(b'+' | b'-') => 1 + digits(&rest[1..]),
        Some(c) if c.is_ascii_digit() => {
            let d = digits(rest);
            d + usize::from(matches!(rest.get(d), Some(b'+' | b'-')))
        }
        _ => 0,
    };
    i += m;
    let modifiers = s[start..i].to_vec();
    // (?P<comments>[ \t]+#.*)?$
    if i < s.len() {
        let ws = php::strspn(s, b" \t", i);
        if ws == 0 || s.get(i + ws) != Some(&b'#') || s[i..].contains(&b'\n') {
            return None;
        }
    }
    Some(BlockHeader {
        tag,
        separator,
        modifiers,
    })
}

/// Matches a quoted key at `i` (`Inline::REGEX_QUOTED_STRING`). Returns its end.
fn match_quoted_key(s: &[u8]) -> Option<usize> {
    let quote = *s.first()?;
    let mut p = 1;
    while p < s.len() {
        match s[p] {
            c if c == quote => {
                if quote == b'\'' && s.get(p + 1) == Some(&b'\'') {
                    p += 2;
                    continue;
                }
                return Some(p + 1);
            }
            b'\\' if quote == b'"' => p += 2,
            _ => p += 1,
        }
    }
    None
}

/// The plain key scanner of the key regexes:
/// `[^ :]++| ++(?!:(?:WS|$))|:(?!WS|$)` repeated possessively. Returns the end.
fn scan_plain_key(s: &[u8], start: usize, ws: fn(u8) -> bool) -> usize {
    let colon_ends = |p: usize| -> bool {
        // `:(?:WS|$)` at p
        s.get(p) == Some(&b':') && s.get(p + 1).is_none_or(|c| ws(*c))
    };
    let mut p = start;
    while p < s.len() {
        match s[p] {
            b' ' => {
                let n = php::strspn(s, b" ", p);
                if colon_ends(p + n) {
                    break;
                }
                p += n;
            }
            b':' => {
                if colon_ends(p) {
                    break;
                }
                p += 1;
            }
            _ => p += 1,
        }
    }
    p
}

fn is_space_or_tab(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// The block mapping line regex of `doParse()`. Returns the key and the value.
fn match_mapping_line(line: &[u8]) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    // (?:![^\s]++\s++)?(?:QUOTED|PLAIN) | ![^\s]++(?= +\:)
    let key_body = |start: usize| -> Option<usize> {
        let first = *line.get(start)?;
        if first == b'"' || first == b'\'' {
            match_quoted_key(&line[start..]).map(|e| start + e)
        } else if b" '\"[{!".contains(&first) {
            None
        } else {
            Some(scan_plain_key(line, start + 1, is_space_or_tab))
        }
    };
    if line.first() != Some(&b'!') {
        return finish_mapping_line(line, key_body(0)?);
    }
    // `![^\s]++` needs at least one character after `!`.
    let tag = line.iter().take_while(|b| !php::is_pcre_space(**b)).count();
    if tag < 2 {
        return None;
    }
    let ws = line[tag..]
        .iter()
        .take_while(|b| php::is_pcre_space(**b))
        .count();
    // First alternative: a tag, then a quoted or plain key, then `:`.
    if ws > 0
        && let Some(end) = key_body(tag + ws)
        && let Some(found) = finish_mapping_line(line, end)
    {
        return Some(found);
    }
    // Second alternative: a tag alone as the key (`!foo : bar`).
    let sp = php::strspn(line, b" ", tag);
    if sp == 0 || line.get(tag + sp) != Some(&b':') {
        return None;
    }
    finish_mapping_line(line, tag)
}

/// The end of the mapping line regex after the key: ` *+\:(( |\t)++(?P<value>.+))?$`.
fn finish_mapping_line(line: &[u8], key_end: usize) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let mut p = key_end + php::strspn(line, b" ", key_end);
    if line.get(p) != Some(&b':') {
        return None;
    }
    p += 1;
    let key = line[..key_end].to_vec();
    if p == line.len() {
        return Some((key, None));
    }
    let ws = php::strspn(line, b" \t", p);
    if ws == 0 || p + ws >= line.len() {
        return None;
    }
    Some((key, Some(line[p + ws..].to_vec())))
}

/// The regex that tells if a sequence item value starts an embedded mapping.
fn is_embedded_mapping_item(value: &[u8]) -> bool {
    let Some(&first) = value.first() else {
        return false;
    };
    let key_end = if first == b'"' || first == b'\'' {
        match match_quoted_key(value) {
            Some(e) => e,
            None => return false,
        }
    } else if b" '\"{[".contains(&first) {
        return false;
    } else {
        scan_plain_key(value, 1, php::is_pcre_space)
    };
    let p = key_end + php::strspn(value, b" ", key_end);
    if value.get(p) != Some(&b':') {
        return false;
    }
    value.get(p + 1).is_none_or(|c| php::is_pcre_space(*c))
}

/// `Parser::trimTag()`.
fn trim_tag(value: &[u8]) -> Vec<u8> {
    if value.first() == Some(&b'!') {
        let n = php::strcspn(value, b" \r\n", 1);
        let t = &value[1..1 + n];
        let start = php::strspn(t, b" ", 0);
        return t[start..].to_vec();
    }
    value.to_vec()
}

impl Parser {
    fn new(
        offset: usize,
        total_number_of_lines: Option<usize>,
        refs_being_parsed: Vec<Vec<u8>>,
        depth: usize,
    ) -> Self {
        Self {
            lines: Vec::new(),
            current_line_nb: -1,
            current_line: Vec::new(),
            offset,
            total_number_of_lines,
            refs_being_parsed,
            depth,
        }
    }

    fn real_line(&self) -> usize {
        usize::try_from(self.current_line_nb.max(0)).unwrap_or(0) + self.offset + 1
    }

    fn error(&self, msg: impl Into<String>) -> YamlError {
        YamlError::parse(msg)
            .at_line(self.real_line())
            .with_snippet(&self.current_line)
    }

    fn line(&self, n: isize) -> &[u8] {
        usize::try_from(n)
            .ok()
            .and_then(|n| self.lines.get(n))
            .map_or(&[][..], Vec::as_slice)
    }

    fn num_lines(&self) -> isize {
        isize::try_from(self.lines.len()).unwrap_or(isize::MAX)
    }

    fn move_to_next_line(&mut self) -> bool {
        if self.current_line_nb >= self.num_lines() - 1 {
            return false;
        }
        self.current_line_nb += 1;
        self.current_line = self.line(self.current_line_nb).to_vec();
        true
    }

    fn move_to_previous_line(&mut self) -> bool {
        if self.current_line_nb < 1 {
            return false;
        }
        self.current_line_nb -= 1;
        self.current_line = self.line(self.current_line_nb).to_vec();
        true
    }

    fn has_more_lines(&self) -> bool {
        self.num_lines() - 1 > self.current_line_nb
    }

    fn current_indentation(&self) -> usize {
        indentation(&self.current_line)
    }

    fn is_current_line_empty(&self) -> bool {
        matches!(
            self.current_line.get(self.current_indentation()),
            None | Some(b'#')
        )
    }

    fn is_current_line_blank(&self) -> bool {
        self.current_indentation() == self.current_line.len()
    }

    fn is_current_line_comment(&self) -> bool {
        self.current_line.get(self.current_indentation()) == Some(&b'#')
    }

    fn is_current_line_last_line_in_document(&self) -> bool {
        let total = self.total_number_of_lines.unwrap_or(0);
        let pos = self.offset + usize::try_from(self.current_line_nb.max(0)).unwrap_or(0);
        pos + 1 >= total
    }

    /// The indentation and the text of the next line that is not empty or a comment.
    fn next_content_line(&self) -> Option<(usize, Vec<u8>)> {
        let mut i = self.current_line_nb + 1;
        while i < self.num_lines() {
            let line = self.line(i);
            let indent = indentation(line);
            if !matches!(line.get(indent), None | Some(b'#')) {
                return Some((indent, line.to_vec()));
            }
            i += 1;
        }
        None
    }

    fn is_next_line_indented(&self) -> bool {
        self.next_content_line()
            .is_some_and(|(i, _)| i > self.current_indentation())
    }

    fn is_next_line_unindented_collection(&self) -> bool {
        self.next_content_line().is_some_and(|(i, line)| {
            i == self.current_indentation() && is_unindented_collection_item(&line)
        })
    }

    /// `Parser::isNextLineInBlockScalar()`.
    fn is_next_line_in_block_scalar(&self, value: &[u8]) -> bool {
        if self.current_line_nb + 1 >= self.num_lines() {
            return false;
        }
        // /:[ \t]+(?:TAG[ \t]+)?BLOCK_SCALAR_HEADER$/
        let has_header = value.iter().enumerate().any(|(p, c)| {
            *c == b':'
                && php::strspn(value, b" \t", p + 1) > 0
                && match_block_scalar_header(
                    &value[p + 1 + php::strspn(value, b" \t", p + 1)..],
                    false,
                )
                .is_some()
        });
        if !has_header {
            return false;
        }
        let next = self.line(self.current_line_nb + 1);
        php::trim_chars(next, b" ").is_empty() || indentation(next) > self.current_indentation()
    }

    /// `Parser::cleanup()`.
    fn cleanup(&mut self, value: &[u8]) -> Result<(Vec<u8>, bool)> {
        let mut v = Vec::with_capacity(value.len());
        let mut i = 0;
        while i < value.len() {
            if value[i] == b'\r' {
                v.push(b'\n');
                i += if value.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            } else {
                v.push(value[i]);
                i += 1;
            }
        }
        let is_root = self.total_number_of_lines.is_none();
        if is_root && v.starts_with("\u{feff}".as_bytes()) {
            v.drain(..3);
        }
        // Leading empty and comment lines, and a %YAML directive.
        let mut v = self.remove_leading_lines(v);
        if v.starts_with(b"%YAML")
            && matches!(v.get(5), Some(b':' | b' '))
            && v.get(6).is_some_and(|c| c.is_ascii_digit() || *c == b'.')
        {
            let end = v.iter().position(|b| *b == b'\n');
            if let Some(end) = end {
                v.drain(..=end);
                self.offset += 1;
                v = self.remove_leading_lines(v);
            }
        }
        if !is_root {
            return Ok((v, false));
        }
        // The document start marker.
        let mut count = 0;
        if v.starts_with(b"---") {
            let rest = &v[3..];
            if rest.is_empty() || rest[0] == b'\n' {
                v.drain(..3);
                count = 1;
            } else if is_space_or_tab(rest[0]) {
                let ws = php::strspn(rest, b" \t", 0);
                let line_end = rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len());
                let after = &rest[ws..line_end];
                let props_only = after.first() == Some(&b'%')
                    || (after.first().is_some_and(|c| matches!(c, b'!' | b'&'))
                        && after
                            .split(|b| is_space_or_tab(*b))
                            .filter(|t| !t.is_empty())
                            .take_while(|t| !t.starts_with(b"#"))
                            .all(|t| matches!(t.first(), Some(b'!' | b'&'))));
                let remove = if props_only { 3 + line_end } else { 3 + ws };
                v.drain(..remove);
                count = 1;
            }
        }
        remove_root_anchor(&mut v);
        let offset = self.offset;
        let mut v = self.remove_leading_lines(v);
        let has_content_on_start_marker_line = count == 1 && offset == self.offset;
        // The end marker `...`, followed only by empty or comment lines.
        let mut start = 0;
        while start <= v.len() {
            let end = v[start..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(v.len(), |p| start + p);
            let line = &v[start..end];
            if line.starts_with(b"...") {
                let tail = &line[3..];
                let ws = php::strspn(tail, b" \t", 0);
                let ok_line = tail.is_empty() || (ws > 0 && (ws == tail.len() || tail[ws] == b'#'));
                let rest_ok = v[end..].split(|b| *b == b'\n').skip(1).all(|l| {
                    let t = php::trim_chars(l, b" \t");
                    t.is_empty() || t.starts_with(b"#")
                });
                if ok_line && rest_ok {
                    v.truncate(start);
                    break;
                }
            }
            start = end + 1;
        }
        for line in v.split(|b| *b == b'\n') {
            if (line.starts_with(b"---") || line.starts_with(b"..."))
                && line.get(3).is_none_or(|c| is_space_or_tab(*c))
            {
                return Err(YamlError::parse("Multiple documents are not supported."));
            }
        }
        Ok((v, has_content_on_start_marker_line))
    }

    /// Removes `^(?:[ \t]*+(?:\#[^\n]*+)?+\n)*+` and counts the removed lines.
    fn remove_leading_lines(&mut self, mut v: Vec<u8>) -> Vec<u8> {
        let mut pos = 0;
        let mut removed = 0;
        loop {
            let ws = php::strspn(&v, b" \t", pos);
            let mut p = pos + ws;
            if v.get(p) == Some(&b'#') {
                p += php::strcspn(&v, b"\n", p);
            }
            if v.get(p) == Some(&b'\n') {
                pos = p + 1;
                removed += 1;
            } else {
                break;
            }
        }
        v.drain(..pos);
        self.offset += removed;
        v
    }

    /// `Parser::parseBlock()`.
    fn parse_block(&self, offset: usize, yaml: &[u8], refs: &mut Refs) -> Result<Value> {
        if self.depth + 1 > MAX_NESTING_LEVEL {
            return Err(self.error(format!(
                "Maximum nesting depth of {MAX_NESTING_LEVEL} exceeded."
            )));
        }
        let mut parser = Parser::new(
            offset,
            self.total_number_of_lines,
            self.refs_being_parsed.clone(),
            self.depth + 1,
        );
        parser.do_parse(yaml, refs)
    }

    /// `Parser::doParse()`.
    #[allow(clippy::too_many_lines)]
    fn do_parse(&mut self, input: &[u8], refs: &mut Refs) -> Result<Value> {
        self.current_line_nb = -1;
        self.current_line = Vec::new();
        let (value, has_content_on_start_marker_line) = self.cleanup(input)?;
        self.lines = value.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
        let is_root = self.total_number_of_lines.is_none();
        if is_root {
            self.total_number_of_lines = Some(self.offset + self.lines.len());
        }

        if !self.move_to_next_line() {
            return Ok(Value::Null);
        }
        let mut data = PhpArray::new();
        let mut context: Option<Context> = None;
        let mut allow_overwrite = false;

        while self.is_current_line_empty() {
            if !self.move_to_next_line() {
                return Ok(Value::Null);
            }
        }

        if is_root
            && match_block_scalar_header(php::rtrim(&self.current_line), false).is_some()
            && (self.is_next_line_indented()
                || !self.lines[usize::try_from(self.current_line_nb + 1).unwrap_or(0)..]
                    .iter()
                    .any(|l| matches!(l.get(indentation(l)), Some(c) if *c != b'#')))
        {
            let line = php::rtrim(&self.current_line).to_vec();
            let data = self.parse_value(&line, None, refs)?;
            while self.move_to_next_line() {
                if !self.is_current_line_empty() {
                    return Err(self.error("Unable to parse."));
                }
            }
            return Ok(data);
        }

        let mut tag: Option<Vec<u8>> = None;
        let first = self.current_line.clone();
        if let Some(t) = self.get_line_tag(&first, false)? {
            tag = Some(t);
            loop {
                if !self.move_to_next_line() {
                    return Ok(tagged(
                        tag.as_deref().unwrap_or(b""),
                        Value::String(Vec::new()),
                    ));
                }
                if !self.is_current_line_empty() {
                    break;
                }
            }
        }

        loop {
            if self.is_current_line_empty() {
                if !self.move_to_next_line() {
                    break;
                }
                continue;
            }
            if self.current_line.first() == Some(&b'\t') {
                return Err(self.error("A YAML file cannot contain tabs as indentation."));
            }
            let mut is_ref: Option<Vec<u8>> = None;
            let mut merge_node = false;
            let trimmed_line = php::rtrim(&self.current_line).to_vec();

            if let Some((leadspaces, value)) = self.match_sequence_line(&trimmed_line) {
                if context == Some(Context::Mapping) {
                    return Err(self.error("You cannot define a sequence item when in a mapping."));
                }
                context = Some(Context::Sequence);
                if has_content_on_start_marker_line && self.current_line_nb == 0 {
                    return Err(self.error(
                        "A block collection cannot start on the line of the document start marker (---).",
                    ));
                }
                let mut value = value;
                if let Some(v) = &value
                    && v.first() == Some(&b'!')
                {
                    value = Some(move_anchor_before_tag(v));
                }
                if let Some(v) = &value
                    && v.first() == Some(&b'&')
                    && let Some((name, rest)) = match_reference(v)
                {
                    self.refs_being_parsed.push(name.clone());
                    is_ref = Some(name);
                    value = Some(rest);
                }
                if let Some(v) = &value
                    && v.len() > 1
                    && v[0] == b'?'
                    && v[1] == b' '
                {
                    return Err(self.error("Complex mappings are not supported."));
                }
                let item = match &value {
                    Some(v) if php::trim_chars(v, b" ").starts_with(b"-") => {
                        // Inline first child.
                        let current_line_number = self.real_line() - 1;
                        let seq_indent = leadspaces + 1;
                        let mut sequence_yaml =
                            php::substr(&self.current_line, seq_indent).to_vec();
                        let embed = self.get_next_embed_block(Some(seq_indent), true)?;
                        if current_line_number != self.real_line() - 1 {
                            sequence_yaml.push(b'\n');
                            sequence_yaml.extend_from_slice(&embed);
                        }
                        self.parse_block(current_line_number, &sequence_yaml, refs)?
                    }
                    None => {
                        let off = self.real_line();
                        let embed = self.get_next_embed_block(None, true)?;
                        self.parse_block(off, &embed, refs)?
                    }
                    Some(v)
                        if php::trim_chars(v, b" ").is_empty()
                            || php::ltrim_spaces(v).starts_with(b"#") =>
                    {
                        let off = self.real_line();
                        let embed = self.get_next_embed_block(None, true)?;
                        self.parse_block(off, &embed, refs)?
                    }
                    Some(v) => {
                        let lv = php::ltrim_spaces(v).to_vec();
                        if let Some(sub_tag) = self.get_line_tag(&lv, true)? {
                            let off = self.real_line();
                            let embed = self.get_next_embed_block(None, true)?;
                            let block = self.parse_block(off, &embed, refs)?;
                            tagged(&sub_tag, block)
                        } else if match_block_scalar_header(v, true).is_some() {
                            self.parse_value(v, Some(Context::Sequence), refs)?
                        } else if v[0] == b'!' || is_embedded_mapping_item(&trim_tag(v)) {
                            let current_line_number = self.real_line() - 1;
                            let mut block = v.clone();
                            if self.is_next_line_indented()
                                || self.is_next_line_in_block_scalar(&block)
                            {
                                let indent = self.current_indentation() + leadspaces + 1;
                                let embed = self.get_next_embed_block(Some(indent), false)?;
                                block.push(b'\n');
                                block.extend_from_slice(&embed);
                            }
                            self.parse_block(current_line_number, &block, refs)?
                        } else {
                            self.parse_value(v, Some(Context::Sequence), refs)?
                        }
                    }
                };
                push(&mut data, item.clone());
                if let Some(name) = is_ref {
                    refs.insert(name, item);
                    self.refs_being_parsed.pop();
                }
            } else if let Some((raw_key, value)) = match_mapping_line(&trimmed_line)
                .filter(|(k, _)| !php::contains(k, b" #") || matches!(k[0], b'"' | b'\''))
            {
                if context == Some(Context::Sequence) {
                    return Err(self.error("You cannot define a mapping item when in a sequence."));
                }
                context = Some(Context::Mapping);
                if has_content_on_start_marker_line && self.current_line_nb == 0 {
                    return Err(self.error(
                        "A block collection cannot start on the line of the document start marker (---).",
                    ));
                }
                let mut value = value;
                if let Some(v) = &value
                    && v.first() == Some(&b'!')
                {
                    value = Some(move_anchor_before_tag(v));
                }
                let key = self.parse_key(&raw_key, refs)?;
                let is_merge_key = php::rtrim(&raw_key) == b"<<";
                let mut merge_ref: Option<Vec<u8>> = None;
                if is_merge_key
                    && let Some(v) = &value
                    && v.first() == Some(&b'&')
                {
                    let n = php::strcspn(v, b" ", 1);
                    if n > 0 {
                        merge_ref = Some(v[1..1 + n].to_vec());
                    }
                }
                if is_merge_key && merge_ref.is_none() {
                    merge_node = true;
                    allow_overwrite = true;
                    if let Some(v) = &value
                        && v.first() == Some(&b'*')
                    {
                        let name = strip_comment(&php::rtrim(v)[1..]).to_vec();
                        let Some(ref_value) =
                            refs.resolve(&name).map_err(|e| self.error(e.to_string()))?
                        else {
                            return Err(self.error(format!(
                                "Reference \"{}\" does not exist.",
                                String::from_utf8_lossy(&name)
                            )));
                        };
                        let Value::Array(a) = ref_value else {
                            return Err(self.error(
                                "YAML merge keys used with a scalar value instead of an array.",
                            ));
                        };
                        array_union(&mut data, &a);
                    } else {
                        let current_line_number = self.real_line() - 1;
                        let block = match &value {
                            Some(v) if !v.is_empty() => v.clone(),
                            _ => self.get_next_embed_block(None, false)?,
                        };
                        let parsed = self.parse_block(current_line_number + 1, &block, refs)?;
                        let Value::Array(parsed) = parsed else {
                            return Err(self.error(
                                "YAML merge keys used with a scalar value instead of an array.",
                            ));
                        };
                        if starts_with_sequence(&block) {
                            for (_, item) in parsed.iter() {
                                let Value::Array(item) = item else {
                                    return Err(self.error("Merge items must be arrays."));
                                };
                                array_union(&mut data, item);
                            }
                        } else {
                            array_union(&mut data, &parsed);
                        }
                    }
                } else if !is_merge_key
                    && let Some(v) = &value
                    && v.first() == Some(&b'&')
                    && let Some((name, rest)) = match_reference(v)
                {
                    self.refs_being_parsed.push(name.clone());
                    is_ref = Some(name);
                    value = Some(rest);
                }

                if merge_node {
                    // Merge keys are done.
                } else {
                    let sub_tag = match &value {
                        Some(v) if !v.is_empty() && !v.starts_with(b"#") => {
                            self.get_line_tag(v, true)?
                        }
                        _ => None,
                    };
                    let is_hash = match &value {
                        None => true,
                        Some(v) => v.is_empty() || v.starts_with(b"#") || sub_tag.is_some(),
                    } || is_merge_key;
                    if is_hash {
                        if !self.is_next_line_indented()
                            && !self.is_next_line_unindented_collection()
                        {
                            let v = match &sub_tag {
                                Some(t) => tagged(t, Value::String(Vec::new())),
                                None => Value::Null,
                            };
                            self.insert(&mut data, &key, v, allow_overwrite)?;
                        } else {
                            let off = self.real_line();
                            let embed = self.get_next_embed_block(None, false)?;
                            let v = self.parse_block(off, &embed, refs)?;
                            if is_merge_key {
                                if let Some(name) = &merge_ref {
                                    refs.insert(name.clone(), v.clone());
                                }
                                if let Value::Array(a) = &v {
                                    array_union(&mut data, a);
                                }
                            } else {
                                let v = match &sub_tag {
                                    Some(t) => tagged(t, v),
                                    None => v,
                                };
                                self.insert(&mut data, &key, v, allow_overwrite)?;
                            }
                        }
                    } else {
                        let raw = value.as_deref().unwrap_or(b"");
                        let v = self.parse_value(php::rtrim(raw), Some(Context::Mapping), refs)?;
                        self.insert(&mut data, &key, v, allow_overwrite)?;
                    }
                }
                if let Some(name) = is_ref {
                    if let Some(v) = data.get(key.clone()) {
                        refs.insert(name, v.clone());
                    }
                    self.refs_being_parsed.pop();
                }
            } else if matches!(self.current_line.first(), Some(b'"' | b'\'')) {
                if context.is_some() {
                    return Err(self.error("Unable to parse."));
                }
                let mut cursor = 0;
                let lexed = self.lex_inline_quoted_string(&mut cursor)?;
                return inline::parse(&lexed, refs, self.depth)
                    .map_err(|e| e.at_line(self.real_line()));
            } else if matches!(self.current_line.first(), Some(b'{' | b'[')) {
                if context.is_some() {
                    return Err(self.error("Unable to parse."));
                }
                let mut cursor = 0;
                let closing = if self.current_line[0] == b'{' {
                    b'}'
                } else {
                    b']'
                };
                let lexed = self.lex_inline_structure(&mut cursor, closing, true, self.depth)?;
                let parsed = inline::parse(&lexed, refs, self.depth)
                    .map_err(|e| e.at_line(self.real_line()))?;
                while self.move_to_next_line() {
                    if !self.is_current_line_empty() {
                        return Err(self.error("Unable to parse."));
                    }
                }
                return Ok(parsed);
            } else {
                if self.current_line.len() > 1
                    && self.current_line[0] == b'?'
                    && self.current_line[1] == b' '
                {
                    return Err(self.error("Complex mappings are not supported."));
                }
                // A one-liner, optionally followed by newlines.
                if self.line(0) == php::trim(&value) {
                    let line = self.line(0).to_vec();
                    return inline::parse(&line, refs, self.depth)
                        .map_err(|e| e.at_line(self.real_line()));
                }
                // A multi-line string as a last resort.
                if self.current_line_nb == 0
                    && let Some(v) = self.parse_multiline_plain(refs)?
                {
                    return Ok(v);
                }
                return Err(self.error("Unable to parse."));
            }

            if !self.move_to_next_line() {
                break;
            }
        }

        Ok(match tag {
            Some(t) => tagged(&t, Value::Array(data)),
            None if data.is_empty() => Value::Null,
            None => Value::Array(data),
        })
    }

    /// The last resort of `doParse()`: the whole block is one multi-line plain string.
    fn parse_multiline_plain(&self, refs: &mut Refs) -> Result<Option<Value>> {
        let mut prev_newline = false;
        let mut prev_backslash = false;
        let mut value = Vec::new();
        for line in &self.lines {
            let trimmed = php::trim(line);
            if trimmed.first() == Some(&b'#') {
                continue;
            }
            if self.offset == 0 && line.first() == Some(&b' ') {
                return Err(self.error("Unable to parse."));
            }
            if php::contains(line, b": ") {
                return Err(self.error("Mapping values are not allowed in multi-line blocks."));
            }
            if trimmed.is_empty() {
                value.push(b'\n');
            } else if !prev_newline && !prev_backslash {
                value.push(b' ');
            }
            if !trimmed.is_empty() && line.ends_with(b"\\") {
                value.extend_from_slice(php::ltrim(&line[..line.len() - 1]));
            } else if !trimmed.is_empty() {
                value.extend_from_slice(trimmed);
            }
            prev_newline = trimmed.is_empty();
            prev_backslash = !trimmed.is_empty() && line.ends_with(b"\\");
        }
        // PHP parses this with flags 0: a custom tag is an error there.
        Ok(inline::parse(php::trim(&value), refs, self.depth)
            .ok()
            .filter(|v| !has_tag(v)))
    }

    /// `$data[$key] = $value` with the duplicate key check of `doParse()`.
    fn insert(
        &self,
        data: &mut PhpArray,
        key: &ArrayKey,
        value: Value,
        allow_overwrite: bool,
    ) -> Result<()> {
        let existing = data.get(key.clone());
        if !allow_overwrite && existing.is_some() {
            let k = match key {
                ArrayKey::Int(n) => n.to_string(),
                ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
            };
            return Err(self.error(format!("Duplicate key \"{k}\" detected.")));
        }
        data.insert(key.clone(), value);
        Ok(())
    }

    /// The key of a block mapping line: `Inline::parseScalar($key)` (evaluated).
    fn parse_key(&mut self, raw_key: &[u8], refs: &mut Refs) -> Result<ArrayKey> {
        let key = if raw_key.starts_with(b"*") {
            self.parse_value(raw_key, Some(Context::Mapping), refs)?
        } else {
            let mut i = 0;
            inline::parse_scalar(raw_key, None, &mut i, true, refs)
                .map_err(|e| e.at_line(self.real_line()))?
                .0
        };
        match key {
            Value::String(s) => Ok(php::array_key(&s)),
            Value::Int(n) => Ok(ArrayKey::Int(n)),
            // Symfony checks the type before its float-to-string conversion: float keys fail.
            Value::Float(_) => Err(self.error(
                "Numeric keys are not supported. Quote your evaluable mapping keys instead.",
            )),
            _ => Err(self.error(
                "Non-string keys are not supported. Quote your evaluable mapping keys instead.",
            )),
        }
    }

    /// The sequence line regex `^\-((?P<leadspaces>\s+)(?P<value>.+))?$` on the trimmed line.
    fn match_sequence_line(&self, line: &[u8]) -> Option<(usize, Option<Vec<u8>>)> {
        if self.current_line.first() != Some(&b'-') {
            return None;
        }
        if line == b"-" {
            return Some((0, None));
        }
        let rest = &line[1..];
        let mut ws = rest.iter().take_while(|b| php::is_pcre_space(**b)).count();
        if ws == 0 {
            return None;
        }
        if ws == rest.len() {
            ws -= 1;
            if ws == 0 {
                return None;
            }
        }
        Some((ws, Some(rest[ws..].to_vec())))
    }

    /// `Parser::getLineTag()`.
    fn get_line_tag(&self, value: &[u8], next_line_check: bool) -> Result<Option<Vec<u8>>> {
        let Some(n) = match_tag(value) else {
            return Ok(None);
        };
        // (?: ++(?:#.*+)?+)?+$
        let rest = &value[n..];
        let sp = php::strspn(rest, b" ", 0);
        let ok = rest.is_empty()
            || (sp > 0 && (sp == rest.len() || (rest[sp] == b'#' && !rest.contains(&b'\n'))));
        if !ok {
            return Ok(None);
        }
        if next_line_check
            && !self.is_next_line_indented()
            && (is_unindented_collection_item(&self.current_line)
                || !self.is_next_line_unindented_collection())
        {
            return Ok(None);
        }
        let tag = value[1..n].to_vec();
        if tag.first() == Some(&b'!') {
            if !next_line_check
                && (tag == b"!str" || tag == b"!binary")
                && !self.is_next_line_indented()
            {
                return Ok(None);
            }
            return Err(self.error(format!(
                "The built-in tag \"!{}\" is not implemented.",
                String::from_utf8_lossy(&tag)
            )));
        }
        Ok(Some(tag))
    }

    /// `Parser::getNextEmbedBlock()`.
    fn get_next_embed_block(
        &mut self,
        indent_arg: Option<usize>,
        in_sequence: bool,
    ) -> Result<Vec<u8>> {
        let old_line_indentation = self.current_indentation();
        if !self.move_to_next_line() {
            return Ok(Vec::new());
        }
        let mut next_content_line: Option<Vec<u8>> = None;
        let new_indent: Option<usize> = match indent_arg {
            None => {
                let ni = if self.is_current_line_empty() {
                    self.next_content_line().map(|(ind, line)| {
                        next_content_line = Some(php::substr(&line, ind).to_vec());
                        ind
                    })
                } else {
                    let ind = self.current_indentation();
                    next_content_line = Some(php::substr(&self.current_line, ind).to_vec());
                    Some(ind)
                };
                let unindented = is_unindented_collection_item(&self.current_line);
                if !self.is_current_line_empty() && ni == Some(0) && !unindented {
                    return Err(self.error("Indentation problem."));
                }
                ni
            }
            Some(i) => Some(i),
        };
        let ni = new_indent.unwrap_or(0);
        let mut data: Vec<Vec<u8>> = Vec::new();
        if new_indent.is_none() || self.current_indentation() >= ni {
            data.push(php::substr(&self.current_line, ni).to_vec());
        } else if self.is_current_line_empty() || self.is_current_line_comment() {
            data.push(self.current_line.clone());
        } else {
            self.move_to_previous_line();
            return Ok(Vec::new());
        }
        let next_content_line = next_content_line.unwrap_or_else(|| data[0].clone());
        if in_sequence
            && new_indent == Some(old_line_indentation)
            && next_content_line.first() == Some(&b'-')
        {
            self.move_to_previous_line();
            return Ok(Vec::new());
        }
        let mut is_unindented = is_unindented_collection_item(&self.current_line);
        let mut is_comment = self.is_current_line_comment();
        let last = self.num_lines() - 1;
        while self.current_line_nb < last {
            self.current_line_nb += 1;
            let line = self.line(self.current_line_nb).to_vec();
            let indent = indentation(&line);
            let first = line.get(indent).copied();
            if is_comment && !is_unindented {
                is_unindented = is_unindented_collection_item(&line);
                is_comment = first == Some(b'#');
            }
            if is_unindented
                && first.is_some()
                && first != Some(b'#')
                && new_indent == Some(indent)
                && !is_unindented_collection_item(&line)
            {
                self.current_line_nb -= 1;
                break;
            }
            if first.is_none() || new_indent.is_none() || indent >= ni {
                data.push(php::substr(&line, ni).to_vec());
            } else if first == Some(b'#') {
                data.push(line);
            } else if indent == 0 {
                self.current_line_nb -= 1;
                break;
            } else {
                return Err(self.error("Indentation problem."));
            }
        }
        self.current_line = self.line(self.current_line_nb).to_vec();
        Ok(data.join(&b'\n'))
    }

    /// `Parser::parseValue()`.
    fn parse_value(
        &mut self,
        value: &[u8],
        context: Option<Context>,
        refs: &mut Refs,
    ) -> Result<Value> {
        if let Some(name) = value.strip_prefix(b"*") {
            let name = strip_comment(name);
            let resolved = refs.resolve(name).map_err(|e| self.error(e.to_string()))?;
            return resolved.ok_or_else(|| {
                let circular = self.refs_being_parsed.iter().any(|r| r == name);
                self.error(format!(
                    "{} \"{}\" {}.",
                    if circular {
                        "Circular reference for"
                    } else {
                        "Reference"
                    },
                    String::from_utf8_lossy(name),
                    if circular {
                        "detected"
                    } else {
                        "does not exist"
                    }
                ))
            });
        }
        if matches!(value.first(), Some(b'!' | b'|' | b'>'))
            && let Some(header) = match_block_scalar_header(value, false)
        {
            if !header.tag.is_empty() && header.tag.get(1) != Some(&b'!') {
                // PARSE_CUSTOM_TAGS is on: custom tags are allowed.
            }
            let chomping: Vec<u8> = header
                .modifiers
                .iter()
                .copied()
                .filter(|b| !b.is_ascii_digit())
                .collect();
            let digits: Vec<u8> = header
                .modifiers
                .iter()
                .copied()
                .filter(u8::is_ascii_digit)
                .collect();
            let indent = std::str::from_utf8(&digits)
                .ok()
                .and_then(|t| t.parse::<usize>().ok())
                .unwrap_or(0);
            let text = self.parse_block_scalar(header.separator, &chomping, indent);
            return self.resolve_block_scalar_tag(&header.tag, text);
        }
        let result = (|| -> Result<Value> {
            match value.first() {
                Some(b'{' | b'[') => {
                    let mut cursor = php::rtrim(&self.current_line)
                        .len()
                        .saturating_sub(php::rtrim(value).len());
                    let closing = if value[0] == b'{' { b'}' } else { b']' };
                    let lexed =
                        self.lex_inline_structure(&mut cursor, closing, true, self.depth)?;
                    inline::parse(&lexed, refs, self.depth)
                }
                Some(b'"' | b'\'') => {
                    let mut cursor = php::rtrim(&self.current_line)
                        .len()
                        .saturating_sub(php::rtrim(value).len());
                    let lexed = self.lex_inline_quoted_string(&mut cursor)?;
                    let parsed = inline::parse(&lexed, refs, self.depth)?;
                    let rest = php::substr(&self.current_line, cursor);
                    let ws = rest.iter().take_while(|b| php::is_pcre_space(**b)).count();
                    let rest = &rest[ws..];
                    // PHP: `if (preg_replace(...))`: the rest "0" is falsy and allowed.
                    if !rest.is_empty()
                        && php::substr(&self.current_line, cursor) != b"0"
                        && !(rest[0] == b'#' && !rest.contains(&b'\n'))
                    {
                        return Err(YamlError::parse(format!(
                            "Unexpected characters near \"{}\".",
                            String::from_utf8_lossy(php::substr(&self.current_line, cursor))
                        )));
                    }
                    Ok(parsed)
                }
                _ => {
                    let mut lines: Vec<Vec<u8>> = Vec::new();
                    while self.move_to_next_line() {
                        if self.current_indentation() == 0 {
                            self.move_to_previous_line();
                            break;
                        }
                        if self.is_current_line_comment() {
                            break;
                        }
                        if context == Some(Context::Mapping)
                            && php::contains(&self.current_line, b": ")
                        {
                            return Err(YamlError::parse(
                                "A colon cannot be used in an unquoted mapping value.",
                            ));
                        }
                        lines.push(php::trim(&self.current_line).to_vec());
                    }
                    let mut v = value.to_vec();
                    let mut previous_blank = false;
                    for line in &lines {
                        if line.is_empty() {
                            v.push(b'\n');
                            previous_blank = true;
                        } else if previous_blank {
                            v.extend_from_slice(line);
                            previous_blank = false;
                        } else {
                            v.push(b' ');
                            v.extend_from_slice(line);
                        }
                    }
                    let parsed = inline::parse(&v, refs, self.depth)?;
                    if context == Some(Context::Mapping)
                        && let Value::String(s) = &parsed
                        && !matches!(v.first(), Some(b'"' | b'\'' | b'[' | b'{' | b'!'))
                        && php::contains(s, b": ")
                    {
                        return Err(YamlError::parse(
                            "A colon cannot be used in an unquoted mapping value.",
                        ));
                    }
                    Ok(parsed)
                }
            }
        })();
        result.map_err(|e| e.caught_at(self.real_line(), &self.current_line))
    }

    fn resolve_block_scalar_tag(&self, tag: &[u8], data: Vec<u8>) -> Result<Value> {
        if tag.is_empty() {
            return Ok(Value::String(data));
        }
        if tag.get(1) == Some(&b'!') {
            return match tag {
                b"!!str" => Ok(Value::String(data)),
                b"!!binary" => inline::evaluate_binary_scalar(&data),
                b"!!int" => inline::resolve_tagged_int(&data),
                b"!!float" => inline::resolve_tagged_float(&data),
                _ => Err(self.error(format!(
                    "The built-in tag \"{}\" is not implemented.",
                    String::from_utf8_lossy(tag)
                ))),
            };
        }
        Ok(tagged(&tag[1..], Value::String(data)))
    }

    /// `Parser::parseBlockScalar()`.
    fn parse_block_scalar(&mut self, style: u8, chomping: &[u8], indent_arg: usize) -> Vec<u8> {
        let mut indentation_level = indent_arg;
        let mut not_eof = self.move_to_next_line();
        if !not_eof {
            return Vec::new();
        }
        let mut is_blank = self.is_current_line_blank();
        let mut block_lines: Vec<Vec<u8>> = Vec::new();
        while not_eof
            && is_blank
            && (indentation_level == 0 || self.current_line.len() <= indentation_level)
        {
            not_eof = self.move_to_next_line();
            if not_eof {
                block_lines.push(Vec::new());
                is_blank = self.is_current_line_blank();
            }
        }
        if indentation_level == 0 {
            indentation_level = self.current_indentation();
        }
        if !not_eof || indentation_level == 0 || self.current_indentation() < indentation_level {
            if not_eof {
                self.move_to_previous_line();
            } else if !self.is_current_line_last_line_in_document() {
                block_lines.push(Vec::new());
            }
            return if chomping == b"+" {
                vec![b'\n'; block_lines.len()]
            } else {
                Vec::new()
            };
        }
        while not_eof && (is_blank || self.current_indentation() >= indentation_level) {
            if is_blank && self.current_line.len() > indentation_level {
                block_lines.push(self.current_line[indentation_level..].to_vec());
            } else if is_blank {
                block_lines.push(Vec::new());
            } else {
                block_lines.push(self.current_line[indentation_level..].to_vec());
            }
            not_eof = self.move_to_next_line();
            if not_eof {
                is_blank = self.is_current_line_blank();
            }
        }
        if not_eof {
            block_lines.push(Vec::new());
            self.move_to_previous_line();
        } else if !self.is_current_line_last_line_in_document() {
            block_lines.push(Vec::new());
        }
        let mut text: Vec<u8> = Vec::new();
        if style == b'>' {
            let mut previous_indented: Option<bool> = None;
            let mut previous_blank = false;
            for (i, line) in block_lines.iter().enumerate() {
                if line.is_empty() {
                    text.push(b'\n');
                    previous_blank = true;
                } else if line[0] == b' ' || line[0] == b'\t' {
                    if previous_indented.is_some() {
                        text.push(b'\n');
                    }
                    text.extend_from_slice(line);
                    previous_indented = Some(true);
                    previous_blank = false;
                } else if previous_indented == Some(true) {
                    text.push(b'\n');
                    text.extend_from_slice(line);
                    previous_indented = Some(false);
                    previous_blank = false;
                } else if previous_blank || i == 0 {
                    text.extend_from_slice(line);
                    previous_indented = Some(false);
                    previous_blank = false;
                } else {
                    text.push(b' ');
                    text.extend_from_slice(line);
                    previous_indented = Some(false);
                    previous_blank = false;
                }
            }
        } else {
            text = block_lines.join(&b'\n');
        }
        if chomping.is_empty() && text.ends_with(b"\n") {
            while text.ends_with(b"\n") {
                text.pop();
            }
            text.push(b'\n');
        } else if chomping == b"-" {
            while text.ends_with(b"\n") {
                text.pop();
            }
        }
        text
    }

    /// `Parser::lexInlineQuotedString()`.
    fn lex_inline_quoted_string(&mut self, cursor: &mut usize) -> Result<Vec<u8>> {
        let quotation = self.current_line[*cursor];
        let mut value = vec![quotation];
        *cursor += 1;
        let mut previous_newline = true;
        let mut previous_backslash = false;
        let mut line_number = 0;
        loop {
            line_number += 1;
            if line_number > 1 {
                *cursor += php::strspn(&self.current_line, b" \t", *cursor);
            }
            let is_blank = php::trim_chars(&self.current_line, b" \t").is_empty();
            if is_blank {
                value.push(b'\n');
            } else if !previous_newline && !previous_backslash {
                value.push(b' ');
            }
            let mut line: Vec<u8> = Vec::new();
            let mut escaped_length = 0;
            while *cursor < self.current_line.len() {
                let c = self.current_line[*cursor];
                if c == b'\\' {
                    if quotation == b'\'' {
                        line.push(b'\\');
                    } else {
                        *cursor += 1;
                        if let Some(&n) = self.current_line.get(*cursor) {
                            line.push(b'\\');
                            line.push(n);
                            escaped_length = line.len();
                        }
                    }
                } else if c == quotation {
                    *cursor += 1;
                    if quotation == b'\'' && self.current_line.get(*cursor) == Some(&b'\'') {
                        line.extend_from_slice(b"''");
                    } else {
                        value.extend_from_slice(&line);
                        value.push(quotation);
                        return Ok(value);
                    }
                } else {
                    line.push(c);
                }
                *cursor += 1;
            }
            if is_blank {
                previous_newline = true;
                previous_backslash = false;
            } else if quotation == b'"' && {
                let trailing = self
                    .current_line
                    .iter()
                    .rev()
                    .take_while(|b| **b == b'\\')
                    .count();
                trailing % 2 == 1
            } {
                previous_newline = false;
                previous_backslash = true;
            } else {
                previous_newline = false;
                previous_backslash = false;
                let kept = line[..escaped_length].to_vec();
                let tail = php::trim_chars_end(&line[escaped_length..], b" \t").to_vec();
                line = kept;
                line.extend_from_slice(&tail);
            }
            value.extend_from_slice(&line);
            if self.has_more_lines() {
                *cursor = 0;
            }
            if !self.move_to_next_line() {
                break;
            }
        }
        Err(self.error(
            "Unterminated quoted string. If it spans multiple lines, its continuation lines must be indented at least as deeply as where it starts.",
        ))
    }

    /// `Parser::lexUnquotedString()`.
    fn lex_unquoted_string(&self, cursor: &mut usize) -> Result<Vec<u8>> {
        let offset = *cursor;
        let line = &self.current_line;
        while *cursor < line.len() {
            let c = line[*cursor];
            if matches!(c, b'[' | b']' | b'{' | b'}' | b',' | b':') {
                break;
            }
            if is_space_or_tab(c) && line.get(*cursor + 1) == Some(&b'#') {
                break;
            }
            *cursor += 1;
        }
        if *cursor == offset {
            return Err(self.error("Malformed unquoted YAML string."));
        }
        Ok(line[offset..*cursor].to_vec())
    }

    /// `Parser::lexInlineAnchorOrAlias()`.
    fn lex_inline_anchor_or_alias(&self, cursor: &mut usize) -> Vec<u8> {
        let offset = *cursor;
        *cursor += 1;
        let line = &self.current_line;
        while *cursor < line.len()
            && !matches!(
                line[*cursor],
                b' ' | b'\t' | b',' | b'[' | b']' | b'{' | b'}'
            )
        {
            *cursor += 1;
        }
        line[offset..*cursor].to_vec()
    }

    /// `Parser::lexInlineStructure()`.
    fn lex_inline_structure(
        &mut self,
        cursor: &mut usize,
        closing: u8,
        consume_until_eol: bool,
        depth: usize,
    ) -> Result<Vec<u8>> {
        let level = inline::enter_nesting_level(depth).map_err(|e| e.at_line(self.real_line()))?;
        let mut value = vec![self.current_line[*cursor]];
        *cursor += 1;
        loop {
            self.consume_whitespaces(cursor);
            while let Some(&c) = self.current_line.get(*cursor) {
                match c {
                    b'"' | b'\'' => {
                        let s = self.lex_inline_quoted_string(cursor)?;
                        value.extend_from_slice(&s);
                    }
                    b':' | b',' => {
                        value.push(c);
                        *cursor += 1;
                    }
                    b'{' => {
                        let s = self.lex_inline_structure(cursor, b'}', false, level)?;
                        value.extend_from_slice(&s);
                    }
                    b'[' => {
                        let s = self.lex_inline_structure(cursor, b']', false, level)?;
                        value.extend_from_slice(&s);
                    }
                    b'&' | b'*' => {
                        let s = self.lex_inline_anchor_or_alias(cursor);
                        value.extend_from_slice(&s);
                    }
                    c if c == closing => {
                        value.push(c);
                        *cursor += 1;
                        if consume_until_eol && *cursor < self.current_line.len() {
                            let ws = php::strspn(&self.current_line, b" ", *cursor) + *cursor;
                            if ws < self.current_line.len() && self.current_line[ws] != b'#' {
                                return Err(self.error(format!(
                                    "Unexpected token \"{}\".",
                                    String::from_utf8_lossy(php::trim(
                                        &self.current_line[*cursor..]
                                    ))
                                )));
                            }
                        }
                        return Ok(value);
                    }
                    b'#' => break,
                    _ => {
                        let s = self.lex_unquoted_string(cursor)?;
                        value.extend_from_slice(&s);
                    }
                }
                if self.consume_whitespaces(cursor) {
                    value.push(b' ');
                }
            }
            if self.has_more_lines() {
                *cursor = 0;
            }
            if !self.move_to_next_line() {
                break;
            }
        }
        Err(self.error("Malformed inline YAML string."))
    }

    /// `Parser::consumeWhitespaces()`.
    fn consume_whitespaces(&mut self, cursor: &mut usize) -> bool {
        let mut consumed = 0;
        loop {
            let n = php::strspn(&self.current_line, b" \t", *cursor);
            consumed += n;
            *cursor += n;
            if *cursor < self.current_line.len() {
                return consumed > 0;
            }
            if self.has_more_lines() {
                *cursor = 0;
            }
            if !self.move_to_next_line() {
                return consumed > 0;
            }
        }
    }
}

/// Removes the anchor of the root node, as nothing can refer to it:
/// `^((?:![^! \t\n][^ \t\n]*+[ \t]++)?+)&[^ \t\n]++(?:[ \t]++|(?=\n)|\z)` → `$1`.
/// The anchor name takes every character up to white space, so `&a: x` is `x`.
fn remove_root_anchor(v: &mut Vec<u8>) {
    let mut start = 0;
    if v.first() == Some(&b'!') && v.get(1).is_some_and(|c| !b"! \t\n".contains(c)) {
        let tag_end = 2 + php::strcspn(v, b" \t\n", 2);
        let ws = php::strspn(v, b" \t", tag_end);
        if ws > 0 {
            start = tag_end + ws;
        }
    }
    if v.get(start) != Some(&b'&') {
        return;
    }
    let name = php::strcspn(v, b" \t\n", start + 1);
    if name == 0 {
        return;
    }
    let end = start + 1 + name;
    let end = end + php::strspn(v, b" \t", end);
    v.drain(start..end);
}

/// True if a value holds a tagged value (custom tags are an error without `PARSE_CUSTOM_TAGS`).
fn has_tag(v: &Value) -> bool {
    match v {
        Value::Object(_) => true,
        Value::Array(a) => a.iter().any(|(_, v)| has_tag(v)),
        _ => false,
    }
}

/// `REFERENCE_PATTERN`: `^&(?P<ref>[^ ]++) *+(?P<value>.*)`.
fn match_reference(v: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let rest = v.strip_prefix(b"&")?;
    let n = php::strcspn(rest, b" ", 0);
    if n == 0 {
        return None;
    }
    let sp = php::strspn(rest, b" ", n);
    let value_end = rest[n + sp..]
        .iter()
        .position(|b| *b == b'\n')
        .map_or(rest.len(), |p| n + sp + p);
    Some((rest[..n].to_vec(), rest[n + sp..value_end].to_vec()))
}

/// `Parser::moveAnchorBeforeTag()`: "!tag &anchor value" → "&anchor !tag value".
fn move_anchor_before_tag(value: &[u8]) -> Vec<u8> {
    if value.starts_with(b"!!") {
        return value.to_vec();
    }
    let Some(n) = match_tag(value) else {
        return value.to_vec();
    };
    let sp = php::strspn(value, b" ", n);
    if sp == 0 || value.get(n + sp) != Some(&b'&') {
        return value.to_vec();
    }
    let a = php::strcspn(value, b" ", n + sp);
    let mut out = value[n + sp..n + sp + a].to_vec();
    out.push(b' ');
    out.extend_from_slice(&value[..n]);
    out.extend_from_slice(&value[n + sp + a..]);
    out
}

/// `/^(?:[ \t]*+(?:#.*+)?\n)*+[ \t]*+(?:\[|-(?:\s|$))/`: the merge value is a sequence.
fn starts_with_sequence(block: &[u8]) -> bool {
    for line in block.split(|b| *b == b'\n') {
        let ws = php::strspn(line, b" \t", 0);
        let rest = &line[ws..];
        if rest.is_empty() || rest[0] == b'#' {
            continue;
        }
        return rest[0] == b'['
            || (rest[0] == b'-' && rest.get(1).is_none_or(|c| php::is_pcre_space(*c)));
    }
    false
}
