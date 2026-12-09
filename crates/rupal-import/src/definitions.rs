//! The installed entity and field definitions of a PHP site
//! (`key_value` collection `entity.definitions.installed`): PHP `serialize()` data of six classes, read with an explicit
//! class allowlist (the method of 0065) into typed
//! values.
//!
//! Row names:
//!
//! - `<entity type>.entity_type`: a `ContentEntityType` or
//!   `ConfigEntityType` object ([`InstalledEntityType`]).
//! - `<entity type>.field_storage_definitions`: an array of
//!   `BaseFieldDefinition` (with its `FieldItemDataDefinition`) and
//!   `FieldStorageConfig` objects ([`InstalledFieldStorage`]).
//!
//! Labels and descriptions are strings or `TranslatableMarkup` objects
//! ([`Text`]). Every property of every object lands in a typed field or in
//! an `other` map ("no data loss": nothing is dropped but the
//! `FieldItemDataDefinition::$fieldDefinition` back reference, which is the
//! containing field). PHP property visibility is not kept (all properties
//! of these classes are protected, `FieldStorageConfig::$custom_storage` is
//! public).
//!
//! After the import the rows hold the JSON of [`StoredDefinition`]
//! (Rupal format, one-way); [`decode`] reads both
//! formats.

use rupal_php_compat::{
    ArrayKey, ClassAllowlist, ClassName, PhpArray, PhpObject, UnserializeOptions, Value as Php,
    unserialize_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as J};

/// `Drupal\Core\StringTranslation\TranslatableMarkup`.
pub const TRANSLATABLE_MARKUP: &str = "Drupal\\Core\\StringTranslation\\TranslatableMarkup";
/// `Drupal\Core\Entity\ContentEntityType`.
pub const CONTENT_ENTITY_TYPE: &str = "Drupal\\Core\\Entity\\ContentEntityType";
/// `Drupal\Core\Config\Entity\ConfigEntityType`.
pub const CONFIG_ENTITY_TYPE: &str = "Drupal\\Core\\Config\\Entity\\ConfigEntityType";
/// `Drupal\Core\Field\BaseFieldDefinition`.
pub const BASE_FIELD_DEFINITION: &str = "Drupal\\Core\\Field\\BaseFieldDefinition";
/// `Drupal\Core\Field\TypedData\FieldItemDataDefinition`.
pub const FIELD_ITEM_DATA_DEFINITION: &str =
    "Drupal\\Core\\Field\\TypedData\\FieldItemDataDefinition";
/// `Drupal\field\Entity\FieldStorageConfig`.
pub const FIELD_STORAGE_CONFIG: &str = "Drupal\\field\\Entity\\FieldStorageConfig";

/// The class allowlist of `entity.definitions.installed`. Any other class, at any depth, is an error.
pub const DEFINITION_CLASSES: [&str; 6] = [
    CONTENT_ENTITY_TYPE,
    CONFIG_ENTITY_TYPE,
    BASE_FIELD_DEFINITION,
    FIELD_ITEM_DATA_DEFINITION,
    FIELD_STORAGE_CONFIG,
    TRANSLATABLE_MARKUP,
];

/// The JSON key of a `TranslatableMarkup` object in converted data.
pub const MARKUP_KEY: &str = "@translatable_markup";

/// The version of the JSON format of [`StoredDefinition`].
pub const FORMAT_VERSION: u32 = 1;

/// An error while reading an installed definition.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DefinitionError {
    /// Not PHP data, or a class outside the allowlist.
    #[error("{0}")]
    Unserialize(String),
    /// Invalid JSON of the Rupal format.
    #[error("JSON: {0}")]
    Json(String),
    /// The value does not have the expected shape.
    #[error("{path}: {message}")]
    Shape {
        /// Where (`node.entity_type.label`).
        path: String,
        /// What is wrong.
        message: String,
    },
}

