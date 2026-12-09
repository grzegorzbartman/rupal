//! Checks of one stored value (`key_value.value`, `key_value_expire.value`,
//! `queue.data`): its format, the PHP classes in it, whether Rupal reads it
//! and whether a JSON conversion is lossless.

use rupal_php_compat::{
    ClassAllowlist, UnserializeOptions, Value as Php, unserialize, unserialize_with,
};
use serde::Serialize;
use std::collections::BTreeSet;

/// The format of a stored value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// JSON (Rupal format).
    Json,
    /// PHP `serialize()` data.
    Php,
    /// Neither.
    Other,
}

/// The result of [`check_value`].
#[derive(Debug, Clone, PartialEq)]
pub struct ValueCheck {
    /// The format.
    pub format: Format,
    /// The PHP classes (objects, `Serializable` objects, enums) in the value.
    pub classes: BTreeSet<String>,
    /// Rupal's stores read the value (`rupal_keyvalue::decode_stored`).
    pub rupal_reads: bool,
    /// For PHP data: the JSON bytes of a lossless conversion, or why there is
    /// none. `None` for values that are not PHP data.
    pub conversion: Option<Result<Vec<u8>, String>>,
}

fn collect_classes(v: &Php, out: &mut BTreeSet<String>) {
    match v {
        Php::Array(a) => {
            for (_, x) in a.iter() {
                collect_classes(x, out);
            }
        }
        Php::Object(o) => {
            out.insert(o.class.as_str().to_string());
            for (_, x) in o.props.iter() {
                collect_classes(x, out);
            }
        }
        Php::Custom { class, .. } | Php::Enum { class, .. } => {
            out.insert(class.as_str().to_string());
        }
        _ => {}
    }
}

/// The PHP classes in PHP `serialize()` data (diagnostics only: the values
/// are never used).
#[must_use]
pub fn php_classes(bytes: &[u8]) -> BTreeSet<String> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::any_for_diagnostics(),
        ..UnserializeOptions::default()
    };
    let mut out = BTreeSet::new();
    if let Ok(v) = unserialize_with(bytes, &opts) {
        collect_classes(&v, &mut out);
    }
    out
}

/// The lossless JSON form of PHP data without objects: JSON that gives back
/// the same PHP value (`json_decode($json, TRUE)`) and that Rupal reads as
/// it reads the PHP bytes.
///
/// # Errors
///
/// Why there is no lossless form (objects, invalid UTF-8, non-finite
/// floats, a string key PHP would make an integer).
pub fn lossless_json(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let php = unserialize(bytes).map_err(|e| e.to_string())?;
    let json = rupal_keyvalue::php_to_json(&php)
        .ok_or_else(|| "holds a PHP object, enum or reference".to_string())?;
    if rupal_keyvalue::json_to_php(&json) != php {
        return Err(
            "not lossless: invalid UTF-8, a non-finite float or a numeric string key".to_string(),
        );
    }
    let out = serde_json::to_vec(&json).map_err(|e| e.to_string())?;
    // What Rupal reads must not change.
    let before = rupal_keyvalue::decode_stored(bytes).map_err(|e| e.to_string())?;
    let after = rupal_keyvalue::decode_stored(&out).map_err(|e| e.to_string())?;
    if before != after {
        return Err("Rupal would read a different value".to_string());
    }
    Ok(out)
}

/// Checks one stored value.
#[must_use]
pub fn check_value(bytes: &[u8]) -> ValueCheck {
    let rupal_reads = rupal_keyvalue::decode_stored(bytes).is_ok();
    if serde_json::from_slice::<serde_json::Value>(bytes).is_ok() {
        return ValueCheck {
            format: Format::Json,
            classes: BTreeSet::new(),
            rupal_reads,
            conversion: None,
        };
    }
    let classes = php_classes(bytes);
    let any = UnserializeOptions {
        allowlist: ClassAllowlist::any_for_diagnostics(),
        ..UnserializeOptions::default()
    };
    if unserialize_with(bytes, &any).is_err() {
        return ValueCheck {
            format: Format::Other,
            classes,
            rupal_reads,
            conversion: None,
        };
    }
    ValueCheck {
        format: Format::Php,
        classes,
        rupal_reads,
        conversion: Some(lossless_json(bytes)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_conversions() {
        let c = check_value(b"{\"a\":1}");
        assert_eq!(c.format, Format::Json);
        assert!(c.rupal_reads);

        let c = check_value(b"a:2:{s:1:\"k\";i:1;i:5;b:0;}");
        assert_eq!(c.format, Format::Php);
        assert_eq!(
            c.conversion,
            Some(Ok(b"{\"k\":1,\"5\":false}".to_vec())),
            "int key 5 comes back as 5 through PHP key normalization"
        );

        let c = check_value(b"a:2:{i:0;s:1:\"x\";i:1;d:1.5;}");
        assert_eq!(c.conversion, Some(Ok(b"[\"x\",1.5]".to_vec())));
        let c = check_value(b"d:1;");
        assert_eq!(c.conversion, Some(Ok(b"1.0".to_vec())));
        let c = check_value(b"a:0:{}");
        assert_eq!(c.conversion, Some(Ok(b"[]".to_vec())));
        let c = check_value(b"s:3:\"a\xffb\";");
        assert!(matches!(c.conversion, Some(Err(_))), "invalid UTF-8");

        let c = check_value(b"O:8:\"stdClass\":1:{s:1:\"a\";i:1;}");
        assert_eq!(c.format, Format::Php);
        assert!(!c.rupal_reads);
        assert_eq!(c.classes.iter().collect::<Vec<_>>(), ["stdClass"]);
        assert!(matches!(c.conversion, Some(Err(_))));

        let c = check_value(b"not data");
        assert_eq!(c.format, Format::Other);
        assert!(!c.rupal_reads);
    }

    #[test]
    fn nested_classes() {
        let bytes = b"a:1:{s:1:\"x\";O:3:\"Foo\":1:{s:1:\"b\";O:3:\"Bar\":0:{}}}";
        assert_eq!(
            php_classes(bytes).into_iter().collect::<Vec<_>>(),
            ["Bar", "Foo"]
        );
    }
}
