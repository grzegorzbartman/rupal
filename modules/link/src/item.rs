//! The `link` field type: `LinkItem`, `LinkItemInterface`, `LinkTitleVisibility`.

use rupal_entity::plugin::{FieldItem, FieldType};
use rupal_entity::{
    ColumnKind, FieldError, FieldItemType, FieldTypeDefinition, FieldValue, RawItem,
};
use rupal_php_compat::{PhpArray, Value, serialize, unserialize};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};
use std::borrow::Cow;

use rupal_component::url_helper;

use crate::url::{InvalidUri, LinkEnvironment, LinkUrl, Url};

/// The `link_type` field setting (`LinkItemInterface::LINK_*`), a bit set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkType(pub u8);

impl LinkType {
    /// `LINK_INTERNAL = 0x01`
    pub const INTERNAL: LinkType = LinkType(0x01);
    /// `LINK_EXTERNAL = 0x10`
    pub const EXTERNAL: LinkType = LinkType(0x10);
    /// `LINK_GENERIC = 0x11`
    pub const GENERIC: LinkType = LinkType(0x11);

    /// `$link_type & LINK_INTERNAL`
    pub fn allows_internal(self) -> bool {
        self.0 & Self::INTERNAL.0 != 0
    }

    /// `$link_type & LINK_EXTERNAL`
    pub fn allows_external(self) -> bool {
        self.0 & Self::EXTERNAL.0 != 0
    }
}

/// `LinkTitleVisibility` (the `title` field setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTitleVisibility {
    /// 0
    Disabled,
    /// 1
    Optional,
    /// 2
    Required,
}

impl LinkTitleVisibility {
    /// `LinkTitleVisibility::tryFrom((int) $setting)`.
    pub fn try_from_int(n: i64) -> Option<Self> {
        match n {
            0 => Some(Self::Disabled),
            1 => Some(Self::Optional),
            2 => Some(Self::Required),
            _ => None,
        }
    }

    /// The backing integer.
    pub fn value(self) -> i64 {
        match self {
            Self::Disabled => 0,
            Self::Optional => 1,
            Self::Required => 2,
        }
    }

    /// `label()`
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Optional => "Optional",
            Self::Required => "Required",
        }
    }
}

/// Field settings of a `link` field (`LinkItem::defaultFieldSettings()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFieldSettings {
    /// `title`: the raw integer setting (a value outside the enum is possible).
    pub title: i64,
    /// `link_type`
    pub link_type: LinkType,
}

impl Default for LinkFieldSettings {
    fn default() -> Self {
        Self {
            title: LinkTitleVisibility::Optional.value(),
            link_type: LinkType::GENERIC,
        }
    }
}

impl LinkFieldSettings {
    /// The title visibility, if the setting is a valid enum value.
    pub fn title_visibility(&self) -> Option<LinkTitleVisibility> {
        LinkTitleVisibility::try_from_int(self.title)
    }
}

/// The field definition data that link code reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFieldDefinition {
    /// `getLabel()`
    pub label: String,
    /// Field settings.
    pub settings: LinkFieldSettings,
}

/// One value of a `link` field. Registered as the `link` field type plugin
/// (`#[FieldType(id: "link", ...)]`).
#[rupal_plugin::plugin(FieldType, id = "link", definition = FIELD_TYPE)]
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinkItem {
    /// `uri` (varchar 2048). `None` is SQL NULL.
    pub uri: Option<String>,
    /// `title` (varchar 255).
    pub title: Option<String>,
    /// `options` (blob, PHP-serialized array): `query`, `fragment`, `attributes`, ...
    pub options: PhpArray,
}

/// The definition of the `link` field type plugin (`LinkItem` attribute and
/// `schema()` columns).
pub const FIELD_TYPE: FieldTypeDefinition = FieldTypeDefinition {
    label: Cow::Borrowed("Link"),
    description: Cow::Borrowed("A URL or internal path, with optional link text"),
    default_widget: Some("link_default"),
    default_formatter: Some("link"),
    columns: &[
        ("uri", ColumnKind::Str),
        ("title", ColumnKind::Str),
        ("options", ColumnKind::Blob),
    ],
    main_property: "uri",
    ..FieldTypeDefinition::DEFAULT
};

