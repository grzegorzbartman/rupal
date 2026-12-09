//! The typed view of one library definition.

use std::cmp::Ordering;
use std::fmt;

use rupal_php_compat::{PhpArray, Value};

/// A library ID `extension/name` (`explode('/', $library, 2)`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LibraryId(String);

impl LibraryId {
    /// Wraps a library ID string.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The full ID.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The extension and the name. Without a `/`, the name is empty (PHP: a
    /// warning and a `NULL` name, which finds no library).
    pub fn split(&self) -> (&str, &str) {
        self.0.split_once('/').unwrap_or((self.0.as_str(), ""))
    }
}

impl fmt::Display for LibraryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for LibraryId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// A PHP number (weights and groups can be int or float).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    /// PHP int.
    Int(i64),
    /// PHP float.
    Float(f64),
}

impl Number {
    /// The number of a PHP value (`0` for non-numbers, as PHP arithmetic
    /// uses for `NULL` and `FALSE`).
    pub fn from_value(v: &Value) -> Self {
        match v {
            Value::Int(i) => Self::Int(*i),
            Value::Float(f) => Self::Float(*f),
            Value::Bool(b) => Self::Int(i64::from(*b)),
            Value::String(s) => {
                let text = String::from_utf8_lossy(s);
                let t = text.trim();
                if let Ok(i) = t.parse::<i64>() {
                    Self::Int(i)
                } else if let Ok(f) = t.parse::<f64>() {
                    Self::Float(f)
                } else {
                    Self::Int(0)
                }
            }
            _ => Self::Int(0),
        }
    }

    /// As a PHP value.
    pub fn to_value(self) -> Value {
        match self {
            Self::Int(i) => Value::Int(i),
            Self::Float(f) => Value::Float(f),
        }
    }

    /// PHP `$a + $b` with an int (`$options['weight'] += CSS_*`).
    pub fn plus(self, b: i64) -> Self {
        match self {
            Self::Int(a) => a
                .checked_add(b)
                .map_or(Self::Float(a as f64 + b as f64), Self::Int),
            Self::Float(a) => Self::Float(a + b as f64),
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Int(i) => i as f64,
            Self::Float(f) => f,
        }
    }

    /// PHP numeric comparison.
    pub fn php_cmp(self, other: Self) -> Ordering {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a.cmp(&b),
            _ => self
                .as_f64()
                .partial_cmp(&other.as_f64())
                .unwrap_or(Ordering::Equal),
        }
    }
}

/// `type` of an asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetKind {
    /// `file`: a path relative to the app root, or a stream wrapper URI.
    File,
    /// `external`: a URL.
    External,
    /// Another value (only hooks set one).
    Other(String),
}

impl AssetKind {
    fn from_value(v: Option<&Value>) -> Self {
        match v.and_then(Value::as_str) {
            None | Some("file") => Self::File,
            Some("external") => Self::External,
            Some(other) => Self::Other(other.to_owned()),
        }
    }

    /// The PHP string.
    pub fn as_str(&self) -> &str {
        match self {
            Self::File => "file",
            Self::External => "external",
            Self::Other(s) => s,
        }
    }
}

/// The options of one CSS, JS or font file of a library, after
/// `buildByExtension()`. All options are kept in [`AssetOptions::options`].
#[derive(Debug, Clone, PartialEq)]
pub struct AssetOptions {
    /// `data`: the path relative to the app root, or the URL.
    pub data: String,
    /// `type`.
    pub kind: AssetKind,
    /// `group`, if set.
    pub group: Option<Number>,
    /// `weight`, if set (CSS: always, with the category weight).
    pub weight: Option<Number>,
    /// All options as PHP has them.
    pub options: PhpArray,
}

impl AssetOptions {
    fn from_value(v: &Value) -> Option<Self> {
        let Value::Array(options) = v else {
            return None;
        };
        let data = match options.get("data") {
            Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
            Some(Value::Int(i)) => i.to_string(),
            _ => String::new(),
        };
        Some(Self {
            data,
            kind: AssetKind::from_value(options.get("type")),
            group: options.get("group").map(Number::from_value),
            weight: options.get("weight").map(Number::from_value),
            options: options.clone(),
        })
    }
}

/// One library definition: the PHP array that `getLibraryByName()` returns
/// and the typed fields that the resolver reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    /// The definition as PHP has it.
    pub definition: PhpArray,
    /// `dependencies`.
    pub dependencies: Vec<LibraryId>,
    /// `css` (flattened, in definition order).
    pub css: Vec<AssetOptions>,
    /// `js`.
    pub js: Vec<AssetOptions>,
    /// `fonts`.
    pub fonts: Vec<AssetOptions>,
    /// `header`: JS in the page header.
    pub header: bool,
    /// `drupalSettings`.
    pub drupal_settings: Option<Value>,
    /// `license`.
    pub license: Value,
    /// `aggregate_target`.
    pub aggregate_target: Value,
    /// `after`: libraries this one is ordered after (when both are loaded).
    pub after: Vec<LibraryId>,
    /// `before`.
    pub before: Vec<LibraryId>,
}

fn id_list(v: Option<&Value>) -> Vec<LibraryId> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| v.as_str().map(LibraryId::from))
            .collect(),
        _ => Vec::new(),
    }
}

fn asset_list(v: Option<&Value>) -> Vec<AssetOptions> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| AssetOptions::from_value(v))
            .collect(),
        _ => Vec::new(),
    }
}

/// PHP `empty()`.
pub(crate) fn php_empty(v: Option<&Value>) -> bool {
    v.is_none_or(|v| !rupal_component::nested_array::php_truthy(v))
}

impl Library {
    /// The typed view of a processed definition.
    pub fn from_definition(definition: PhpArray) -> Self {
        let header = !php_empty(definition.get("header"));
        Self {
            dependencies: id_list(definition.get("dependencies")),
            css: asset_list(definition.get("css")),
            js: asset_list(definition.get("js")),
            fonts: asset_list(definition.get("fonts")),
            header,
            drupal_settings: definition.get("drupalSettings").cloned(),
            license: definition.get("license").cloned().unwrap_or(Value::Null),
            aggregate_target: definition
                .get("aggregate_target")
                .cloned()
                .unwrap_or(Value::Null),
            after: id_list(definition.get("after")),
            before: id_list(definition.get("before")),
            definition,
        }
    }

    /// PHP `empty($definition[$type])` for `css`, `js` or `fonts`.
    pub fn has_assets(&self, asset_type: &str) -> bool {
        !php_empty(self.definition.get(asset_type))
    }
}
