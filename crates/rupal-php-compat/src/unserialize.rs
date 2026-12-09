//! Parser for PHP `serialize()` data.

use std::collections::{BTreeSet, HashMap};

use crate::value::{ArrayKey, ClassName, PhpArray, PhpObject, Value};

/// An error while parsing PHP serialized data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UnserializeError {
    /// The input is not valid PHP serialized data.
    #[error("invalid PHP serialized data at byte {offset}: {message}")]
    Syntax {
        /// Byte offset of the error.
        offset: usize,
        /// What the parser expected.
        message: String,
    },
    /// The data contains an object of a class that is not in the allowlist.
    #[error("PHP class `{class}` is not in the allowlist (byte {offset})")]
    ClassNotAllowed {
        /// The class name.
        class: String,
        /// Byte offset of the object.
        offset: usize,
    },
    /// The data is nested deeper than the limit.
    #[error("PHP serialized data is nested deeper than {limit} levels")]
    TooDeep {
        /// The depth limit.
        limit: usize,
    },
}

/// The classes that the parser accepts. Unknown classes are an error.
///
/// PHP `unserialize()` with arbitrary classes is a known attack vector
/// (object injection). Rupal never makes PHP objects; it only reads their
/// data. The allowlist makes each accepted class an explicit decision.
#[derive(Debug, Clone, Default)]
pub struct ClassAllowlist {
    classes: BTreeSet<String>,
    any: bool,
}

impl ClassAllowlist {
    /// No classes: arrays and scalars only (the `config` table).
    pub fn none() -> Self {
        Self::default()
    }

    /// The given classes.
    pub fn new<I, S>(classes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            classes: classes.into_iter().map(Into::into).collect(),
            any: false,
        }
    }

    /// All classes. Only for diagnostics and tools that list classes; never
    /// use it for data that the application then uses.
    pub fn any_for_diagnostics() -> Self {
        Self {
            classes: BTreeSet::new(),
            any: true,
        }
    }

    /// True if the class is allowed.
    pub fn allows(&self, class: &str) -> bool {
        self.any || self.classes.contains(class)
    }
}

/// Options for [`unserialize_with`].
#[derive(Debug, Clone)]
pub struct UnserializeOptions {
    /// Allowed classes.
    pub allowlist: ClassAllowlist,
    /// Maximum nesting depth of arrays and objects.
    pub max_depth: usize,
}

impl Default for UnserializeOptions {
    fn default() -> Self {
        Self {
            allowlist: ClassAllowlist::none(),
            max_depth: 128,
        }
    }
}

/// Parses PHP serialized data with no allowed classes.
pub fn unserialize(input: &[u8]) -> Result<Value, UnserializeError> {
    unserialize_with(input, &UnserializeOptions::default())
}

/// Parses PHP serialized data with the given options. The input must hold
/// exactly one value (no trailing bytes).
pub fn unserialize_with(
    input: &[u8],
    opts: &UnserializeOptions,
) -> Result<Value, UnserializeError> {
    let mut p = Parser {
        input,
        pos: 0,
        opts,
    };
    let value = p.value(0)?;
    if p.pos != input.len() {
        return Err(p.err("trailing bytes after the value"));
    }
    Ok(value)
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
    opts: &'a UnserializeOptions,
}