/// `createInstance('link', ['values' => ...])`: an item from stored values.
impl CreatePlugin<FieldType> for LinkItem {
    fn create(args: CreateArgs<'_, FieldType>) -> Result<Self, PluginError> {
        Self::from_raw(&args.configuration).map_err(|e| PluginError::Configuration {
            plugin_id: args.plugin_id.to_string(),
            message: e.to_string(),
        })
    }
}

impl FieldItem for LinkItem {
    fn is_empty(&self) -> bool {
        LinkItem::is_empty(self)
    }

    fn to_raw(&self) -> RawItem {
        FieldItemType::to_raw(self)
    }
}

/// Column definition of `LinkItem::schema()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSchema {
    /// Column name.
    pub name: &'static str,
    /// `description`
    pub description: &'static str,
    /// `type`
    pub sql_type: &'static str,
    /// `length` for varchar.
    pub length: Option<u32>,
    /// `size` for blob.
    pub size: Option<&'static str>,
    /// `serialize`
    pub serialize: bool,
}

/// `LinkItem::schema()['columns']`.
pub const SCHEMA_COLUMNS: [ColumnSchema; 3] = [
    ColumnSchema {
        name: "uri",
        description: "The URI of the link.",
        sql_type: "varchar",
        length: Some(2048),
        size: None,
        serialize: false,
    },
    ColumnSchema {
        name: "title",
        description: "The link text.",
        sql_type: "varchar",
        length: Some(255),
        size: None,
        serialize: false,
    },
    ColumnSchema {
        name: "options",
        description: "Serialized array of options for the link.",
        sql_type: "blob",
        size: Some("big"),
        length: None,
        serialize: true,
    },
];

/// `LinkItem::schema()['indexes']`: `uri` with prefix length 30.
pub const SCHEMA_INDEXES: [(&str, &str, u32); 1] = [("uri", "uri", 30)];

/// Property definitions: name, data type, computed.
pub const PROPERTIES: [(&str, &str, bool); 4] = [
    ("uri", "uri", false),
    ("resolvable_uri", "resolvable_uri", true),
    ("title", "string", false),
    ("options", "map", false),
];

impl LinkItem {
    /// `mainPropertyName()`
    pub const MAIN_PROPERTY: &'static str = "uri";

    /// An item with only a URI (`setValue('https://...')`).
    pub fn from_uri(uri: &str) -> Self {
        Self {
            uri: Some(uri.to_owned()),
            ..Self::default()
        }
    }

    /// `isEmpty()`: the URI is NULL or `''`.
    pub fn is_empty(&self) -> bool {
        self.uri.as_deref().is_none_or(str::is_empty)
    }

    /// `getTitle()`: `$this->title ?: NULL` (PHP: `''` and `'0'` give NULL).
    pub fn get_title(&self) -> Option<&str> {
        self.title.as_deref().filter(|t| !t.is_empty() && *t != "0")
    }

    /// `getUrl()`: `Url::fromUri($this->uri, (array) $this->options)`.
    pub fn get_url(&self, env: &dyn LinkEnvironment) -> Result<Url, InvalidUri> {
        crate::url::from_uri(self.uri.as_deref().unwrap_or_default(), &self.options, env)
    }

    /// `isExternal()`
    pub fn is_external(&self, env: &dyn LinkEnvironment) -> Result<bool, InvalidUri> {
        Ok(self.get_url(env)?.is_external())
    }

    /// The `options` column bytes (`serialize($options)`).
    pub fn options_serialized(&self) -> Vec<u8> {
        serialize(&Value::Array(self.options.clone()))
    }

    /// `options['attributes']`, if it is a non-empty array.
    pub fn attributes(&self) -> Option<&PhpArray> {
        match self.options.get("attributes") {
            Some(Value::Array(a)) if !a.is_empty() => Some(a),
            _ => None,
        }
    }

    /// The computed `resolvable_uri` property (`LinkResolvableUriComputed::getValue()`):
    /// the generated URL of the item.
    pub fn resolvable_uri(&self, env: &dyn LinkEnvironment) -> Result<String, ResolvableError> {
        Ok(self.get_url(env)?.to_url_string(env)?)
    }

