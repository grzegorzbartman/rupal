//! Source-to-source translator: Twig 3 template -> MiniJinja template.
//!
//! The translator does the Twig lexing (including whitespace control and the
//! "eat one newline after a block tag" rule), parses each expression with the
//! Twig operator table and emits MiniJinja syntax. Twig semantics that
//! MiniJinja does not have are emitted as calls to helper functions that
//! [`crate::engine`] registers (names start with `__`).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt::Write as _;

/// A translation error with the 1-based line of the Twig source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message} (line {line})")]
pub struct TranslateError {
    /// What went wrong.
    pub message: String,
    /// Line in the Twig source.
    pub line: usize,
}

/// Result of a translation.
#[derive(Debug, Clone, Default)]
pub struct Translation {
    /// MiniJinja source of the template.
    pub source: String,
    /// Synthetic templates made from `{% embed %}` tags: (name, MiniJinja source).
    pub embeds: Vec<(String, String)>,
}

/// Translates the Twig source `src` of the template `name`.
pub fn translate(name: &str, src: &str) -> Result<Translation, TranslateError> {
    let items = lex_template(src)?;
    let mut t = Translator::new(name);
    // `_self.macro()` calls a macro of the same template (Twig 3.15+).
    t.self_aliases.insert("_self".to_string());
    t.run(&items)?;
    Ok(t.finish())
}

// ---------------------------------------------------------------------------
// Template lexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Item {
    Text(String),
    Raw(String),
    Print(Vec<Tok>, usize),
    Block(Vec<Tok>, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrimNext {
    None,
    All,
    Line,
    OneNewline,
}

fn is_php_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B' | '\x0C')
}

fn is_line_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\0' | '\x0B')
}

fn apply_trim_next(text: &str, mode: TrimNext) -> &str {
    match mode {
        TrimNext::None => text,
        TrimNext::All => text.trim_start_matches(is_php_ws),
        TrimNext::Line => text.trim_start_matches(is_line_ws),
        TrimNext::OneNewline => text
            .strip_prefix("\r\n")
            .or_else(|| text.strip_prefix('\n'))
            .or_else(|| text.strip_prefix('\r'))
            .unwrap_or(text),
    }
}

fn line_of(src: &str, pos: usize) -> usize {
    src.get(..pos).map_or(0, |s| s.matches('\n').count()) + 1
}

fn lex_template(src: &str) -> Result<Vec<Item>, TranslateError> {
    let mut items: Vec<Item> = Vec::new();
    let mut pos = 0usize;
    let mut trim_next = TrimNext::None;
    let bytes = src.as_bytes();
    loop {
        // Find the next tag start.
        let mut next = None;
        let mut i = pos;
        while i + 1 < bytes.len() {
            if bytes[i] == b'{' && matches!(bytes[i + 1], b'{' | b'%' | b'#') {
                next = Some(i);
                break;
            }
            i += 1;
        }
        let Some(start) = next else {
            let text = apply_trim_next(&src[pos..], trim_next);
            if !text.is_empty() {
                items.push(Item::Text(text.to_string()));
            }
            break;
        };
        let kind = bytes[start + 1];
        let mut text = apply_trim_next(&src[pos..start], trim_next).to_string();
        let mut cur = start + 2;
        match bytes.get(cur) {
            Some(b'-') => {
                text = text.trim_end_matches(is_php_ws).to_string();
                cur += 1;
            }
            Some(b'~') => {
                text = text.trim_end_matches(is_line_ws).to_string();
                cur += 1;
            }
            _ => {}
        }
        if !text.is_empty() {
            items.push(Item::Text(text));
        }
        let line = line_of(src, start);
        match kind {
            b'#' => {
                let Some(rel) = src[cur..].find("#}") else {
                    return Err(err("unclosed comment", line));
                };
                let end = cur + rel;
                trim_next = match bytes.get(end.wrapping_sub(1)) {
                    Some(b'-') if end > cur => TrimNext::All,
                    Some(b'~') if end > cur => TrimNext::Line,
                    _ => TrimNext::OneNewline,
                };
                pos = end + 2;
            }
            b'{' | b'%' => {
                let is_block = kind == b'%';
                let (toks, after, mode) = lex_expr_until_close(src, cur, is_block, line)?;
                trim_next = mode;
                pos = after;
                if is_block {
                    let tag = match toks.first() {
                        Some(Tok::Name(n)) => n.as_str(),
                        _ => "",
                    };
                    if tag == "verbatim" || tag == "raw" {
                        // Raw data until {% endverbatim %} / {% endraw %}.
                        let (raw, after_end, mode2) = lex_raw_block(src, pos, tag, line)?;
                        // Twig's lex_block_raw/lex_raw_data regexes do not eat the
                        // newline after `verbatim %}` or `endverbatim %}`.
                        let open_mode = if trim_next == TrimNext::OneNewline {
                            TrimNext::None
                        } else {
                            trim_next
                        };
                        let raw = apply_trim_next(&raw, open_mode).to_string();
                        let mode2 = if mode2 == TrimNext::OneNewline {
                            TrimNext::None
                        } else {
                            mode2
                        };
                        items.push(Item::Raw(raw));
                        trim_next = mode2;
                        pos = after_end;
                        continue;
                    }
                    items.push(Item::Block(toks, line));
                } else {
                    items.push(Item::Print(toks, line));
                }
            }
            _ => return Err(err("internal lexer error", line)),
        }
    }
    Ok(items)
}

fn lex_raw_block(
    src: &str,
    from: usize,
    tag: &str,
    line: usize,
) -> Result<(String, usize, TrimNext), TranslateError> {
    let end_tag = format!("end{tag}");
    let mut search = from;
    while let Some(rel) = src[search..].find("{%") {
        let start = search + rel;
        let mut cur = start + 2;
        let mut lead_trim = None;
        if let Some(c @ (b'-' | b'~')) = src.as_bytes().get(cur) {
            lead_trim = Some(*c);
            cur += 1;
        }
        let rest = src[cur..].trim_start_matches(is_php_ws);
        if let Some(after_name) = rest.strip_prefix(end_tag.as_str()) {
            let after_name_trim = after_name.trim_start_matches(is_php_ws);
            let (mode, close_len) = if after_name_trim.starts_with("-%}") {
                (TrimNext::All, 3)
            } else if after_name_trim.starts_with("~%}") {
                (TrimNext::Line, 3)
            } else if after_name_trim.starts_with("%}") {
                (TrimNext::OneNewline, 2)
            } else {
                search = start + 2;
                continue;
            };
            let after = src.len() - after_name_trim.len() + close_len;
            let mut raw = src[from..start].to_string();
            match lead_trim {
                Some(b'-') => raw = raw.trim_end_matches(is_php_ws).to_string(),
                Some(b'~') => raw = raw.trim_end_matches(is_line_ws).to_string(),
                _ => {}
            }
            return Ok((raw, after, mode));
        }
        search = start + 2;
    }
    Err(err(&format!("unclosed {tag} block"), line))
}