impl Parser<'_> {
    fn err(&self, message: &str) -> UnserializeError {
        UnserializeError::Syntax {
            offset: self.pos,
            message: message.to_owned(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), UnserializeError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected `{}`", byte as char)))
        }
    }

    /// Reads bytes up to (not including) `end`, and consumes `end`.
    fn until(&mut self, end: u8) -> Result<&[u8], UnserializeError> {
        let rest = &self.input[self.pos..];
        let Some(len) = rest.iter().position(|b| *b == end) else {
            return Err(self.err(&format!("missing `{}`", end as char)));
        };
        let start = self.pos;
        self.pos += len + 1;
        Ok(&self.input[start..start + len])
    }

    fn int_until(&mut self, end: u8) -> Result<i64, UnserializeError> {
        let start = self.pos;
        let raw = self.until(end)?;
        parse_int(raw).ok_or(UnserializeError::Syntax {
            offset: start,
            message: "invalid integer".to_owned(),
        })
    }

    fn len_until(&mut self, end: u8) -> Result<usize, UnserializeError> {
        let start = self.pos;
        let n = self.int_until(end)?;
        usize::try_from(n).map_err(|_| UnserializeError::Syntax {
            offset: start,
            message: "negative length".to_owned(),
        })
    }

    fn take(&mut self, len: usize) -> Result<&[u8], UnserializeError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.input.len())
            .ok_or_else(|| self.err("length is past the end of the input"))?;
        let start = self.pos;
        self.pos = end;
        Ok(&self.input[start..end])
    }

    /// `<len>:"<bytes>"` then `end`.
    fn quoted(&mut self, end: u8) -> Result<Vec<u8>, UnserializeError> {
        let len = self.len_until(b':')?;
        self.expect(b'"')?;
        let bytes = self.take(len)?.to_vec();
        self.expect(b'"')?;
        self.expect(end)?;
        Ok(bytes)
    }

    fn class_name(&mut self, bytes: Vec<u8>, offset: usize) -> Result<ClassName, UnserializeError> {
        let name = String::from_utf8(bytes).map_err(|_| UnserializeError::Syntax {
            offset,
            message: "class name is not UTF-8".to_owned(),
        })?;
        if !self.opts.allowlist.allows(&name) {
            return Err(UnserializeError::ClassNotAllowed {
                class: name,
                offset,
            });
        }
        Ok(ClassName::new(name))
    }

    fn value(&mut self, depth: usize) -> Result<Value, UnserializeError> {
        let start = self.pos;
        let tag = self
            .peek()
            .ok_or_else(|| self.err("unexpected end of input"))?;
        self.pos += 1;
        if tag == b'N' {
            self.expect(b';')?;
            return Ok(Value::Null);
        }
        self.expect(b':')?;
        match tag {
            b'b' => match self.until(b';')? {
                b"0" => Ok(Value::Bool(false)),
                b"1" => Ok(Value::Bool(true)),
                _ => Err(self.err("invalid boolean")),
            },
            b'i' => Ok(Value::Int(self.int_until(b';')?)),
            b'd' => {
                let raw = self.until(b';')?;
                parse_float(raw)
                    .map(Value::Float)
                    .ok_or(UnserializeError::Syntax {
                        offset: start,
                        message: "invalid float".to_owned(),
                    })
            }
            b's' => Ok(Value::String(self.quoted(b';')?)),
            b'a' => {
                let n = self.len_until(b':')?;
                Ok(Value::Array(self.entries(n, depth, true)?))
            }
            b'O' => {
                let class = self.quoted(b':')?;
                let class = self.class_name(class, start)?;
                let n = self.len_until(b':')?;
                let props = self.entries(n, depth, false)?;
                Ok(Value::Object(PhpObject { class, props }))
            }
            b'C' => {
                let class = self.quoted(b':')?;
                let class = self.class_name(class, start)?;
                let len = self.len_until(b':')?;
                self.expect(b'{')?;
                let data = self.take(len)?.to_vec();
                self.expect(b'}')?;
                Ok(Value::Custom { class, data })
            }
            b'E' => {
                let raw = self.quoted(b';')?;
                let raw = String::from_utf8(raw).map_err(|_| self.err("enum name is not UTF-8"))?;
                let Some((class, case)) = raw.split_once(':') else {
                    return Err(self.err("enum value without `:`"));
                };
                let class = self.class_name(class.as_bytes().to_vec(), start)?;
                Ok(Value::Enum {
                    class,
                    case: case.to_owned(),
                })
            }
            b'r' | b'R' => {
                let n = self.int_until(b';')?;
                let n = u64::try_from(n).map_err(|_| self.err("negative reference"))?;
                Ok(if tag == b'r' {
                    Value::ObjectReference(n)
                } else {
                    Value::Reference(n)
                })
            }
            _ => Err(UnserializeError::Syntax {
                offset: start,
                message: format!("unknown type tag `{}`", tag as char),
            }),
        }
    }

    /// `{` then `n` key/value pairs then `}`.
    ///
    /// Like PHP (`zend_symtable_update()`), a later duplicate key replaces
    /// the value at the position of the first one, and in an array (not an
    /// object) a numeric string key (`s:1:"1";`) is the integer key `1`.
    /// Before, Rupal kept both entries and `get()` saw the first value while
    /// PHP sees the last (found while writing the `php_unserialize` fuzz
    /// target).
    fn entries(
        &mut self,
        n: usize,
        depth: usize,
        is_array: bool,
    ) -> Result<PhpArray, UnserializeError> {
        if depth >= self.opts.max_depth {
            return Err(UnserializeError::TooDeep {
                limit: self.opts.max_depth,
            });
        }
        self.expect(b'{')?;
        // Do not trust `n` for the allocation: each entry needs at least 4 bytes.
        let mut out = PhpArray::with_capacity(n.min(self.input.len() / 4));
        let mut seen: HashMap<ArrayKey, usize> = HashMap::new();
        for _ in 0..n {
            let key = match self.value(depth + 1)? {
                Value::Int(i) => ArrayKey::Int(i),
                Value::String(s) if is_array => ArrayKey::php(&s),
                Value::String(s) => ArrayKey::Str(s),
                _ => return Err(self.err("array key must be an integer or a string")),
            };
            let value = self.value(depth + 1)?;
            match seen.get(&key) {
                Some(&at) => out.set_at(at, value),
                None => {
                    seen.insert(key.clone(), out.len());
                    out.push_raw(key, value);
                }
            }
        }
        self.expect(b'}')?;
        Ok(out)
    }
}

