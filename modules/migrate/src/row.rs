//! `Drupal\migrate\Row`: the source values of one item, the destination
//! values the process pipelines build, and the ID map row of the item.

use rupal_component::nested_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::error::{MigrateError, STATUS_NEEDS_UPDATE};
use crate::php;

/// One migration row.
#[derive(Debug, Clone)]
pub struct Row {
    source: Value,
    source_ids: PhpArray,
    is_stub: bool,
    destination: Value,
    raw_destination: PhpArray,
    empty_destination: Vec<String>,
    id_map: PhpArray,
    frozen: bool,
}

impl Row {
    /// `new Row($source, $source_ids, $is_stub)`.
    ///
    /// # Errors
    ///
    /// A source ID without a value (`\InvalidArgumentException`).
    pub fn new(
        source: PhpArray,
        source_ids: PhpArray,
        is_stub: bool,
    ) -> Result<Self, MigrateError> {
        let source = Value::Array(source);
        for (id, _) in source_ids.iter() {
            let id = php::key_text(id);
            if !nested_array::key_exists(&source, &php::path(&id)) {
                return Err(MigrateError::Other(format!(
                    "'{id}' is defined as a source ID but has no value."
                )));
            }
        }
        let mut id_map = PhpArray::new();
        id_map.insert("original_hash", Value::str(""));
        id_map.insert("hash", Value::str(""));
        id_map.insert("source_row_status", Value::Int(STATUS_NEEDS_UPDATE));
        Ok(Self {
            source,
            source_ids,
            is_stub,
            destination: Value::Array(PhpArray::new()),
            raw_destination: PhpArray::new(),
            empty_destination: Vec::new(),
            id_map,
            frozen: false,
        })
    }

