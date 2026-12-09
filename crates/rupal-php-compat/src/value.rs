//! The value model for PHP `serialize()` data.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

/// The name of a PHP class, for example `Drupal\Core\Field\BaseFieldDefinition`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClassName(String);

impl ClassName {
    /// Makes a class name. PHP class names are ASCII identifiers with `\` separators.
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// The class name as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ClassName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A key of a PHP array: an integer or a byte string.
///
/// PHP converts canonical numeric string keys (`"8"`) to integers when it builds
/// an array, so `serialize()` writes them as `i:8`. The parser keeps the key
/// type of the input, so that a round trip is byte-exact.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArrayKey {
    /// `i:<n>;`
    Int(i64),
    /// `s:<len>:"<bytes>";`
    Str(Vec<u8>),
}

impl ArrayKey {
    /// Makes a string key.
    pub fn str(s: &str) -> Self {
        Self::Str(s.as_bytes().to_vec())
    }

    /// The key that PHP uses for the string `s` in `$a[$s]`: a canonical
    /// decimal integer string (`"8"`, `"-3"`, not `"08"`, `"-0"`, `"1.0"` or
    /// out of `i64` range) becomes [`ArrayKey::Int`] (`ZEND_HANDLE_NUMERIC_STR`).
    pub fn php(s: &[u8]) -> Self {
        match php_int(s) {
            Some(i) => Self::Int(i),
            None => Self::Str(s.to_vec()),
        }
    }

    /// The key as PHP converts it to a string (`(string) $key`).
    pub fn to_php_string(&self) -> Vec<u8> {
        match self {
            Self::Int(i) => i.to_string().into_bytes(),
            Self::Str(s) => s.clone(),
        }
    }
}

/// The integer of a canonical decimal string key (`ZEND_HANDLE_NUMERIC_STR`).
fn php_int(s: &[u8]) -> Option<i64> {
    let digits = s.strip_prefix(b"-").unwrap_or(s);
    let canonical = match digits {
        [] => false,
        [b'0'] => s.len() == 1,
        [first, rest @ ..] => (b'1'..=b'9').contains(first) && rest.iter().all(u8::is_ascii_digit),
    };
    if !canonical {
        return None;
    }
    std::str::from_utf8(s).ok()?.parse::<i64>().ok()
}

/// A borrowed array key: what a lookup compares, without the allocation of
/// an [`ArrayKey::Str`] (`$a['#markup']` is the most frequent lookup of a
/// render).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRef<'a> {
    /// An integer key.
    Int(i64),
    /// A string key.
    Str(&'a [u8]),
}

impl KeyRef<'_> {
    /// Whether `key` is this key.
    pub fn matches(self, key: &ArrayKey) -> bool {
        match (self, key) {
            (Self::Int(a), ArrayKey::Int(b)) => a == *b,
            (Self::Str(a), ArrayKey::Str(b)) => a == b.as_slice(),
            _ => false,
        }
    }
}

/// A key to look up: `&str` (PHP's rule for numeric strings, as
/// `ArrayKey::from`), `i64`, an [`ArrayKey`] or a reference to one.
pub trait AsArrayKey {
    /// The key, borrowed.
    fn key_ref(&self) -> KeyRef<'_>;
}

impl AsArrayKey for &str {
    fn key_ref(&self) -> KeyRef<'_> {
        let bytes = self.as_bytes();
        match php_int(bytes) {
            Some(i) => KeyRef::Int(i),
            None => KeyRef::Str(bytes),
        }
    }
}

impl AsArrayKey for i64 {
    fn key_ref(&self) -> KeyRef<'_> {
        KeyRef::Int(*self)
    }
}

impl AsArrayKey for ArrayKey {
    fn key_ref(&self) -> KeyRef<'_> {
        match self {
            Self::Int(i) => KeyRef::Int(*i),
            Self::Str(s) => KeyRef::Str(s),
        }
    }
}

impl AsArrayKey for &ArrayKey {
    fn key_ref(&self) -> KeyRef<'_> {
        (*self).key_ref()
    }
}

