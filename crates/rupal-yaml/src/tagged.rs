//! Custom tags (`!foo value`): Symfony returns a `TaggedValue` object.
//!
//! Rupal keeps it as the PHP object that `serialize()` would write, so that
//! YAML data and PHP-serialized data have the same shape.

use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};

/// The PHP class of a tagged value.
pub const TAGGED_VALUE_CLASS: &str = "Symfony\\Component\\Yaml\\Tag\\TaggedValue";

fn prop_key(name: &str) -> ArrayKey {
    // Private property: "\0<class>\0<name>".
    let mut k = Vec::with_capacity(TAGGED_VALUE_CLASS.len() + name.len() + 2);
    k.push(0);
    k.extend_from_slice(TAGGED_VALUE_CLASS.as_bytes());
    k.push(0);
    k.extend_from_slice(name.as_bytes());
    ArrayKey::Str(k)
}

/// Makes a tagged value (`new TaggedValue($tag, $value)`).
pub fn tagged(tag: &[u8], value: Value) -> Value {
    let mut props = PhpArray::with_capacity(2);
    props.insert(prop_key("tag"), Value::String(tag.to_vec()));
    props.insert(prop_key("value"), value);
    Value::Object(PhpObject {
        class: ClassName::new(TAGGED_VALUE_CLASS),
        props,
    })
}

/// The tag and the value of a tagged value.
pub fn as_tagged(value: &Value) -> Option<(&[u8], &Value)> {
    let Value::Object(o) = value else {
        return None;
    };
    if o.class.as_str() != TAGGED_VALUE_CLASS {
        return None;
    }
    let tag = match o.props.get(prop_key("tag"))? {
        Value::String(s) => s.as_slice(),
        _ => return None,
    };
    Some((tag, o.props.get(prop_key("value"))?))
}
