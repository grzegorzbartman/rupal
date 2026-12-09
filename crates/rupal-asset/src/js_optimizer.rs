//! `JsOptimizer` (`asset.js.optimizer`): Drupal 12 parses each JS file with
//! Peast (`mck89/peast`) and renders the AST with its `Compact` formatter.
//! This module is a JavaScript parser whose tree has the shape that the
//! renderer needs, and a port of `Peast\Renderer` with the compact options
//! (no new lines, no spaces around operators, no comments, blocks only
//! where needed). Literals, identifiers, regular expressions and template
//! parts keep their raw source text, and parentheses are nodes
//! (`ParenthesizedExpression`), as in Peast.
//!
//! A file that does not parse is returned unchanged, as PHP does after it
//! logs the syntax error.

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use rupal_php_compat::{PhpArray, Value};

// ------------------------------------------------------------------ public

/// `JsOptimizer::optimize()` of one file asset.
pub(crate) fn optimize(asset: &PhpArray, path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let data: String = if let Some(enc) = rupal_component::unicode::encoding_from_bom(&bytes) {
        rupal_component::unicode::convert_to_utf8(&bytes, enc)
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned())
            .chars()
            .skip(1)
            .collect()
    } else if let Some(charset) = asset
        .get("attributes")
        .and_then(Value::as_array)
        .and_then(|a| a.get("charset"))
        .and_then(Value::as_str)
    {
        rupal_component::unicode::convert_to_utf8(&bytes, charset).unwrap_or_default()
    } else {
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => return e.into_bytes(),
        }
    };
    match minify(&data) {
        Some(out) => out.into_bytes(),
        None => data.into_bytes(),
    }
}

/// `JsOptimizer::clean()`: removes `sourceURL` / `sourceMappingURL` lines.
pub(crate) fn clean(data: &[u8]) -> Vec<u8> {
    static RE: LazyLock<Option<regex::bytes::Regex>> = LazyLock::new(|| {
        regex::bytes::Regex::new(
            r"(?m-u)//(#|@)[\t\n\x0B\x0C\r ](sourceURL|sourceMappingURL)=[\t\n\x0B\x0C\r ]*([^\t\n\x0B\x0C\r ]*?)[\t\n\x0B\x0C\r ]*$",
        )
        .ok()
    });
    match RE.as_ref() {
        Some(re) => re.replace_all(data, &b""[..]).into_owned(),
        None => data.to_vec(),
    }
}

/// Parses `source` and renders it like Peast's compact renderer. `None`
/// when the source does not parse.
pub fn minify(source: &str) -> Option<String> {
    let mut p = Parser::new(source)?;
    let body = p.parse_program()?;
    Some(Renderer.program(&body))
}

// ------------------------------------------------------------------- lexer

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Private(String),
    Punct(&'static str),
    Num(String),
    Str(String),
    /// A template part: raw text, `true` when it ends the template.
    Template(String, bool),
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    start: usize,
    end: usize,
    nl_before: bool,
}

const PUNCTS: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", ">>", "**", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%",
    "&", "|", "^", "!", "~", "?", ":", "=", ".", "@",
];

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_id_start(c: char) -> bool {
    c.is_ascii_alphabetic()
        || c == '$'
        || c == '_'
        || c == '\\'
        || (!c.is_ascii() && c.is_alphabetic())
}

fn is_id_part(c: char) -> bool {
    is_id_start(c)
        || c.is_ascii_digit()
        || c == '\u{200c}'
        || c == '\u{200d}'
        || (!c.is_ascii() && c.is_alphanumeric())
}

struct Lexer<'a> {
    src: &'a str,
}

