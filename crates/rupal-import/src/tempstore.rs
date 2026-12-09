//! Temp store items of a PHP site (`key_value_expire`, collections
//! `tempstore.private.*` and `tempstore.shared.*`).
//!
//! PHP stores each item as a serialized `stdClass` with the public
//! properties `owner`, `data` and `updated`; Rupal stores the JSON object
//! `{"owner", "data", "updated"}` (`rupal_keyvalue::tempstore`). An item
//! converts when its data holds scalars and arrays only. An item whose data
//! holds objects (Field UI's `FieldStorageConfig`, Views UI's `ViewUI`, an
//! entity being edited) is a PHP edit session that Rupal cannot resume: the
//! import deletes it and lists it, because Rupal's temp stores answer an
//! error for a value they cannot decode (until it expires).
//!
//! The `expire` column is kept: an item expires when it would have expired
//! on the PHP site (`updated` + `tempstore.expire`, one week by default).

use rupal_php_compat::{ClassAllowlist, UnserializeOptions, Value as Php, unserialize_with};
use serde_json::{Map, Value as J};

/// `stdClass`.
const STD_CLASS: &str = "stdClass";

/// The Rupal JSON of a PHP temp store item.
///
/// # Errors
///
/// Not a `stdClass` with `owner`/`data`/`updated`, or data with objects
/// (the classes are listed) or without a lossless JSON form.
pub fn convert(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new([STD_CLASS]),
        ..UnserializeOptions::default()
    };
    let value = unserialize_with(bytes, &opts).map_err(|_| {
        let classes = crate::values::php_classes(bytes);
        if classes.is_empty() {
            "not PHP data of a temp store item".to_owned()
        } else {
            format!(
                "holds PHP objects ({})",
                classes.into_iter().collect::<Vec<_>>().join(", ")
            )
        }
    })?;
    let Php::Object(o) = &value else {
        return Err("not a stdClass temp store item".to_owned());
    };
    if o.class.as_str() != STD_CLASS {
        return Err("not a stdClass temp store item".to_owned());
    }
    let mut out = Map::new();
    for name in ["owner", "data", "updated"] {
        let v = o
            .prop(name)
            .ok_or_else(|| format!("no `{name}` property"))?;
        let j = rupal_keyvalue::php_to_json(v)
            .ok_or_else(|| format!("`{name}` holds a PHP object (stdClass)"))?;
        if rupal_keyvalue::json_to_php(&j) != *v {
            return Err(format!(
                "`{name}` has no lossless JSON form (invalid UTF-8, a non-finite float or a numeric string key)"
            ));
        }
        out.insert(name.to_owned(), j);
    }
    if o.props.len() != 3 {
        return Err("unexpected properties besides owner, data and updated".to_owned());
    }
    serde_json::to_vec(&J::Object(out)).map_err(|e| e.to_string())
}

/// The owner of a converted or PHP item, as text (`1`, or a random value
/// for an anonymous user's session), for the report.
#[must_use]
pub fn owner_of(bytes: &[u8]) -> Option<String> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::any_for_diagnostics(),
        ..UnserializeOptions::default()
    };
    let owner = match serde_json::from_slice::<J>(bytes) {
        Ok(j) => j.get("owner").cloned()?,
        Err(_) => match unserialize_with(bytes, &opts).ok()? {
            Php::Object(o) => rupal_keyvalue::php_to_json(o.prop("owner")?)?,
            _ => return None,
        },
    };
    Some(match owner {
        J::String(s) => s,
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_arrays_and_refuses_objects() {
        let item = b"O:8:\"stdClass\":3:{s:5:\"owner\";s:1:\"1\";s:4:\"data\";a:1:{s:1:\"a\";i:5;}s:7:\"updated\";i:1700000000;}";
        let json = convert(item).unwrap();
        assert_eq!(
            json,
            b"{\"owner\":\"1\",\"data\":{\"a\":5},\"updated\":1700000000}".to_vec()
        );
        assert_eq!(owner_of(item).as_deref(), Some("1"));
        assert_eq!(owner_of(&json).as_deref(), Some("1"));
        let with_object = b"O:8:\"stdClass\":3:{s:5:\"owner\";i:1;s:4:\"data\";O:6:\"ViewUI\":0:{}s:7:\"updated\";i:1;}";
        let err = convert(with_object).unwrap_err();
        assert!(err.contains("ViewUI"), "{err}");
        let nested_std = b"O:8:\"stdClass\":3:{s:5:\"owner\";i:1;s:4:\"data\";O:8:\"stdClass\":0:{}s:7:\"updated\";i:1;}";
        assert!(convert(nested_std).is_err());
    }
}