fn shape(path: &str, message: impl Into<String>) -> DefinitionError {
    DefinitionError::Shape {
        path: path.to_owned(),
        message: message.into(),
    }
}

/// A `TranslatableMarkup` object: the untranslated string, its arguments
/// and options (`context`, `langcode`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Markup {
    /// `$string`.
    pub string: String,
    /// `$arguments` (generic JSON).
    pub arguments: J,
    /// `$options` (generic JSON).
    pub options: J,
}

/// A label or description: a plain string or a `TranslatableMarkup`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Text {
    /// A plain string.
    Plain(String),
    /// A `TranslatableMarkup` object (`{"@translatable_markup": {...}}`).
    Translatable {
        /// The markup.
        #[serde(rename = "@translatable_markup")]
        markup: Markup,
    },
}

impl Text {
    /// The untranslated string (`(string)` without a translation).
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Translatable { markup } => &markup.string,
        }
    }
}

/// The class of an installed entity type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityTypeKind {
    /// `ContentEntityType`.
    Content,
    /// `ConfigEntityType`.
    Config,
}

/// An installed entity type (`<id>.entity_type`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledEntityType {
    /// Content or config entity type.
    pub kind: EntityTypeKind,
    /// `$id`.
    pub id: String,
    /// `$class` (the PHP entity class, as data).
    pub class: String,
    /// `$provider`.
    pub provider: String,
    /// `$label`.
    pub label: Text,
    /// `$entity_keys` (key => field name, PHP order).
    pub entity_keys: Map<String, J>,
    /// `$revision_metadata_keys` (content entity types).
    pub revision_metadata_keys: Option<Map<String, J>>,
    /// `$base_table`.
    pub base_table: Option<String>,
    /// `$data_table`.
    pub data_table: Option<String>,
    /// `$revision_table`.
    pub revision_table: Option<String>,
    /// `$revision_data_table`.
    pub revision_data_table: Option<String>,
    /// `$translatable`.
    pub translatable: bool,
    /// `$bundle_entity_type`.
    pub bundle_entity_type: Option<String>,
    /// `$bundle_of`.
    pub bundle_of: Option<String>,
    /// `$admin_permission`.
    pub admin_permission: Option<String>,
    /// `$constraints` (entity level).
    pub constraints: J,
    /// `$handlers` (PHP class names, as data).
    pub handlers: J,
    /// `$links`.
    pub links: J,
    /// `$config_prefix` (config entity types).
    pub config_prefix: Option<String>,
    /// `$config_export` (config entity types).
    pub config_export: Option<J>,
    /// The other properties (generic JSON; `TranslatableMarkup` as
    /// `{"@translatable_markup": ...}`).
    pub other: Map<String, J>,
}

impl InstalledEntityType {
    /// `isRevisionable()`: a non-empty `revision` key.
    #[must_use]
    pub fn revisionable(&self) -> bool {
        self.entity_keys
            .get("revision")
            .and_then(J::as_str)
            .is_some_and(|s| !s.is_empty())
    }
}

/// Base field or configurable field storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldStorageKind {
    /// `BaseFieldDefinition`.
    Base,
    /// `FieldStorageConfig`.
    Config,
}