    /// `getSourceIdValues()`.
    pub fn source_id_values(&self) -> PhpArray {
        let mut out = self.source_ids.clone();
        if let Value::Array(src) = &self.source {
            for (k, _) in self.source_ids.iter() {
                if let Some(v) = src.get(k.clone()) {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        out
    }

    /// The source ID definitions (`getIds()` of the source plugin).
    pub fn source_ids(&self) -> &PhpArray {
        &self.source_ids
    }

    /// `hasSourceProperty()`.
    pub fn has_source_property(&self, property: &str) -> bool {
        nested_array::key_exists(&self.source, &php::path(property))
    }

    /// `getSourceProperty()`.
    pub fn source_property(&self, property: &str) -> Option<&Value> {
        nested_array::get_value(&self.source, &php::path(property))
    }

    /// `getSource()`.
    pub fn source(&self) -> PhpArray {
        match &self.source {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `setSourceProperty()`.
    ///
    /// # Errors
    ///
    /// A frozen source.
    pub fn set_source_property(&mut self, property: &str, data: Value) -> Result<(), MigrateError> {
        if self.frozen {
            return Err(MigrateError::Other(
                "The source is frozen and can't be changed any more".into(),
            ));
        }
        let _ = nested_array::set_value(&mut self.source, &php::path(property), data, true);
        Ok(())
    }

    /// `freezeSource()`.
    pub fn freeze(&mut self) {
        self.frozen = true;
    }

    /// `cloneWithoutDestination()`.
    #[must_use]
    pub fn clone_without_destination(&self) -> Self {
        let mut r = Self {
            source: self.source.clone(),
            source_ids: self.source_ids.clone(),
            is_stub: self.is_stub,
            destination: Value::Array(PhpArray::new()),
            raw_destination: PhpArray::new(),
            empty_destination: Vec::new(),
            id_map: Self::default_id_map(),
            frozen: true,
        };
        r.id_map = Self::default_id_map();
        r
    }

    fn default_id_map() -> PhpArray {
        let mut id_map = PhpArray::new();
        id_map.insert("original_hash", Value::str(""));
        id_map.insert("hash", Value::str(""));
        id_map.insert("source_row_status", Value::Int(STATUS_NEEDS_UPDATE));
        id_map
    }

    /// `hasDestinationProperty()`.
    pub fn has_destination_property(&self, property: &str) -> bool {
        nested_array::key_exists(&self.destination, &php::path(property))
    }

    /// `setDestinationProperty()`.
    pub fn set_destination_property(&mut self, property: &str, value: Value) {
        self.raw_destination
            .insert(ArrayKey::php(property.as_bytes()), value.clone());
        let _ = nested_array::set_value(&mut self.destination, &php::path(property), value, true);
    }

    /// `removeDestinationProperty()`.
    pub fn remove_destination_property(&mut self, property: &str) {
        self.raw_destination
            .remove(ArrayKey::php(property.as_bytes()));
        nested_array::unset_value(&mut self.destination, &php::path(property));
    }

    /// `setEmptyDestinationProperty()`.
    pub fn set_empty_destination_property(&mut self, property: &str) {
        self.empty_destination.push(property.to_owned());
    }

    /// `getEmptyDestinationProperties()`.
    pub fn empty_destination_properties(&self) -> &[String] {
        &self.empty_destination
    }

    /// `getDestination()`.
    pub fn destination(&self) -> PhpArray {
        match &self.destination {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `getRawDestination()`.
    pub fn raw_destination(&self) -> &PhpArray {
        &self.raw_destination
    }

    /// `getDestinationProperty()`.
    pub fn destination_property(&self, property: &str) -> Option<&Value> {
        nested_array::get_value(&self.destination, &php::path(property))
    }

    /// `get($property)`: a source property, or a destination property for
    /// an odd number of leading `@` (`@@` escapes one `@`).
    pub fn get(&self, property: &str) -> Value {
        let mut is_source = true;
        let mut name = property.to_owned();
        if property.starts_with('@') {
            let at = property.bytes().take_while(|b| *b == b'@').count();
            is_source = at % 2 == 0;
            let rest = &property[at..];
            let kept = "@".repeat(at / 2);
            name = format!("{kept}{rest}");
        }
        if is_source {
            self.source_property(&name).cloned().unwrap_or(Value::Null)
        } else {
            self.destination_property(&name)
                .cloned()
                .unwrap_or(Value::Null)
        }
    }

    /// `setIdMap()`.
    pub fn set_id_map(&mut self, id_map: PhpArray) {
        self.id_map = id_map;
    }

    /// `getIdMap()`.
    pub fn id_map(&self) -> &PhpArray {
        &self.id_map
    }

    /// `rehash()`: the SHA-256 of the serialized source.
    pub fn rehash(&mut self) {
        let hash = self.id_map.get("hash").cloned().unwrap_or(Value::str(""));
        self.id_map.insert("original_hash", hash);
        let data = rupal_php_compat::serialize(&self.source);
        self.id_map.insert(
            "hash",
            Value::str(&rupal_component::crypt::sha256_hex(&data)),
        );
    }

    /// `changed()`.
    pub fn changed(&self) -> bool {
        let a = self
            .id_map
            .get("original_hash")
            .cloned()
            .unwrap_or(Value::Null);
        let b = self.id_map.get("hash").cloned().unwrap_or(Value::Null);
        !php::loose_eq(&a, &b)
    }

    /// `needsUpdate()`.
    pub fn needs_update(&self) -> bool {
        self.id_map
            .get("source_row_status")
            .is_some_and(|v| php::loose_eq(v, &Value::Int(STATUS_NEEDS_UPDATE)))
    }

    /// `getHash()`.
    pub fn hash(&self) -> Value {
        self.id_map.get("hash").cloned().unwrap_or(Value::Null)
    }

    /// `isStub()`.
    pub fn is_stub(&self) -> bool {
        self.is_stub
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_references() {
        let mut src = PhpArray::new();
        src.insert("id", Value::Int(1));
        let mut ids = PhpArray::new();
        ids.insert("id", Value::Array(PhpArray::new()));
        let mut row = Row::new(src, ids, false).unwrap_or_else(|_| unreachable!());
        row.set_destination_property("body/value", Value::str("x"));
        assert_eq!(row.get("@body/value"), Value::str("x"));
        assert_eq!(row.get("id"), Value::Int(1));
        assert_eq!(row.get("@@id"), Value::Null);
        assert!(row.raw_destination().contains_key("body/value"));
    }
}