/// `$a["1"]` is `$a[1]` in PHP: a canonical decimal string becomes an
/// integer key ([`ArrayKey::php`]). [`ArrayKey::str`] keeps the string (the
/// unserialize parser and tests of key types). Before, `insert("1", ..)`
/// made a string key that no PHP-style lookup found: a table whose `#rows`
/// were keyed by ID strings printed empty rows in a Rupal theme.
impl From<&str> for ArrayKey {
    fn from(s: &str) -> Self {
        Self::php(s.as_bytes())
    }
}

impl From<i64> for ArrayKey {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}

/// An ordered PHP array (hash map with insertion order).
///
/// Like a PHP array, a clone shares the entries until one side changes
/// (copy-on-write): `clone()` is O(1), and the first change of a shared
/// array copies its own level only (the nested arrays stay shared). Render
/// arrays are copied at every theme call, template variable and printed
/// array; deep copies made one node form page allocate 4 GB and keep a
/// 500 MB peak.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PhpArray {
    entries: Arc<Vec<(ArrayKey, Value)>>,
}

impl PhpArray {
    /// Makes an empty array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes an array with capacity for `n` entries.
    pub fn with_capacity(n: usize) -> Self {
        Self {
            entries: Arc::new(Vec::with_capacity(n)),
        }
    }

    /// The entries for a change: copies them first if another array
    /// shares them (PHP's array separation).
    fn entries_mut(&mut self) -> &mut Vec<(ArrayKey, Value)> {
        Arc::make_mut(&mut self.entries)
    }

    /// True if both arrays share the same entries (a clone that neither side
    /// changed). For tests of the copy-on-write behavior.
    pub fn shares_entries_with(&self, other: &PhpArray) -> bool {
        Arc::ptr_eq(&self.entries, &other.entries)
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True if the array has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn position(&self, key: KeyRef<'_>) -> Option<usize> {
        self.entries.iter().position(|(k, _)| key.matches(k))
    }

    /// Sets `key` to `value`. Keeps the position of an existing key (PHP behavior).
    pub fn insert(&mut self, key: impl Into<ArrayKey>, value: Value) {
        let key = key.into();
        match self.position(key.key_ref()) {
            Some(pos) => self.entries_mut()[pos].1 = value,
            None => self.entries_mut().push((key, value)),
        }
    }

    /// Replaces the value of the entry at `index` (parser fast path).
    pub(crate) fn set_at(&mut self, index: usize, value: Value) {
        if let Some(slot) = self.entries_mut().get_mut(index) {
            slot.1 = value;
        }
    }

    /// Appends an entry without a duplicate check (parser fast path).
    pub(crate) fn push_raw(&mut self, key: ArrayKey, value: Value) {
        self.entries_mut().push((key, value));
    }

    /// The value for `key`.
    pub fn get(&self, key: impl AsArrayKey) -> Option<&Value> {
        let key = key.key_ref();
        self.entries
            .iter()
            .find(|(k, _)| key.matches(k))
            .map(|(_, v)| v)
    }

    /// The value for `key`, mutable.
    pub fn get_mut(&mut self, key: impl AsArrayKey) -> Option<&mut Value> {
        let pos = self.position(key.key_ref())?;
        Some(&mut self.entries_mut()[pos].1)
    }

    /// The mutable value for `key`. Inserts `Value::Null` first if the key is missing.
    pub fn entry(&mut self, key: impl Into<ArrayKey>) -> &mut Value {
        let key = key.into();
        let pos = match self.position(key.key_ref()) {
            Some(pos) => pos,
            None => {
                let entries = self.entries_mut();
                entries.push((key, Value::Null));
                entries.len() - 1
            }
        };
        &mut self.entries_mut()[pos].1
    }

    /// The entries in order.
    pub fn iter(&self) -> impl Iterator<Item = &(ArrayKey, Value)> {
        self.entries.iter()
    }

    /// True if the array has `key` (PHP `array_key_exists()`).
    pub fn contains_key(&self, key: impl AsArrayKey) -> bool {
        let key = key.key_ref();
        self.entries.iter().any(|(k, _)| key.matches(k))
    }

    /// Removes `key` and returns its value (PHP `unset($a[$key])`).
    pub fn remove(&mut self, key: impl AsArrayKey) -> Option<Value> {
        let pos = self.position(key.key_ref())?;
        Some(self.entries_mut().remove(pos).1)
    }

    /// The key that PHP `$a[] = ...` uses: the largest integer key plus one, or 0.
    ///
    /// PHP keeps a high-water mark (`nNextFreeElement`) that `unset()` does not
    /// lower. This array does not track removed keys, so after [`Self::remove`]
    /// of the largest integer key the result can be lower than in PHP.
    /// `None` if the largest key is `i64::MAX` (PHP refuses the append).
    pub fn next_index(&self) -> Option<i64> {
        let max = self
            .entries
            .iter()
            .filter_map(|(k, _)| match k {
                ArrayKey::Int(i) => Some(*i),
                ArrayKey::Str(_) => None,
            })
            .max();
        match max {
            None => Some(0),
            Some(i) => i.checked_add(1),
        }
    }

    /// PHP `$a[] = $value`. Returns false if PHP would refuse the append.
    pub fn push(&mut self, value: Value) -> bool {
        match self.next_index() {
            Some(i) => {
                self.entries_mut().push((ArrayKey::Int(i), value));
                true
            }
            None => false,
        }
    }

    /// The entries in order, mutable values.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&ArrayKey, &mut Value)> {
        self.entries_mut().iter_mut().map(|(k, v)| (&*k, v))
    }

