//! `PoHeader::parsePluralForms()`: parses a `Plural-Forms` header and
//! evaluates the formula for 0–199, exactly as PHP does.
//!
//! PHP converts the formula to postfix with a shunting-yard parser, checks
//! the operator count, then evaluates the postfix stack once per number with
//! PHP's loose types (numeric strings, ints, floats, bools). This module
//! keeps that algorithm and those types, so malformed formulas give the same
//! result, error or (where PHP loops forever) [`PluralFormulaError::Endless`].

use std::fmt;

/// A parsed `Plural-Forms` header: what `parsePluralForms()` returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluralForms {
    /// The `nplurals=` value, as the raw string PHP returns (`"2"`).
    pub nplurals: String,
    /// The plural index of each number 0–199 whose index is not `default`,
    /// in ascending order. Empty when `nplurals` is 0.
    pub plurals: Vec<(u32, i64)>,
    /// The index of every other number.
    pub default: i64,
}

impl PluralForms {
    /// The plural index of `n`: the stored index, or `default`.
    pub fn index(&self, n: u64) -> i64 {
        u32::try_from(n)
            .ok()
            .and_then(|n| {
                self.plurals
                    .binary_search_by_key(&n, |(k, _)| *k)
                    .ok()
                    .map(|i| self.plurals[i].1)
            })
            .unwrap_or(self.default)
    }

    /// `nplurals` as an integer, as PHP's `(int)` cast reads it.
    pub fn nplurals_int(&self) -> i64 {
        string_to_int(self.nplurals.as_bytes())
    }
}

/// Why a plural formula cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralFormulaError {
    /// PHP throws `\Exception('The plural formula could not be parsed.')`.
    Unparsable,
    /// PHP throws `DivisionByZeroError` (`/ 0` or `% 0` for some n).
    DivisionByZero,
    /// PHP throws `TypeError` (arithmetic on an operator string).
    Type,
    /// PHP's `evaluatePlural()` never ends for this formula.
    Endless,
}

impl fmt::Display for PluralFormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unparsable => "The plural formula could not be parsed.",
            Self::DivisionByZero => "Division by zero in the plural formula.",
            Self::Type => "Unsupported operand types in the plural formula.",
            Self::Endless => "The plural formula could not be evaluated.",
        })
    }
}

impl std::error::Error for PluralFormulaError {}

/// `PoHeader::parsePluralForms($plural_forms)`.
///
/// `Ok(None)` is PHP's `FALSE` (no `nplurals=...;` or `plural=...;`).
pub fn parse_plural_forms(plural_forms: &str) -> Result<Option<PluralForms>, PluralFormulaError> {
    let s: Vec<u8> = plural_forms
        .bytes()
        .filter(|b| *b != b' ' && *b != b'\t')
        .collect();
    let Some(nplurals) = between(&s, b"nplurals=") else {
        return Ok(None);
    };
    let Some(plural) = between(&s, b"plural=") else {
        return Ok(None);
    };
    let nplurals = String::from_utf8_lossy(nplurals).into_owned();
    if is_zero(nplurals.as_bytes()) {
        return Ok(Some(PluralForms {
            nplurals,
            plurals: Vec::new(),
            default: 0,
        }));
    }
    let stack = parse_arithmetic(plural).ok_or(PluralFormulaError::Unparsable)?;
    let mut values = Vec::with_capacity(200);
    for n in 0..=199 {
        values.push(evaluate(&stack, n)?);
    }
    let default = values[199];
    let plurals = (0u32..)
        .zip(values)
        .filter(|(_, v)| *v != default)
        .collect();
    Ok(Some(PluralForms {
        nplurals,
        plurals,
        default,
    }))
}

/// `strstr($s, $tag)` then the text between the tag and the first `;`
/// (PHP: `strpos($x, ';')` must be truthy, i.e. not at position 0).
fn between<'a>(s: &'a [u8], tag: &[u8]) -> Option<&'a [u8]> {
    let start = s.windows(tag.len()).position(|w| w == tag)?;
    let rest = &s[start..];
    let semi = rest.iter().position(|b| *b == b';').filter(|p| *p > 0)?;
    Some(rest.get(tag.len()..semi).unwrap_or_default())
}

/// `$nplurals == 0` for a string (PHP 8: numeric strings compare as numbers).
fn is_zero(s: &[u8]) -> bool {
    numeric(s).is_some_and(|n| n.as_f64() == 0.0)
}

const OPERATORS: [(&str, i32); 17] = [
    ("(", -1),
    (")", -1),
    ("?", 1),
    (":", 1),
    ("||", 3),
    ("&&", 4),
    ("==", 5),
    ("!=", 5),
    ("<", 6),
    (">", 6),
    ("<=", 6),
    (">=", 6),
    ("+", 7),
    ("-", 7),
    ("*", 8),
    ("/", 8),
    ("%", 8),
];

