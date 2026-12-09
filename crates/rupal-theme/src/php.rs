//! The PHP array functions that the registry build uses, on [`PhpArray`].

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `isset($a[$key])`.
pub(crate) fn isset(a: &PhpArray, key: &str) -> bool {
    a.get(key).is_some_and(|v| !matches!(v, Value::Null))
}

/// `empty($v)`.
pub(crate) fn empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) | Some(Value::Int(0)) => true,
        Some(Value::Float(f)) => *f == 0.0,
        Some(Value::String(s)) => s.is_empty() || s == b"0",
        Some(Value::Array(a)) => a.is_empty(),
        _ => false,
    }
}

/// `$a[$key]` as an array.
pub(crate) fn arr<'a>(a: &'a PhpArray, key: &str) -> Option<&'a PhpArray> {
    match a.get(key) {
        Some(Value::Array(x)) => Some(x),
        _ => None,
    }
}

/// `$a[$key]` as a mutable array; makes it an array when it is missing.
pub(crate) fn arr_mut<'a>(a: &'a mut PhpArray, key: &str) -> &'a mut PhpArray {
    let slot = a.entry(key);
    if !matches!(slot, Value::Array(_)) {
        *slot = Value::Array(PhpArray::new());
    }
    match slot {
        Value::Array(x) => x,
        _ => unreachable!("set to an array above"),
    }
}

/// `$a[$key]` as a string.
pub(crate) fn string(a: &PhpArray, key: &str) -> Option<String> {
    match a.get(key) {
        Some(Value::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
        _ => None,
    }
}

/// The string values of an array, in order.
pub(crate) fn strings(a: &PhpArray) -> Vec<String> {
    a.iter()
        .filter_map(|(_, v)| match v {
            Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
            _ => None,
        })
        .collect()
}

/// `array_merge(...$arrays)`: integer keys renumbered, string keys replaced.
pub(crate) fn array_merge(arrays: &[&PhpArray]) -> PhpArray {
    let mut out = PhpArray::new();
    for a in arrays {
        for (k, v) in a.iter() {
            match k {
                ArrayKey::Int(_) => {
                    out.push(v.clone());
                }
                ArrayKey::Str(_) => out.insert(k.clone(), v.clone()),
            }
        }
    }
    out
}

/// `$a + $b`.
pub(crate) fn union(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = a.clone();
    for (k, v) in b.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `(string) $v` for the scalar values of the registry.
pub(crate) fn to_string(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Bool(true) => "1".to_owned(),
        Value::Float(f) => f.to_string(),
        _ => String::new(),
    }
}

/// `array_unique($a)` (string comparison, the first key wins).
pub(crate) fn array_unique(a: &PhpArray) -> PhpArray {
    let mut seen: Vec<String> = Vec::new();
    let mut out = PhpArray::new();
    for (k, v) in a.iter() {
        let s = to_string(v);
        if !seen.contains(&s) {
            seen.push(s);
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `array_diff($a, $b)`: the values of `$a` not in `$b`, keys kept.
pub(crate) fn array_diff(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let other: Vec<String> = b.iter().map(|(_, v)| to_string(v)).collect();
    let mut out = PhpArray::new();
    for (k, v) in a.iter() {
        if !other.contains(&to_string(v)) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `in_array($needle, $a)` (loose comparison of strings).
pub(crate) fn in_array(needle: &str, a: &PhpArray) -> bool {
    a.iter().any(|(_, v)| to_string(v) == needle)
}

/// `strtr($s, $from, $to)` for one character.
pub(crate) fn strtr(s: &str, from: char, to: char) -> String {
    s.chars().map(|c| if c == from { to } else { c }).collect()
}