/// One installed field storage definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledFieldStorage {
    /// Base field or `FieldStorageConfig`.
    pub kind: FieldStorageKind,
    /// `getName()`.
    pub field_name: String,
    /// `getTargetEntityTypeId()`.
    pub entity_type: String,
    /// `getType()`.
    pub field_type: String,
    /// `getProvider()` (base) or `$module` (config).
    pub provider: String,
    /// `getCardinality()` as stored (default 1).
    pub cardinality: i64,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// `isRevisionable()` (always true for a `FieldStorageConfig`).
    pub revisionable: bool,
    /// `isRequired()`.
    pub required: bool,
    /// `isReadOnly()`.
    pub read_only: bool,
    /// `isComputed()`.
    pub computed: bool,
    /// `hasCustomStorage()`.
    pub custom_storage: bool,
    /// The settings: the item definition's settings (base) or `$settings`
    /// (config, as stored).
    pub settings: J,
    /// `getLabel()` (base).
    pub label: Option<Text>,
    /// `getDescription()` (base).
    pub description: Option<Text>,
    /// The stored `getSchema()` (base: `$schema`; config: none).
    pub schema: Option<J>,
    /// `$indexes`.
    pub indexes: J,
    /// `$uuid` (config: `getUniqueStorageIdentifier()`).
    pub uuid: Option<String>,
    /// The other keys of the base field's `$definition` (`display`,
    /// `default_value`, `initial_value`, `constraints`, ...).
    pub definition: Map<String, J>,
    /// The other keys of the item definition (`constraints`, `class`).
    pub item_definition: Map<String, J>,
    /// `$originalEntity` of a `FieldStorageConfig` (the storage as loaded
    /// before the save that installed it), when PHP kept it.
    pub original: Option<Box<InstalledFieldStorage>>,
    /// The other object properties (config: `$langcode`, `$locked`,
    /// `$dependencies`, ...).
    pub other: Map<String, J>,
}

impl InstalledFieldStorage {
    /// `isRevisionable()`: the stored flag, or a multi-value field
    /// (`BaseFieldDefinition::isRevisionable()`).
    #[must_use]
    pub fn is_revisionable(&self) -> bool {
        self.revisionable || self.cardinality == -1 || self.cardinality > 1
    }
}

/// One row of `entity.definitions.installed`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstalledDefinition {
    /// `<id>.entity_type`.
    EntityType(Box<InstalledEntityType>),
    /// `<id>.field_storage_definitions` (in PHP order, keyed by field name).
    FieldStorageDefinitions(Vec<InstalledFieldStorage>),
}

/// The JSON that the import stores in the row (Rupal format).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredDefinition {
    /// [`FORMAT_VERSION`].
    pub rupal_installed_definition: u32,
    /// The definition.
    #[serde(flatten)]
    pub definition: InstalledDefinition,
}

// --- Generic values -------------------------------------------------------

fn markup_of(o: &PhpObject, path: &str) -> Result<Markup, DefinitionError> {
    let string = match o.prop("string") {
        Some(Php::String(b)) => utf8(b, path)?,
        _ => return Err(shape(path, "TranslatableMarkup without a string")),
    };
    Ok(Markup {
        string,
        arguments: generic(o.prop("arguments").unwrap_or(&Php::Null), path)?,
        options: generic(o.prop("options").unwrap_or(&Php::Null), path)?,
    })
}

fn utf8(b: &[u8], path: &str) -> Result<String, DefinitionError> {
    String::from_utf8(b.to_vec()).map_err(|_| shape(path, "a string is not UTF-8"))
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| matches!(k, ArrayKey::Int(n) if usize::try_from(*n) == Ok(i)))
}

/// A PHP value of the allowlisted data as JSON: lists for arrays with keys
/// 0..n-1, objects for other arrays, `{"@translatable_markup": ...}` for
/// markup. Checked lossless: [`php_of`] gives back the same PHP value.
///
/// # Errors
///
/// An object of another class, a reference, a non-UTF-8 string, a
/// non-finite float, or a value whose JSON form is not lossless.
pub fn generic(v: &Php, path: &str) -> Result<J, DefinitionError> {
    let j = generic_unchecked(v, path)?;
    if php_of(&j) != *v {
        return Err(shape(path, "no lossless JSON form"));
    }
    Ok(j)
}

