//! `Drupal\layout_builder\Section` and `SectionComponent`: the typed model,
//! the config array form (`toArray()`/`fromArray()`, used by
//! `layout_builder.sections` third-party settings and `navigation.block_layout`)
//! and the PHP `serialize()` form of the `layout_section` field column
//! (PHP format, class allowlist `Section`,
//! `SectionComponent`).
//!
//! The PHP object form keeps PHP's property order: `Section` declares
//! `$components` first, then the promoted constructor properties `layoutId`,
//! `layoutSettings`, `thirdPartySettings`; `SectionComponent` declares
//! `$weight` first, then `uuid`, `region`, `configuration`, `additional`.
//! All are `protected` (`"\0*\0name"`).

use rupal_php_compat::{
    ArrayKey, ClassAllowlist, ClassName, PhpArray, PhpObject, UnserializeOptions, Value, serialize,
    unserialize_with,
};

/// The PHP class of a section.
pub const SECTION_CLASS: &str = "Drupal\\layout_builder\\Section";
/// The PHP class of a section component.
pub const COMPONENT_CLASS: &str = "Drupal\\layout_builder\\SectionComponent";

/// Errors of reading section data.
#[derive(Debug, thiserror::Error)]
pub enum SectionError {
    /// The bytes are not valid PHP serialized data, or hold a class that is
    /// not allowed.
    #[error("layout section: {0}")]
    Unserialize(#[from] rupal_php_compat::UnserializeError),
    /// The data does not have the shape of a section.
    #[error("layout section: {0}")]
    Shape(String),
}

fn shape(message: impl Into<String>) -> SectionError {
    SectionError::Shape(message.into())
}

/// The class allowlist of the `layout_section` column.
pub fn allowlist() -> ClassAllowlist {
    ClassAllowlist::new([SECTION_CLASS, COMPONENT_CLASS])
}

/// One block placed in a section (`SectionComponent`).
#[derive(Debug, Clone, PartialEq)]
pub struct SectionComponent {
    /// `uuid`.
    pub uuid: String,
    /// `region`.
    pub region: String,
    /// `configuration`: the block plugin configuration (`id` is the plugin ID).
    pub configuration: PhpArray,
    /// `weight`.
    pub weight: i64,
    /// `additional`.
    pub additional: PhpArray,
}

/// A layout section (`Section`): a layout plugin with its settings and the
/// components keyed by UUID, in insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// `layoutId`.
    pub layout_id: String,
    /// `layoutSettings`.
    pub layout_settings: PhpArray,
    /// `components`, in PHP array order.
    pub components: Vec<SectionComponent>,
    /// `thirdPartySettings`.
    pub third_party_settings: PhpArray,
}

fn text(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
        Some(Value::Int(i)) => Some(i.to_string()),
        _ => None,
    }
}

fn array(v: Option<&Value>) -> Result<PhpArray, SectionError> {
    match v {
        Some(Value::Array(a)) => Ok(a.clone()),
        None | Some(Value::Null) => Ok(PhpArray::new()),
        Some(_) => Err(shape("expected an array")),
    }
}

fn weight(v: Option<&Value>) -> Result<i64, SectionError> {
    match v {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Int(i)) => Ok(*i),
        Some(Value::String(s)) => std::str::from_utf8(s)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| shape("weight is not an integer")),
        Some(_) => Err(shape("weight is not an integer")),
    }
}

fn protected(name: &str) -> ArrayKey {
    let mut k = b"\0*\0".to_vec();
    k.extend_from_slice(name.as_bytes());
    ArrayKey::Str(k)
}

impl SectionComponent {
    /// The block plugin ID (`configuration.id`).
    pub fn plugin_id(&self) -> String {
        text(self.configuration.get("id")).unwrap_or_default()
    }

