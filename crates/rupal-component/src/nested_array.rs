//! Port of `Drupal\Component\Utility\NestedArray` on PHP arrays
//! ([`rupal_php_compat::Value`] / [`PhpArray`]).
//!
//! PHP passes the root array by reference; Rupal takes `&Value` /
//! `&mut Value` (normally [`Value::Array`]). Parent keys follow PHP key
//! rules: the string `"1"` is the integer key `1` ([`ArrayKey::php`]).

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// PHP array key normalization for a parent key.
fn norm(key: &ArrayKey) -> ArrayKey {
    match key {
        ArrayKey::Str(s) => ArrayKey::php(s),
        ArrayKey::Int(i) => ArrayKey::Int(*i),
    }
}

/// `NestedArray::getValue()`: the value at `parents`, or `None` if a key does
/// not exist (PHP returns `NULL` and sets `$key_exists` to false).
pub fn get_value<'a>(array: &'a Value, parents: &[ArrayKey]) -> Option<&'a Value> {
    let mut cur = array;
    for parent in parents {
        match cur {
            Value::Array(a) => cur = a.get(norm(parent))?,
            _ => return None,
        }
    }
    Some(cur)
}

/// [`get_value`], mutable (PHP returns a reference).
pub fn get_value_mut<'a>(array: &'a mut Value, parents: &[ArrayKey]) -> Option<&'a mut Value> {
    let mut cur = array;
    for parent in parents {
        match cur {
            Value::Array(a) => cur = a.get_mut(norm(parent))?,
            _ => return None,
        }
    }
    Some(cur)
}

/// `NestedArray::keyExists()`.
pub fn key_exists(array: &Value, parents: &[ArrayKey]) -> bool {
    get_value(array, parents).is_some()
}

/// The error of [`set_value`] without `force` (PHP `\LogicException`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonArrayParent {
    /// The key that could not be created.
    pub key: ArrayKey,
}

impl std::fmt::Display for NonArrayParent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let key = String::from_utf8_lossy(&self.key.to_php_string()).into_owned();
        write!(f, "Cannot create key \"{key}\" on non-array value.")
    }
}

impl std::error::Error for NonArrayParent {}

/// `NestedArray::setValue()`: sets the value at `parents`, creating arrays on
/// the way (and over `NULL`). A non-array value on the way is an error, or is
/// replaced by an array when `force` is true.
pub fn set_value(
    array: &mut Value,
    parents: &[ArrayKey],
    value: Value,
    force: bool,
) -> Result<(), NonArrayParent> {
    // Check first: PHP throws before it changes anything (it creates keys
    // only below the first missing key, where every value is NULL).
    if !force {
        let mut cur = &*array;
        for parent in parents {
            match cur {
                Value::Array(a) => match a.get(norm(parent)) {
                    Some(v) => cur = v,
                    None => break,
                },
                Value::Null => break,
                _ => return Err(NonArrayParent { key: norm(parent) }),
            }
        }
    }
    let mut cur = array;
    for parent in parents {
        if !matches!(cur, Value::Array(_)) {
            // NULL, or a non-array with `force`.
            *cur = Value::Array(PhpArray::new());
        }
        let Value::Array(a) = cur else {
            return Ok(());
        };
        let key = norm(parent);
        if !a.contains_key(key.clone()) {
            a.insert(key.clone(), Value::Null);
        }
        match a.get_mut(key) {
            Some(slot) => cur = slot,
            None => return Ok(()),
        }
    }
    *cur = value;
    Ok(())
}

/// `NestedArray::unsetValue()`: removes the value at `parents`. Returns
/// `$key_existed`.
///
/// With empty `parents`, PHP unsets the key `""` (`array_pop([])` is `NULL`,
/// and `NULL` is the key `""`).
pub fn unset_value(array: &mut Value, parents: &[ArrayKey]) -> bool {
    let (unset_key, rest) = match parents.split_last() {
        Some((last, rest)) => (norm(last), rest),
        None => (ArrayKey::str(""), parents),
    };
    match get_value_mut(array, rest) {
        Some(Value::Array(a)) => a.remove(unset_key).is_some(),
        _ => false,
    }
}

/// `NestedArray::mergeDeep(...$arrays)`: [`merge_deep_array`] without
/// keeping integer keys.
pub fn merge_deep(arrays: &[PhpArray]) -> PhpArray {
    merge_deep_array(arrays, false)
}

/// `NestedArray::mergeDeepArray()`: merges arrays recursively. String keys
/// are merged (later scalar values win); integer keys are appended
/// (renumbered) unless `preserve_integer_keys` is true.
pub fn merge_deep_array(arrays: &[PhpArray], preserve_integer_keys: bool) -> PhpArray {
    let mut result = PhpArray::new();
    for array in arrays {
        merge_into(&mut result, array, preserve_integer_keys);
    }
    result
}

fn merge_into(result: &mut PhpArray, array: &PhpArray, preserve_integer_keys: bool) {
    for (key, value) in array.iter() {
        if matches!(key, ArrayKey::Int(_)) && !preserve_integer_keys {
            // `$result[] = $value`. PHP fails silently at PHP_INT_MAX.
            result.push(value.clone());
            continue;
        }
        match (result.get_mut(key.clone()), value) {
            (Some(Value::Array(existing)), Value::Array(incoming)) => {
                // PHP merges into a new array: the integer keys of the
                // existing value are renumbered too.
                let mut merged = PhpArray::new();
                merge_into(&mut merged, existing, preserve_integer_keys);
                merge_into(&mut merged, incoming, preserve_integer_keys);
                *existing = merged;
            }
            _ => result.insert(key.clone(), value.clone()),
        }
    }
}

/// PHP truthiness (`(bool) $value`).
pub fn php_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// `NestedArray::filter()`: `array_filter()` on each level (with `callable`,
/// or PHP truthiness when `None`), keys kept.
pub fn filter(array: &PhpArray, callable: Option<&dyn Fn(&Value) -> bool>) -> PhpArray {
    let mut out = array.clone();
    out.retain(|_, v| match callable {
        Some(f) => f(v),
        None => php_truthy(v),
    });
    for (_, v) in out.iter_mut() {
        if let Value::Array(child) = v {
            *child = filter(child, callable);
        }
    }
    out
}