fn generic_unchecked(v: &Php, path: &str) -> Result<J, DefinitionError> {
    Ok(match v {
        Php::Null => J::Null,
        Php::Bool(b) => J::Bool(*b),
        Php::Int(i) => J::from(*i),
        Php::Float(f) => J::Number(
            serde_json::Number::from_f64(*f).ok_or_else(|| shape(path, "a non-finite float"))?,
        ),
        Php::String(b) => J::String(utf8(b, path)?),
        Php::Array(a) => {
            if is_list(a) {
                J::Array(
                    a.iter()
                        .map(|(_, x)| generic_unchecked(x, path))
                        .collect::<Result<_, _>>()?,
                )
            } else {
                let mut m = Map::new();
                for (k, x) in a.iter() {
                    let key = utf8(&k.to_php_string(), path)?;
                    let sub = format!("{path}.{key}");
                    m.insert(key, generic_unchecked(x, &sub)?);
                }
                J::Object(m)
            }
        }
        Php::Object(o) if o.class.as_str() == TRANSLATABLE_MARKUP => {
            let m = markup_of(o, path)?;
            let mut inner = Map::new();
            inner.insert("string".into(), J::String(m.string));
            inner.insert("arguments".into(), m.arguments);
            inner.insert("options".into(), m.options);
            let mut outer = Map::new();
            outer.insert(MARKUP_KEY.into(), J::Object(inner));
            J::Object(outer)
        }
        Php::Object(o) => {
            return Err(shape(
                path,
                format!("unexpected object of class {}", o.class.as_str()),
            ));
        }
        Php::Reference(_) | Php::ObjectReference(_) => {
            return Err(shape(path, "unexpected PHP reference"));
        }
        Php::Custom { class, .. } | Php::Enum { class, .. } => {
            return Err(shape(
                path,
                format!("unexpected value of class {}", class.as_str()),
            ));
        }
    })
}

fn protected(name: &str) -> ArrayKey {
    let mut k = b"\0*\0".to_vec();
    k.extend_from_slice(name.as_bytes());
    ArrayKey::Str(k)
}

/// The PHP value of generic JSON (the inverse of [`generic`]):
/// `json_decode($json, TRUE)` with the markup objects made again.
#[must_use]
pub fn php_of(j: &J) -> Php {
    match j {
        J::Object(m) if m.len() == 1 && m.contains_key(MARKUP_KEY) => {
            let inner = m.get(MARKUP_KEY).cloned().unwrap_or(J::Null);
            let mut props = PhpArray::new();
            props.insert(
                protected("string"),
                Php::str(inner.get("string").and_then(J::as_str).unwrap_or_default()),
            );
            props.insert(
                protected("arguments"),
                php_of(inner.get("arguments").unwrap_or(&J::Null)),
            );
            props.insert(
                protected("options"),
                php_of(inner.get("options").unwrap_or(&J::Null)),
            );
            Php::Object(PhpObject {
                class: ClassName::new(TRANSLATABLE_MARKUP),
                props,
            })
        }
        J::Array(items) => {
            let mut out = PhpArray::new();
            for v in items {
                out.push(php_of(v));
            }
            Php::Array(out)
        }
        J::Object(m) => {
            let mut out = PhpArray::new();
            for (k, v) in m {
                out.insert(ArrayKey::php(k.as_bytes()), php_of(v));
            }
            Php::Array(out)
        }
        other => rupal_keyvalue::json_to_php(other),
    }
}

// --- Object properties ----------------------------------------------------

/// The properties of an object by unmangled name; consumed ones are removed
/// so that the rest goes to `other`.
struct Props {
    path: String,
    props: Vec<(String, Php)>,
}

impl Props {
    fn of(o: &PhpObject, path: &str) -> Result<Self, DefinitionError> {
        let mut props = Vec::with_capacity(o.props.len());
        for (k, v) in o.props.iter() {
            let ArrayKey::Str(raw) = k else {
                return Err(shape(path, "an integer property name"));
            };
            let name = match raw.first() {
                Some(0) => raw[1..]
                    .iter()
                    .position(|b| *b == 0)
                    .map_or(&raw[..], |p| &raw[p + 2..]),
                _ => &raw[..],
            };
            props.push((utf8(name, path)?, v.clone()));
        }
        Ok(Self {
            path: path.to_owned(),
            props,
        })
    }