fn precedence(token: &[u8]) -> Option<i32> {
    OPERATORS
        .iter()
        .find(|(op, _)| op.as_bytes() == token)
        .map(|(_, p)| *p)
}

fn right_assoc(token: &[u8]) -> bool {
    token == b"?" || token == b":"
}

/// An element of the postfix stack.
#[derive(Debug, Clone)]
enum Elem {
    Int(i64),
    Float(f64),
    Bool(bool),
    /// A token: digits, an operator, `(` or the variable `$n`.
    Str(Vec<u8>),
}

/// `tokenizeFormula()`.
fn tokenize(formula: &[u8]) -> Vec<Vec<u8>> {
    let f: Vec<u8> = formula.iter().copied().filter(|b| *b != b' ').collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < f.len() {
        let c = f[i];
        if c.is_ascii_digit() {
            let len = f[i..].iter().take_while(|b| b.is_ascii_digit()).count();
            tokens.push(f[i..i + len].to_vec());
            i += len;
            continue;
        }
        let next = f.get(i + 1).copied();
        match c {
            b'=' | b'<' | b'>' | b'!' if next == Some(b'=') => {
                tokens.push(vec![c, b'=']);
                i += 1;
            }
            b'&' if next == Some(b'&') => {
                tokens.push(b"&&".to_vec());
                i += 1;
            }
            b'|' if next == Some(b'|') => {
                tokens.push(b"||".to_vec());
                i += 1;
            }
            _ => tokens.push(vec![c]),
        }
        i += 1;
    }
    tokens
}

/// `parseArithmetic()`: the postfix stack, or `None` (PHP `FALSE`).
fn parse_arithmetic(formula: &[u8]) -> Option<Vec<Elem>> {
    let mut operators: Vec<Vec<u8>> = Vec::new();
    let mut elements: Vec<Vec<u8>> = Vec::new();
    for token in tokenize(formula) {
        if token.iter().all(u8::is_ascii_digit) && !token.is_empty() {
            elements.push(token);
        } else if token == b"n" {
            elements.push(b"$n".to_vec());
        } else if token == b"(" {
            operators.push(token);
        } else if token == b")" {
            while let Some(top) = operators.pop() {
                if top == b"(" {
                    break;
                }
                elements.push(top);
            }
        } else {
            let p = precedence(&token)?;
            let mut top = operators.pop();
            while let Some(t) = &top {
                let tp = precedence(t).unwrap_or(0);
                let both_right = tp == p && right_assoc(t) && right_assoc(&token);
                if tp >= p && !both_right {
                    elements.push(t.clone());
                    top = operators.pop();
                } else {
                    break;
                }
            }
            if let Some(t) = top {
                operators.push(t);
            }
            operators.push(token);
        }
    }
    while let Some(top) = operators.pop() {
        elements.push(top);
    }

    // Validate: reduce the first operator at index >= 2 with its two
    // predecessors until nothing changes; one element must be left. Only
    // whether an element is an operator matters (`(` counts as one).
    let mut ops: Vec<bool> = elements.iter().map(|e| precedence(e).is_some()).collect();
    while let Some(i) = (2..ops.len()).find(|&i| ops[i]) {
        ops.splice(i - 2..=i, [false]);
    }
    (ops.len() == 1).then(|| elements.into_iter().map(Elem::Str).collect())
}

/// `evaluatePlural()`.
fn evaluate(stack: &[Elem], n: i64) -> Result<i64, PluralFormulaError> {
    let count = stack.len();
    let mut stack: Vec<Elem> = stack
        .iter()
        .map(|e| match e {
            Elem::Str(s) if s == b"$n" => Elem::Int(n),
            other => other.clone(),
        })
        .collect();
    while stack.len() > 1 {
        let mut done = false;
        for i in 2..count {
            let Some(Elem::Str(op)) = stack.get(i) else {
                continue;
            };
            if numeric(op).is_some() {
                continue;
            }
            let op = op.clone();
            let a = || stack[i - 2].clone();
            let b = || stack[i - 1].clone();
            let (f, delta, length) = match op.as_slice() {
                b"==" => (Elem::Bool(compare(&a(), &b()) == Some(0)), 2, 3),
                b"!=" => (Elem::Bool(compare(&a(), &b()) != Some(0)), 2, 3),
                b"<=" => (
                    Elem::Bool(compare(&a(), &b()).is_some_and(|c| c <= 0)),
                    2,
                    3,
                ),
                b">=" => (
                    Elem::Bool(compare(&b(), &a()).is_some_and(|c| c <= 0)),
                    2,
                    3,
                ),
                b"<" => (Elem::Bool(compare(&a(), &b()).is_some_and(|c| c < 0)), 2, 3),
                b">" => (Elem::Bool(compare(&b(), &a()).is_some_and(|c| c < 0)), 2, 3),
                b"+" | b"-" | b"*" | b"/" => (arithmetic(op[0], &a(), &b())?, 2, 3),
                b"%" => (modulo(&a(), &b())?, 2, 3),
                b"&&" => (Elem::Bool(truthy(&a()) && truthy(&b())), 2, 3),
                b"||" => (Elem::Bool(truthy(&a()) || truthy(&b())), 2, 3),
                b":" => {
                    // `$element_stack[$i - 3]` is undefined (NULL) for i = 2.
                    let cond = i.checked_sub(3).is_some_and(|j| truthy(&stack[j]));
                    (if cond { a() } else { b() }, 3, 5)
                }
                _ => continue,
            };
            // array_splice($stack, $i - $delta, $length, $f); a negative
            // offset counts from the end.
            let len = stack.len();
            let start = match i.checked_sub(delta) {
                Some(s) => s,
                None => len.saturating_sub(delta - i),
            };
            let end = (start + length).min(len);
            stack.splice(start..end, [f]);
            done = true;
            break;
        }
        if !done {
            return Err(PluralFormulaError::Endless);
        }
    }
    if count == 0 {
        return Err(PluralFormulaError::Unparsable);
    }
    Ok(stack.first().map_or(0, to_int))
}