    /// `setValue(['resolvable_uri' => $value])` without `uri`:
    /// `LinkResolvableUriComputed::setValue()` generates the URL, then
    /// `LinkItem::onChange('resolvable_uri')` stores its path as `uri` and its
    /// query and fragment as `options`.
    pub fn set_resolvable_uri(
        &mut self,
        value: &str,
        env: &dyn LinkEnvironment,
    ) -> Result<(), ResolvableError> {
        if value.is_empty() || value == "0" {
            return Ok(());
        }
        let generated = resolve(value, env)?;
        if generated.is_empty() || generated == "0" {
            return Ok(());
        }
        let parsed = url_helper::parse(&generated);
        self.uri = Some(internal_if_schemeless(parsed.path.unwrap_or_default()));
        if !parsed.query.is_empty() || !(parsed.fragment.is_empty() || parsed.fragment == "0") {
            let mut options = PhpArray::new();
            options.insert("query", Value::Array(parsed.query));
            options.insert("fragment", Value::str(&parsed.fragment));
            self.options = options;
        }
        Ok(())
    }
}

/// Errors of the computed `resolvable_uri` property.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolvableError {
    /// `Url::fromUri()` failed.
    #[error(transparent)]
    Uri(#[from] InvalidUri),
    /// URL generation failed.
    #[error(transparent)]
    Url(#[from] crate::url::UrlError),
}

fn internal_if_schemeless(path: String) -> String {
    if path.contains(':') {
        path
    } else {
        format!("internal:{path}")
    }
}

/// `LinkResolvableUriComputed::setValue()`: the generated URL of a user value.
fn resolve(value: &str, env: &dyn LinkEnvironment) -> Result<String, ResolvableError> {
    let parsed = url_helper::parse(value);
    let mut options = PhpArray::new();
    options.insert("query", Value::Array(parsed.query));
    options.insert("fragment", Value::str(&parsed.fragment));
    let url: Url = crate::url::from_uri(
        &internal_if_schemeless(parsed.path.unwrap_or_default()),
        &options,
        env,
    )?;
    Ok(url.to_url_string(env)?)
}

impl FieldItemType for LinkItem {
    const FIELD_TYPE: &'static str = "link";

    fn from_raw(raw: &RawItem) -> Result<Self, FieldError> {
        let text = |p: &str| -> Result<Option<String>, FieldError> {
            match raw.get(p) {
                None | Some(FieldValue::Null) => Ok(None),
                Some(FieldValue::Str(s)) => Ok(Some(s.clone())),
                Some(FieldValue::Bytes(b)) => Ok(Some(String::from_utf8_lossy(b).into_owned())),
                Some(FieldValue::Int(_)) => Err(FieldError::Property {
                    property: p.to_owned(),
                    expected: "a string",
                }),
            }
        };
        let options = match raw.get("options") {
            None | Some(FieldValue::Null) => PhpArray::new(),
            Some(FieldValue::Bytes(b)) => parse_options(b)?,
            Some(FieldValue::Str(s)) => parse_options(s.as_bytes())?,
            Some(FieldValue::Int(_)) => {
                return Err(FieldError::Property {
                    property: "options".to_owned(),
                    expected: "a serialized array",
                });
            }
        };
        Ok(Self {
            uri: text("uri")?,
            title: text("title")?,
            options,
        })
    }

    fn to_raw(&self) -> RawItem {
        let opt = |v: &Option<String>| v.clone().map_or(FieldValue::Null, FieldValue::Str);
        RawItem::from([
            ("uri".to_owned(), opt(&self.uri)),
            ("title".to_owned(), opt(&self.title)),
            (
                "options".to_owned(),
                FieldValue::Bytes(self.options_serialized()),
            ),
        ])
    }
}

/// Reads the `options` column: a PHP-serialized array without objects.
fn parse_options(bytes: &[u8]) -> Result<PhpArray, FieldError> {
    match unserialize(bytes) {
        Ok(Value::Array(a)) => Ok(a),
        // PHP: (array) on a scalar or NULL; an unreadable value gives no options.
        Ok(_) => Ok(PhpArray::new()),
        Err(_) => Err(FieldError::Property {
            property: "options".to_owned(),
            expected: "a serialized array",
        }),
    }
}