    fn sub(&self, name: &str) -> String {
        format!("{}.{name}", self.path)
    }

    fn take(&mut self, name: &str) -> Option<Php> {
        let pos = self.props.iter().position(|(k, _)| k == name)?;
        Some(self.props.remove(pos).1)
    }

    fn string(&mut self, name: &str) -> Result<String, DefinitionError> {
        self.opt_string(name)?
            .ok_or_else(|| shape(&self.sub(name), "missing or NULL"))
    }

    fn opt_string(&mut self, name: &str) -> Result<Option<String>, DefinitionError> {
        let path = self.sub(name);
        match self.take(name) {
            None | Some(Php::Null) => Ok(None),
            Some(Php::String(b)) => utf8(&b, &path).map(Some),
            Some(_) => Err(shape(&path, "not a string")),
        }
    }

    fn boolean(&mut self, name: &str, default: bool) -> Result<bool, DefinitionError> {
        let path = self.sub(name);
        match self.take(name) {
            None | Some(Php::Null) => Ok(default),
            Some(Php::Bool(b)) => Ok(b),
            Some(_) => Err(shape(&path, "not a boolean")),
        }
    }

    fn generic(&mut self, name: &str) -> Result<J, DefinitionError> {
        let path = self.sub(name);
        self.take(name).map_or(Ok(J::Null), |v| generic(&v, &path))
    }

    fn map(&mut self, name: &str) -> Result<Map<String, J>, DefinitionError> {
        let path = self.sub(name);
        match self.generic(name)? {
            J::Object(m) => Ok(m),
            J::Array(a) if a.is_empty() => Ok(Map::new()),
            _ => Err(shape(&path, "not a keyed array")),
        }
    }

    fn opt_map(&mut self, name: &str) -> Result<Option<Map<String, J>>, DefinitionError> {
        if self.props.iter().any(|(k, _)| k == name) {
            self.map(name).map(Some)
        } else {
            Ok(None)
        }
    }

    fn text(&mut self, name: &str) -> Result<Option<Text>, DefinitionError> {
        let path = self.sub(name);
        match self.take(name) {
            None | Some(Php::Null) => Ok(None),
            Some(v) => text_of(&v, &path).map(Some),
        }
    }

    fn rest(self) -> Result<Map<String, J>, DefinitionError> {
        let mut m = Map::new();
        for (k, v) in self.props {
            let path = format!("{}.{k}", self.path);
            m.insert(k, generic(&v, &path)?);
        }
        Ok(m)
    }
}

fn text_of(v: &Php, path: &str) -> Result<Text, DefinitionError> {
    match v {
        Php::String(b) => utf8(b, path).map(Text::Plain),
        Php::Object(o) if o.class.as_str() == TRANSLATABLE_MARKUP => Ok(Text::Translatable {
            markup: markup_of(o, path)?,
        }),
        _ => Err(shape(path, "not a string or TranslatableMarkup")),
    }
}

/// The keys of a PHP array (a `$definition`) as a property list.
fn array_props(a: &PhpArray, path: &str) -> Result<Props, DefinitionError> {
    let mut props = Vec::with_capacity(a.len());
    for (k, v) in a.iter() {
        props.push((utf8(&k.to_php_string(), path)?, v.clone()));
    }
    Ok(Props {
        path: path.to_owned(),
        props,
    })
}

// --- Parsing ---------------------------------------------------------------