    /// Keeps only the entries for which `f` returns true (order is kept).
    pub fn retain(&mut self, mut f: impl FnMut(&ArrayKey, &Value) -> bool) {
        match Arc::get_mut(&mut self.entries) {
            Some(entries) => entries.retain(|(k, v)| f(k, v)),
            None => {
                let kept: Vec<_> = self
                    .entries
                    .iter()
                    .filter(|(k, v)| f(k, v))
                    .cloned()
                    .collect();
                if kept.len() != self.entries.len() {
                    self.entries = Arc::new(kept);
                }
            }
        }
    }
}

impl IntoIterator for PhpArray {
    type Item = (ArrayKey, Value);
    type IntoIter = std::vec::IntoIter<(ArrayKey, Value)>;

    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.entries).into_iter()
    }
}

impl FromIterator<(ArrayKey, Value)> for PhpArray {
    /// Builds an array; a repeated key overwrites in place (PHP behavior).
    fn from_iter<I: IntoIterator<Item = (ArrayKey, Value)>>(iter: I) -> Self {
        let mut a = PhpArray::new();
        for (k, v) in iter {
            a.insert(k, v);
        }
        a
    }
}

impl ArrayKey {
    /// The key that PHP uses for a key written in source code: a canonical
    /// decimal integer string ("8", "-3") becomes an int key. Other strings stay strings.
    pub fn from_php_source(s: &str) -> Self {
        Self::php(s.as_bytes())
    }
}

/// A PHP object: `O:<len>:"<class>":<n>:{<props>}`.
///
/// Property keys keep the PHP mangling: `"\0*\0name"` for protected and
/// `"\0Class\0name"` for private properties. Classes with `__serialize()` can
/// write integer keys, so keys are [`ArrayKey`].
#[derive(Debug, Clone, PartialEq)]
pub struct PhpObject {
    /// The class of the object.
    pub class: ClassName,
    /// The properties in order.
    pub props: PhpArray,
}

impl PhpObject {
    /// The value of a property, without visibility mangling (public, protected or private).
    pub fn prop(&self, name: &str) -> Option<&Value> {
        let name = name.as_bytes();
        self.props
            .iter()
            .find(|(k, _)| match k {
                ArrayKey::Str(k) => unmangle(k) == name,
                ArrayKey::Int(_) => false,
            })
            .map(|(_, v)| v)
    }
}

/// Removes the PHP visibility prefix from a property name.
fn unmangle(key: &[u8]) -> &[u8] {
    if key.first() == Some(&0)
        && let Some(pos) = key[1..].iter().position(|b| *b == 0)
    {
        return &key[pos + 2..];
    }
    key
}

