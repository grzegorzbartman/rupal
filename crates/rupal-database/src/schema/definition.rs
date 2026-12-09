//! Schema definitions.
//!
//! [`FieldSpec`] and [`TableSpec`] are the array form of `hook_schema()`.
//! [`Column`] and [`Table`] are the value objects of Drupal 12
//! `Database\SchemaDefinition`; [`Table::to_spec`] is `Table::toArray()`.

use crate::{Error, Result};

/// `ColumnType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    /// `char`.
    Char,
    /// `varchar`.
    Varchar,
    /// `varchar_ascii`.
    VarcharAscii,
    /// `text`.
    Text,
    /// `int`.
    Int,
    /// `serial`.
    Serial,
    /// `float`.
    Float,
    /// `numeric`.
    Numeric,
    /// `blob`.
    Blob,
}

impl ColumnType {
    /// The Drupal name (`varchar_ascii`).
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnType::Char => "char",
            ColumnType::Varchar => "varchar",
            ColumnType::VarcharAscii => "varchar_ascii",
            ColumnType::Text => "text",
            ColumnType::Int => "int",
            ColumnType::Serial => "serial",
            ColumnType::Float => "float",
            ColumnType::Numeric => "numeric",
            ColumnType::Blob => "blob",
        }
    }

    /// Parses a Drupal type name.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "char" => ColumnType::Char,
            "varchar" => ColumnType::Varchar,
            "varchar_ascii" => ColumnType::VarcharAscii,
            "text" => ColumnType::Text,
            "int" => ColumnType::Int,
            "serial" => ColumnType::Serial,
            "float" => ColumnType::Float,
            "numeric" => ColumnType::Numeric,
            "blob" => ColumnType::Blob,
            _ => return None,
        })
    }
}

/// `ColumnSize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnSize {
    /// `normal`.
    #[default]
    Normal,
    /// `tiny`.
    Tiny,
    /// `small`.
    Small,
    /// `medium`.
    Medium,
    /// `big`.
    Big,
}

impl ColumnSize {
    /// The Drupal name (`tiny`).
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnSize::Normal => "normal",
            ColumnSize::Tiny => "tiny",
            ColumnSize::Small => "small",
            ColumnSize::Medium => "medium",
            ColumnSize::Big => "big",
        }
    }
}

/// A column default (`StringValue`, `IntValue`, `FloatValue`, `NullValue`).
#[derive(Debug, Clone, PartialEq)]
pub enum DefaultValue {
    /// A string default.
    Str(String),
    /// An integer default.
    Int(i64),
    /// A float default.
    Float(f64),
    /// `NULL`.
    Null,
}

/// A key column: a name and an optional prefix length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyColumn {
    /// The column name.
    pub name: String,
    /// The prefix length (indexes only).
    pub length: Option<u32>,
}

impl KeyColumn {
    /// A full column.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            length: None,
        }
    }

    /// A column prefix of `length` characters.
    pub fn prefix(name: &str, length: u32) -> Self {
        Self {
            name: name.to_owned(),
            length: Some(length),
        }
    }
}

impl From<&str> for KeyColumn {
    fn from(name: &str) -> Self {
        KeyColumn::new(name)
    }
}

impl From<(&str, u32)> for KeyColumn {
    fn from((name, length): (&str, u32)) -> Self {
        KeyColumn::prefix(name, length)
    }
}

/// One field in array form (`hook_schema()` field specification).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FieldSpec {
    /// `type`.
    pub type_: Option<ColumnType>,
    /// `size` (default `normal`).
    pub size: Option<ColumnSize>,
    /// `not null`.
    pub not_null: Option<bool>,
    /// `default`.
    pub default: Option<DefaultValue>,
    /// `length`.
    pub length: Option<u32>,
    /// `unsigned`.
    pub unsigned: Option<bool>,
    /// `precision`.
    pub precision: Option<u32>,
    /// `scale`.
    pub scale: Option<u32>,
    /// `binary`.
    pub binary: Option<bool>,
    /// `description`.
    pub description: Option<String>,
    /// `serialize`.
    pub serialize: Option<bool>,
    /// `mysql_type`, `pgsql_type`, `sqlite_type`.
    pub mysql_type: Option<String>,
    /// `pgsql_type`.
    pub pgsql_type: Option<String>,
    /// `sqlite_type`.
    pub sqlite_type: Option<String>,
    /// `initial`: value for existing rows when the field is added.
    pub initial: Option<crate::Value>,
    /// `initial_from_field`: copy existing rows from this field.
    pub initial_from_field: Option<String>,
}