fn entity_type(o: &PhpObject, path: &str) -> Result<InstalledEntityType, DefinitionError> {
    let kind = match o.class.as_str() {
        CONTENT_ENTITY_TYPE => EntityTypeKind::Content,
        CONFIG_ENTITY_TYPE => EntityTypeKind::Config,
        c => return Err(shape(path, format!("{c} is not an entity type class"))),
    };
    let mut p = Props::of(o, path)?;
    Ok(InstalledEntityType {
        kind,
        id: p.string("id")?,
        class: p.string("class")?,
        provider: p.string("provider")?,
        label: p
            .text("label")?
            .ok_or_else(|| shape(&format!("{path}.label"), "missing"))?,
        entity_keys: p.map("entity_keys")?,
        revision_metadata_keys: p.opt_map("revision_metadata_keys")?,
        base_table: p.opt_string("base_table")?,
        data_table: p.opt_string("data_table")?,
        revision_table: p.opt_string("revision_table")?,
        revision_data_table: p.opt_string("revision_data_table")?,
        translatable: p.boolean("translatable", false)?,
        bundle_entity_type: p.opt_string("bundle_entity_type")?,
        bundle_of: p.opt_string("bundle_of")?,
        admin_permission: p.opt_string("admin_permission")?,
        constraints: p.generic("constraints")?,
        handlers: p.generic("handlers")?,
        links: p.generic("links")?,
        config_prefix: p.opt_string("config_prefix")?,
        config_export: match kind {
            EntityTypeKind::Config => Some(p.generic("config_export")?),
            EntityTypeKind::Content => None,
        },
        other: p.rest()?,
    })
}

fn base_field(o: &PhpObject, path: &str) -> Result<InstalledFieldStorage, DefinitionError> {
    let mut p = Props::of(o, path)?;
    let field_type = p.string("type")?;
    let Some(Php::Array(definition)) = p.take("definition") else {
        return Err(shape(&p.sub("definition"), "missing or not an array"));
    };
    let mut d = array_props(&definition, &p.sub("definition"))?;
    // The item definition: type and settings, its back reference to this
    // field is dropped (it is the containing object).
    let item_path = p.sub("itemDefinition");
    let Some(Php::Object(item)) = p.take("itemDefinition") else {
        return Err(shape(&item_path, "missing or not an object"));
    };
    if item.class.as_str() != FIELD_ITEM_DATA_DEFINITION {
        return Err(shape(
            &item_path,
            format!("{} is not FieldItemDataDefinition", item.class.as_str()),
        ));
    }
    let mut ip = Props::of(&item, &item_path)?;
    match ip.take("fieldDefinition") {
        Some(Php::ObjectReference(_)) => {}
        _ => {
            return Err(shape(
                &ip.sub("fieldDefinition"),
                "not the back reference to the field",
            ));
        }
    }
    let Some(Php::Array(item_def)) = ip.take("definition") else {
        return Err(shape(&ip.sub("definition"), "missing or not an array"));
    };
    let item_rest = ip.rest()?;
    if !item_rest.is_empty() {
        return Err(shape(
            &item_path,
            format!(
                "unexpected properties {:?}",
                item_rest.keys().collect::<Vec<_>>()
            ),
        ));
    }
    let mut idp = array_props(&item_def, &format!("{item_path}.definition"))?;
    let item_type = idp.string("type")?;
    if item_type != format!("field_item:{field_type}") {
        return Err(shape(
            &item_path,
            format!("item type {item_type} is not field_item:{field_type}"),
        ));
    }
    let settings = idp.generic("settings")?;
    let path_d = d.path.clone();
    let cardinality = match d.take("cardinality") {
        None | Some(Php::Null) => 1,
        Some(Php::Int(n)) => n,
        Some(_) => return Err(shape(&format!("{path_d}.cardinality"), "not an integer")),
    };
    Ok(InstalledFieldStorage {
        kind: FieldStorageKind::Base,
        field_name: d.string("field_name")?,
        entity_type: d.string("entity_type")?,
        provider: d.string("provider")?,
        cardinality,
        translatable: d.boolean("translatable", false)?,
        revisionable: d.boolean("revisionable", false)?,
        required: d.boolean("required", false)?,
        read_only: d.boolean("read-only", false)?,
        computed: d.boolean("computed", false)?,
        custom_storage: d.boolean("custom_storage", false)?,
        label: d.text("label")?,
        description: d.text("description")?,
        settings,
        schema: Some(p.generic("schema")?),
        indexes: p.generic("indexes")?,
        uuid: None,
        definition: d.rest()?,
        item_definition: idp.rest()?,
        original: None,
        other: p.rest()?,
        field_type,
    })
}