impl Lexer<'_> {
    fn char_at(&self, i: usize) -> Option<char> {
        self.src.get(i..).and_then(|s| s.chars().next())
    }

    /// Skips white space and comments from `pos`; returns the new position
    /// and whether a line terminator was crossed. `None` for an unclosed
    /// comment.
    fn skip(&self, mut pos: usize) -> Option<(usize, bool)> {
        let mut nl = false;
        while let Some(c) = self.char_at(pos) {
            if is_line_terminator(c) {
                nl = true;
                pos += c.len_utf8();
            } else if c.is_whitespace() || c == '\u{feff}' {
                pos += c.len_utf8();
            } else if self.src[pos..].starts_with("//") {
                while let Some(c) = self.char_at(pos) {
                    if is_line_terminator(c) {
                        break;
                    }
                    pos += c.len_utf8();
                }
            } else if self.src[pos..].starts_with("/*") {
                let end = self.src[pos + 2..].find("*/")? + pos + 2;
                if self.src[pos..end].chars().any(is_line_terminator) {
                    nl = true;
                }
                pos = end + 2;
            } else {
                break;
            }
        }
        Some((pos, nl))
    }

    /// The next token at `pos` (division context: `/` is a punctuator).
    fn token(&self, pos: usize) -> Option<Token> {
        let (start, nl_before) = self.skip(pos)?;
        let Some(c) = self.char_at(start) else {
            return Some(Token {
                tok: Tok::Eof,
                start,
                end: start,
                nl_before,
            });
        };
        let rest = &self.src[start..];
        let (tok, end) = if is_id_start(c) {
            let mut end = start;
            while let Some(c) = self.char_at(end) {
                if c == '\\' {
                    // \uXXXX or \u{...}
                    end += 1;
                    while let Some(c) = self.char_at(end) {
                        if c.is_ascii_hexdigit() || matches!(c, 'u' | '{' | '}') {
                            end += 1;
                            if c == '}' {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                } else if is_id_part(c) {
                    end += c.len_utf8();
                } else {
                    break;
                }
            }
            (Tok::Ident(self.src[start..end].to_owned()), end)
        } else if c == '#' {
            let mut end = start + 1;
            while let Some(c) = self.char_at(end).filter(|c| is_id_part(*c)) {
                end += c.len_utf8();
            }
            (Tok::Private(self.src[start + 1..end].to_owned()), end)
        } else if c.is_ascii_digit()
            || (c == '.' && self.char_at(start + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let hex = rest.len() > 1
                && rest.starts_with('0')
                && matches!(rest.as_bytes()[1], b'x' | b'X' | b'o' | b'O' | b'b' | b'B');
            let mut end = start;
            let mut prev = ' ';
            while let Some(c) = self.char_at(end) {
                let take = c.is_ascii_alphanumeric()
                    || c == '_'
                    || c == '.'
                    || (!hex && matches!(c, '+' | '-') && matches!(prev, 'e' | 'E'));
                if !take {
                    break;
                }
                prev = c;
                end += 1;
            }
            (Tok::Num(self.src[start..end].to_owned()), end)
        } else if c == '"' || c == '\'' {
            let mut end = start + 1;
            loop {
                let d = self.char_at(end)?;
                end += d.len_utf8();
                if d == '\\' {
                    let e = self.char_at(end)?;
                    end += e.len_utf8();
                } else if d == c {
                    break;
                } else if d == '\n' || d == '\r' {
                    return None;
                }
            }
            (Tok::Str(self.src[start..end].to_owned()), end)
        } else if c == '`' {
            let (raw, tail, end) = self.template(start + 1)?;
            (Tok::Template(raw, tail), end)
        } else {
            let p = PUNCTS.iter().find(|p| rest.starts_with(**p))?;
            if *p == "?." && self.char_at(start + 2).is_some_and(|d| d.is_ascii_digit()) {
                (Tok::Punct("?"), start + 1)
            } else {
                (Tok::Punct(p), start + p.len())
            }
        };
        Some(Token {
            tok,
            start,
            end,
            nl_before,
        })
    }

    /// A template part from `pos` (after `` ` `` or `}`): raw text, tail?, end.
    fn template(&self, pos: usize) -> Option<(String, bool, usize)> {
        let mut end = pos;
        loop {
            let c = self.char_at(end)?;
            if c == '\\' {
                end += 1;
                let e = self.char_at(end)?;
                end += e.len_utf8();
            } else if c == '`' {
                return Some((self.src[pos..end].to_owned(), true, end + 1));
            } else if self.src[end..].starts_with("${") {
                return Some((self.src[pos..end].to_owned(), false, end + 2));
            } else {
                end += c.len_utf8();
            }
        }
    }

    /// A regular expression literal at `start` (a `/`).
    fn regex(&self, start: usize) -> Option<(String, usize)> {
        let mut end = start + 1;
        let mut class = false;
        loop {
            let c = self.char_at(end)?;
            if is_line_terminator(c) {
                return None;
            }
            end += c.len_utf8();
            match c {
                '\\' => {
                    let e = self.char_at(end)?;
                    end += e.len_utf8();
                }
                '[' => class = true,
                ']' => class = false,
                '/' if !class => break,
                _ => {}
            }
        }
        while let Some(c) = self.char_at(end).filter(|c| is_id_part(*c)) {
            end += c.len_utf8();
        }
        Some((self.src[start..end].to_owned(), end))
    }
}

// --------------------------------------------------------------------- AST

#[derive(Debug, Clone)]
enum Expr {
    Ident(String),
    Literal(String),
    Template(Vec<TplPart>),
    Tagged(Box<Expr>, Vec<TplPart>),
    This,
    Super,
    Array(Vec<Option<Expr>>),
    Object(Vec<Prop>),
    Function(Box<Func>),
    Arrow(Box<Arrow>),
    Class(Box<Class>),
    Paren(Box<Expr>),
    Unary(String, Box<Expr>),
    Update(&'static str, bool, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    Logical(&'static str, Box<Expr>, Box<Expr>),
    Assign(&'static str, Box<Expr>, Box<Expr>),
    /// `AssignmentPattern` (a default value).
    AssignPattern(Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>, bool),
    New(Box<Expr>, Vec<Expr>),
    Member(Box<Expr>, Box<Expr>, bool, bool),
    Seq(Vec<Expr>),
    Spread(Box<Expr>),
    Yield(Option<Box<Expr>>, bool),
    Await(Box<Expr>),
    Meta(String, String),
    Private(String),
}

#[derive(Debug, Clone)]
enum TplPart {
    Str(String),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PropKind {
    Init,
    Get,
    Set,
}

#[derive(Debug, Clone)]
enum Prop {
    Prop {
        key: Expr,
        value: Expr,
        kind: PropKind,
        method: bool,
        shorthand: bool,
        computed: bool,
    },
    Spread(Expr),
}

#[derive(Debug, Clone)]
struct Func {
    id: Option<String>,
    params: Vec<Expr>,
    body: Vec<Stmt>,
    is_async: bool,
    generator: bool,
}

#[derive(Debug, Clone)]
enum ArrowBody {
    Expr(Expr),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
struct Arrow {
    params: Vec<Expr>,
    body: ArrowBody,
    is_async: bool,
}

#[derive(Debug, Clone)]
struct Class {
    id: Option<String>,
    superclass: Option<Expr>,
    body: Vec<ClassMember>,
}

#[derive(Debug, Clone)]
enum ClassMember {
    Method {
        key: Expr,
        value: Func,
        kind: PropKind,
        is_static: bool,
        computed: bool,
    },
    Field {
        key: Expr,
        value: Option<Expr>,
        is_static: bool,
        computed: bool,
    },
    StaticBlock(Vec<Stmt>),
    Empty,
}

#[derive(Debug, Clone)]
struct VarDecl {
    kind: String,
    decls: Vec<(Expr, Option<Expr>)>,
}

#[derive(Debug, Clone)]
enum ForInit {
    Var(VarDecl),
    Expr(Expr),
}

#[derive(Debug, Clone)]
struct Case {
    test: Option<Expr>,
    body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
enum Stmt {
    Expr(Expr),
    Var(VarDecl),
    Func(Func),
    Class(Class),
    Return(Option<Expr>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    Block(Vec<Stmt>),
    For(Option<ForInit>, Option<Expr>, Option<Expr>, Box<Stmt>),
    ForIn(ForInit, Expr, Box<Stmt>, bool, bool),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Break(Option<String>),
    Continue(Option<String>),
    Throw(Expr),
    Try(
        Vec<Stmt>,
        Option<(Option<Expr>, Vec<Stmt>)>,
        Option<Vec<Stmt>>,
    ),
    Switch(Expr, Vec<Case>),
    Labeled(String, Box<Stmt>),
    Empty,
    Debugger,
}

// ------------------------------------------------------------------ parser

struct Parser<'a> {
    lex: Lexer<'a>,
    cur: Token,
    prev_end: usize,
    /// Token starts where an arrow function did not parse. Without this memo
    /// `([([...` re-parsed each level twice: 2^n time (a 34 KB file hung;
    /// found by the `js_minify` fuzz target).
    failed_arrows: HashSet<usize>,
}

const ASSIGN_OPS: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=", "||=",
    "??=",
];

fn binary_precedence(op: &str, no_in: bool) -> Option<u8> {
    Some(match op {
        "??" => 1,
        "||" => 2,
        "&&" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "==" | "!=" | "===" | "!==" => 7,
        "<" | ">" | "<=" | ">=" | "instanceof" => 8,
        "in" if !no_in => 8,
        "<<" | ">>" | ">>>" => 9,
        "+" | "-" => 10,
        "*" | "/" | "%" => 11,
        "**" => 12,
        _ => return None,
    })
}

fn static_op(op: &str) -> &'static str {
    const OPS: &[&str] = &[
        "??",
        "||",
        "&&",
        "|",
        "^",
        "&",
        "==",
        "!=",
        "===",
        "!==",
        "<",
        ">",
        "<=",
        ">=",
        "instanceof",
        "in",
        "<<",
        ">>",
        ">>>",
        "+",
        "-",
        "*",
        "/",
        "%",
        "**",
    ];
    OPS.iter().find(|o| **o == op).copied().unwrap_or("")
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Option<Self> {
        let lex = Lexer { src };
        let cur = lex.token(0)?;
        Some(Self {
            lex,
            cur,
            prev_end: 0,
            failed_arrows: HashSet::new(),
        })
    }

    fn advance(&mut self) -> Option<()> {
        self.prev_end = self.cur.end;
        self.cur = self.lex.token(self.cur.end)?;
        Some(())
    }

    fn peek(&self) -> Option<Token> {
        self.lex.token(self.cur.end)
    }

    fn is(&self, p: &str) -> bool {
        matches!(&self.cur.tok, Tok::Punct(q) if *q == p)
    }

    fn is_kw(&self, k: &str) -> bool {
        matches!(&self.cur.tok, Tok::Ident(s) if s == k)
    }

    fn eat(&mut self, p: &str) -> Option<bool> {
        if self.is(p) {
            self.advance()?;
            Some(true)
        } else {
            Some(false)
        }
    }

    fn expect(&mut self, p: &str) -> Option<()> {
        if self.is(p) { self.advance() } else { None }
    }

    fn eat_kw(&mut self, k: &str) -> Option<bool> {
        if self.is_kw(k) {
            self.advance()?;
            Some(true)
        } else {
            Some(false)
        }
    }

    /// `;` or automatic semicolon insertion.
    fn semicolon(&mut self) -> Option<()> {
        if self.is(";") {
            return self.advance();
        }
        if self.is("}") || self.cur.tok == Tok::Eof || self.cur.nl_before {
            return Some(());
        }
        None
    }

    fn ident_name(&mut self) -> Option<String> {
        match &self.cur.tok {
            Tok::Ident(s) => {
                let s = s.clone();
                self.advance()?;
                Some(s)
            }
            _ => None,
        }
    }

    fn parse_program(&mut self) -> Option<Vec<Stmt>> {
        let mut body = Vec::new();
        while self.cur.tok != Tok::Eof {
            body.push(self.statement()?);
        }
        Some(body)
    }

    fn block_body(&mut self) -> Option<Vec<Stmt>> {
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.is("}") {
            if self.cur.tok == Tok::Eof {
                return None;
            }
            body.push(self.statement()?);
        }
        self.advance()?;
        Some(body)
    }

    fn statement(&mut self) -> Option<Stmt> {
        match &self.cur.tok {
            Tok::Punct("{") => return Some(Stmt::Block(self.block_body()?)),
            Tok::Punct(";") => {
                self.advance()?;
                return Some(Stmt::Empty);
            }
            Tok::Ident(k) => {
                let k = k.clone();
                match k.as_str() {
                    "var" | "const" => {
                        let d = self.var_decl(false)?;
                        self.semicolon()?;
                        return Some(Stmt::Var(d));
                    }
                    "let" => {
                        let next = self.peek()?;
                        if matches!(next.tok, Tok::Ident(_) | Tok::Punct("[" | "{")) {
                            let d = self.var_decl(false)?;
                            self.semicolon()?;
                            return Some(Stmt::Var(d));
                        }
                    }
                    "function" => return Some(Stmt::Func(self.function(false)?)),
                    "async" => {
                        let next = self.peek()?;
                        if matches!(&next.tok, Tok::Ident(f) if f == "function") && !next.nl_before
                        {
                            self.advance()?;
                            return Some(Stmt::Func(self.function(true)?));
                        }
                    }
                    "class" => return Some(Stmt::Class(self.class()?)),
                    "if" => {
                        self.advance()?;
                        self.expect("(")?;
                        let test = self.expression(false)?;
                        self.expect(")")?;
                        let cons = self.statement()?;
                        let alt = if self.eat_kw("else")? {
                            Some(Box::new(self.statement()?))
                        } else {
                            None
                        };
                        return Some(Stmt::If(test, Box::new(cons), alt));
                    }
                    "return" => {
                        self.advance()?;
                        let arg = if self.is(";")
                            || self.is("}")
                            || self.cur.tok == Tok::Eof
                            || self.cur.nl_before
                        {
                            None
                        } else {
                            Some(self.expression(false)?)
                        };
                        self.semicolon()?;
                        return Some(Stmt::Return(arg));
                    }
                    "throw" => {
                        self.advance()?;
                        if self.cur.nl_before {
                            return None;
                        }
                        let arg = self.expression(false)?;
                        self.semicolon()?;
                        return Some(Stmt::Throw(arg));
                    }
                    "break" | "continue" => {
                        self.advance()?;
                        let label = match &self.cur.tok {
                            Tok::Ident(l) if !self.cur.nl_before => {
                                let l = l.clone();
                                self.advance()?;
                                Some(l)
                            }
                            _ => None,
                        };
                        self.semicolon()?;
                        return Some(if k == "break" {
                            Stmt::Break(label)
                        } else {
                            Stmt::Continue(label)
                        });
                    }
                    "while" => {
                        self.advance()?;
                        self.expect("(")?;
                        let test = self.expression(false)?;
                        self.expect(")")?;
                        let body = self.statement()?;
                        return Some(Stmt::While(test, Box::new(body)));
                    }
                    "do" => {
                        self.advance()?;
                        let body = self.statement()?;
                        if !self.eat_kw("while")? {
                            return None;
                        }
                        self.expect("(")?;
                        let test = self.expression(false)?;
                        self.expect(")")?;
                        // ASI after do-while is always allowed.
                        self.eat(";")?;
                        return Some(Stmt::DoWhile(Box::new(body), test));
                    }
                    "for" => return self.for_statement(),
                    "try" => {
                        self.advance()?;
                        let block = self.block_body()?;
                        let handler = if self.eat_kw("catch")? {
                            let param = if self.eat("(")? {
                                let p = self.binding_target()?;
                                self.expect(")")?;
                                Some(p)
                            } else {
                                None
                            };
                            Some((param, self.block_body()?))
                        } else {
                            None
                        };
                        let finalizer = if self.eat_kw("finally")? {
                            Some(self.block_body()?)
                        } else {
                            None
                        };
                        return Some(Stmt::Try(block, handler, finalizer));
                    }
                    "switch" => {
                        self.advance()?;
                        self.expect("(")?;
                        let d = self.expression(false)?;
                        self.expect(")")?;
                        self.expect("{")?;
                        let mut cases = Vec::new();
                        while !self.eat("}")? {
                            let test = if self.eat_kw("case")? {
                                Some(self.expression(false)?)
                            } else if self.eat_kw("default")? {
                                None
                            } else {
                                return None;
                            };
                            self.expect(":")?;
                            let mut body = Vec::new();
                            while !self.is("}") && !self.is_kw("case") && !self.is_kw("default") {
                                if self.cur.tok == Tok::Eof {
                                    return None;
                                }
                                body.push(self.statement()?);
                            }
                            cases.push(Case { test, body });
                        }
                        return Some(Stmt::Switch(d, cases));
                    }
                    "debugger" => {
                        self.advance()?;
                        self.semicolon()?;
                        return Some(Stmt::Debugger);
                    }
                    "import" | "export" => return None,
                    _ => {
                        if matches!(self.peek()?.tok, Tok::Punct(":")) {
                            self.advance()?;
                            self.advance()?;
                            let body = self.statement()?;
                            return Some(Stmt::Labeled(k, Box::new(body)));
                        }
                    }
                }
            }
            _ => {}
        }
        let e = self.expression(false)?;
        self.semicolon()?;
        Some(Stmt::Expr(e))
    }

    fn for_statement(&mut self) -> Option<Stmt> {
        self.advance()?;
        let is_await = self.eat_kw("await")?;
        self.expect("(")?;
        let init = if self.is(";") {
            None
        } else if self.is_kw("var") || self.is_kw("const") || self.is_kw("let") {
            Some(ForInit::Var(self.var_decl(true)?))
        } else {
            Some(ForInit::Expr(self.expression(true)?))
        };
        if let Some(init) = init.clone()
            && (self.is_kw("in") || self.is_kw("of"))
        {
            let of = self.is_kw("of");
            self.advance()?;
            let right = if of {
                self.assignment(false)?
            } else {
                self.expression(false)?
            };
            self.expect(")")?;
            let body = self.statement()?;
            return Some(Stmt::ForIn(init, right, Box::new(body), of, is_await));
        }
        self.expect(";")?;
        let test = if self.is(";") {
            None
        } else {
            Some(self.expression(false)?)
        };
        self.expect(";")?;
        let update = if self.is(")") {
            None
        } else {
            Some(self.expression(false)?)
        };
        self.expect(")")?;
        let body = self.statement()?;
        Some(Stmt::For(init, test, update, Box::new(body)))
    }

    fn var_decl(&mut self, no_in: bool) -> Option<VarDecl> {
        let kind = self.ident_name()?;
        let mut decls = Vec::new();
        loop {
            let id = self.binding_target()?;
            let init = if self.eat("=")? {
                Some(self.assignment(no_in)?)
            } else {
                None
            };
            decls.push((id, init));
            if !self.eat(",")? {
                break;
            }
        }
        Some(VarDecl { kind, decls })
    }

    /// A binding identifier or pattern.
    fn binding_target(&mut self) -> Option<Expr> {
        if self.is("[") || self.is("{") {
            // Patterns have the shape of array/object literals.
            return self.primary();
        }
        match &self.cur.tok {
            Tok::Ident(s) => {
                let s = s.clone();
                self.advance()?;
                Some(Expr::Ident(s))
            }
            _ => None,
        }
    }

    /// One parameter: `x`, `x = 1`, `{a}`, `...rest`.
    fn param(&mut self) -> Option<Expr> {
        if self.eat("...")? {
            return Some(Expr::Spread(Box::new(self.binding_target()?)));
        }
        let target = self.binding_target()?;
        if self.eat("=")? {
            let def = self.assignment(false)?;
            return Some(Expr::AssignPattern(Box::new(target), Box::new(def)));
        }
        Some(target)
    }

    fn params(&mut self) -> Option<Vec<Expr>> {
        self.expect("(")?;
        let mut out = Vec::new();
        while !self.is(")") {
            out.push(self.param()?);
            if !self.eat(",")? {
                break;
            }
        }
        self.expect(")")?;
        Some(out)
    }

    /// `function` keyword at the current token.
    fn function(&mut self, is_async: bool) -> Option<Func> {
        if !self.eat_kw("function")? {
            return None;
        }
        let generator = self.eat("*")?;
        let id = match &self.cur.tok {
            Tok::Ident(s) => {
                let s = s.clone();
                self.advance()?;
                Some(s)
            }
            _ => None,
        };
        let params = self.params()?;
        let body = self.block_body()?;
        Some(Func {
            id,
            params,
            body,
            is_async,
            generator,
        })
    }

    fn class(&mut self) -> Option<Class> {
        self.advance()?;
        let id = match &self.cur.tok {
            Tok::Ident(s) if s != "extends" => {
                let s = s.clone();
                self.advance()?;
                Some(s)
            }
            _ => None,
        };
        let superclass = if self.eat_kw("extends")? {
            Some(self.lhs()?)
        } else {
            None
        };
        self.expect("{")?;
        let mut body = Vec::new();
        while !self.eat("}")? {
            if self.eat(";")? {
                body.push(ClassMember::Empty);
                continue;
            }
            body.push(self.class_member()?);
        }
        Some(Class {
            id,
            superclass,
            body,
        })
    }

    fn is_name_end(tok: &Tok) -> bool {
        matches!(tok, Tok::Punct("(" | "=" | ";" | "}" | ":" | ","))
    }

    fn class_member(&mut self) -> Option<ClassMember> {
        let mut is_static = false;
        if self.is_kw("static") && !Self::is_name_end(&self.peek()?.tok) {
            self.advance()?;
            is_static = true;
            if self.is("{") {
                return Some(ClassMember::StaticBlock(self.block_body()?));
            }
        }
        let (key, computed, kind, is_async, generator) = self.method_head()?;
        if self.is("(") {
            let params = self.params()?;
            let body = self.block_body()?;
            return Some(ClassMember::Method {
                key,
                value: Func {
                    id: None,
                    params,
                    body,
                    is_async,
                    generator,
                },
                kind,
                is_static,
                computed,
            });
        }
        let value = if self.eat("=")? {
            Some(self.assignment(false)?)
        } else {
            None
        };
        self.semicolon()?;
        Some(ClassMember::Field {
            key,
            value,
            is_static,
            computed,
        })
    }

    /// `[get|set|async|*] key`: key, computed, kind, async, generator.
    fn method_head(&mut self) -> Option<(Expr, bool, PropKind, bool, bool)> {
        let mut kind = PropKind::Init;
        let mut is_async = false;
        let mut generator = false;
        if let Tok::Ident(w) = &self.cur.tok {
            let w = w.clone();
            let next = self.peek()?;
            if !Self::is_name_end(&next.tok) {
                match w.as_str() {
                    "get" => {
                        kind = PropKind::Get;
                        self.advance()?;
                    }
                    "set" => {
                        kind = PropKind::Set;
                        self.advance()?;
                    }
                    "async" if !next.nl_before => {
                        is_async = true;
                        self.advance()?;
                    }
                    _ => {}
                }
            }
        }
        if self.eat("*")? {
            generator = true;
        }
        let (key, computed) = self.property_key()?;
        Some((key, computed, kind, is_async, generator))
    }

    fn property_key(&mut self) -> Option<(Expr, bool)> {
        let tok = self.cur.tok.clone();
        match tok {
            Tok::Ident(s) => {
                self.advance()?;
                Some((Expr::Ident(s), false))
            }
            Tok::Str(s) | Tok::Num(s) => {
                self.advance()?;
                Some((Expr::Literal(s), false))
            }
            Tok::Private(s) => {
                self.advance()?;
                Some((Expr::Private(s), false))
            }
            Tok::Punct("[") => {
                self.advance()?;
                let e = self.assignment(false)?;
                self.expect("]")?;
                Some((e, true))
            }
            _ => None,
        }
    }

    fn expression(&mut self, no_in: bool) -> Option<Expr> {
        let first = self.assignment(no_in)?;
        if !self.is(",") {
            return Some(first);
        }
        let mut list = vec![first];
        while self.eat(",")? {
            list.push(self.assignment(no_in)?);
        }
        Some(Expr::Seq(list))
    }

    /// Tries an arrow function at the current token.
    fn try_arrow(&mut self, no_in: bool) -> Option<Option<Expr>> {
        let saved = (self.cur.clone(), self.prev_end);
        if self.failed_arrows.contains(&saved.0.start) {
            return Some(None);
        }
        let is_async = self.is_kw("async") && {
            let n = self.peek()?;
            !n.nl_before && matches!(n.tok, Tok::Punct("(") | Tok::Ident(_))
        };
        if is_async {
            self.advance()?;
        }
        let params = if self.is("(") {
            self.params()
        } else if let Tok::Ident(s) = &self.cur.tok {
            let s = s.clone();
            self.advance().map(|()| vec![Expr::Ident(s)])
        } else {
            None
        };
        let arrow_follows = self.is("=>") && !self.cur.nl_before;
        let Some(params) = params.filter(|_| arrow_follows) else {
            self.failed_arrows.insert(saved.0.start);
            self.cur = saved.0;
            self.prev_end = saved.1;
            return Some(None);
        };
        self.advance()?;
        let body = if self.is("{") {
            ArrowBody::Block(self.block_body()?)
        } else {
            ArrowBody::Expr(self.assignment(no_in)?)
        };
        Some(Some(Expr::Arrow(Box::new(Arrow {
            params,
            body,
            is_async,
        }))))
    }

    fn assignment(&mut self, no_in: bool) -> Option<Expr> {
        let arrow_start = self.is("(")
            || (matches!(&self.cur.tok, Tok::Ident(_))
                && matches!(self.peek()?.tok, Tok::Punct("=>" | "(") | Tok::Ident(_)));
        if arrow_start && let Some(arrow) = self.try_arrow(no_in)? {
            return Some(arrow);
        }
        if self.is_kw("yield") {
            self.advance()?;
            let delegate = self.eat("*")?;
            let arg = if self.cur.nl_before
                || matches!(
                    self.cur.tok,
                    Tok::Punct(")" | "]" | "}" | "," | ";" | ":") | Tok::Eof
                ) {
                None
            } else {
                Some(Box::new(self.assignment(no_in)?))
            };
            return Some(Expr::Yield(arg, delegate));
        }
        let left = self.conditional(no_in)?;
        if let Tok::Punct(op) = self.cur.tok
            && let Some(op) = ASSIGN_OPS.iter().find(|o| **o == op)
        {
            self.advance()?;
            let right = self.assignment(no_in)?;
            return Some(Expr::Assign(op, Box::new(left), Box::new(right)));
        }
        Some(left)
    }

    fn conditional(&mut self, no_in: bool) -> Option<Expr> {
        let test = self.binary(0, no_in)?;
        if !self.eat("?")? {
            return Some(test);
        }
        let cons = self.assignment(false)?;
        self.expect(":")?;
        let alt = self.assignment(no_in)?;
        Some(Expr::Cond(Box::new(test), Box::new(cons), Box::new(alt)))
    }

    fn current_op(&self) -> Option<&str> {
        match &self.cur.tok {
            Tok::Punct(p) => Some(p),
            Tok::Ident(s) if s == "in" || s == "instanceof" => Some(s.as_str()),
            _ => None,
        }
    }

    fn binary(&mut self, min: u8, no_in: bool) -> Option<Expr> {
        let mut left = self.unary()?;
        while let Some(op) = self.current_op().map(static_op).filter(|o| !o.is_empty()) {
            let Some(prec) = binary_precedence(op, no_in) else {
                break;
            };
            if prec <= min {
                break;
            }
            self.advance()?;
            // `**` is right-associative.
            let next_min = if op == "**" { prec - 1 } else { prec };
            let right = self.binary(next_min, no_in)?;
            left = if matches!(op, "&&" | "||" | "??") {
                Expr::Logical(op, Box::new(left), Box::new(right))
            } else {
                Expr::Binary(op, Box::new(left), Box::new(right))
            };
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Expr> {
        let op: Option<String> = match &self.cur.tok {
            Tok::Punct(p @ ("!" | "~" | "+" | "-")) => Some((*p).to_owned()),
            Tok::Ident(k) if matches!(k.as_str(), "typeof" | "void" | "delete") => Some(k.clone()),
            _ => None,
        };
        if let Some(op) = op {
            self.advance()?;
            let arg = self.unary()?;
            return Some(Expr::Unary(op, Box::new(arg)));
        }
        if self.is_kw("await") {
            self.advance()?;
            return Some(Expr::Await(Box::new(self.unary()?)));
        }
        if let Tok::Punct(p @ ("++" | "--")) = self.cur.tok {
            self.advance()?;
            let arg = self.unary()?;
            return Some(Expr::Update(p, true, Box::new(arg)));
        }
        let e = self.lhs()?;
        if let Tok::Punct(p @ ("++" | "--")) = self.cur.tok
            && !self.cur.nl_before
        {
            self.advance()?;
            return Some(Expr::Update(p, false, Box::new(e)));
        }
        Some(e)
    }

    fn arguments(&mut self) -> Option<Vec<Expr>> {
        self.expect("(")?;
        let mut args = Vec::new();
        while !self.is(")") {
            if self.eat("...")? {
                args.push(Expr::Spread(Box::new(self.assignment(false)?)));
            } else {
                args.push(self.assignment(false)?);
            }
            if !self.eat(",")? {
                break;
            }
        }
        self.expect(")")?;
        Some(args)
    }

    /// Left-hand side expression: member, call, new, optional chains.
    fn lhs(&mut self) -> Option<Expr> {
        let mut e = if self.is_kw("new") {
            self.advance()?;
            if self.is(".") {
                self.advance()?;
                let prop = self.ident_name()?;
                Expr::Meta("new".into(), prop)
            } else {
                let callee = self.member_only()?;
                let args = if self.is("(") {
                    self.arguments()?
                } else {
                    Vec::new()
                };
                Expr::New(Box::new(callee), args)
            }
        } else {
            self.primary()?
        };
        loop {
            match &self.cur.tok {
                Tok::Punct(".") => {
                    self.advance()?;
                    let prop = match &self.cur.tok {
                        Tok::Private(p) => {
                            let p = p.clone();
                            self.advance()?;
                            Expr::Private(p)
                        }
                        _ => Expr::Ident(self.ident_name()?),
                    };
                    e = Expr::Member(Box::new(e), Box::new(prop), false, false);
                }
                Tok::Punct("?.") => {
                    self.advance()?;
                    if self.is("(") {
                        let args = self.arguments()?;
                        e = Expr::Call(Box::new(e), args, true);
                    } else if self.eat("[")? {
                        let prop = self.expression(false)?;
                        self.expect("]")?;
                        e = Expr::Member(Box::new(e), Box::new(prop), true, true);
                    } else {
                        let prop = Expr::Ident(self.ident_name()?);
                        e = Expr::Member(Box::new(e), Box::new(prop), false, true);
                    }
                }
                Tok::Punct("[") => {
                    self.advance()?;
                    let prop = self.expression(false)?;
                    self.expect("]")?;
                    e = Expr::Member(Box::new(e), Box::new(prop), true, false);
                }
                Tok::Punct("(") => {
                    let args = self.arguments()?;
                    e = Expr::Call(Box::new(e), args, false);
                }
                Tok::Template(..) => {
                    let parts = self.template()?;
                    e = Expr::Tagged(Box::new(e), parts);
                }
                _ => break,
            }
        }
        Some(e)
    }

    /// The callee of `new`: a member expression without calls.
    fn member_only(&mut self) -> Option<Expr> {
        let mut e = if self.is_kw("new") {
            self.advance()?;
            let callee = self.member_only()?;
            let args = if self.is("(") {
                self.arguments()?
            } else {
                Vec::new()
            };
            Expr::New(Box::new(callee), args)
        } else {
            self.primary()?
        };
        loop {
            if self.eat(".")? {
                let prop = Expr::Ident(self.ident_name()?);
                e = Expr::Member(Box::new(e), Box::new(prop), false, false);
            } else if self.eat("[")? {
                let prop = self.expression(false)?;
                self.expect("]")?;
                e = Expr::Member(Box::new(e), Box::new(prop), true, false);
            } else {
                break;
            }
        }
        Some(e)
    }

    fn template(&mut self) -> Option<Vec<TplPart>> {
        let mut parts = Vec::new();
        let Tok::Template(raw, mut tail) = self.cur.tok.clone() else {
            return None;
        };
        parts.push(TplPart::Str(raw));
        self.advance()?;
        while !tail {
            parts.push(TplPart::Expr(self.expression(false)?));
            if !self.is("}") {
                return None;
            }
            let (raw, t, end) = self.lex.template(self.cur.start + 1)?;
            parts.push(TplPart::Str(raw));
            tail = t;
            self.prev_end = end;
            self.cur = self.lex.token(end)?;
        }
        Some(parts)
    }

    fn primary(&mut self) -> Option<Expr> {
        let tok = self.cur.tok.clone();
        match tok {
            Tok::Ident(s) => match s.as_str() {
                "function" => Some(Expr::Function(Box::new(self.function(false)?))),
                "async" if matches!(&self.peek()?.tok, Tok::Ident(f) if f == "function") => {
                    self.advance()?;
                    Some(Expr::Function(Box::new(self.function(true)?)))
                }
                "class" => Some(Expr::Class(Box::new(self.class()?))),
                "this" => {
                    self.advance()?;
                    Some(Expr::This)
                }
                "super" => {
                    self.advance()?;
                    Some(Expr::Super)
                }
                "true" | "false" | "null" => {
                    self.advance()?;
                    Some(Expr::Literal(s))
                }
                _ => {
                    self.advance()?;
                    Some(Expr::Ident(s))
                }
            },
            Tok::Num(s) | Tok::Str(s) => {
                self.advance()?;
                Some(Expr::Literal(s))
            }
            Tok::Template(..) => Some(Expr::Template(self.template()?)),
            Tok::Punct("/" | "/=") => {
                let (raw, end) = self.lex.regex(self.cur.start)?;
                self.prev_end = end;
                self.cur = self.lex.token(end)?;
                Some(Expr::Literal(raw))
            }
            Tok::Punct("(") => {
                self.advance()?;
                let e = self.expression(false)?;
                self.expect(")")?;
                Some(Expr::Paren(Box::new(e)))
            }
            Tok::Punct("[") => {
                self.advance()?;
                let mut items = Vec::new();
                loop {
                    if self.eat("]")? {
                        break;
                    }
                    if self.is(",") {
                        self.advance()?;
                        items.push(None);
                        continue;
                    }
                    let item = if self.eat("...")? {
                        Expr::Spread(Box::new(self.assignment(false)?))
                    } else {
                        self.assignment(false)?
                    };
                    items.push(Some(item));
                    if !self.is("]") {
                        self.expect(",")?;
                    }
                }
                Some(Expr::Array(items))
            }
            Tok::Punct("{") => self.object(),
            _ => None,
        }
    }

    fn object(&mut self) -> Option<Expr> {
        self.expect("{")?;
        let mut props = Vec::new();
        while !self.eat("}")? {
            if self.eat("...")? {
                props.push(Prop::Spread(self.assignment(false)?));
            } else {
                props.push(self.property()?);
            }
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        Some(Expr::Object(props))
    }

    fn property(&mut self) -> Option<Prop> {
        let (key, computed, kind, is_async, generator) = self.method_head()?;
        if self.is("(") {
            let params = self.params()?;
            let body = self.block_body()?;
            return Some(Prop::Prop {
                key,
                value: Expr::Function(Box::new(Func {
                    id: None,
                    params,
                    body,
                    is_async,
                    generator,
                })),
                kind,
                method: kind == PropKind::Init,
                shorthand: false,
                computed,
            });
        }
        if self.eat(":")? {
            let value = self.assignment(false)?;
            return Some(Prop::Prop {
                key,
                value,
                kind: PropKind::Init,
                method: false,
                shorthand: false,
                computed,
            });
        }
        // Shorthand, maybe with a default (`{a = 1}` in a pattern).
        let value = if self.eat("=")? {
            let def = self.assignment(false)?;
            Expr::AssignPattern(Box::new(key.clone()), Box::new(def))
        } else {
            key.clone()
        };
        Some(Prop::Prop {
            key,
            value,
            kind: PropKind::Init,
            method: false,
            shorthand: true,
            computed,
        })
    }
}

// ---------------------------------------------------------------- renderer

/// `Peast\Renderer` with `Peast\Formatter\Compact`.
struct Renderer;

/// The parent of a statement block (`needsBrackets()`).
#[derive(Clone, Copy)]
enum Parent<'a> {
    If(&'a Option<Box<Stmt>>),
    SwitchCase,
    Other,
}

fn strip_before_paren(code: &str) -> &str {
    // preg_replace("/^[^(]+/", "", $code)
    match code.find('(') {
        Some(i) => &code[i..],
        None => code,
    }
}

fn requires_semicolon(s: &Stmt) -> bool {
    !matches!(
        s,
        Stmt::Class(_)
            | Stmt::ForIn(..)
            | Stmt::For(..)
            | Stmt::Func(_)
            | Stmt::If(..)
            | Stmt::Labeled(..)
            | Stmt::Switch(..)
            | Stmt::Try(..)
            | Stmt::While(..)
            | Stmt::Block(_)
    )
}

/// The checks of `needsBrackets()` on one node and its children.
fn check_brackets(s: &Stmt, in_if_with_else: bool) -> bool {
    match s {
        Stmt::If(_, _, alt) if in_if_with_else => alt.is_none(),
        Stmt::Block(body) => {
            body.len() == 1 && body.iter().any(|c| check_brackets(c, in_if_with_else))
        }
        Stmt::Labeled(_, body) if in_if_with_else => matches!(**body, Stmt::Block(_)),
        Stmt::Var(d) => d.kind == "let" || d.kind == "const",
        Stmt::DoWhile(body, _) | Stmt::While(_, body) => check_brackets(body, in_if_with_else),
        Stmt::For(init, _, _, body) => {
            matches!(init, Some(ForInit::Var(d)) if d.kind == "let" || d.kind == "const")
                || check_brackets(body, in_if_with_else)
        }
        Stmt::ForIn(left, _, body, ..) => {
            matches!(left, ForInit::Var(d) if d.kind == "let" || d.kind == "const")
                || check_brackets(body, in_if_with_else)
        }
        _ => false,
    }
}

impl Renderer {
    fn program(&self, body: &[Stmt]) -> String {
        self.block(Parent::Other, body, Some(false), false)
    }

    /// `renderStatementBlock()` of a list of statements (a single statement
    /// is a list of one; a single `BlockStatement` is its body).
    fn block(
        &self,
        parent: Parent<'_>,
        nodes: &[Stmt],
        force: Option<bool>,
        mandatory_separator: bool,
    ) -> String {
        let nodes: &[Stmt] = match nodes {
            [Stmt::Block(body)] => body,
            other => other,
        };
        let has_brackets = force.unwrap_or_else(|| self.needs_brackets(parent, nodes));
        let mut code = String::new();
        if has_brackets {
            code.push('{');
        } else if mandatory_separator {
            code.push(' ');
        }
        for s in nodes {
            code.push_str(&self.stmt(s, requires_semicolon(s)));
        }
        if has_brackets {
            code.push('}');
        }
        code
    }

    /// `renderStatementBlock($node, $block, TRUE)` of a `BlockStatement`
    /// node (function, try, catch, finally bodies): its body list is not
    /// unwrapped again.
    fn body(&self, nodes: &[Stmt]) -> String {
        let mut code = "{".to_owned();
        for s in nodes {
            code.push_str(&self.stmt(s, requires_semicolon(s)));
        }
        code.push('}');
        code
    }

    fn needs_brackets(&self, parent: Parent<'_>, nodes: &[Stmt]) -> bool {
        let in_switch_case = matches!(parent, Parent::SwitchCase);
        if !in_switch_case && nodes.len() != 1 {
            return true;
        }
        let in_if_with_else = matches!(parent, Parent::If(Some(_)));
        nodes.iter().any(|n| check_brackets(n, in_if_with_else))
    }

    fn stmt(&self, s: &Stmt, semicolon: bool) -> String {
        let mut code = match s {
            Stmt::Expr(e) => self.expr(e),
            Stmt::Var(d) => self.var(d),
            Stmt::Func(f) => self.func(f),
            Stmt::Class(c) => self.class(c),
            Stmt::Return(arg) => match arg {
                Some(a) => format!("return {}", self.expr(a)),
                None => "return".into(),
            },
            Stmt::If(test, cons, alt) => {
                let parent = Parent::If(alt);
                let mut code = format!(
                    "if({}){}",
                    self.expr(test),
                    self.block(parent, std::slice::from_ref(cons), None, false)
                );
                if let Some(alt) = alt {
                    code.push_str("else");
                    code.push_str(&self.block(parent, std::slice::from_ref(alt), None, true));
                }
                code
            }
            Stmt::Block(body) => self.block(Parent::Other, body, Some(true), false),
            Stmt::For(init, test, update, body) => {
                let mut code = "for(".to_owned();
                match init {
                    Some(ForInit::Var(d)) => code.push_str(&self.var(d)),
                    Some(ForInit::Expr(e)) => code.push_str(&self.expr(e)),
                    None => {}
                }
                code.push(';');
                if let Some(t) = test {
                    code.push_str(&self.expr(t));
                }
                code.push(';');
                if let Some(u) = update {
                    code.push_str(&self.expr(u));
                }
                code.push(')');
                code.push_str(&self.block(Parent::Other, std::slice::from_ref(body), None, false));
                code
            }
            Stmt::ForIn(left, right, body, of, is_await) => {
                let left = match left {
                    ForInit::Var(d) => self.var(d),
                    ForInit::Expr(e) => self.expr(e),
                };
                format!(
                    "for{}({left} {} {}){}",
                    if *is_await { " await" } else { "" },
                    if *of { "of" } else { "in" },
                    self.expr(right),
                    self.block(Parent::Other, std::slice::from_ref(body), None, false)
                )
            }
            Stmt::While(test, body) => format!(
                "while({}){}",
                self.expr(test),
                self.block(Parent::Other, std::slice::from_ref(body), None, false)
            ),
            Stmt::DoWhile(body, test) => format!(
                "do{}while({})",
                self.block(Parent::Other, std::slice::from_ref(body), None, true),
                self.expr(test)
            ),
            Stmt::Break(l) => match l {
                Some(l) => format!("break {l}"),
                None => "break".into(),
            },
            Stmt::Continue(l) => match l {
                Some(l) => format!("continue {l}"),
                None => "continue".into(),
            },
            Stmt::Throw(e) => format!("throw {}", self.expr(e)),
            Stmt::Try(block, handler, finalizer) => {
                let mut code = format!("try{}", self.body(block));
                if let Some((param, body)) = handler {
                    code.push_str("catch");
                    if let Some(p) = param {
                        code.push('(');
                        code.push_str(&self.expr(p));
                        code.push(')');
                    }
                    code.push_str(&self.body(body));
                }
                if let Some(f) = finalizer {
                    code.push_str("finally");
                    code.push_str(&self.body(f));
                }
                code
            }
            Stmt::Switch(d, cases) => {
                let mut code = format!("switch({}){{", self.expr(d));
                for c in cases {
                    match &c.test {
                        Some(t) => {
                            code.push_str("case ");
                            code.push_str(&self.expr(t));
                        }
                        None => code.push_str("default"),
                    }
                    code.push(':');
                    if !c.body.is_empty() {
                        code.push_str(&self.block(Parent::SwitchCase, &c.body, None, false));
                    }
                }
                code.push('}');
                code
            }
            Stmt::Labeled(label, body) => {
                let mut code = format!("{label}:");
                if let Stmt::Block(b) = &**body {
                    code.push_str(&self.body(b));
                } else {
                    code.push_str(&self.stmt(body, false));
                }
                if requires_semicolon(body) {
                    code.push(';');
                }
                code
            }
            Stmt::Empty => String::new(),
            Stmt::Debugger => "debugger".into(),
        };
        if semicolon {
            code.push(';');
        }
        code
    }

    fn var(&self, d: &VarDecl) -> String {
        let decls: Vec<String> = d
            .decls
            .iter()
            .map(|(id, init)| match init {
                Some(i) => format!("{}={}", self.expr(id), self.expr(i)),
                None => self.expr(id),
            })
            .collect();
        format!("{} {}", d.kind, decls.join(","))
    }

    fn join(&self, list: &[Expr]) -> String {
        list.iter()
            .map(|e| self.expr(e))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn func(&self, f: &Func) -> String {
        let mut code = String::new();
        if f.is_async {
            code.push_str("async ");
        }
        code.push_str("function");
        if f.generator {
            code.push('*');
        } else if f.id.is_some() {
            code.push(' ');
        }
        if let Some(id) = &f.id {
            code.push_str(id);
        }
        code.push('(');
        code.push_str(&self.join(&f.params));
        code.push(')');
        code.push_str(&self.body(&f.body));
        code
    }

    fn class(&self, c: &Class) -> String {
        let mut code = "class".to_owned();
        if let Some(id) = &c.id {
            code.push(' ');
            code.push_str(id);
        }
        if let Some(s) = &c.superclass {
            code.push_str(" extends ");
            code.push_str(&self.expr(s));
        }
        code.push('{');
        for m in &c.body {
            match m {
                ClassMember::Method {
                    key,
                    value,
                    kind,
                    is_static,
                    computed,
                } => {
                    if *is_static {
                        code.push_str("static ");
                    }
                    match kind {
                        PropKind::Get => code.push_str("get "),
                        PropKind::Set => code.push_str("set "),
                        PropKind::Init => {
                            if value.is_async {
                                code.push_str("async ");
                            }
                            if value.generator {
                                code.push('*');
                            }
                        }
                    }
                    if *computed {
                        code.push_str(&format!("[{}]", self.expr(key)));
                    } else {
                        code.push_str(&self.expr(key));
                    }
                    code.push_str(strip_before_paren(&self.func(value)));
                }
                ClassMember::Field {
                    key,
                    value,
                    is_static,
                    computed,
                } => {
                    if *is_static {
                        code.push_str("static ");
                    }
                    if *computed {
                        code.push_str(&format!("[{}]", self.expr(key)));
                    } else {
                        code.push_str(&self.expr(key));
                    }
                    if let Some(v) = value {
                        code.push('=');
                        code.push_str(&self.expr(v));
                    }
                    code.push(';');
                }
                ClassMember::StaticBlock(body) => {
                    code.push_str("static");
                    code.push_str(&self.body(body));
                }
                ClassMember::Empty => code.push(';'),
            }
        }
        code.push('}');
        code
    }

    fn template(&self, parts: &[TplPart]) -> String {
        let mut code = "`".to_owned();
        for p in parts {
            match p {
                TplPart::Str(s) => code.push_str(s),
                TplPart::Expr(e) => {
                    code.push_str("${");
                    code.push_str(&self.expr(e));
                    code.push('}');
                }
            }
        }
        code.push('`');
        code
    }

    fn prop(&self, p: &Prop) -> String {
        match p {
            Prop::Spread(e) => format!("...{}", self.expr(e)),
            Prop::Prop {
                key,
                value,
                kind,
                method,
                shorthand,
                computed,
            } => {
                let compiled_key = self.expr(key);
                let compiled_value = self.expr(value);
                if let Expr::AssignPattern(left, _) = value
                    && compiled_key == self.expr(left)
                {
                    return compiled_value;
                }
                let mut code = String::new();
                let getter_setter = *kind != PropKind::Init;
                match kind {
                    PropKind::Get => code.push_str("get "),
                    PropKind::Set => code.push_str("set "),
                    PropKind::Init => {
                        if let Expr::Function(f) = value
                            && f.generator
                        {
                            code.push('*');
                        }
                    }
                }
                if *method
                    && let Expr::Function(f) = value
                    && f.is_async
                {
                    code.push_str("async ");
                }
                if *computed {
                    code.push_str(&format!("[{compiled_key}]"));
                } else {
                    code.push_str(&compiled_key);
                }
                if *method || getter_setter {
                    code.push_str(strip_before_paren(&compiled_value));
                } else if !matches!(key, Expr::Ident(_))
                    || !matches!(value, Expr::Ident(_))
                    || compiled_key != compiled_value
                {
                    code.push(if *shorthand { '=' } else { ':' });
                    code.push_str(&compiled_value);
                }
                code
            }
        }
    }

    fn expr(&self, e: &Expr) -> String {
        match e {
            Expr::Ident(s) | Expr::Literal(s) => s.clone(),
            Expr::Private(s) => format!("#{s}"),
            Expr::Template(parts) => self.template(parts),
            Expr::Tagged(tag, parts) => format!("{}{}", self.expr(tag), self.template(parts)),
            Expr::This => "this".into(),
            Expr::Super => "super".into(),
            Expr::Array(items) => {
                let parts: Vec<String> = items
                    .iter()
                    .map(|i| i.as_ref().map(|e| self.expr(e)).unwrap_or_default())
                    .collect();
                format!("[{}]", parts.join(","))
            }
            Expr::Object(props) => {
                let parts: Vec<String> = props.iter().map(|p| self.prop(p)).collect();
                format!("{{{}}}", parts.join(","))
            }
            Expr::Function(f) => self.func(f),
            Expr::Arrow(a) => {
                let mut code = String::new();
                if a.is_async {
                    code.push_str("async");
                }
                code.push('(');
                code.push_str(&self.join(&a.params));
                code.push_str(")=>");
                match &a.body {
                    ArrowBody::Expr(b) => code.push_str(&self.expr(b)),
                    ArrowBody::Block(b) => {
                        code.push_str(&self.body(b));
                    }
                }
                code
            }
            Expr::Class(c) => self.class(c),
            Expr::Paren(e) => format!("({})", self.expr(e)),
            Expr::Unary(op, arg) => {
                let space = if op.chars().all(|c| c.is_ascii_alphabetic()) {
                    " "
                } else {
                    ""
                };
                format!("{op}{space}{}", self.expr(arg))
            }
            Expr::Update(op, prefix, arg) => {
                if *prefix {
                    format!("{op}{}", self.expr(arg))
                } else {
                    format!("{}{op}", self.expr(arg))
                }
            }
            Expr::Binary(op, l, r) => {
                let mut code = self.expr(l);
                let right = self.expr(r);
                if op.chars().all(|c| c.is_ascii_alphabetic()) {
                    code.push(' ');
                    code.push_str(op);
                    code.push(' ');
                } else {
                    if code.chars().last().is_some_and(|c| c.to_string() == *op) {
                        code.push(' ');
                    }
                    code.push_str(op);
                    if right.chars().next().is_some_and(|c| c.to_string() == *op) {
                        code.push(' ');
                    }
                }
                code.push_str(&right);
                code
            }
            Expr::Logical(op, l, r) | Expr::Assign(op, l, r) => {
                format!("{}{op}{}", self.expr(l), self.expr(r))
            }
            Expr::AssignPattern(l, r) => format!("{}={}", self.expr(l), self.expr(r)),
            Expr::Cond(t, c, a) => {
                format!("{}?{}:{}", self.expr(t), self.expr(c), self.expr(a))
            }
            Expr::Call(callee, args, optional) => format!(
                "{}{}({})",
                self.expr(callee),
                if *optional { "?." } else { "" },
                self.join(args)
            ),
            Expr::New(callee, args) => format!("new {}({})", self.expr(callee), self.join(args)),
            Expr::Member(obj, prop, computed, optional) => {
                let property = self.expr(prop);
                let object = self.expr(obj);
                let is_name = matches!(**prop, Expr::Ident(_) | Expr::Private(_));
                if *computed || !is_name {
                    format!("{object}{}[{property}]", if *optional { "?." } else { "" })
                } else {
                    format!("{object}{}{property}", if *optional { "?." } else { "." })
                }
            }
            Expr::Seq(list) => self.join(list),
            Expr::Spread(e) => format!("...{}", self.expr(e)),
            Expr::Yield(arg, delegate) => {
                let mut code = "yield".to_owned();
                if *delegate {
                    code.push_str(" *");
                }
                if let Some(a) = arg {
                    code.push(' ');
                    code.push_str(&self.expr(a));
                }
                code
            }
            Expr::Await(e) => format!("await {}", self.expr(e)),
            Expr::Meta(m, p) => format!("{m}.{p}"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::minify;

    // Found by the `js_minify` fuzz target: each `(`
    // first tried an arrow function and then re-parsed its content, so 18
    // levels of `([` took 7 s and 40 levels would take days.
    #[test]
    fn nested_parentheses_parse_in_linear_time() {
        let start = std::time::Instant::now();
        for (open, close) in [("([", "])"), ("({a:", "})"), ("(", ")"), ("((a)=>", ")")] {
            let src = format!("x={}1{};", open.repeat(60), close.repeat(60));
            let out = minify(&src).unwrap();
            assert_eq!(minify(&out).unwrap(), out);
        }
        assert_eq!(
            minify("x=([a])=>a;y=([a]);").unwrap(),
            "x=([a])=>a;y=([a]);"
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn compact_like_peast() {
        let src = "/**\n * x\n */\n(function () {\n  // c\n  const s = document.querySelector(\n    'a',\n  );\n  window.x = {};\n  if (s !== null) {\n    window.x = JSON.parse(s.textContent);\n  }\n})();\n";
        assert_eq!(
            minify(src).unwrap(),
            "(function(){const s=document.querySelector('a');window.x={};if(s!==null)window.x=JSON.parse(s.textContent);})();"
        );
    }

    #[test]
    fn objects_arrows_and_loops() {
        let src = "const o = { a: a, b, c() { return 1 }, get d() { return 2 } };\nfor (let i = 0; i < 2; i++) { x(i); y(); }\nif (a) { b(); } else if (c) { d(); }\nconst f = x => x + +y;\nlet t = `a${b}c`;\n";
        assert_eq!(
            minify(src).unwrap(),
            "const o={a,b,c(){return 1;},get d(){return 2;}};for(let i=0;i<2;i++){x(i);y();}if(a)b();else{if(c)d();}const f=(x)=>x+ +y;let t=`a${b}c`;"
        );
    }
}