fn parse_int(raw: &[u8]) -> Option<i64> {
    let digits = match raw.first() {
        Some(b'-' | b'+') => &raw[1..],
        _ => raw,
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(raw).ok()?.parse().ok()
}

fn parse_float(raw: &[u8]) -> Option<f64> {
    match raw {
        b"INF" => return Some(f64::INFINITY),
        b"-INF" => return Some(f64::NEG_INFINITY),
        b"NAN" => return Some(f64::NAN),
        _ => {}
    }
    if raw.is_empty()
        || !raw
            .iter()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return None;
    }
    std::str::from_utf8(raw).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unknown_class() {
        let err = unserialize(br#"O:8:"stdClass":0:{}"#).unwrap_err();
        assert!(
            matches!(err, UnserializeError::ClassNotAllowed { ref class, .. } if class == "stdClass")
        );
    }

    #[test]
    fn accepts_allowed_class() {
        let opts = UnserializeOptions {
            allowlist: ClassAllowlist::new(["stdClass"]),
            ..Default::default()
        };
        let v = unserialize_with(br#"O:8:"stdClass":1:{s:1:"a";i:1;}"#, &opts).unwrap();
        assert_eq!(v.get("a"), Some(&Value::Int(1)));
    }

    #[test]
    fn rejects_bad_input() {
        for bad in [
            &b""[..],
            b"i:;",
            b"i:1",
            b"s:5:\"abc\";",
            b"a:1:{i:0;}",
            b"a:-1:{}",
            b"b:2;",
            b"d:1x;",
            b"x:1;",
            b"i:1;i:2;",
            b"a:1:{d:1.5;i:1;}",
            b"i:99999999999999999999;",
            b"s:18446744073709551615:\"\";",
        ] {
            assert!(
                unserialize(bad).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    // PHP 8.5: `unserialize('a:3:{i:0;i:1;s:1:"x";i:5;i:0;i:2;}')` is
    // `[0 => 2, 'x' => 5]`, and `a:2:{i:1;i:1;s:1:"1";i:2;}` is `[1 => 2]`.
    #[test]
    fn duplicate_and_numeric_string_keys_like_php() {
        let v = unserialize(b"a:3:{i:0;i:1;s:1:\"x\";i:5;i:0;i:2;}").unwrap();
        let Value::Array(a) = v else { panic!("array") };
        assert_eq!(a.len(), 2);
        assert_eq!(a.get(0i64), Some(&Value::Int(2)));
        assert_eq!(
            a.iter().next().map(|(k, _)| k.clone()),
            Some(ArrayKey::Int(0))
        );
        let v = unserialize(b"a:2:{i:1;i:1;s:1:\"1\";i:2;}").unwrap();
        let Value::Array(a) = v else { panic!("array") };
        assert_eq!(a.len(), 1);
        assert_eq!(a.get(1i64), Some(&Value::Int(2)));
        // Object properties keep string names.
        let v = unserialize_with(
            b"O:8:\"stdClass\":1:{s:1:\"1\";i:2;}",
            &UnserializeOptions {
                allowlist: ClassAllowlist::new(["stdClass"]),
                max_depth: 128,
            },
        )
        .unwrap();
        let Value::Object(o) = v else {
            panic!("object")
        };
        assert_eq!(o.props.get(ArrayKey::str("1")), Some(&Value::Int(2)));
    }

    #[test]
    fn depth_limit() {
        let deep = "a:1:{i:0;".repeat(200) + "N;" + &"}".repeat(200);
        assert_eq!(
            unserialize(deep.as_bytes()),
            Err(UnserializeError::TooDeep { limit: 128 })
        );
    }
}