fn field_storage_config(
    o: &PhpObject,
    path: &str,
) -> Result<InstalledFieldStorage, DefinitionError> {
    let mut p = Props::of(o, path)?;
    let original_path = p.sub("originalEntity");
    let original = match p.take("originalEntity") {
        None | Some(Php::Null) => None,
        Some(Php::Object(orig)) if orig.class.as_str() == FIELD_STORAGE_CONFIG => {
            Some(Box::new(field_storage_config(&orig, &original_path)?))
        }
        Some(_) => return Err(shape(&original_path, "not a FieldStorageConfig")),
    };
    let path_c = p.sub("cardinality");
    let cardinality = match p.take("cardinality") {
        None | Some(Php::Null) => 1,
        Some(Php::Int(n)) => n,
        Some(_) => return Err(shape(&path_c, "not an integer")),
    };
    Ok(InstalledFieldStorage {
        kind: FieldStorageKind::Config,
        field_name: p.string("field_name")?,
        entity_type: p.string("entity_type")?,
        field_type: p.string("type")?,
        provider: p.string("module")?,
        cardinality,
        translatable: p.boolean("translatable", true)?,
        revisionable: true,
        required: false,
        read_only: false,
        computed: false,
        custom_storage: p.boolean("custom_storage", false)?,
        settings: p.generic("settings")?,
        label: None,
        description: None,
        schema: None,
        indexes: p.generic("indexes")?,
        uuid: p.opt_string("uuid")?,
        definition: Map::new(),
        item_definition: Map::new(),
        original,
        other: p.rest()?,
    })
}

/// Parses one `entity.definitions.installed` row in PHP format with the
/// class allowlist [`DEFINITION_CLASSES`].
///
/// # Errors
///
/// Not PHP data, a class outside the allowlist, an unknown row name or an
/// unexpected shape.
pub fn parse_php(name: &str, bytes: &[u8]) -> Result<InstalledDefinition, DefinitionError> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(DEFINITION_CLASSES),
        ..UnserializeOptions::default()
    };
    let value =
        unserialize_with(bytes, &opts).map_err(|e| DefinitionError::Unserialize(e.to_string()))?;
    if name.ends_with(".entity_type") {
        let Php::Object(o) = &value else {
            return Err(shape(name, "not an object"));
        };
        return entity_type(o, name).map(|t| InstalledDefinition::EntityType(Box::new(t)));
    }
    if name.ends_with(".field_storage_definitions") {
        let Php::Array(a) = &value else {
            return Err(shape(name, "not an array"));
        };
        let mut out = Vec::with_capacity(a.len());
        for (k, v) in a.iter() {
            let key = utf8(&k.to_php_string(), name)?;
            let path = format!("{name}.{key}");
            let storage = match v {
                Php::Object(o) if o.class.as_str() == BASE_FIELD_DEFINITION => {
                    base_field(o, &path)?
                }
                Php::Object(o) if o.class.as_str() == FIELD_STORAGE_CONFIG => {
                    field_storage_config(o, &path)?
                }
                _ => return Err(shape(&path, "not a field storage definition object")),
            };
            if storage.field_name != key {
                return Err(shape(&path, "the key is not the field name"));
            }
            out.push(storage);
        }
        return Ok(InstalledDefinition::FieldStorageDefinitions(out));
    }
    Err(shape(name, "unknown row name"))
}