impl FieldSpec {
    /// A spec with a type.
    pub fn of(type_: ColumnType) -> Self {
        Self {
            type_: Some(type_),
            ..Self::default()
        }
    }

    /// Sets `not null`.
    pub fn not_null(mut self, v: bool) -> Self {
        self.not_null = Some(v);
        self
    }

    /// Sets `default`.
    pub fn default_value(mut self, v: DefaultValue) -> Self {
        self.default = Some(v);
        self
    }

    /// Sets `length`.
    pub fn length(mut self, v: u32) -> Self {
        self.length = Some(v);
        self
    }

    /// Sets `size`.
    pub fn size(mut self, v: ColumnSize) -> Self {
        self.size = Some(v);
        self
    }

    /// Sets `unsigned`.
    pub fn unsigned(mut self, v: bool) -> Self {
        self.unsigned = Some(v);
        self
    }

    /// The size, `normal` if not set.
    pub fn size_or_normal(&self) -> ColumnSize {
        self.size.unwrap_or_default()
    }
}

/// A table in array form (`hook_schema()` table specification).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableSpec {
    /// `description`.
    pub description: Option<String>,
    /// `fields`, in order.
    pub fields: Vec<(String, FieldSpec)>,
    /// `primary key`.
    pub primary_key: Vec<KeyColumn>,
    /// `unique keys`.
    pub unique_keys: Vec<(String, Vec<KeyColumn>)>,
    /// `indexes`.
    pub indexes: Vec<(String, Vec<KeyColumn>)>,
    /// `mysql_engine` (default `InnoDB`).
    pub mysql_engine: Option<String>,
    /// `mysql_character_set` (default `utf8mb4`).
    pub mysql_character_set: Option<String>,
}

impl TableSpec {
    /// The spec of a field.
    pub fn field(&self, name: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|(n, _)| n == name).map(|(_, f)| f)
    }
}

/// A column value object (`SchemaDefinition\Column`).
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    name: String,
    spec: FieldSpec,
}

impl Column {
    fn typed(name: &str, t: ColumnType) -> Self {
        Self {
            name: name.to_owned(),
            spec: FieldSpec::of(t),
        }
    }

    /// `Column::serial()`.
    pub fn serial(name: &str) -> Self {
        Self::typed(name, ColumnType::Serial)
    }
    /// `Column::int()`.
    pub fn int(name: &str) -> Self {
        Self::typed(name, ColumnType::Int)
    }
    /// `Column::varchar()`.
    pub fn varchar(name: &str, length: u32) -> Self {
        Self::typed(name, ColumnType::Varchar).length(length)
    }
    /// `Column::varcharAscii()`.
    pub fn varchar_ascii(name: &str, length: u32) -> Self {
        Self::typed(name, ColumnType::VarcharAscii).length(length)
    }
    /// `Column::char()`.
    pub fn char(name: &str, length: u32) -> Self {
        Self::typed(name, ColumnType::Char).length(length)
    }
    /// `Column::text()`.
    pub fn text(name: &str) -> Self {
        Self::typed(name, ColumnType::Text)
    }
    /// `Column::blob()`.
    pub fn blob(name: &str) -> Self {
        Self::typed(name, ColumnType::Blob)
    }
    /// `Column::float()`.
    pub fn float(name: &str) -> Self {
        Self::typed(name, ColumnType::Float)
    }
    /// `Column::numeric()`.
    pub fn numeric(name: &str, precision: u32, scale: u32) -> Self {
        let mut c = Self::typed(name, ColumnType::Numeric);
        c.spec.precision = Some(precision);
        c.spec.scale = Some(scale);
        c
    }

    /// `size`.
    pub fn size(mut self, size: ColumnSize) -> Self {
        self.spec.size = Some(size);
        self
    }
    /// `notNull`.
    pub fn not_null(mut self, v: bool) -> Self {
        self.spec.not_null = Some(v);
        self
    }
    /// `default`.
    pub fn default_value(mut self, v: DefaultValue) -> Self {
        self.spec.default = Some(v);
        self
    }
    /// `length`.
    pub fn length(mut self, v: u32) -> Self {
        self.spec.length = Some(v);
        self
    }
    /// `unsigned`.
    pub fn unsigned(mut self, v: bool) -> Self {
        self.spec.unsigned = Some(v);
        self
    }
    /// `binary`.
    pub fn binary(mut self, v: bool) -> Self {
        self.spec.binary = Some(v);
        self
    }
    /// `description`.
    pub fn description(mut self, v: &str) -> Self {
        self.spec.description = Some(v.to_owned());
        self
    }
    /// `serialize`.
    pub fn serialize(mut self, v: bool) -> Self {
        self.spec.serialize = Some(v);
        self
    }