/// A PHP number.
#[derive(Debug, Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    fn as_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }
}

/// A PHP 8 numeric string as a number (whitespace, sign, digits, fraction,
/// exponent); integers that do not fit in i64 become floats.
fn numeric(s: &[u8]) -> Option<Num> {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let start = s.iter().take_while(|b| ws(b)).count();
    let end = s.len() - s.iter().rev().take_while(|b| ws(b)).count();
    let t = std::str::from_utf8(s.get(start..end.max(start))?).ok()?;
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let mantissa_end = body.find(['e', 'E']).unwrap_or(body.len());
    let (mantissa, exponent) = body.split_at(mantissa_end);
    let mut parts = mantissa.splitn(2, '.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    let digits_ok = int_part.bytes().all(|b| b.is_ascii_digit())
        && frac_part.is_none_or(|f| f.bytes().all(|b| b.is_ascii_digit()))
        && !(int_part.is_empty() && frac_part.is_none_or(str::is_empty));
    let exp_ok = exponent.is_empty() || {
        let e = &exponent[1..];
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits_ok || !exp_ok {
        return None;
    }
    if frac_part.is_none()
        && exponent.is_empty()
        && let Ok(i) = t.parse::<i64>()
    {
        return Some(Num::Int(i));
    }
    t.parse::<f64>().ok().map(Num::Float)
}

/// The number of an arithmetic operand; `None` for a non-numeric string
/// (PHP 8 throws `TypeError`).
fn to_num(e: &Elem) -> Option<Num> {
    match e {
        Elem::Int(i) => Some(Num::Int(*i)),
        Elem::Float(f) => Some(Num::Float(*f)),
        Elem::Bool(b) => Some(Num::Int(i64::from(*b))),
        Elem::Str(s) => numeric(s),
    }
}

fn truthy(e: &Elem) -> bool {
    match e {
        Elem::Int(i) => *i != 0,
        Elem::Float(f) => *f != 0.0,
        Elem::Bool(b) => *b,
        Elem::Str(s) => !(s.is_empty() || s == b"0"),
    }
}

/// PHP float to int (`zend_dval_to_lval`): NaN and infinities are 0, out of
/// range values wrap modulo 2^64.
fn float_to_int(d: f64) -> i64 {
    if !d.is_finite() {
        return 0;
    }
    const TWO_63: f64 = 9_223_372_036_854_775_808.0;
    if (-TWO_63..TWO_63).contains(&d) {
        return d as i64;
    }
    let two_64 = TWO_63 * 2.0;
    let mut m = d % two_64;
    if m < 0.0 {
        m += two_64;
    }
    if m >= TWO_63 {
        m -= two_64;
    }
    m as i64
}

/// PHP string to int: numeric prefix; float strings saturate.
fn string_to_int(s: &[u8]) -> i64 {
    // The longest numeric prefix (PHP `strtol`-like `ZEND_STRTOL` for (int)).
    let ws = s
        .iter()
        .take_while(|b| matches!(**b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .count();
    let rest = &s[ws..];
    let mut end = 0;
    for len in (1..=rest.len()).rev() {
        if numeric(&rest[..len]).is_some() && !rest[len - 1].is_ascii_whitespace() {
            end = len;
            break;
        }
    }
    match numeric(&rest[..end]) {
        Some(Num::Int(i)) => i,
        Some(Num::Float(f)) => {
            if f.is_nan() {
                0
            } else if f >= 9_223_372_036_854_775_807.0 {
                i64::MAX
            } else if f <= -9_223_372_036_854_775_808.0 {
                i64::MIN
            } else {
                f as i64
            }
        }
        None => 0,
    }
}

/// `(int) $value`.
fn to_int(e: &Elem) -> i64 {
    match e {
        Elem::Int(i) => *i,
        Elem::Float(f) => float_to_int(*f),
        Elem::Bool(b) => i64::from(*b),
        Elem::Str(s) => string_to_int(s),
    }
}

/// The int operand of `%` (`zendi_try_get_long`).
fn to_long(e: &Elem) -> Result<i64, PluralFormulaError> {
    Ok(match e {
        Elem::Str(s) => match numeric(s) {
            None => return Err(PluralFormulaError::Type),
            Some(Num::Int(i)) => i,
            Some(Num::Float(_)) => string_to_int(s),
        },
        other => to_int(other),
    })
}

fn modulo(a: &Elem, b: &Elem) -> Result<Elem, PluralFormulaError> {
    let x = to_long(a)?;
    let y = to_long(b)?;
    if y == 0 {
        return Err(PluralFormulaError::DivisionByZero);
    }
    if y == -1 {
        return Ok(Elem::Int(0));
    }
    Ok(Elem::Int(x % y))
}

fn arithmetic(op: u8, a: &Elem, b: &Elem) -> Result<Elem, PluralFormulaError> {
    let x = to_num(a).ok_or(PluralFormulaError::Type)?;
    let y = to_num(b).ok_or(PluralFormulaError::Type)?;
    if op == b'/' && y.as_f64() == 0.0 {
        return Err(PluralFormulaError::DivisionByZero);
    }
    if let (Num::Int(i), Num::Int(j)) = (x, y) {
        let exact = match op {
            b'+' => i.checked_add(j),
            b'-' => i.checked_sub(j),
            b'*' => i.checked_mul(j),
            _ => (i.checked_rem(j) == Some(0))
                .then(|| i.checked_div(j))
                .flatten(),
        };
        if let Some(r) = exact {
            return Ok(Elem::Int(r));
        }
    }
    let (x, y) = (x.as_f64(), y.as_f64());
    Ok(Elem::Float(match op {
        b'+' => x + y,
        b'-' => x - y,
        b'*' => x * y,
        _ => x / y,
    }))
}

/// PHP 8 `zend_compare($a, $b)`: `Some(-1 | 0 | 1)`; `None` when a float
/// comparison is unordered (NaN: every relation is false, `!=` is true).
fn compare(a: &Elem, b: &Elem) -> Option<i32> {
    use std::cmp::Ordering;
    let ord = |o: Ordering| match o {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    };
    let nums = |x: Num, y: Num| match (x, y) {
        (Num::Int(i), Num::Int(j)) => Some(ord(i.cmp(&j))),
        _ => x.as_f64().partial_cmp(&y.as_f64()).map(ord),
    };
    // A number as PHP converts it to a string for a string comparison.
    let text = |n: Num| match n {
        Num::Int(i) => i.to_string().into_bytes(),
        Num::Float(f) => crate::php::float_to_string(f).into_bytes(),
    };
    match (a, b) {
        // A bool compares with the other side converted to bool.
        (Elem::Bool(x), other) => Some(ord(x.cmp(&truthy(other)))),
        (other, Elem::Bool(y)) => Some(ord(truthy(other).cmp(y))),
        (Elem::Str(x), Elem::Str(y)) => match (numeric(x), numeric(y)) {
            (Some(p), Some(q)) => nums(p, q),
            _ => Some(ord(x.cmp(y))),
        },
        // A non-numeric string compares with the number as a string.
        (Elem::Str(s), other) => {
            let n = to_num(other)?;
            match numeric(s) {
                Some(m) => nums(m, n),
                None => Some(ord(s.as_slice().cmp(&text(n)))),
            }
        }
        (other, Elem::Str(s)) => {
            let n = to_num(other)?;
            match numeric(s) {
                Some(m) => nums(n, m),
                None => Some(ord(text(n).as_slice().cmp(s))),
            }
        }
        _ => nums(to_num(a)?, to_num(b)?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english() {
        let p = parse_plural_forms("nplurals=2; plural=(n != 1);")
            .unwrap()
            .unwrap();
        assert_eq!(p.nplurals, "2");
        assert_eq!(p.plurals, vec![(1, 0)]);
        assert_eq!(p.default, 1);
        assert_eq!(p.index(1), 0);
        assert_eq!(p.index(5), 1);
    }

    #[test]
    fn float_wraps_like_php() {
        assert_eq!(float_to_int(1e20), 7_766_279_631_452_241_920);
        assert_eq!(float_to_int(-1e20), -7_766_279_631_452_241_920);
        assert_eq!(string_to_int(b"99999999999999999999"), i64::MAX);
    }
}