    /// `SectionComponent::fromArray()`.
    ///
    /// # Errors
    ///
    /// A missing `uuid` or `region`, or values of the wrong type.
    pub fn from_array(a: &PhpArray) -> Result<Self, SectionError> {
        Ok(Self {
            uuid: text(a.get("uuid")).ok_or_else(|| shape("component without uuid"))?,
            region: text(a.get("region")).ok_or_else(|| shape("component without region"))?,
            configuration: array(a.get("configuration"))?,
            weight: weight(a.get("weight"))?,
            additional: array(a.get("additional"))?,
        })
    }

    /// `SectionComponent::toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut a = PhpArray::new();
        a.insert("uuid", Value::str(&self.uuid));
        a.insert("region", Value::str(&self.region));
        a.insert("configuration", Value::Array(self.configuration.clone()));
        a.insert("weight", Value::Int(self.weight));
        a.insert("additional", Value::Array(self.additional.clone()));
        a
    }

    fn from_object(o: &PhpObject) -> Result<Self, SectionError> {
        if o.class.as_str() != COMPONENT_CLASS {
            return Err(shape(format!("unexpected class {}", o.class.as_str())));
        }
        Ok(Self {
            uuid: text(o.prop("uuid")).ok_or_else(|| shape("component without uuid"))?,
            region: text(o.prop("region")).ok_or_else(|| shape("component without region"))?,
            configuration: array(o.prop("configuration"))?,
            weight: weight(o.prop("weight"))?,
            additional: array(o.prop("additional"))?,
        })
    }

    fn to_object(&self) -> Value {
        let mut props = PhpArray::new();
        props.insert(protected("weight"), Value::Int(self.weight));
        props.insert(protected("uuid"), Value::str(&self.uuid));
        props.insert(protected("region"), Value::str(&self.region));
        props.insert(
            protected("configuration"),
            Value::Array(self.configuration.clone()),
        );
        props.insert(
            protected("additional"),
            Value::Array(self.additional.clone()),
        );
        Value::Object(PhpObject {
            class: ClassName::new(COMPONENT_CLASS),
            props,
        })
    }
}

impl Section {
    /// `Section::fromArray()` (missing keys get the defaults).
    ///
    /// # Errors
    ///
    /// Values of the wrong type.
    pub fn from_array(a: &PhpArray) -> Result<Self, SectionError> {
        let mut components = Vec::new();
        for (_, c) in array(a.get("components"))?.iter() {
            let Value::Array(c) = c else {
                return Err(shape("component is not an array"));
            };
            components.push(SectionComponent::from_array(c)?);
        }
        Ok(Self {
            layout_id: text(a.get("layout_id")).unwrap_or_default(),
            layout_settings: array(a.get("layout_settings"))?,
            components,
            third_party_settings: array(a.get("third_party_settings"))?,
        })
    }

    /// `Section::toArray()`.
    pub fn to_array(&self) -> PhpArray {
        let mut components = PhpArray::new();
        for c in &self.components {
            components.insert(c.uuid.as_str(), Value::Array(c.to_array()));
        }
        let mut a = PhpArray::new();
        a.insert("layout_id", Value::str(&self.layout_id));
        a.insert(
            "layout_settings",
            Value::Array(self.layout_settings.clone()),
        );
        a.insert("components", Value::Array(components));
        a.insert(
            "third_party_settings",
            Value::Array(self.third_party_settings.clone()),
        );
        a
    }

    /// A section from an unserialized PHP value (`O:29:"Drupal\layout_builder\Section"`).
    ///
    /// # Errors
    ///
    /// Another class or shape.
    pub fn from_php(v: &Value) -> Result<Self, SectionError> {
        let Value::Object(o) = v else {
            return Err(shape("not an object"));
        };
        if o.class.as_str() != SECTION_CLASS {
            return Err(shape(format!("unexpected class {}", o.class.as_str())));
        }
        let mut components = Vec::new();
        for (_, c) in array(o.prop("components"))?.iter() {
            let Value::Object(c) = c else {
                return Err(shape("component is not an object"));
            };
            components.push(SectionComponent::from_object(c)?);
        }
        Ok(Self {
            layout_id: text(o.prop("layoutId")).unwrap_or_default(),
            layout_settings: array(o.prop("layoutSettings"))?,
            components,
            third_party_settings: array(o.prop("thirdPartySettings"))?,
        })
    }