/// Reads one row in either format (the Rupal JSON of an imported site, or
/// PHP data).
///
/// # Errors
///
/// See [`parse_php`]; invalid JSON of the Rupal format.
pub fn decode(name: &str, bytes: &[u8]) -> Result<InstalledDefinition, DefinitionError> {
    if bytes.first() == Some(&b'{') {
        let stored: StoredDefinition =
            serde_json::from_slice(bytes).map_err(|e| DefinitionError::Json(e.to_string()))?;
        if stored.rupal_installed_definition != FORMAT_VERSION {
            return Err(DefinitionError::Json(format!(
                "unknown format version {}",
                stored.rupal_installed_definition
            )));
        }
        return Ok(stored.definition);
    }
    parse_php(name, bytes)
}

/// The Rupal JSON of a PHP row, checked: reading the JSON gives the same
/// typed value as reading the PHP data.
///
/// # Errors
///
/// The row does not parse, or the JSON does not read back equal.
pub fn convert(name: &str, bytes: &[u8]) -> Result<Vec<u8>, DefinitionError> {
    let definition = parse_php(name, bytes)?;
    let out = serde_json::to_vec(&StoredDefinition {
        rupal_installed_definition: FORMAT_VERSION,
        definition: definition.clone(),
    })
    .map_err(|e| DefinitionError::Json(e.to_string()))?;
    if decode(name, &out)? != definition {
        return Err(shape(name, "the JSON does not read back equal"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markup(s: &str) -> String {
        format!(
            "O:48:\"{TRANSLATABLE_MARKUP}\":3:{{s:9:\"\0*\0string\";s:{}:\"{s}\";s:12:\"\0*\0arguments\";a:0:{{}}s:10:\"\0*\0options\";a:0:{{}}}}",
            s.len()
        )
    }

    #[test]
    fn generic_round_trip_and_markup() {
        let bytes = format!("a:2:{{s:1:\"a\";{}i:3;a:1:{{i:0;b:1;}}}}", markup("Hi"));
        let v = unserialize_with(
            bytes.as_bytes(),
            &UnserializeOptions {
                allowlist: ClassAllowlist::new(DEFINITION_CLASSES),
                ..UnserializeOptions::default()
            },
        )
        .unwrap();
        let j = generic(&v, "x").unwrap();
        assert_eq!(
            j,
            serde_json::json!({"a": {"@translatable_markup": {"string": "Hi", "arguments": [], "options": []}}, "3": [true]})
        );
        assert_eq!(php_of(&j), v);
        let t: Text = serde_json::from_value(j["a"].clone()).unwrap();
        assert_eq!(t.as_str(), "Hi");
        assert_eq!(
            serde_json::to_value(Text::Plain("x".into())).unwrap(),
            J::String("x".into())
        );
    }

    #[test]
    fn other_classes_are_refused() {
        let err = parse_php("x.entity_type", b"O:8:\"stdClass\":0:{}").unwrap_err();
        assert!(matches!(err, DefinitionError::Unserialize(_)), "{err}");
        let nested = format!(
            "a:1:{{s:1:\"f\";O:{}:\"{FIELD_STORAGE_CONFIG}\":1:{{s:1:\"x\";O:8:\"stdClass\":0:{{}}}}}}",
            FIELD_STORAGE_CONFIG.len()
        );
        let err = parse_php("x.field_storage_definitions", nested.as_bytes()).unwrap_err();
        assert!(matches!(err, DefinitionError::Unserialize(_)), "{err}");
        let err = parse_php("x.other", b"a:0:{}").unwrap_err();
        assert!(err.to_string().contains("unknown row name"), "{err}");
    }

    #[test]
    fn non_utf8_and_floats() {
        assert!(generic(&Php::String(vec![0xff]), "x").is_err());
        assert!(generic(&Php::Float(f64::NAN), "x").is_err());
        assert_eq!(
            generic(&Php::Float(1.5), "x").unwrap(),
            serde_json::json!(1.5)
        );
    }
}
