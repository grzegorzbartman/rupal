//! `MediaLibraryState`: the parameters of
//! the media library UI (opener, allowed and selected media type, remaining
//! slots, opener parameters) and their hash, a `Crypt::hmacBase64()` with the
//! site's private key and hash salt, so that the query string of
//! `/media-library` cannot be changed.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// Why a state is refused (`\InvalidArgumentException`,
/// `BadRequestHttpException`); the message is PHP's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateError(pub String);

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StateError {}

/// `MediaLibraryState` (a `ParameterBag`): `params` in PHP's order, with
/// `hash` last.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaLibraryState {
    /// `all()`.
    pub params: PhpArray,
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn array(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

impl MediaLibraryState {
    /// `MediaLibraryState::create()`: validates the required parameters and
    /// adds the hash. `key` is `private_key . hash_salt`.
    ///
    /// # Errors
    ///
    /// The `\InvalidArgumentException` messages of
    /// `validateRequiredParameters()`.
    pub fn create(
        opener_id: &str,
        allowed_types: PhpArray,
        selected_type: &str,
        remaining: Value,
        opener_parameters: PhpArray,
        key: &str,
    ) -> Result<Self, StateError> {
        let mut params = PhpArray::new();
        params.insert("media_library_opener_id", Value::str(opener_id));
        params.insert("media_library_allowed_types", Value::Array(allowed_types));
        params.insert("media_library_selected_type", Value::str(selected_type));
        params.insert("media_library_remaining", remaining);
        params.insert(
            "media_library_opener_parameters",
            Value::Array(opener_parameters),
        );
        let mut state = Self { params };
        state.validate()?;
        let hash = state.hash(key);
        state.params.insert("hash", Value::str(&hash));
        Ok(state)
    }

    /// The state of the open button (`#media_library_state` of the widget:
    /// the parameters without the hash).
    ///
    /// # Errors
    ///
    /// The messages of [`Self::create`].
    pub fn from_array(a: &PhpArray, key: &str) -> Result<Self, StateError> {
        Self::create(
            &text(a.get("media_library_opener_id")),
            array(a.get("media_library_allowed_types")),
            &text(a.get("media_library_selected_type")),
            a.get("media_library_remaining")
                .cloned()
                .unwrap_or(Value::Null),
            array(a.get("media_library_opener_parameters")),
            key,
        )
    }

    /// `MediaLibraryState::fromRequest()`: the state of the query, which must
    /// carry a valid hash; then the parameters are the whole query.
    ///
    /// # Errors
    ///
    /// The validation messages, "Invalid media library parameters
    /// specified." for a wrong hash.
    pub fn from_query(query: &PhpArray, key: &str) -> Result<Self, StateError> {
        let state = Self::from_array(query, key)?;
        if !state.is_valid_hash(&text(query.get("hash")), key) {
            return Err(StateError(
                "Invalid media library parameters specified.".into(),
            ));
        }
        Ok(Self {
            params: query.clone(),
        })
    }

    fn validate(&self) -> Result<(), StateError> {
        let opener = self.params.get("media_library_opener_id");
        if !matches!(opener, Some(Value::String(_))) || text(opener).trim().is_empty() {
            return Err(StateError(
                "The opener ID parameter is required and must be a string.".into(),
            ));
        }
        let allowed = self.allowed_type_ids();
        let types_error = || {
            StateError(
                "The allowed types parameter is required and must be an array of strings.".into(),
            )
        };
        if allowed.is_empty() {
            return Err(types_error());
        }
        for (_, t) in allowed.iter() {
            if !matches!(t, Value::String(_)) || text(Some(t)).trim().is_empty() {
                return Err(types_error());
            }
        }
        let selected = self.params.get("media_library_selected_type");
        if !matches!(selected, Some(Value::String(_))) || text(selected).trim().is_empty() {
            return Err(StateError(
                "The selected type parameter is required and must be a string.".into(),
            ));
        }
        let selected = text(selected);
        if !allowed
            .iter()
            .any(|(_, t)| matches!(t, Value::String(s) if s.as_slice() == selected.as_bytes()))
        {
            return Err(StateError(
                "The selected type parameter must be present in the list of allowed types.".into(),
            ));
        }
        if !self
            .params
            .get("media_library_remaining")
            .is_some_and(is_numeric)
        {
            return Err(StateError(
                "The remaining slots parameter is required and must be numeric.".into(),
            ));
        }
        Ok(())
    }

    /// `getHash()`.
    #[must_use]
    pub fn hash(&self, key: &str) -> String {
        let mut types: Vec<String> = self
            .allowed_type_ids()
            .iter()
            .map(|(_, v)| text(Some(v)))
            .collect();
        types.sort();
        let serialized =
            rupal_php_compat::serialize(&Value::Array(ksort(&self.opener_parameters())));
        let mut data = [
            self.opener_id(),
            types.join(":"),
            self.selected_type_id(),
            self.available_slots().to_string(),
        ]
        .join(":")
        .into_bytes();
        data.push(b':');
        data.extend_from_slice(&serialized);
        rupal_component::crypt::hmac_base64(&data, key.as_bytes())
    }

    /// `isValidHash()` (`hash_equals()`).
    #[must_use]
    pub fn is_valid_hash(&self, hash: &str, key: &str) -> bool {
        let expected = self.hash(key);
        expected.len() == hash.len()
            && expected
                .bytes()
                .zip(hash.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }

    /// `getOpenerId()`.
    #[must_use]
    pub fn opener_id(&self) -> String {
        text(self.params.get("media_library_opener_id"))
    }

    /// `getAllowedTypeIds()`.
    #[must_use]
    pub fn allowed_type_ids(&self) -> PhpArray {
        array(self.params.get("media_library_allowed_types"))
    }

    /// `getSelectedTypeId()`.
    #[must_use]
    pub fn selected_type_id(&self) -> String {
        text(self.params.get("media_library_selected_type"))
    }

    /// `getAvailableSlots()` (`getInt()`).
    #[must_use]
    pub fn available_slots(&self) -> i64 {
        match self.params.get("media_library_remaining") {
            Some(Value::Int(i)) => *i,
            Some(v) => rupal_typed_data::php::to_int(v),
            None => 0,
        }
    }

    /// `getOpenerParameters()`.
    #[must_use]
    pub fn opener_parameters(&self) -> PhpArray {
        array(self.params.get("media_library_opener_parameters"))
    }

    /// `get($key)`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.params.get(key)
    }

    /// `set($key, $value)`.
    pub fn set(&mut self, key: &str, value: Value) {
        self.params.insert(key, value);
    }

    /// `remove($key)`.
    pub fn remove(&mut self, key: &str) {
        self.params.remove(key);
    }
}

/// PHP `ksort()` of string or integer keys (integers numerically, the
/// rest as strings).
fn ksort(a: &PhpArray) -> PhpArray {
    let mut entries: Vec<(ArrayKey, Value)> =
        a.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    entries.sort_by(|(a, _), (b, _)| match (a, b) {
        (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
        _ => key_bytes(a).cmp(&key_bytes(b)),
    });
    let mut out = PhpArray::new();
    for (k, v) in entries {
        out.insert(k, v);
    }
    out
}

fn key_bytes(k: &ArrayKey) -> Vec<u8> {
    match k {
        ArrayKey::Int(i) => i.to_string().into_bytes(),
        ArrayKey::Str(s) => s.clone(),
    }
}

/// PHP `is_numeric()`.
fn is_numeric(v: &Value) -> bool {
    match v {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(s) => {
            let t = String::from_utf8_lossy(s);
            let t = t.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
            let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
            !t.is_empty()
                && t.parse::<f64>().is_ok_and(f64::is_finite)
                && !t.contains(['x', 'X', '_'])
                && !t.eq_ignore_ascii_case("inf")
                && !t.eq_ignore_ascii_case("nan")
        }
        _ => false,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn types() -> PhpArray {
        let mut t = PhpArray::new();
        t.insert("image", Value::str("image"));
        t.insert("document", Value::str("document"));
        t
    }

    #[test]
    fn hash_round_trips_and_detects_changes() {
        let mut opener = PhpArray::new();
        opener.insert("field_widget_id", Value::str("field_media"));
        let state = MediaLibraryState::create(
            "media_library.opener.field_widget",
            types(),
            "image",
            Value::Int(-1),
            opener,
            "key",
        )
        .unwrap();
        let mut query = state.params.clone();
        assert!(MediaLibraryState::from_query(&query, "key").is_ok());
        query.insert("media_library_remaining", Value::str("5"));
        assert_eq!(
            MediaLibraryState::from_query(&query, "key").unwrap_err().0,
            "Invalid media library parameters specified."
        );
    }

    #[test]
    fn selected_type_must_be_allowed() {
        let err =
            MediaLibraryState::create("o", types(), "video", Value::Int(1), PhpArray::new(), "k")
                .unwrap_err();
        assert!(err.0.contains("must be present"));
    }
}