/// A PHP value as `serialize()` writes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `N;`
    Null,
    /// `b:0;` or `b:1;`
    Bool(bool),
    /// `i:<n>;`
    Int(i64),
    /// `d:<float>;` (see [`crate::format_php_float`]).
    Float(f64),
    /// `s:<len>:"<bytes>";` PHP strings are bytes, not UTF-8.
    String(Vec<u8>),
    /// `a:<n>:{...}`
    Array(PhpArray),
    /// `O:...` An object of an allowed class.
    Object(PhpObject),
    /// `C:<len>:"<class>":<len>:{<data>}` An object with the `Serializable` interface.
    Custom {
        /// The class of the object.
        class: ClassName,
        /// The opaque bytes that the class wrote.
        data: Vec<u8>,
    },
    /// `E:<len>:"<class>:<case>";` A PHP enum case.
    Enum {
        /// The enum class.
        class: ClassName,
        /// The case name.
        case: String,
    },
    /// `R:<n>;` A PHP reference to the value with slot number `n` (1-based).
    Reference(u64),
    /// `r:<n>;` The same object as the value with slot number `n` (1-based).
    ObjectReference(u64),
}

impl Value {
    /// Makes a string value from UTF-8 text.
    pub fn str(s: &str) -> Self {
        Self::String(s.as_bytes().to_vec())
    }

    /// The string value as UTF-8, if this is a valid UTF-8 string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }

    /// The array, if this is an array.
    pub fn as_array(&self) -> Option<&PhpArray> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The integer, if this is an integer.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// Looks up `key` in an array or an object (unmangled property name).
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Array(a) => a.get(key),
            Self::Object(o) => o.prop(key),
            _ => None,
        }
    }

    /// All class names in this value (objects, custom objects and enums).
    pub fn classes(&self) -> BTreeSet<ClassName> {
        let mut out = BTreeSet::new();
        self.collect_classes(&mut out);
        out
    }

    fn collect_classes(&self, out: &mut BTreeSet<ClassName>) {
        match self {
            Self::Array(a) => a.iter().for_each(|(_, v)| v.collect_classes(out)),
            Self::Object(o) => {
                out.insert(o.class.clone());
                o.props.iter().for_each(|(_, v)| v.collect_classes(out));
            }
            Self::Custom { class, .. } | Self::Enum { class, .. } => {
                out.insert(class.clone());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested() -> PhpArray {
        let mut inner = PhpArray::new();
        inner.insert("#markup", Value::str("x"));
        let mut a = PhpArray::new();
        a.insert("child", Value::Array(inner));
        a.insert("#weight", Value::Int(1));
        a
    }

    fn child(a: &PhpArray) -> &PhpArray {
        match a.get("child") {
            Some(Value::Array(c)) => c,
            other => panic!("no child array: {other:?}"),
        }
    }

    #[test]
    fn numeric_string_keys_are_integer_keys() {
        // PHP: `$a["1"] = 'x'` sets `$a[1]`; `"01"`, `"1.0"`, `"-0"` stay strings.
        let mut a = PhpArray::new();
        a.insert("1", Value::str("x"));
        a.insert(2, Value::str("y"));
        a.insert("01", Value::str("z"));
        assert_eq!(a.get(1), Some(&Value::str("x")));
        assert_eq!(a.get("2"), Some(&Value::str("y")));
        let keys: Vec<_> = a.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(
            keys,
            vec![ArrayKey::Int(1), ArrayKey::Int(2), ArrayKey::str("01")]
        );
        assert_eq!(a.next_index(), Some(3));
        assert_eq!(ArrayKey::from("-3"), ArrayKey::Int(-3));
        assert_eq!(ArrayKey::from("-0"), ArrayKey::str("-0"));
        assert_eq!(ArrayKey::from("1.0"), ArrayKey::str("1.0"));
    }

    /// A borrowed key finds what the owned key finds (no allocation per
    /// lookup).
    #[test]
    fn borrowed_keys_find_like_owned_keys() {
        let mut a = PhpArray::new();
        a.insert("#markup", Value::str("m"));
        a.insert("7", Value::str("seven"));
        a.insert("07", Value::str("zero seven"));
        a.insert(-2, Value::str("minus two"));
        for key in ["#markup", "7", "07", "-2", "-0", "", "8"] {
            let owned = ArrayKey::from(key);
            assert_eq!(a.get(key), a.get(&owned), "{key}");
            assert_eq!(a.get(key), a.get(owned), "{key}");
            assert_eq!(a.contains_key(key), a.get(key).is_some(), "{key}");
        }
        assert_eq!(a.get(7), Some(&Value::str("seven")));
        assert_eq!(a.get("07"), Some(&Value::str("zero seven")));
        assert_eq!(a.get(-2), Some(&Value::str("minus two")));
        assert_eq!(a.remove("-2"), Some(Value::str("minus two")));
        assert!(a.get_mut("#markup").is_some());
        assert_eq!(a.len(), 3);
    }

    /// A clone shares the entries; a change copies one level of the side
    /// that changes, and the other side keeps its value (PHP array value
    /// semantics).
    #[test]
    fn clones_share_entries_until_a_change() {
        let a = nested();
        let mut b = a.clone();
        assert!(a.shares_entries_with(&b));
        b.insert("#weight", Value::Int(2));
        assert!(!a.shares_entries_with(&b));
        assert_eq!(a.get("#weight"), Some(&Value::Int(1)));
        assert_eq!(b.get("#weight"), Some(&Value::Int(2)));
        // The nested array is still shared after the outer copy.
        assert!(child(&a).shares_entries_with(child(&b)));
        // A change through get_mut separates the nested array only.
        if let Some(Value::Array(c)) = b.get_mut("child") {
            c.insert("#markup", Value::str("y"));
        }
        assert_eq!(child(&a).get("#markup"), Some(&Value::str("x")));
        assert_eq!(child(&b).get("#markup"), Some(&Value::str("y")));

        for change in [
            (|x: &mut PhpArray| x.insert("new", Value::Null)) as fn(&mut PhpArray),
            |x| {
                x.remove("#weight");
            },
            |x| {
                x.push(Value::Int(9));
            },
            |x| *x.entry("#weight") = Value::Null,
            |x| x.retain(|k, _| *k != ArrayKey::from("child")),
            |x| x.iter_mut().for_each(|(_, v)| *v = Value::Null),
        ] {
            let original = nested();
            let mut copy = original.clone();
            change(&mut copy);
            assert_eq!(original, nested());
            assert_ne!(copy, original);
        }
        // A retain that keeps everything does not separate.
        let mut copy = a.clone();
        copy.retain(|_, _| true);
        assert!(copy.shares_entries_with(&a));
        // into_iter of a shared array leaves the other side intact.
        let keys: Vec<_> = a.clone().into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(a, nested());
    }

    #[test]
    fn unmangle_removes_visibility_prefix() {
        assert_eq!(unmangle(b"\0*\0y"), b"y");
        assert_eq!(unmangle(b"\0Point\0z"), b"z");
        assert_eq!(unmangle(b"x"), b"x");
    }

    #[test]
    fn insert_keeps_position_of_existing_key() {
        let mut a = PhpArray::new();
        a.insert("a", Value::Int(1));
        a.insert("b", Value::Int(2));
        a.insert("a", Value::Int(3));
        let keys: Vec<_> = a.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(keys, vec![ArrayKey::str("a"), ArrayKey::str("b")]);
        assert_eq!(a.get("a"), Some(&Value::Int(3)));
    }
}

#[cfg(test)]
mod next_index_tests {
    use super::*;

    #[test]
    fn next_index_follows_php_8_3_rules() {
        let mut a = PhpArray::new();
        assert_eq!(a.next_index(), Some(0));
        a.insert(-5i64, Value::Null);
        assert_eq!(a.next_index(), Some(-4));
        a.push(Value::Int(2));
        assert_eq!(a.get(-4i64), Some(&Value::Int(2)));
        a.insert(ArrayKey::str("x"), Value::Null);
        a.insert(7i64, Value::Null);
        a.push(Value::Null);
        assert!(a.get(8i64).is_some());
    }
}
