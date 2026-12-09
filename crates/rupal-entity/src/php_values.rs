//! Short constructors for PHP values in definitions (settings, defaults,
//! constraint options).

use rupal_php_compat::{PhpArray, Value};

/// A string value.
#[must_use]
pub fn s(text: &str) -> Value {
    Value::str(text)
}

/// An integer value.
#[must_use]
pub fn i(n: i64) -> Value {
    Value::Int(n)
}

/// A boolean value.
#[must_use]
pub fn b(v: bool) -> Value {
    Value::Bool(v)
}

/// An empty array.
#[must_use]
pub fn empty() -> Value {
    Value::Array(PhpArray::new())
}

/// An array with string keys, in order.
#[must_use]
pub fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// [`arr`] as a value.
#[must_use]
pub fn map(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

/// A list value.
#[must_use]
pub fn list(items: &[Value]) -> Value {
    let mut a = PhpArray::new();
    for v in items {
        a.push(v.clone());
    }
    Value::Array(a)
}