    /// The PHP object value of the section.
    pub fn to_php(&self) -> Value {
        let mut components = PhpArray::new();
        for c in &self.components {
            components.insert(c.uuid.as_str(), c.to_object());
        }
        let mut props = PhpArray::new();
        props.insert(protected("components"), Value::Array(components));
        props.insert(protected("layoutId"), Value::str(&self.layout_id));
        props.insert(
            protected("layoutSettings"),
            Value::Array(self.layout_settings.clone()),
        );
        props.insert(
            protected("thirdPartySettings"),
            Value::Array(self.third_party_settings.clone()),
        );
        Value::Object(PhpObject {
            class: ClassName::new(SECTION_CLASS),
            props,
        })
    }

    /// Reads the `layout_section` column: `unserialize()` with the class
    /// allowlist `Section`, `SectionComponent`.
    ///
    /// # Errors
    ///
    /// Invalid data, another class, or another shape.
    pub fn unserialize(bytes: &[u8]) -> Result<Self, SectionError> {
        let opts = UnserializeOptions {
            allowlist: allowlist(),
            ..UnserializeOptions::default()
        };
        Self::from_php(&unserialize_with(bytes, &opts)?)
    }

    /// The `layout_section` column value: PHP `serialize($section)`.
    pub fn serialize(&self) -> Vec<u8> {
        serialize(&self.to_php())
    }

    /// `getComponentsByRegion($region)`: the components of one region sorted
    /// by weight (`uasort`, stable).
    pub fn components_by_region(&self, region: &str) -> Vec<&SectionComponent> {
        let mut list: Vec<&SectionComponent> = self
            .components
            .iter()
            .filter(|c| c.region == region)
            .collect();
        list.sort_by_key(|c| c.weight);
        list
    }

    /// `getThirdPartySetting($provider, $key)`.
    pub fn third_party_setting(&self, provider: &str, key: &str) -> Option<&Value> {
        match self.third_party_settings.get(provider) {
            Some(Value::Array(a)) => a.get(key),
            _ => None,
        }
    }
}

/// The sections of a list in the config array form (`sections` of
/// `third_party_settings.layout_builder`, `navigation.block_layout`).
///
/// # Errors
///
/// A section of the wrong shape.
pub fn sections_from_config(v: Option<&Value>) -> Result<Vec<Section>, SectionError> {
    let mut out = Vec::new();
    if let Some(Value::Array(list)) = v {
        for (_, s) in list.iter() {
            let Value::Array(s) = s else {
                return Err(shape("section is not an array"));
            };
            out.push(Section::from_array(s)?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_other_classes() {
        let bytes = b"O:8:\"stdClass\":0:{}";
        assert!(Section::unserialize(bytes).is_err());
        let nested = b"O:29:\"Drupal\\layout_builder\\Section\":1:{s:13:\"\0*\0components\";a:1:{i:0;O:8:\"stdClass\":0:{}}}";
        assert!(Section::unserialize(nested).is_err());
    }

    #[test]
    fn components_by_region_is_stable() {
        let c = |uuid: &str, region: &str, weight| SectionComponent {
            uuid: uuid.into(),
            region: region.into(),
            configuration: PhpArray::new(),
            weight,
            additional: PhpArray::new(),
        };
        let s = Section {
            layout_id: "layout_onecol".into(),
            layout_settings: PhpArray::new(),
            components: vec![
                c("a", "content", 1),
                c("b", "content", 0),
                c("c", "content", 1),
            ],
            third_party_settings: PhpArray::new(),
        };
        let order: Vec<_> = s
            .components_by_region("content")
            .iter()
            .map(|c| c.uuid.clone())
            .collect();
        assert_eq!(order, ["b", "a", "c"]);
    }
}