    /// The column name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `Column::validate()`.
    pub fn validate(&self) -> Result<()> {
        let s = &self.spec;
        let t = s.type_;
        let err = |m: &str| Err(Error::Schema(format!("Column '{}': {m}", self.name)));
        use ColumnType as T;
        if t == Some(T::Serial) && s.not_null.is_some() {
            return err("serial columns cannot set notNull");
        }
        if s.unsigned.is_some() && !matches!(t, Some(T::Int | T::Float | T::Numeric | T::Serial)) {
            return err("unsigned is only valid for int, float and numeric");
        }
        if s.length.is_some()
            && !matches!(t, Some(T::Char | T::Varchar | T::VarcharAscii | T::Text))
        {
            return err("length is only valid for string types");
        }
        if s.binary.is_some()
            && !matches!(t, Some(T::Char | T::Varchar | T::VarcharAscii | T::Text))
        {
            return err("binary is only valid for string types");
        }
        if (s.precision.is_some() || s.scale.is_some()) && t != Some(T::Numeric) {
            return err("precision and scale are only valid for numeric");
        }
        if s.serialize.is_some() && !matches!(t, Some(T::Text | T::Blob)) {
            return err("serialize is only valid for text and blob");
        }
        if let (Some(t), Some(d)) = (t, &s.default) {
            let ok = match d {
                DefaultValue::Null => t != T::Serial,
                DefaultValue::Str(_) => matches!(
                    t,
                    T::Char | T::Varchar | T::VarcharAscii | T::Text | T::Blob
                ),
                DefaultValue::Int(_) => t == T::Int,
                DefaultValue::Float(_) => matches!(t, T::Float | T::Numeric),
            };
            if !ok {
                return err("invalid default value type");
            }
        }
        if s.not_null == Some(true) && s.default == Some(DefaultValue::Null) {
            return err("a NOT NULL column cannot default to NULL");
        }
        Ok(())
    }

    /// `Column::toArray()`.
    pub fn to_spec(&self) -> FieldSpec {
        let mut s = self.spec.clone();
        if s.type_ == Some(ColumnType::Serial) {
            s.not_null = Some(true);
            s.unsigned = Some(true);
        }
        s
    }
}

/// A table value object (`SchemaDefinition\Table`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// The table name.
    pub name: String,
    /// The description.
    pub description: Option<String>,
    /// The columns.
    pub columns: Vec<Column>,
    /// The primary key (no prefix lengths).
    pub primary_key: Vec<KeyColumn>,
    /// Unique keys (no prefix lengths).
    pub unique_keys: Vec<(String, Vec<KeyColumn>)>,
    /// Indexes.
    pub indexes: Vec<(String, Vec<KeyColumn>)>,
}

impl Table {
    /// A table with a name.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Self::default()
        }
    }

    /// Adds a column.
    pub fn column(mut self, c: Column) -> Self {
        self.columns.push(c);
        self
    }

    /// Sets the description.
    pub fn description(mut self, d: &str) -> Self {
        self.description = Some(d.to_owned());
        self
    }

    /// Sets the primary key.
    pub fn primary_key(mut self, cols: &[&str]) -> Self {
        self.primary_key = cols.iter().map(|c| KeyColumn::new(c)).collect();
        self
    }

    /// Adds a unique key.
    pub fn unique_key(mut self, name: &str, cols: &[&str]) -> Self {
        self.unique_keys.push((
            name.to_owned(),
            cols.iter().map(|c| KeyColumn::new(c)).collect(),
        ));
        self
    }

    /// Adds an index.
    pub fn index(mut self, name: &str, cols: Vec<KeyColumn>) -> Self {
        self.indexes.push((name.to_owned(), cols));
        self
    }

    /// Validates the table and its columns.
    pub fn validate(&self) -> Result<()> {
        for c in &self.columns {
            c.validate()?;
        }
        let lengths = self
            .primary_key
            .iter()
            .chain(self.unique_keys.iter().flat_map(|(_, k)| k))
            .any(|k| k.length.is_some());
        if lengths {
            return Err(Error::Schema(
                "Limited length columns not allowed in this context".into(),
            ));
        }
        Ok(())
    }

    /// `Table::toArray()`.
    pub fn to_spec(&self) -> TableSpec {
        TableSpec {
            description: self.description.clone(),
            fields: self
                .columns
                .iter()
                .map(|c| (c.name.clone(), c.to_spec()))
                .collect(),
            primary_key: self.primary_key.clone(),
            unique_keys: self.unique_keys.clone(),
            indexes: self.indexes.clone(),
            mysql_engine: None,
            mysql_character_set: None,
        }
    }
}