// ---------------------------------------------------------------------------
// Expression tokens
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum StrPart {
    Lit(String),
    Expr(Vec<Tok>),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Num(String),
    Str(Vec<StrPart>),
    Op(&'static str),
}

const OPS: &[&str] = &[
    "...", "===", "!==", "<=>", "??", "?:", "?.", "==", "!=", "<=", ">=", "..", "//", "**", "=>",
    "+", "-", "~", "*", "/", "%", "<", ">", "=", "(", ")", "[", "]", "{", "}", ",", ".", ":", "|",
    "?",
];

fn err(msg: &str, line: usize) -> TranslateError {
    TranslateError {
        message: msg.to_string(),
        line,
    }
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (c as u32) >= 0x7f
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit()
}

/// Lexes expression tokens from `cur` until the closing delimiter at bracket
/// depth 0. Returns the tokens, the position after the delimiter and the trim
/// mode for the following text.
fn lex_expr_until_close(
    src: &str,
    mut cur: usize,
    is_block: bool,
    line: usize,
) -> Result<(Vec<Tok>, usize, TrimNext), TranslateError> {
    let close = if is_block { "%}" } else { "}}" };
    let mut toks = Vec::new();
    let mut depth = 0i32;
    loop {
        let rest = &src[cur..];
        let trimmed = rest.trim_start_matches(is_php_ws);
        cur += rest.len() - trimmed.len();
        if trimmed.is_empty() {
            return Err(err("unclosed tag", line));
        }
        if depth == 0 {
            if let Some(after) = trimmed.strip_prefix('-')
                && after.starts_with(close)
            {
                return Ok((toks, cur + 1 + close.len(), TrimNext::All));
            }
            if let Some(after) = trimmed.strip_prefix('~')
                && after.starts_with(close)
            {
                return Ok((toks, cur + 1 + close.len(), TrimNext::Line));
            }
            if trimmed.starts_with(close) {
                let mode = if is_block {
                    TrimNext::OneNewline
                } else {
                    TrimNext::None
                };
                return Ok((toks, cur + close.len(), mode));
            }
        }
        let (tok, len) = lex_one(trimmed, toks.last(), line)?;
        if let Tok::Op(op) = &tok {
            match *op {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
        }
        toks.push(tok);
        cur += len;
    }
}

fn lex_all(src: &str, line: usize) -> Result<Vec<Tok>, TranslateError> {
    let mut toks = Vec::new();
    let mut cur = 0;
    loop {
        let rest = &src[cur..];
        let trimmed = rest.trim_start_matches(is_php_ws);
        cur += rest.len() - trimmed.len();
        if trimmed.is_empty() {
            return Ok(toks);
        }
        let (tok, len) = lex_one(trimmed, toks.last(), line)?;
        toks.push(tok);
        cur += len;
    }
}

fn lex_one(s: &str, prev: Option<&Tok>, line: usize) -> Result<(Tok, usize), TranslateError> {
    let mut chars = s.chars();
    let Some(c) = chars.next() else {
        return Err(err("unexpected end of expression", line));
    };
    if is_name_start(c) {
        let len = s.find(|ch: char| !is_name_char(ch)).unwrap_or(s.len());
        let word = &s[..len];
        if word == "b" {
            for suffix in ["-and", "-or", "-xor"] {
                if s[len..].starts_with(suffix) {
                    let total = len + suffix.len();
                    return Ok((Tok::Name(s[..total].to_string()), total));
                }
            }
        }
        return Ok((Tok::Name(word.to_string()), len));
    }
    if c.is_ascii_digit() {
        let after_dot = matches!(prev, Some(Tok::Op(".")));
        if after_dot {
            let len = s.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(s.len());
            return Ok((Tok::Num(s[..len].to_string()), len));
        }
        return Ok(lex_number(s));
    }
    if c == '\'' || c == '"' {
        return lex_string(s, c, line);
    }
    for op in OPS {
        if s.starts_with(op) {
            return Ok((Tok::Op(op), op.len()));
        }
    }
    Err(err(&format!("unexpected character '{c}'"), line))
}

/// Twig's number regex: `LNUM(\.LNUM)?([eE][+-]?LNUM)?` with
/// `LNUM = [0-9]+(_[0-9]+)*`. Returns the number without underscores.
fn lex_number(s: &str) -> (Tok, usize) {
    let b = s.as_bytes();
    let lnum = |from: usize| -> usize {
        let mut i = from;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        while i + 1 < b.len() && b[i] == b'_' && b[i + 1].is_ascii_digit() {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
        i
    };
    let mut len = lnum(0);
    if b.get(len) == Some(&b'.') && b.get(len + 1).is_some_and(u8::is_ascii_digit) {
        len = lnum(len + 1);
    }
    if matches!(b.get(len), Some(b'e' | b'E')) {
        let mut e = len + 1;
        if matches!(b.get(e), Some(b'+' | b'-')) {
            e += 1;
        }
        if b.get(e).is_some_and(u8::is_ascii_digit) {
            len = lnum(e);
        }
    }
    (Tok::Num(s[..len].replace('_', "")), len)
}

fn lex_string(s: &str, quote: char, line: usize) -> Result<(Tok, usize), TranslateError> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut iter = s.char_indices().skip(1).peekable();
    while let Some((i, c)) = iter.next() {
        if c == '\\' {
            if let Some((_, n)) = iter.next() {
                match n {
                    'n' => lit.push('\n'),
                    't' => lit.push('\t'),
                    'r' => lit.push('\r'),
                    'v' => lit.push('\x0B'),
                    'f' => lit.push('\x0C'),
                    'e' => lit.push('\x1B'),
                    '0' => lit.push('\0'),
                    '\\' | '\'' | '"' | '#' => lit.push(n),
                    other => {
                        lit.push('\\');
                        lit.push(other);
                    }
                }
            }
            continue;
        }
        if c == quote {
            if !lit.is_empty() || parts.is_empty() {
                parts.push(StrPart::Lit(lit));
            }
            return Ok((Tok::Str(parts), i + c.len_utf8()));
        }
        if quote == '"' && c == '#' && iter.peek().is_some_and(|(_, n)| *n == '{') {
            iter.next();
            // Find the matching '}'.
            let start = i + 2;
            let mut depth = 1;
            let mut end = None;
            for (j, ch) in s[start..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(start + j);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(end) = end else {
                return Err(err("unclosed string interpolation", line));
            };
            if !lit.is_empty() {
                parts.push(StrPart::Lit(std::mem::take(&mut lit)));
            }
            parts.push(StrPart::Expr(lex_all(&s[start..end], line)?));
            while iter.peek().is_some_and(|(j, _)| *j <= end) {
                iter.next();
            }
            continue;
        }
        lit.push(c);
    }
    Err(err("unclosed string", line))
}

// ---------------------------------------------------------------------------
// Expression AST and parser (Twig 3 operator table)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Arg {
    name: Option<String>,
    value: Expr,
}

#[derive(Debug, Clone)]
enum Expr {
    Str(String),
    Interp(Vec<Expr>),
    Num(String),
    Bool(bool),
    Null,
    Name(String),
    Array(Vec<Expr>),
    Hash(Vec<(Expr, Expr)>),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    GetAttr(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    Method(Box<Expr>, String, Vec<Arg>),
    /// `obj.(expr)` and `obj.(expr)(args)` (dynamic attribute or macro name).
    DynAttr(Box<Expr>, Box<Expr>, Option<Vec<Arg>>),
    Call(String, Vec<Arg>),
    Filter(Box<Expr>, String, Vec<Arg>),
    Test(Box<Expr>, bool, String, Vec<Arg>),
    Arrow(Vec<String>, Box<Expr>),
    Spread(Box<Expr>),
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
    line: usize,
}

fn binary_info(op: &str) -> Option<(u32, bool)> {
    Some(match op {
        "or" => (10, false),
        "xor" => (12, false),
        "and" => (15, false),
        "b-or" => (16, false),
        "b-xor" => (17, false),
        "b-and" => (18, false),
        "==" | "!=" | "<=>" | "<" | ">" | ">=" | "<=" | "===" | "!==" | "not in" | "in"
        | "matches" | "starts with" | "ends with" | "has some" | "has every" => (20, false),
        ".." => (25, false),
        "+" | "-" => (30, false),
        "~" => (40, false),
        "*" | "/" | "//" | "%" => (60, false),
        "is" | "is not" => (100, false),
        "**" => (200, true),
        "??" => (300, true),
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn new(toks: &'a [Tok], line: usize) -> Self {
        Parser { toks, pos: 0, line }
    }

    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, n: usize) -> Option<&'a Tok> {
        self.toks.get(self.pos + n)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn err<T>(&self, msg: &str) -> Result<T, TranslateError> {
        Err(err(msg, self.line))
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if *o == op)
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(n)) if n == name)
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if self.is_op(op) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_name(&mut self, name: &str) -> bool {
        if self.is_name(name) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn eat_name_any(&mut self) -> Option<String> {
        match self.peek() {
            Some(Tok::Name(n)) => {
                self.pos += 1;
                Some(n.clone())
            }
            _ => None,
        }
    }

    fn expect_op(&mut self, op: &str) -> Result<(), TranslateError> {
        if self.eat_op(op) {
            Ok(())
        } else {
            self.err(&format!("expected '{op}', found {:?}", self.peek()))
        }
    }

    fn name(&mut self) -> Result<String, TranslateError> {
        match self.peek() {
            Some(Tok::Name(n)) => {
                self.pos += 1;
                Ok(n.clone())
            }
            other => self.err(&format!("expected a name, found {other:?}")),
        }
    }

    /// Returns the binary operator at the cursor and its token length.
    fn peek_binary(&self) -> Option<(String, usize)> {
        match self.peek()? {
            Tok::Op(o) => binary_info(o).map(|_| ((*o).to_string(), 1)),
            Tok::Name(n) => {
                let next = match self.peek_at(1) {
                    Some(Tok::Name(m)) => Some(m.as_str()),
                    _ => None,
                };
                let two = match (n.as_str(), next) {
                    ("not", Some("in")) => Some("not in"),
                    ("is", Some("not")) => Some("is not"),
                    ("starts", Some("with")) => Some("starts with"),
                    ("ends", Some("with")) => Some("ends with"),
                    ("has", Some("some")) => Some("has some"),
                    ("has", Some("every")) => Some("has every"),
                    _ => None,
                };
                if let Some(op) = two {
                    return Some((op.to_string(), 2));
                }
                match n.as_str() {
                    "or" | "xor" | "and" | "b-or" | "b-xor" | "b-and" | "in" | "matches" | "is" => {
                        Some((n.clone(), 1))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn parse_expression(&mut self, min_prec: u32) -> Result<Expr, TranslateError> {
        let mut left = self.parse_unary()?;
        while let Some((op, len)) = self.peek_binary() {
            let Some((prec, right_assoc)) = binary_info(&op) else {
                break;
            };
            if prec < min_prec {
                break;
            }
            self.pos += len;
            if op == "is" || op == "is not" {
                left = self.parse_test(left, op == "is not")?;
                continue;
            }
            let right = self.parse_expression(if right_assoc { prec } else { prec + 1 })?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        if min_prec == 0 {
            if self.eat_op("?:") {
                let other = self.parse_expression(0)?;
                return Ok(Expr::Ternary(Box::new(left), None, Some(Box::new(other))));
            }
            if self.eat_op("?") {
                if self.eat_op(":") {
                    let other = self.parse_expression(0)?;
                    return Ok(Expr::Ternary(Box::new(left), None, Some(Box::new(other))));
                }
                let then = self.parse_expression(0)?;
                let other = if self.eat_op(":") {
                    Some(Box::new(self.parse_expression(0)?))
                } else {
                    None
                };
                return Ok(Expr::Ternary(Box::new(left), Some(Box::new(then)), other));
            }
        }
        Ok(left)
    }

    fn parse_test(&mut self, node: Expr, negated: bool) -> Result<Expr, TranslateError> {
        let mut name = self.name()?;
        let second = match (name.as_str(), self.peek()) {
            ("same", Some(Tok::Name(n))) if n == "as" => Some("as"),
            ("divisible", Some(Tok::Name(n))) if n == "by" => Some("by"),
            _ => None,
        };
        if let Some(s) = second {
            self.pos += 1;
            name = format!("{name} {s}");
        }
        let args = if self.is_op("(") {
            self.parse_args()?
        } else if name == "same as" || name == "divisible by" {
            vec![Arg {
                name: None,
                value: self.parse_primary_postfix()?,
            }]
        } else {
            Vec::new()
        };
        Ok(Expr::Test(Box::new(node), negated, name, args))
    }

    fn parse_unary(&mut self) -> Result<Expr, TranslateError> {
        if self.is_name("not") {
            self.pos += 1;
            let e = self.parse_expression(50)?;
            return Ok(Expr::Not(Box::new(e)));
        }
        if self.eat_op("-") {
            let e = self.parse_power_operand()?;
            return Ok(Expr::Neg(Box::new(e)));
        }
        if self.eat_op("+") {
            return self.parse_power_operand();
        }
        self.parse_primary_postfix()
    }

    /// The operand of unary `-`/`+`: Twig 3.31 applies `**` first
    /// (`-1**0` is `-(1**0)`), other binary operators after.
    fn parse_power_operand(&mut self) -> Result<Expr, TranslateError> {
        let e = self.parse_expression(500)?;
        if self.eat_op("**") {
            let right = self.parse_expression(200)?;
            return Ok(Expr::Binary("**".into(), Box::new(e), Box::new(right)));
        }
        Ok(e)
    }

    fn parse_primary_postfix(&mut self) -> Result<Expr, TranslateError> {
        let primary = self.parse_primary()?;
        self.parse_postfix(primary)
    }

    fn parse_primary(&mut self) -> Result<Expr, TranslateError> {
        let Some(tok) = self.peek() else {
            return self.err("unexpected end of expression");
        };
        match tok {
            Tok::Name(n) => {
                self.pos += 1;
                if self.is_op("=>") {
                    self.pos += 1;
                    let body = self.parse_expression(0)?;
                    return Ok(Expr::Arrow(vec![n.clone()], Box::new(body)));
                }
                match n.to_ascii_lowercase().as_str() {
                    "true" => return Ok(Expr::Bool(true)),
                    "false" => return Ok(Expr::Bool(false)),
                    "null" | "none" => return Ok(Expr::Null),
                    _ => {}
                }
                if self.is_op("(") {
                    let args = self.parse_args()?;
                    return Ok(Expr::Call(n.clone(), args));
                }
                Ok(Expr::Name(n.clone()))
            }
            Tok::Num(n) => {
                self.pos += 1;
                Ok(Expr::Num(n.clone()))
            }
            Tok::Str(parts) => {
                self.pos += 1;
                if let [StrPart::Lit(s)] = parts.as_slice() {
                    return Ok(Expr::Str(s.clone()));
                }
                let mut out = Vec::new();
                for p in parts {
                    match p {
                        StrPart::Lit(s) => out.push(Expr::Str(s.clone())),
                        StrPart::Expr(toks) => {
                            let mut sub = Parser::new(toks, self.line);
                            out.push(sub.parse_expression(0)?);
                        }
                    }
                }
                Ok(Expr::Interp(out))
            }
            Tok::Op("[") => {
                self.pos += 1;
                let mut items = Vec::new();
                while !self.eat_op("]") {
                    if self.eat_op("...") {
                        let e = self.parse_expression(0)?;
                        items.push(Expr::Spread(Box::new(e)));
                    } else {
                        items.push(self.parse_expression(0)?);
                    }
                    if !self.eat_op(",") {
                        self.expect_op("]")?;
                        break;
                    }
                }
                Ok(Expr::Array(items))
            }
            Tok::Op("{") => {
                self.pos += 1;
                let mut items = Vec::new();
                while !self.eat_op("}") {
                    if self.eat_op("...") {
                        let e = self.parse_expression(0)?;
                        items.push((Expr::Spread(Box::new(e)), Expr::Null));
                    } else {
                        let key = match self.peek() {
                            Some(Tok::Name(n)) => {
                                self.pos += 1;
                                if !self.is_op(":") {
                                    // Shorthand {a} == {a: a}.
                                    items.push((Expr::Str(n.clone()), Expr::Name(n.clone())));
                                    if !self.eat_op(",") {
                                        self.expect_op("}")?;
                                        break;
                                    }
                                    continue;
                                }
                                Expr::Str(n.clone())
                            }
                            Some(Tok::Str(parts)) => {
                                self.pos += 1;
                                match parts.as_slice() {
                                    [StrPart::Lit(s)] => Expr::Str(s.clone()),
                                    _ => return self.err("interpolated hash key"),
                                }
                            }
                            Some(Tok::Num(n)) => {
                                self.pos += 1;
                                Expr::Num(n.clone())
                            }
                            Some(Tok::Op("(")) => {
                                self.pos += 1;
                                let e = self.parse_expression(0)?;
                                self.expect_op(")")?;
                                e
                            }
                            other => return self.err(&format!("invalid hash key {other:?}")),
                        };
                        self.expect_op(":")?;
                        let value = self.parse_expression(0)?;
                        items.push((key, value));
                    }
                    if !self.eat_op(",") {
                        self.expect_op("}")?;
                        break;
                    }
                }
                Ok(Expr::Hash(items))
            }
            Tok::Op("(") => {
                // `(a, b) => body`: a list of names, `)` and `=>`.
                let mut i = 1;
                let mut params = Vec::new();
                while let Some(Tok::Name(n)) = self.peek_at(i) {
                    params.push(n.clone());
                    match self.peek_at(i + 1) {
                        Some(Tok::Op(",")) => i += 2,
                        _ => {
                            i += 1;
                            break;
                        }
                    }
                }
                if params.len() > 1
                    && matches!(self.peek_at(i), Some(Tok::Op(")")))
                    && matches!(self.peek_at(i + 1), Some(Tok::Op("=>")))
                {
                    self.pos += i + 2;
                    let body = self.parse_expression(0)?;
                    return Ok(Expr::Arrow(params, Box::new(body)));
                }
                self.pos += 1;
                let e = self.parse_expression(0)?;
                self.expect_op(")")?;
                if self.is_op("=>") {
                    self.pos += 1;
                    let body = self.parse_expression(0)?;
                    let Expr::Name(param) = e else {
                        return self.err("unsupported: arrow function with several parameters");
                    };
                    return Ok(Expr::Arrow(vec![param], Box::new(body)));
                }
                Ok(e)
            }
            Tok::Op("-") => {
                self.pos += 1;
                let e = self.parse_primary_postfix()?;
                Ok(Expr::Neg(Box::new(e)))
            }
            other => self.err(&format!("unexpected token {other:?}")),
        }
    }

    fn parse_postfix(&mut self, mut node: Expr) -> Result<Expr, TranslateError> {
        loop {
            if self.eat_op(".") || self.eat_op("?.") {
                if self.eat_op("(") {
                    let name = self.parse_expression(0)?;
                    self.expect_op(")")?;
                    let args = if self.is_op("(") {
                        Some(self.parse_args()?)
                    } else {
                        None
                    };
                    node = Expr::DynAttr(Box::new(node), Box::new(name), args);
                    continue;
                }
                let attr = match self.peek() {
                    Some(Tok::Name(n)) | Some(Tok::Num(n)) => n.clone(),
                    other => return self.err(&format!("expected attribute, found {other:?}")),
                };
                self.pos += 1;
                if self.is_op("(") {
                    let args = self.parse_args()?;
                    node = Expr::Method(Box::new(node), attr, args);
                } else {
                    node = Expr::GetAttr(Box::new(node), attr);
                }
            } else if self.eat_op("[") {
                if self.eat_op(":") {
                    let len = if self.is_op("]") {
                        None
                    } else {
                        Some(Box::new(self.parse_expression(0)?))
                    };
                    self.expect_op("]")?;
                    node = Expr::Slice(Box::new(node), None, len);
                    continue;
                }
                let key = self.parse_expression(0)?;
                if self.eat_op(":") {
                    let len = if self.is_op("]") {
                        None
                    } else {
                        Some(Box::new(self.parse_expression(0)?))
                    };
                    self.expect_op("]")?;
                    node = Expr::Slice(Box::new(node), Some(Box::new(key)), len);
                    continue;
                }
                self.expect_op("]")?;
                node = Expr::Index(Box::new(node), Box::new(key));
            } else if self.eat_op("|") {
                let name = self.name()?;
                let args = if self.is_op("(") {
                    self.parse_args()?
                } else {
                    Vec::new()
                };
                node = Expr::Filter(Box::new(node), name, args);
            } else {
                return Ok(node);
            }
        }
    }

    fn parse_args(&mut self) -> Result<Vec<Arg>, TranslateError> {
        self.expect_op("(")?;
        let mut args = Vec::new();
        while !self.eat_op(")") {
            let mut name = None;
            if let (Some(Tok::Name(n)), Some(Tok::Op("=" | ":"))) = (self.peek(), self.peek_at(1)) {
                name = Some(n.clone());
                self.pos += 2;
            }
            let value = if name.is_none() && self.eat_op("...") {
                Expr::Spread(Box::new(self.parse_expression(0)?))
            } else {
                if args
                    .iter()
                    .any(|a: &Arg| matches!(a.value, Expr::Spread(_)))
                {
                    return self.err("Normal arguments must be placed before argument unpacking");
                }
                self.parse_expression(0)?
            };
            args.push(Arg { name, value });
            if !self.eat_op(",") {
                self.expect_op(")")?;
                break;
            }
        }
        Ok(args)
    }
}

// ---------------------------------------------------------------------------
// Emitter
// ---------------------------------------------------------------------------

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn camel_to_snake(n: &str) -> String {
    let mut out = String::with_capacity(n.len() + 2);
    for c in n.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Parameters (after the filtered value for filters) of Twig core filters and
/// functions: (name, default); `None` is required, a `...name` is variadic.
fn signature(kind: &str, name: &str) -> Option<Vec<(&'static str, Option<Expr>)>> {
    let s = |v: &str| Some(Expr::Str(v.to_string()));
    let null = Some(Expr::Null);
    let num = |n: &str| Some(Expr::Num(n.to_string()));
    let f = Some(Expr::Bool(false));
    let t = Some(Expr::Bool(true));
    Some(match (kind, name) {
        ("filter", "trim") => vec![("character_mask", null), ("side", s("both"))],
        ("filter", "reverse") => vec![("preserve_keys", f)],
        ("filter", "join") => vec![("glue", s("")), ("and", null)],
        ("filter", "date") => vec![("format", null.clone()), ("timezone", null)],
        ("filter", "round") => vec![("precision", num("0")), ("method", s("common"))],
        ("filter", "number_format") => vec![
            ("decimal", null.clone()),
            ("decimal_point", null.clone()),
            ("thousand_sep", null),
        ],
        ("filter", "slice") => vec![("start", None), ("length", null), ("preserve_keys", f)],
        ("filter", "split") => vec![("delimiter", None), ("limit", null)],
        ("filter", "batch") => vec![("size", None), ("fill", null), ("preserve_keys", t)],
        ("filter", "default") => vec![("default", s(""))],
        ("filter", "replace") => vec![("from", None)],
        ("filter", "striptags") => vec![("allowable_tags", null)],
        ("filter", "column") => vec![("name", None), ("index", null)],
        ("filter", "e" | "escape") => vec![("strategy", s("html")), ("charset", null)],
        ("filter", "convert_encoding") => vec![("to", None), ("from", None)],
        ("filter", "json_encode") => vec![("options", null)],
        ("function", "range") => vec![("low", None), ("high", None), ("step", num("1"))],
        ("function", "cycle") => vec![("values", None), ("position", None)],
        ("function", "attribute") => {
            vec![("variable", None), ("attribute", None), ("arguments", null)]
        }
        ("function", "max" | "min") => vec![("value", None), ("...values", null)],
        ("function", "date") => vec![("date", null.clone()), ("timezone", null)],
        ("function", "random") => vec![("values", null.clone()), ("max", null)],
        ("function", "source") => vec![("name", None), ("ignore_missing", f)],
        ("function", "block") => vec![("name", None), ("template", null)],
        _ => return None,
    })
}

/// A Twig number literal as a MiniJinja literal: integers stay integers (PHP
/// int), a fraction or an exponent gives a float, an int overflow a float.
fn num_literal(n: &str) -> String {
    let is_float = n.contains(['.', 'e', 'E']);
    if !is_float && let Ok(i) = n.parse::<i64>() {
        return i.to_string();
    }
    match n.parse::<f64>() {
        Ok(f) if f.is_finite() => format!("{f:?}"),
        _ => n.to_string(),
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// MiniJinja names of Twig tests.
fn map_test(name: &str) -> Option<&'static str> {
    Some(match name {
        "defined" => "defined",
        "null" | "none" => "twig_null",
        "empty" => "twig_empty",
        "iterable" => "twig_iterable",
        "even" => "even",
        "odd" => "odd",
        "same as" => "sameas",
        "divisible by" => "divisibleby",
        "sequence" => "sequence",
        "mapping" => "mapping",
        "string" => "string",
        "number" => "number",
        "true" => "true",
        "false" => "false",
        _ => return None,
    })
}

struct Emitter<'a> {
    template: &'a str,
    self_aliases: &'a HashSet<String>,
    line: usize,
    /// Statements to put before the current tag (arrow function macros).
    pre: &'a RefCell<Vec<String>>,
    counter: &'a Cell<usize>,
    /// The strategy of an enclosing `{% autoescape 'js' %}` (not html/false).
    autoescape: Option<&'a str>,
    /// The innermost open for loop (for `loop.parent`).
    for_id: Option<usize>,
    /// Macros of this template (and their `from _self` aliases) with variable
    /// arguments: they are called with `__a` (positional) and `__k` (named).
    variadic: &'a HashSet<String>,
    /// Names of the macros defined in this template.
    macro_names: &'a HashSet<String>,
}

impl Emitter<'_> {
    fn unsupported<T>(&self, what: &str) -> Result<T, TranslateError> {
        Err(err(&format!("unsupported: {what}"), self.line))
    }

    fn args(&self, args: &[Arg]) -> Result<String, TranslateError> {
        let mut parts = Vec::with_capacity(args.len());
        if args
            .iter()
            .any(|a| a.name.is_none() && matches!(a.value, Expr::Spread(_)))
        {
            // `f(1, ...xs)`: all positional arguments as one splat.
            let positional: Vec<Expr> = args
                .iter()
                .filter(|a| a.name.is_none())
                .map(|a| a.value.clone())
                .collect();
            parts.push(format!("*{}", self.expr(&Expr::Array(positional))?));
            for a in args.iter().filter(|a| a.name.is_some()) {
                let v = self.expr(&a.value)?;
                parts.push(format!("{}={v}", a.name.as_deref().unwrap_or_default()));
            }
            return Ok(parts.join(", "));
        }
        for a in args {
            let v = self.expr(&a.value)?;
            match &a.name {
                Some(n) => parts.push(format!("{n}={v}")),
                None => parts.push(v),
            }
        }
        Ok(parts.join(", "))
    }

    fn truthy(&self, e: &Expr) -> Result<String, TranslateError> {
        Ok(format!("__t({})", self.expr(e)?))
    }

    fn concat_parts(&self, e: &Expr, out: &mut Vec<String>) -> Result<(), TranslateError> {
        if let Expr::Binary(op, a, b) = e
            && op == "~"
        {
            self.concat_parts(a, out)?;
            self.concat_parts(b, out)?;
            return Ok(());
        }
        out.push(self.expr(e)?);
        Ok(())
    }

    fn expr(&self, e: &Expr) -> Result<String, TranslateError> {
        Ok(match e {
            Expr::Str(s) => quote(s),
            Expr::Interp(parts) => {
                let mut out = Vec::new();
                for p in parts {
                    out.push(self.expr(p)?);
                }
                format!("__concat({})", out.join(", "))
            }
            Expr::Num(n) => num_literal(n),
            Expr::Bool(true) => "true".into(),
            Expr::Bool(false) => "false".into(),
            Expr::Null => "none".into(),
            Expr::Name(n) => match n.as_str() {
                "_self" => quote(self.template),
                "_charset" => quote("UTF-8"),
                "_context" => return self.unsupported("_context"),
                _ => n.clone(),
            },
            Expr::Array(items) => {
                // `[a, ...b, c]`: segments merged by __spread_list.
                let mut segs = Vec::new();
                let mut out = Vec::new();
                for i in items {
                    if let Expr::Spread(e) = i {
                        if !out.is_empty() {
                            segs.push(format!("[{}]", out.join(", ")));
                            out.clear();
                        }
                        segs.push(self.expr(e)?);
                    } else {
                        out.push(self.expr(i)?);
                    }
                }
                if segs.is_empty() {
                    format!("[{}]", out.join(", "))
                } else {
                    if !out.is_empty() {
                        segs.push(format!("[{}]", out.join(", ")));
                    }
                    format!("__spread_list({})", segs.join(", "))
                }
            }
            Expr::Hash(items) => {
                let mut segs = Vec::new();
                let mut out = Vec::new();
                for (k, v) in items {
                    if let Expr::Spread(e) = k {
                        if !out.is_empty() {
                            segs.push(format!("{{{}}}", out.join(", ")));
                            out.clear();
                        }
                        segs.push(self.expr(e)?);
                    } else {
                        out.push(format!("{}: {}", self.expr(k)?, self.expr(v)?));
                    }
                }
                if segs.is_empty() {
                    format!("{{{}}}", out.join(", "))
                } else {
                    if !out.is_empty() {
                        segs.push(format!("{{{}}}", out.join(", ")));
                    }
                    format!("__spread_map({})", segs.join(", "))
                }
            }
            Expr::Not(e) => format!("(not {})", self.truthy(e)?),
            Expr::Neg(e) => match e.as_ref() {
                Expr::Num(n) => format!("(-{})", num_literal(n)),
                _ => format!("__neg({})", self.expr(e)?),
            },
            Expr::Binary(op, a, b) => self.binary(op, a, b)?,
            Expr::Ternary(c, a, b) => match (a, b) {
                (None, Some(b)) => format!("__elvis({}, {})", self.expr(c)?, self.expr(b)?),
                (Some(a), b) => format!(
                    "({} if {} else {})",
                    self.expr(a)?,
                    self.truthy(c)?,
                    match b {
                        Some(b) => self.expr(b)?,
                        None => "\"\"".into(),
                    }
                ),
                (None, None) => return self.unsupported("empty ternary"),
            },
            Expr::GetAttr(base, attr)
                if attr == "parent"
                    && self.for_id.is_some()
                    && matches!(base.as_ref(), Expr::Name(n) if n == "loop") =>
            {
                format!("__lp{}", self.for_id.unwrap_or_default())
            }
            // `macros.name` without parentheses calls the macro (legacy).
            Expr::GetAttr(base, attr)
                if matches!(base.as_ref(), Expr::Name(a) if self.self_aliases.contains(a))
                    && self.macro_names.contains(attr) =>
            {
                self.expr(&Expr::Method(base.clone(), attr.clone(), Vec::new()))?
            }
            Expr::DynAttr(base, name, args) => {
                let is_self =
                    matches!(base.as_ref(), Expr::Name(a) if self.self_aliases.contains(a));
                let target = if is_self {
                    format!("__macro({})", self.expr(name)?)
                } else {
                    format!("__item({}, {})", self.expr(base)?, self.expr(name)?)
                };
                match args {
                    Some(args) => {
                        let a = self.args(args)?;
                        if a.is_empty() {
                            format!("__call({target})")
                        } else {
                            format!("__call({target}, {a})")
                        }
                    }
                    // `_self.(name)` without parentheses calls the macro (legacy).
                    None if is_self => format!("__call({target})"),
                    None => target,
                }
            }
            Expr::GetAttr(base, attr) => {
                let b = self.expr(base)?;
                if is_ident(attr) {
                    format!("{b}.{attr}")
                } else if attr.chars().all(|c| c.is_ascii_digit()) {
                    format!("__item({b}, {attr})")
                } else {
                    format!("{b}[{}]", quote(attr))
                }
            }
            Expr::Index(base, key) => format!("__item({}, {})", self.expr(base)?, self.expr(key)?),
            Expr::Slice(base, start, len) => format!(
                "__slice({}, {}, {})",
                self.expr(base)?,
                match start {
                    Some(s) => self.expr(s)?,
                    None => "0".into(),
                },
                match len {
                    Some(l) => self.expr(l)?,
                    None => "none".into(),
                }
            ),
            Expr::Method(base, name, args) => {
                if let Expr::Name(alias) = base.as_ref()
                    && self.self_aliases.contains(alias)
                {
                    if self.variadic.contains(name) {
                        return self.variadic_call(name, args);
                    }
                    return Ok(format!("{name}({})", self.args(args)?));
                }
                // A method call on null is null (Twig with strict_variables off).
                let a = self.args(args)?;
                if a.is_empty() {
                    format!("__method({}, {})", self.expr(base)?, quote(name))
                } else {
                    format!("__method({}, {}, {a})", self.expr(base)?, quote(name))
                }
            }
            Expr::Call(name, args) => self.call(name, args)?,
            Expr::Filter(base, name, args) => {
                let has_arrow = matches!(
                    args.first(),
                    Some(Arg {
                        value: Expr::Arrow(..),
                        ..
                    })
                );
                let mapped = match name.as_str() {
                    "raw" => "safe",
                    "e" | "escape" => "drupal_escape",
                    // Twig's callable filters (arrow functions are macros,
                    // see Expr::Arrow; the engine calls them with call_arrow()).
                    "filter" => "twig_filter",
                    "map" => "twig_map",
                    "sort" if has_arrow => "twig_sort",
                    other => other,
                };
                let a = self.args(&self.normalize_args("filter", name, args)?)?;
                // pre_escape filters do not escape a constant string.
                let b = match base.as_ref() {
                    Expr::Str(_) if matches!(mapped, "nl2br" | "spaceless") => {
                        format!("({})|safe", self.expr(base)?)
                    }
                    _ => self.expr(base)?,
                };
                if a.is_empty() {
                    format!("(({b})|{mapped})")
                } else {
                    format!("(({b})|{mapped}({a}))")
                }
            }
            Expr::Test(base, neg, name, args) if name == "constant" || name == "same as" => {
                let not = if *neg { "not " } else { "" };
                let Some(arg) = args.first() else {
                    return self.unsupported(&format!("test '{name}' without argument"));
                };
                let other = if name == "constant" {
                    format!("__constant({})", self.expr(&arg.value)?)
                } else {
                    self.expr(&arg.value)?
                };
                format!("({not}__same({}, {other}))", self.expr(base)?)
            }
            Expr::Test(base, neg, name, _)
                if name == "defined"
                    && matches!(base.as_ref(), Expr::Call(f, a) if f == "block" && a.len() == 1) =>
            {
                // `block('x') is defined`: BlockReferenceExpression::compileDefined().
                let Expr::Call(_, a) = base.as_ref() else {
                    return self.unsupported("block test");
                };
                let not = if *neg { "not " } else { "" };
                format!("({not}__has_block({}))", self.expr(&a[0].value)?)
            }
            // `macros.hello is defined` (and the legacy `macros.hello() is
            // defined`, `hello() is defined`): a macro of this template or a
            // macro variable (imported, inherited).
            Expr::Test(base, neg, name, _)
                if name == "defined"
                    && let Some(m) = self.macro_reference(base) =>
            {
                let not = if *neg { "not " } else { "" };
                format!("({not}(__macro({m}) is defined))")
            }
            Expr::Test(base, _, name, _)
                if name == "defined"
                    && !matches!(
                        base.as_ref(),
                        Expr::Name(_)
                            | Expr::GetAttr(..)
                            | Expr::Index(..)
                            | Expr::Method(..)
                            | Expr::DynAttr(..)
                            | Expr::Str(_)
                            | Expr::Num(_)
                            | Expr::Bool(_)
                            | Expr::Null
                            | Expr::Array(_)
                            | Expr::Hash(_)
                    )
                    && !matches!(base.as_ref(), Expr::Call(f, _) if matches!(f.as_str(), "constant" | "block" | "attribute")) =>
            {
                return Err(err(
                    "The \"defined\" test only works with simple variables.",
                    self.line,
                ));
            }
            Expr::Test(base, neg, name, args) => {
                let Some(mapped) = map_test(name) else {
                    return self.unsupported(&format!("test '{name}'"));
                };
                let not = if *neg { "not " } else { "" };
                let a = self.args(args)?;
                if a.is_empty() {
                    format!("({} is {not}{mapped})", self.expr(base)?)
                } else {
                    format!("({} is {not}{mapped}({a}))", self.expr(base)?)
                }
            }
            Expr::Arrow(params, body) => {
                // MiniJinja has no lambdas. A macro is a callable value: define
                // one before the current tag (so it sees the same variables).
                // It returns its value through a namespace argument `__r`
                // (engine::call_arrow); unused parameters default to none.
                if params.len() > 3 {
                    return self.unsupported("arrow function with more than 3 parameters");
                }
                let n = self.counter.get();
                self.counter.set(n + 1);
                let macro_name = format!("__arrow{n}");
                let mut ps: Vec<String> = params.iter().map(|p| format!("{p}=none")).collect();
                for i in params.len()..3 {
                    ps.push(format!("__p{i}=none"));
                }
                ps.push("__r=none".into());
                let out = self.expr(body)?;
                self.pre.borrow_mut().push(format!(
                    "{{% macro {macro_name}({}) %}}{{% set __r.v = {out} %}}{{% endmacro %}}",
                    ps.join(", ")
                ));
                macro_name
            }
            Expr::Spread(_) => {
                return self.unsupported("spread operator outside an array, hash or call");
            }
        })
    }

    fn binary(&self, op: &str, a: &Expr, b: &Expr) -> Result<String, TranslateError> {
        Ok(match op {
            "and" | "or" => format!("({} {op} {})", self.truthy(a)?, self.truthy(b)?),
            "xor" => format!("__xor({}, {})", self.expr(a)?, self.expr(b)?),
            "==" => format!("__eq({}, {})", self.expr(a)?, self.expr(b)?),
            "!=" => format!("(not __eq({}, {}))", self.expr(a)?, self.expr(b)?),
            "===" => format!("__same({}, {})", self.expr(a)?, self.expr(b)?),
            "!==" => format!("(not __same({}, {}))", self.expr(a)?, self.expr(b)?),
            "<=>" => format!("__cmp({}, {})", self.expr(a)?, self.expr(b)?),
            "in" => format!("__in({}, {})", self.expr(a)?, self.expr(b)?),
            "not in" => format!("(not __in({}, {}))", self.expr(a)?, self.expr(b)?),
            "matches" => format!("__matches({}, {})", self.expr(a)?, self.expr(b)?),
            "has some" => format!("__has_some({}, {})", self.expr(a)?, self.expr(b)?),
            "has every" => format!("__has_every({}, {})", self.expr(a)?, self.expr(b)?),
            "starts with" => format!("__starts_with({}, {})", self.expr(a)?, self.expr(b)?),
            "ends with" => format!("__ends_with({}, {})", self.expr(a)?, self.expr(b)?),
            ".." => format!("__range({}, {})", self.expr(a)?, self.expr(b)?),
            "~" => {
                let mut parts = Vec::new();
                self.concat_parts(a, &mut parts)?;
                self.concat_parts(b, &mut parts)?;
                format!("__concat({})", parts.join(", "))
            }
            "??" => format!("__coalesce({}, {})", self.expr(a)?, self.expr(b)?),
            "b-and" => format!("__bitand({}, {})", self.expr(a)?, self.expr(b)?),
            "b-or" => format!("__bitor({}, {})", self.expr(a)?, self.expr(b)?),
            "b-xor" => format!("__bitxor({}, {})", self.expr(a)?, self.expr(b)?),
            // PHP arithmetic: numeric strings, int/float rules, errors.
            "+" | "-" | "*" | "/" | "//" | "%" | "**" => {
                let f = match op {
                    "+" => "__add",
                    "-" => "__sub",
                    "*" => "__mul",
                    "/" => "__div",
                    "//" => "__floordiv",
                    "%" => "__mod",
                    _ => "__pow",
                };
                format!("{f}({}, {})", self.expr(a)?, self.expr(b)?)
            }
            "<" | ">" | "<=" | ">=" => {
                format!("({} {op} {})", self.expr(a)?, self.expr(b)?)
            }
            other => return self.unsupported(&format!("operator '{other}'")),
        })
    }

    /// Twig resolves named arguments against the PHP callable's parameters
    /// (`CallableArgumentsExtractor`). For the core filters and functions with
    /// a known signature, named arguments become positional ones (skipped
    /// optional parameters get their default); a missing required argument
    /// or an unknown name is a compile error, like in Twig.
    fn normalize_args(
        &self,
        kind: &str,
        name: &str,
        args: &[Arg],
    ) -> Result<Vec<Arg>, TranslateError> {
        let Some(sig) = signature(kind, name) else {
            return Ok(args.to_vec());
        };
        if args.iter().any(|a| matches!(a.value, Expr::Spread(_))) {
            return Ok(args.to_vec());
        }
        let variadic = matches!(sig.last(), Some((p, _)) if p.starts_with("..."));
        let fixed = if variadic { sig.len() - 1 } else { sig.len() };
        let mut slots: Vec<Option<Expr>> = vec![None; fixed];
        let mut extra = Vec::new();
        let mut pos = 0;
        for a in args {
            match &a.name {
                None => {
                    if pos < fixed {
                        slots[pos] = Some(a.value.clone());
                    } else {
                        extra.push(a.clone());
                    }
                    pos += 1;
                }
                Some(n) => {
                    let snake = camel_to_snake(n);
                    let Some(i) = sig[..fixed].iter().position(|(p, _)| *p == snake) else {
                        return self
                            .err_at(&format!("Unknown argument \"{n}\" for {kind} \"{name}\"."));
                    };
                    if slots[i].is_some() {
                        return self.err_at(&format!(
                            "Argument \"{n}\" is defined twice for {kind} \"{name}\"."
                        ));
                    }
                    slots[i] = Some(a.value.clone());
                }
            }
        }
        let last = slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        let mut out = Vec::new();
        for (i, slot) in slots.into_iter().enumerate() {
            let (param, default) = &sig[i];
            match slot {
                Some(v) => out.push(Arg {
                    name: None,
                    value: v,
                }),
                None if default.is_none() => {
                    return self.err_at(&format!(
                        "Value for argument \"{param}\" is required for {kind} \"{name}\"."
                    ));
                }
                None if i < last => out.push(Arg {
                    name: None,
                    value: default.clone().unwrap_or(Expr::Null),
                }),
                None => {}
            }
        }
        out.extend(extra);
        Ok(out)
    }

    fn err_at<T>(&self, msg: &str) -> Result<T, TranslateError> {
        Err(err(msg, self.line))
    }

    fn call(&self, name: &str, args: &[Arg]) -> Result<String, TranslateError> {
        let normalized = self.normalize_args("function", name, args)?;
        let args = normalized.as_slice();
        Ok(match name {
            "parent" => "super()".into(),
            "attribute" => {
                if args.len() > 2 {
                    return self.unsupported("attribute() with arguments");
                }
                let (Some(obj), Some(key)) = (args.first(), args.get(1)) else {
                    return self.unsupported("attribute() without 2 arguments");
                };
                format!(
                    "__item({}, {})",
                    self.expr(&obj.value)?,
                    self.expr(&key.value)?
                )
            }
            "include" => format!("__include({})", self.args(args)?),
            // Twig 3.x: include() without the current context.
            "include_only" => {
                let a = self.args(args)?;
                if a.is_empty() {
                    return self.unsupported("include_only() without arguments");
                }
                format!("__include({a}, with_context=false)")
            }
            // block('name') renders a block of the current template hierarchy.
            "block" if args.len() == 1 => {
                format!("__block({})", self.expr(&args[0].value)?)
            }
            // block('name', 'template'): a block of another template.
            "block" => format!("__block_of({})", self.args(args)?),
            "source" => format!("__source({})", self.args(args)?),
            // Twig functions and variables are separate namespaces; in
            // MiniJinja a variable hides a global function. Components pass a
            // prop named `icon` and call icon().
            "icon" => format!("__icon({})", self.args(args)?),
            // The same for url(), path() and link(): a template that tests an
            // optional `url` variable (`{% if url %}`) must not see the global
            // function (navigation:message).
            "url" | "path" | "link" => format!("__{name}({})", self.args(args)?),
            "range" => format!("__range({})", self.args(args)?),
            "constant" => format!("__constant({})", self.args(args)?),
            "template_from_string" => {
                return self.unsupported(&format!("function '{name}()'"));
            }
            _ if self.variadic.contains(name) => self.variadic_call(name, args)?,
            _ => format!("{name}({})", self.args(args)?),
        })
    }

    /// The macro name expression of `alias.name`, `alias.name()`,
    /// `alias.(expr)`, `alias.(expr)()` (self aliases) or `name()` (a macro
    /// of this template), for the `defined` test.
    fn macro_reference(&self, e: &Expr) -> Option<String> {
        let is_self = |b: &Expr| matches!(b, Expr::Name(a) if self.self_aliases.contains(a));
        match e {
            Expr::GetAttr(b, n) | Expr::Method(b, n, _) if is_self(b) => Some(quote(n)),
            Expr::DynAttr(b, n, _) if is_self(b) => self.expr(n).ok(),
            Expr::Call(n, _) if self.macro_names.contains(n) || self.variadic.contains(n) => {
                Some(quote(n))
            }
            _ => None,
        }
    }

    /// A call of a variadic macro: positional arguments in `__a`, named in `__k`.
    fn variadic_call(&self, name: &str, args: &[Arg]) -> Result<String, TranslateError> {
        let positional: Vec<Expr> = args
            .iter()
            .filter(|a| a.name.is_none())
            .map(|a| a.value.clone())
            .collect();
        let mut named = Vec::new();
        for a in args {
            if let Some(n) = &a.name {
                named.push(format!("{}: {}", quote(n), self.expr(&a.value)?));
            }
        }
        Ok(format!(
            "{name}(__a={}, __k={{{}}})",
            self.expr(&Expr::Array(positional))?,
            named.join(", ")
        ))
    }

    /// Expression for a print node. Twig does not escape constant strings,
    /// also in the branches of a conditional (EscaperNodeVisitor).
    fn print(&self, e: &Expr) -> Result<String, TranslateError> {
        Ok(match e {
            Expr::Str(_) => format!("({})|safe", self.expr(e)?),
            Expr::Ternary(c, Some(a), b) => format!(
                "({} if {} else {})",
                self.print(a)?,
                self.truthy(c)?,
                match b {
                    Some(b) => self.print(b)?,
                    None => "\"\"".into(),
                }
            ),
            Expr::Ternary(c, None, Some(b)) => {
                format!("__elvis({}, {})", self.print(c)?, self.print(b)?)
            }
            Expr::Binary(op, a, b) if op == "??" => {
                format!("__coalesce({}, {})", self.print(a)?, self.print(b)?)
            }
            _ => match self.autoescape {
                // `{% autoescape 'js' %}` etc.: MiniJinja's autoescape is off in
                // the block and each print escapes with the strategy, unless the
                // expression is already safe for it (SafeAnalysisNodeVisitor).
                Some(strategy) => {
                    let (skip, force) = match e {
                        Expr::Filter(_, f, _) if f == "raw" => (true, false),
                        Expr::Filter(_, f, args) if f == "e" || f == "escape" => {
                            let done = match args.first().map(|a| &a.value) {
                                Some(Expr::Str(s)) => s.as_str(),
                                None => "html",
                                Some(_) => "",
                            };
                            let covered = crate::escape::strategy_covers(done, strategy);
                            (covered, !covered)
                        }
                        _ => (false, false),
                    };
                    if skip {
                        self.expr(e)?
                    } else {
                        format!(
                            "__autoescape({}, {}, {force})",
                            self.expr(e)?,
                            quote(strategy)
                        )
                    }
                }
                None => self.expr(e)?,
            },
        })
    }
}

// ---------------------------------------------------------------------------
// Tag translator
// ---------------------------------------------------------------------------

enum Frame {
    Main,
    Macro,
    /// `{% with %}`: the body becomes a synthetic template rendered with the
    /// variables (and the context unless `only`).
    With {
        vars: String,
        only: bool,
        pre: String,
        saved_for: Vec<(usize, Vec<String>)>,
    },
    Embed {
        parent: String,
        vars: Option<String>,
        with_context: bool,
        ignore_missing: bool,
        /// Statements for the parent expression (arrow function macros).
        pre: String,
    },
    Trans {
        options: Option<String>,
        singular: Vec<TransPart>,
        plural: Option<(String, Vec<TransPart>)>,
    },
}

enum TransPart {
    Text(String),
    Placeholder(String, String),
}

struct Translator<'a> {
    name: &'a str,
    self_aliases: HashSet<String>,
    main: String,
    macros: String,
    stack: Vec<(Frame, String)>,
    embeds: Vec<(String, String)>,
    pre: RefCell<Vec<String>>,
    arrow_count: Cell<usize>,
    /// Open for loops: (id, names assigned inside).
    for_stack: Vec<(usize, Vec<String>)>,
    for_count: usize,
    pending_capture: Vec<String>,
    /// Open `{% autoescape %}` tags: "html", "none" or another strategy.
    escape_stack: Vec<String>,
    /// The template uses `loop.parent` (for loops then keep their parent context).
    uses_loop_parent: bool,
    /// Synthetic templates of `{% with %}` bodies (they get the macros too).
    with_templates: Vec<String>,
    /// Variadic macros of this template (see Emitter::variadic).
    variadic: HashSet<String>,
    /// Macros defined in this template.
    macro_names: HashSet<String>,
    /// CorrectnessNodeVisitor state of the main template.
    check: Correctness,
}

/// Twig's `CorrectnessNodeVisitor` for the main template: a child template
/// (`extends`) has no output outside blocks and no block under another tag
/// at its root; `extends` is not allowed in a block or a macro.
#[derive(Default)]
struct Correctness {
    has_parent: bool,
    has_extends: bool,
    block_depth: usize,
    macro_depth: usize,
    capture_depth: usize,
    /// Body tags open at the root of the template: (tag, line).
    tags: Vec<(String, usize)>,
}

impl Correctness {
    /// Not inside a block, a macro or a capturing `set`.
    fn outside_scopes(&self) -> bool {
        self.block_depth == 0 && self.macro_depth == 0 && self.capture_depth == 0
    }

    fn at_root(&self) -> bool {
        self.has_parent && self.outside_scopes()
    }
}

/// Names that `set`, `import` and macro arguments cannot use.
fn reserved_name(n: &str) -> bool {
    matches!(
        n.to_ascii_lowercase().as_str(),
        "true" | "false" | "none" | "null" | "_self" | "_context" | "_charset"
    )
}

impl<'a> Translator<'a> {
    fn new(name: &'a str) -> Self {
        Translator {
            name,
            self_aliases: HashSet::new(),
            main: String::new(),
            macros: String::new(),
            stack: vec![(Frame::Main, String::new())],
            embeds: Vec::new(),
            pre: RefCell::new(Vec::new()),
            arrow_count: Cell::new(0),
            for_stack: Vec::new(),
            for_count: 0,
            pending_capture: Vec::new(),
            escape_stack: Vec::new(),
            uses_loop_parent: false,
            with_templates: Vec::new(),
            variadic: HashSet::new(),
            macro_names: HashSet::new(),
            check: Correctness::default(),
        }
    }

    fn finish(mut self) -> Translation {
        let mut body = String::new();
        for (_, buf) in self.stack.drain(..) {
            body.push_str(&buf);
        }
        self.main.push_str(&body);
        let source = if self.macros.is_empty() {
            self.main
        } else {
            // Twig macros are hoisted: they can be called before their definition.
            for (n, src) in &mut self.embeds {
                if self.with_templates.contains(n) {
                    *src = format!("{}{src}", self.macros);
                }
            }
            format!("{}{}", self.macros, self.main)
        };
        Translation {
            source,
            embeds: self.embeds,
        }
    }

    /// Copies loop-local assignments to the namespace of the innermost open
    /// for loop. The enclosing loops get them when the inner loop ends, and
    /// only for variables that existed before it (`endfor`): Twig drops the
    /// variables that a loop created.
    fn propagate_sets(&mut self, names: &[String]) -> String {
        let mut out = String::new();
        if let Some((id, assigned)) = self.for_stack.last_mut() {
            for n in names {
                let _ = write!(out, "{{% set __ns{id}.{n} = {n} %}}");
                if !assigned.contains(n) {
                    assigned.push(n.clone());
                }
            }
        }
        out
    }

    /// Appends tag output, after the statements that the tag needs first.
    fn push_tag(&mut self, s: &str) {
        let pre: Vec<String> = self.pre.borrow_mut().drain(..).collect();
        for p in pre {
            self.out().push_str(&p);
        }
        self.out().push_str(s);
    }

    fn out(&mut self) -> &mut String {
        match self.stack.last_mut() {
            Some((_, buf)) => buf,
            None => &mut self.main,
        }
    }

    fn emitter<'b>(&'b self, line: usize) -> Emitter<'b> {
        Emitter {
            template: self.name,
            self_aliases: &self.self_aliases,
            line,
            pre: &self.pre,
            counter: &self.arrow_count,
            autoescape: self
                .escape_stack
                .last()
                .map(String::as_str)
                .filter(|s| !matches!(*s, "html" | "none")),
            for_id: self.for_stack.last().map(|(id, _)| *id),
            variadic: &self.variadic,
            macro_names: &self.macro_names,
        }
    }

    fn in_trans(&self) -> bool {
        matches!(self.stack.last(), Some((Frame::Trans { .. }, _)))
    }

    fn run(&mut self, items: &[Item]) -> Result<(), TranslateError> {
        // Pre-scan the self imports, so that macro calls before the import tag work.
        for item in items {
            if let Item::Block(toks, line) = item
                && let Some(Tok::Name(tag)) = toks.first()
            {
                self.prescan_import(tag, &toks[1..], *line)?;
                if tag == "extends" {
                    self.check.has_parent = true;
                }
            }
            let toks = match item {
                Item::Block(t, _) | Item::Print(t, _) => t.as_slice(),
                _ => &[],
            };
            if toks.windows(3).any(|w| {
                matches!(w, [Tok::Name(a), Tok::Op("."), Tok::Name(b)] if a == "loop" && b == "parent")
            }) {
                self.uses_loop_parent = true;
            }
        }
        // Macros with `...rest` or that use `varargs` (legacy) are variadic.
        let mut current: Option<String> = None;
        for item in items {
            let toks = match item {
                Item::Block(t, _) | Item::Print(t, _) => t.as_slice(),
                _ => continue,
            };
            match toks.first() {
                Some(Tok::Name(t)) if t == "macro" && matches!(item, Item::Block(..)) => {
                    if let Some(Tok::Name(n)) = toks.get(1) {
                        current = Some(n.clone());
                        self.macro_names.insert(n.clone());
                        if toks.iter().any(|t| matches!(t, Tok::Op("..."))) {
                            self.variadic.insert(n.clone());
                        }
                    }
                    continue;
                }
                Some(Tok::Name(t)) if t == "endmacro" => current = None,
                _ => {}
            }
            if let Some(m) = &current
                && toks
                    .iter()
                    .any(|t| matches!(t, Tok::Name(n) if n == "varargs"))
            {
                self.variadic.insert(m.clone());
            }
        }
        // `from _self import m as alias`: the alias of a variadic macro too.
        for item in items {
            if let Item::Block(toks, _) = item
                && matches!(toks.first(), Some(Tok::Name(t)) if t == "from")
                && matches!(toks.get(1), Some(Tok::Name(t)) if t == "_self")
            {
                for w in toks.windows(3) {
                    if let [Tok::Name(m), Tok::Name(a), Tok::Name(alias)] = w
                        && a == "as"
                        && self.variadic.contains(m)
                    {
                        self.variadic.insert(alias.clone());
                    }
                }
            }
        }
        const OUTSIDE: &str = "A template that extends another one cannot include content outside Twig blocks. Did you forget to put the content inside a {% block %} tag?";
        for item in items {
            match item {
                Item::Text(t) => {
                    if self.check.at_root() && self.stack.len() == 1 {
                        if !t.chars().all(is_php_ws) {
                            return Err(err(OUTSIDE, 0));
                        }
                        // A child template prints nothing outside its blocks.
                        continue;
                    }
                    if self.in_trans() {
                        self.trans_text(t);
                    } else {
                        self.out().push_str(t);
                    }
                }
                Item::Raw(t) => {
                    let s = format!("{{% raw %}}{t}{{% endraw %}}");
                    self.out().push_str(&s);
                }
                Item::Print(toks, line) => {
                    if self.check.at_root() && self.stack.len() == 1 {
                        return Err(err(OUTSIDE, *line));
                    }
                    let mut p = Parser::new(toks, *line);
                    let e = p.parse_expression(0)?;
                    if !p.at_end() {
                        return p.err(&format!("unexpected token {:?} in print", p.peek()));
                    }
                    if self.in_trans() {
                        self.trans_print(&e, *line)?;
                    } else {
                        let s = self.emitter(*line).print(&e)?;
                        let s = format!("{{{{ {s} }}}}");
                        self.push_tag(&s);
                    }
                }
                Item::Block(toks, line) => self.block(toks, *line)?,
            }
        }
        if self.stack.len() != 1 {
            return Err(err("unclosed tag at end of template", 0));
        }
        Ok(())
    }

    fn prescan_import(
        &mut self,
        tag: &str,
        rest: &[Tok],
        line: usize,
    ) -> Result<(), TranslateError> {
        let mut p = Parser::new(rest, line);
        match tag {
            "import" => {
                let self_import = p.is_name("_self");
                while !p.at_end() && !p.is_name("as") {
                    p.pos += 1;
                }
                if p.eat_name("as") {
                    let alias = p.name()?;
                    if reserved_name(&alias) {
                        return p.err(&format!("You cannot assign a value to \"{alias}\"."));
                    }
                    if self_import {
                        self.self_aliases.insert(alias);
                    }
                }
            }
            "from" | "set" => {
                // `from x import a as b` and `set a, b = ...`: reserved names.
                for (i, t) in rest.iter().enumerate() {
                    let target = match (tag, t) {
                        ("from", Tok::Name(n)) if n == "as" => rest.get(i + 1),
                        ("set", Tok::Name(_))
                            if i == 0 || rest.get(i - 1) == Some(&Tok::Op(",")) =>
                        {
                            if rest[..i].iter().any(|x| matches!(x, Tok::Op("="))) {
                                None
                            } else {
                                Some(t)
                            }
                        }
                        _ => None,
                    };
                    if let Some(Tok::Name(n)) = target
                        && reserved_name(n)
                    {
                        return p.err(&format!("You cannot assign a value to \"{n}\"."));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn trans_text(&mut self, t: &str) {
        if let Some((
            Frame::Trans {
                singular, plural, ..
            },
            _,
        )) = self.stack.last_mut()
        {
            let target = match plural {
                Some((_, p)) => p,
                None => singular,
            };
            target.push(TransPart::Text(t.to_string()));
        }
    }

    fn trans_print(&mut self, e: &Expr, line: usize) -> Result<(), TranslateError> {
        // TwigNodeTrans::compileString(): strip filters, '|placeholder' gives '%'.
        let mut node = e;
        let mut prefix = '@';
        while let Expr::Filter(inner, fname, _) = node {
            if fname == "placeholder" {
                prefix = '%';
            }
            node = inner;
        }
        let mut path = Vec::new();
        let mut cur = node;
        loop {
            match cur {
                Expr::GetAttr(base, attr) => {
                    path.push(attr.clone());
                    cur = base;
                }
                Expr::Method(base, attr, args) if args.is_empty() => {
                    path.push(attr.clone());
                    cur = base;
                }
                Expr::Name(n) => {
                    path.push(n.clone());
                    break;
                }
                _ => return Err(err("unsupported expression in {% trans %}", line)),
            }
        }
        path.reverse();
        let placeholder = format!("{prefix}{}", path.join("."));
        let value = self.emitter(line).expr(node)?;
        if let Some((
            Frame::Trans {
                singular, plural, ..
            },
            _,
        )) = self.stack.last_mut()
        {
            let target = match plural {
                Some((_, p)) => p,
                None => singular,
            };
            target.push(TransPart::Placeholder(placeholder, value));
        }
        Ok(())
    }

    fn block(&mut self, toks: &[Tok], line: usize) -> Result<(), TranslateError> {
        let Some(Tok::Name(tag)) = toks.first() else {
            return Err(err("block tag without a name", line));
        };
        let tag = tag.as_str();
        let mut p = Parser::new(&toks[1..], line);
        if self.in_trans() && !matches!(tag, "plural" | "endtrans") {
            return Err(err(&format!("tag '{tag}' inside {{% trans %}}"), line));
        }
        self.check_tag(tag, &p, line)?;
        let s: String = match tag {
            "if" => {
                let e = p.parse_expression(0)?;
                format!("{{% if {} %}}", self.emitter(line).truthy(&e)?)
            }
            "elseif" => {
                let e = p.parse_expression(0)?;
                format!("{{% elif {} %}}", self.emitter(line).truthy(&e)?)
            }
            "else" => "{% else %}".into(),
            "endif" => "{% endif %}".into(),
            "for" => {
                let first = p.name()?;
                let second = if p.eat_op(",") { Some(p.name()?) } else { None };
                if !p.eat_name("in") {
                    return p.err("expected 'in' in for tag");
                }
                let seq = p.parse_expression(0)?;
                if p.is_name("if") {
                    return p.err("unsupported: for ... if (removed in Twig 3)");
                }
                let seq = self.emitter(line).expr(&seq)?;
                // Twig keeps assignments to variables that existed before the
                // loop (ForNode restores array_intersect_key($context, $_parent)).
                // MiniJinja scopes them to the loop, so copy them out through a
                // namespace (see propagate_sets()).
                let id = self.for_count;
                self.for_count += 1;
                self.for_stack.push((id, Vec::new()));
                // `loop.parent`: the context before the loop (Twig `_parent`).
                let parent = if self.uses_loop_parent {
                    format!("{{% set __lp{id} = __context() %}}")
                } else {
                    String::new()
                };
                match second {
                    Some(v) => format!(
                        "{parent}{{% set __ns{id} = namespace() %}}{{% for {first}, {v} in __pairs({seq}) %}}{}",
                        for_init_marker(id)
                    ),
                    None => format!(
                        "{parent}{{% set __ns{id} = namespace() %}}{{% for {first} in __values({seq}) %}}{}",
                        for_init_marker(id)
                    ),
                }
            }
            "endfor" => {
                let mut out = String::from("{% endfor %}");
                if let Some((id, names)) = self.for_stack.pop() {
                    // Each iteration starts with the values of the previous one.
                    let mut init = String::new();
                    for n in &names {
                        let _ = write!(
                            init,
                            "{{% if __ns{id}.{n} is defined %}}{{% set {n} = __ns{id}.{n} %}}{{% endif %}}"
                        );
                    }
                    let marker = for_init_marker(id);
                    let buf = self.out();
                    *buf = buf.replace(&marker, &init);
                    let outer = self.for_stack.last().map(|(o, _)| *o);
                    for n in &names {
                        // The enclosing loop keeps the value too (it is an
                        // assignment of its body now).
                        let keep = outer
                            .map(|o| format!("{{% set __ns{o}.{n} = {n} %}}"))
                            .unwrap_or_default();
                        let _ = write!(
                            out,
                            "{{% if {n} is defined and __ns{id}.{n} is defined %}}{{% set {n} = __ns{id}.{n} %}}{keep}{{% endif %}}"
                        );
                    }
                    if let Some((_, assigned)) = self.for_stack.last_mut() {
                        for n in names {
                            if !assigned.contains(&n) {
                                assigned.push(n);
                            }
                        }
                    }
                }
                out
            }
            "set" => {
                let mut names = vec![p.name()?];
                while p.eat_op(",") {
                    names.push(p.name()?);
                }
                if p.eat_op("=") {
                    let mut out = String::new();
                    for (i, n) in names.iter().enumerate() {
                        if i > 0 {
                            p.expect_op(",")?;
                        }
                        let e = p.parse_expression(0)?;
                        let _ = write!(out, "{{% set {n} = {} %}}", self.emitter(line).expr(&e)?);
                    }
                    out.push_str(&self.propagate_sets(&names));
                    out
                } else {
                    self.pending_capture = names.clone();
                    format!("{{% set {} %}}", names.join(", "))
                }
            }
            "endset" => {
                let names = std::mem::take(&mut self.pending_capture);
                format!("{{% endset %}}{}", self.propagate_sets(&names))
            }
            "block" => {
                let name = p.name()?;
                if p.at_end() {
                    format!("{{% block {name} %}}")
                } else {
                    let e = p.parse_expression(0)?;
                    format!(
                        "{{% block {name} %}}{{{{ {} }}}}{{% endblock %}}",
                        self.emitter(line).print(&e)?
                    )
                }
            }
            "endblock" => {
                let _ = p.eat_name_any();
                "{% endblock %}".into()
            }
            "extends" => {
                let e = p.parse_expression(0)?;
                match e {
                    Expr::Str(_) => format!("{{% extends {} %}}", self.emitter(line).expr(&e)?),
                    // A list of names (the first that exists) or a dynamic name.
                    _ => format!(
                        "{{% extends __resolve_template({}) %}}",
                        self.emitter(line).expr(&e)?
                    ),
                }
            }
            "include" => {
                let (tpl, ignore_missing, vars, only) = self.parse_include_args(&mut p, line)?;
                format!(
                    "{{{{ __include({tpl}, {}, with_context={}, ignore_missing={}) }}}}",
                    vars.unwrap_or_else(|| "{}".into()),
                    !only,
                    ignore_missing
                )
            }
            "embed" => {
                let (tpl, ignore_missing, vars, only) = self.parse_include_args(&mut p, line)?;
                // The parent expression runs in the embed template.
                let pre: String = self.pre.borrow_mut().drain(..).collect();
                self.stack.push((
                    Frame::Embed {
                        parent: tpl,
                        vars,
                        with_context: !only,
                        ignore_missing,
                        pre,
                    },
                    String::new(),
                ));
                return Ok(());
            }
            "endembed" => {
                let Some((
                    Frame::Embed {
                        parent,
                        vars,
                        with_context,
                        ignore_missing,
                        pre,
                    },
                    body,
                )) = self.stack.pop()
                else {
                    return Err(err("endembed without embed", line));
                };
                let embed_name = format!("{}#embed{}", self.name, self.embeds.len());
                self.embeds.push((
                    embed_name.clone(),
                    format!("{pre}{{% extends {parent} %}}{body}"),
                ));
                format!(
                    "{{{{ __include({}, {}, with_context={with_context}, ignore_missing={ignore_missing}) }}}}",
                    quote(&embed_name),
                    vars.unwrap_or_else(|| "{}".into())
                )
            }
            "import" => {
                if p.eat_name("_self") {
                    // Aliases were collected by prescan_import(); calls become direct.
                    if p.eat_name("as") {
                        let _ = p.name()?;
                    }
                    String::new()
                } else {
                    let e = p.parse_expression(0)?;
                    if !p.eat_name("as") {
                        return p.err("expected 'as' in import");
                    }
                    let alias = p.name()?;
                    format!("{{% import {} as {alias} %}}", self.emitter(line).expr(&e)?)
                }
            }
            "from" => {
                let src = p.parse_expression(0)?;
                if !p.eat_name("import") {
                    return p.err("expected 'import' in from");
                }
                let mut names = Vec::new();
                loop {
                    let n = p.name()?;
                    if p.eat_name("as") {
                        let a = p.name()?;
                        names.push(format!("{n} as {a}"));
                    } else {
                        names.push(n);
                    }
                    if !p.eat_op(",") {
                        break;
                    }
                }
                if matches!(src, Expr::Name(ref n) if n == "_self") {
                    // Macros are hoisted; an alias is a variable for the macro.
                    let mut out = String::new();
                    for n in &names {
                        if let Some((m, a)) = n.split_once(" as ")
                            && m != a
                        {
                            let _ = write!(out, "{{% set {a} = {m} %}}");
                        }
                    }
                    out
                } else {
                    format!(
                        "{{% from {} import {} %}}",
                        self.emitter(line).expr(&src)?,
                        names.join(", ")
                    )
                }
            }
            "macro" => {
                let name = p.name()?;
                p.expect_op("(")?;
                let mut params = Vec::new();
                let mut seen: Vec<String> = Vec::new();
                let mut names: Vec<String> = Vec::new();
                let mut defaults: Vec<String> = Vec::new();
                let mut rest: Option<String> = None;
                while !p.eat_op(")") {
                    if p.eat_op("...") {
                        let r = p.name()?;
                        if seen.contains(&r) {
                            return p.err(&format!(
                                "Argument \"{r}\" is defined twice for macro \"{name}\"."
                            ));
                        }
                        rest = Some(r);
                        p.expect_op(")")?;
                        break;
                    }
                    let pn = p.name()?;
                    if seen.contains(&pn) {
                        return p.err(&format!(
                            "Argument \"{pn}\" is defined twice for macro \"{name}\"."
                        ));
                    }
                    if pn == "varargs" {
                        return p.err(&format!(
                            "The argument \"varargs\" in macro \"{name}\" cannot be defined because the variable \"varargs\" is reserved for arbitrary arguments."
                        ));
                    }
                    seen.push(pn.clone());
                    if p.is_op(":") {
                        return p.err("Arguments must be separated by a comma.");
                    }
                    let d = if p.eat_op("=") {
                        let d = p.parse_expression(0)?;
                        self.emitter(line).expr(&d)?
                    } else {
                        "none".to_string()
                    };
                    params.push(format!("{pn}={d}"));
                    names.push(quote(&pn));
                    defaults.push(d);
                    if !p.eat_op(",") {
                        p.expect_op(")")?;
                        break;
                    }
                }
                self.stack.push((Frame::Macro, String::new()));
                if self.variadic.contains(&name) {
                    // Variadic: all arguments come in __a/__k and are bound here.
                    let rest = rest.unwrap_or_else(|| "varargs".to_string());
                    let mut out = format!(
                        "{{% macro {name}(__a=none, __k=none) %}}{{% set __b = __macro_args(__a, __k, [{}], [{}]) %}}",
                        names.join(", "),
                        defaults.join(", ")
                    );
                    for n in &seen {
                        let _ = write!(out, "{{% set {n} = __b[{}] %}}", quote(n));
                    }
                    let _ = write!(out, "{{% set {rest} = __b.__rest %}}");
                    out
                } else {
                    format!("{{% macro {name}({}) %}}", params.join(", "))
                }
            }
            "endmacro" => {
                let Some((Frame::Macro, mut body)) = self.stack.pop() else {
                    return Err(err("endmacro without macro", line));
                };
                body.push_str("{% endmacro %}");
                self.macros.push_str(&body);
                return Ok(());
            }
            "apply" => {
                let mut filters = Vec::new();
                loop {
                    let fname = p.name()?;
                    let args = if p.is_op("(") {
                        p.parse_args()?
                    } else {
                        Vec::new()
                    };
                    let a = self.emitter(line).args(&args)?;
                    let mapped = match fname.as_str() {
                        "e" | "escape" => "drupal_escape".to_string(),
                        "raw" => "safe".to_string(),
                        other => other.to_string(),
                    };
                    filters.push(if a.is_empty() {
                        mapped
                    } else {
                        format!("{mapped}({a})")
                    });
                    if !p.eat_op("|") {
                        break;
                    }
                }
                format!("{{% filter {} %}}", filters.join("|"))
            }
            "endapply" => "{% endfilter %}".into(),
            "autoescape" => {
                let strategy = if p.at_end() {
                    "html".to_string()
                } else {
                    match p.parse_expression(0)? {
                        Expr::Bool(false) => "none".to_string(),
                        Expr::Bool(true) => "html".to_string(),
                        Expr::Str(s) => s,
                        _ => return p.err("An escaping strategy must be a string or false."),
                    }
                };
                let on = strategy == "html";
                self.escape_stack.push(strategy);
                format!("{{% autoescape {on} %}}")
            }
            "endautoescape" => {
                self.escape_stack.pop();
                "{% endautoescape %}".into()
            }
            "with" => {
                let vars = if !p.at_end() && !p.is_name("only") {
                    let e = p.parse_expression(0)?;
                    self.emitter(line).expr(&e)?
                } else {
                    "{}".to_string()
                };
                let only = p.eat_name("only");
                if !p.at_end() {
                    return p.err(&format!("unexpected token {:?} in tag 'with'", p.peek()));
                }
                let pre: String = self.pre.borrow_mut().drain(..).collect();
                // Assignments in the body do not leave it: no loop propagation.
                let saved_for = std::mem::take(&mut self.for_stack);
                self.stack.push((
                    Frame::With {
                        vars,
                        only,
                        pre,
                        saved_for,
                    },
                    String::new(),
                ));
                return Ok(());
            }
            "endwith" => {
                let Some((
                    Frame::With {
                        vars,
                        only,
                        pre,
                        saved_for,
                    },
                    body,
                )) = self.stack.pop()
                else {
                    return Err(err("endwith without with", line));
                };
                self.for_stack = saved_for;
                let with_name = format!("{}#with{}", self.name, self.embeds.len());
                self.embeds.push((with_name.clone(), body));
                self.with_templates.push(with_name.clone());
                format!(
                    "{pre}{{{{ __include({}, __with_vars({vars}), with_context={}) }}}}",
                    quote(&with_name),
                    !only
                )
            }
            "do" => {
                let e = p.parse_expression(0)?;
                format!("{{% set __do = {} %}}", self.emitter(line).expr(&e)?)
            }
            "trans" => {
                let options = if p.eat_name("with") {
                    let e = p.parse_expression(0)?;
                    Some(self.emitter(line).expr(&e)?)
                } else {
                    None
                };
                self.stack.push((
                    Frame::Trans {
                        options,
                        singular: Vec::new(),
                        plural: None,
                    },
                    String::new(),
                ));
                return Ok(());
            }
            "plural" => {
                let e = p.parse_expression(0)?;
                let count = self.emitter(line).expr(&e)?;
                if let Some((Frame::Trans { plural, .. }, _)) = self.stack.last_mut() {
                    *plural = Some((count, Vec::new()));
                }
                return Ok(());
            }
            "endtrans" => {
                let Some((
                    Frame::Trans {
                        options,
                        singular,
                        plural,
                    },
                    _,
                )) = self.stack.pop()
                else {
                    return Err(err("endtrans without trans", line));
                };
                let (singular_text, mut args) = trans_string(&singular);
                let options = options.unwrap_or_else(|| "{}".into());
                match plural {
                    None => format!(
                        "{{{{ __trans({}, {{{}}}, {options}) }}}}",
                        quote(&singular_text),
                        args.join(", ")
                    ),
                    Some((count, plural_parts)) => {
                        let (plural_text, plural_args) = trans_string(&plural_parts);
                        args.extend(plural_args);
                        format!(
                            "{{{{ __format_plural({count}, {}, {}, {{{}}}, {options}) }}}}",
                            quote(&singular_text),
                            quote(&plural_text),
                            args.join(", ")
                        )
                    }
                }
            }
            "deprecated" | "flush" | "types" | "line" => String::new(),
            "spaceless" => "{% filter spaceless %}".into(),
            "endspaceless" => "{% endfilter %}".into(),
            other => return Err(err(&format!("unsupported: tag '{other}'"), line)),
        };
        if !matches!(tag, "deprecated" | "types" | "line") && !p.at_end() {
            return p.err(&format!("unexpected token {:?} in tag '{tag}'", p.peek()));
        }
        self.push_tag(&s);
        Ok(())
    }

    /// CorrectnessNodeVisitor checks and scope tracking for a block tag.
    fn check_tag(&mut self, tag: &str, p: &Parser<'_>, line: usize) -> Result<(), TranslateError> {
        let c = &mut self.check;
        let body_tags = ["if", "for", "with", "autoescape", "apply", "spaceless"];
        match tag {
            "block" => {
                if c.at_root()
                    && let Some((t, l)) = c.tags.last()
                {
                    return Err(err(
                        &format!("A \"block\" tag cannot be under a \"{t}\" tag (line {l})."),
                        line,
                    ));
                }
                // `{% block name expr %}` has no body.
                if p.toks.len() <= 1 {
                    c.block_depth += 1;
                }
            }
            "endblock" => c.block_depth = c.block_depth.saturating_sub(1),
            "macro" => c.macro_depth += 1,
            "endmacro" => c.macro_depth = c.macro_depth.saturating_sub(1),
            "set" if !p.toks.iter().any(|t| matches!(t, Tok::Op("="))) => c.capture_depth += 1,
            "endset" => c.capture_depth = c.capture_depth.saturating_sub(1),
            "extends" => {
                if c.block_depth > 0 {
                    return Err(err("Cannot use \"extend\" in a block.", line));
                }
                if c.macro_depth > 0 {
                    return Err(err("Cannot use \"extend\" in a macro.", line));
                }
                if c.has_extends {
                    return Err(err("Multiple extends tags are forbidden.", line));
                }
                c.has_extends = true;
            }
            t if body_tags.contains(&t) && c.outside_scopes() => {
                c.tags.push((t.to_string(), line));
            }
            t if t.starts_with("end") && body_tags.contains(&&t[3..]) && c.outside_scopes() => {
                c.tags.pop();
            }
            _ => {}
        }
        Ok(())
    }

    fn parse_include_args(
        &self,
        p: &mut Parser<'_>,
        line: usize,
    ) -> Result<(String, bool, Option<String>, bool), TranslateError> {
        let tpl = p.parse_expression(0)?;
        let tpl = self.emitter(line).expr(&tpl)?;
        let mut ignore_missing = false;
        if p.is_name("ignore") {
            p.pos += 1;
            if !p.eat_name("missing") {
                return p.err("expected 'missing'");
            }
            ignore_missing = true;
        }
        let mut vars = None;
        if p.eat_name("with") {
            let e = p.parse_expression(0)?;
            // The variables must be iterable (an undefined one is an error).
            vars = Some(format!("__include_vars({})", self.emitter(line).expr(&e)?));
        }
        let only = p.eat_name("only");
        Ok((tpl, ignore_missing, vars, only))
    }
}

/// Placeholder after a for tag; endfor replaces it with the loop-carried sets.
fn for_init_marker(id: usize) -> String {
    format!("\u{0}for-init-{id}\u{0}")
}

fn trans_string(parts: &[TransPart]) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut args = Vec::new();
    for part in parts {
        match part {
            TransPart::Text(t) => text.push_str(t),
            TransPart::Placeholder(ph, value) => {
                text.push_str(ph);
                args.push(format!("{}: {value}", quote(ph)));
            }
        }
    }
    (text.trim_matches(is_php_ws).to_string(), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tr(src: &str) -> String {
        translate("t.html.twig", src)
            .map(|t| t.source)
            .unwrap_or_else(|e| format!("ERR {e}"))
    }

    #[test]
    fn whitespace_control() {
        assert_eq!(
            tr("a\n{% if x %}\nb\n{% endif %}\nc"),
            "a\n{% if __t(x) %}b\n{% endif %}c"
        );
        assert_eq!(tr("a  {{- x -}}  b"), "a{{ x }}b");
        assert_eq!(tr("a  {#- c -#}\n  b"), "ab");
    }

    #[test]
    fn expressions() {
        assert_eq!(
            tr("{{ a ? 'x' }}"),
            "{{ ((\"x\")|safe if __t(a) else \"\") }}"
        );
        assert_eq!(tr("{{ {a: 1, 'b': c} }}"), "{{ {\"a\": 1, \"b\": c} }}");
        assert_eq!(tr("{{ a ?? b }}"), "{{ __coalesce(a, b) }}");
        assert_eq!(tr("{{ x is not empty }}"), "{{ (x is not twig_empty) }}");
        assert_eq!(tr("{{ 'a' ~ b ~ 'c' }}"), "{{ __concat(\"a\", b, \"c\") }}");
        assert_eq!(tr("{{ a not in ['x'] }}"), "{{ (not __in(a, [\"x\"])) }}");
        assert_eq!(tr("{{ not a == b }}"), "{{ __eq((not __t(a)), b) }}");
        assert_eq!(tr("{{ \"a#{b}c\" }}"), "{{ __concat(\"a\", b, \"c\") }}");
        assert_eq!(
            tr("{{ x|e('html') }}"),
            "{{ ((x)|drupal_escape(\"html\")) }}"
        );
    }

    #[test]
    fn trans_tag() {
        assert_eq!(
            tr("{% trans %}Hi {{ user.name }} and {{ x|placeholder }}{% endtrans %}"),
            "{{ __trans(\"Hi @user.name and %x\", {\"@user.name\": user.name, \"%x\": x}, {}) }}"
        );
    }

    #[test]
    fn self_macros_are_hoisted() {
        let out = tr("{% import _self as m %}{{ m.f(1) }}{% macro f(a) %}{{ a }}{% endmacro %}");
        assert_eq!(out, "{% macro f(a=none) %}{{ a }}{% endmacro %}{{ f(1) }}");
    }
}
