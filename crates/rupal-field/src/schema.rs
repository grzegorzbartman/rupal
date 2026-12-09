//! The field storage schema handler: the Schema API
//! tables of a configurable field storage, like
//! `SqlContentEntityStorageSchema::getDedicatedTableSchema()`, which
//! `onFieldStorageDefinitionCreate()` creates and
//! `onFieldStorageDefinitionDelete()` drops.
//!
//! The result is the Schema API array of each table (`fields`, `primary key`,
//! `indexes`, `unique keys`, `foreign keys`, `description`), in PHP order,
//! ready for `rupal-database`'s schema `create_table()`.

use rupal_database::schema::{
    ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
};
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::table_mapping::{dedicated_column_name, dedicated_table_name};
use rupal_php_compat::{PhpArray, Value};

use crate::definitions::{FieldStorageConfig, key_text};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn s(t: &str) -> Value {
    Value::str(t)
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(s(i));
    }
    Value::Array(a)
}

fn key_is_integer(t: &EntityTypeDefinition, key: &str) -> bool {
    t.key(key)
        .and_then(|k| t.base_field(k))
        .is_some_and(|f| f.field_type == "integer")
}

/// The tables of a new field storage: `(table name, schema)`, the data
/// table first, then the revision table of a revisionable entity type.
#[must_use]
pub fn dedicated_table_schema(
    entity_type: &EntityTypeDefinition,
    storage: &FieldStorageConfig,
) -> Vec<(String, PhpArray)> {
    let entity = entity_type.id;
    let field = &storage.field_name;
    let id_schema = if key_is_integer(entity_type, "id") {
        arr(&[
            ("type", s("int")),
            ("unsigned", Value::Bool(true)),
            ("not null", Value::Bool(true)),
            ("description", s("The entity id this data is attached to")),
        ])
    } else {
        arr(&[
            ("type", s("varchar_ascii")),
            ("length", Value::Int(128)),
            ("not null", Value::Bool(true)),
            ("description", s("The entity id this data is attached to")),
        ])
    };
    let revision_id_schema = if !entity_type.revisionable {
        let mut r = id_schema.clone();
        r.insert(
            "description",
            s("The entity revision id this data is attached to, which for an unversioned entity type is the same as the entity id"),
        );
        r
    } else if key_is_integer(entity_type, "revision") {
        arr(&[
            ("type", s("int")),
            ("unsigned", Value::Bool(true)),
            ("not null", Value::Bool(true)),
            (
                "description",
                s("The entity revision id this data is attached to"),
            ),
        ])
    } else {
        arr(&[
            ("type", s("varchar")),
            ("length", Value::Int(128)),
            ("not null", Value::Bool(true)),
            (
                "description",
                s("The entity revision id this data is attached to"),
            ),
        ])
    };
    let mut fields = arr(&[
        (
            "bundle",
            Value::Array(arr(&[
                ("type", s("varchar_ascii")),
                ("length", Value::Int(128)),
                ("not null", Value::Bool(true)),
                ("default", s("")),
                (
                    "description",
                    s(
                        "The field instance bundle to which this row belongs, used when deleting a field instance",
                    ),
                ),
            ])),
        ),
        (
            "deleted",
            Value::Array(arr(&[
                ("type", s("int")),
                ("size", s("tiny")),
                ("not null", Value::Bool(true)),
                ("default", Value::Int(0)),
                (
                    "description",
                    s("A boolean indicating whether this data item has been deleted"),
                ),
            ])),
        ),
        ("entity_id", Value::Array(id_schema)),
        ("revision_id", Value::Array(revision_id_schema)),
        (
            "langcode",
            Value::Array(arr(&[
                ("type", s("varchar_ascii")),
                ("length", Value::Int(32)),
                ("not null", Value::Bool(true)),
                ("default", s("")),
                ("description", s("The language code for this data item.")),
            ])),
        ),
        (
            "delta",
            Value::Array(arr(&[
                ("type", s("int")),
                ("unsigned", Value::Bool(true)),
                ("not null", Value::Bool(true)),
                (
                    "description",
                    s("The sequence number for this data item, used for multi-value fields"),
                ),
            ])),
        ),
    ]);
    let schema = storage.schema();
    let section = |k: &str| match schema.get(k) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let settings = storage.settings();
    let required: Vec<(String, bool)> =
        (storage.field_type.properties)(rupal_entity::field_type::FieldTypeContext {
            settings: &settings,
            label: None,
        })
        .into_iter()
        .map(|(n, d)| (n, d.required))
        .collect();
    for (column, attributes) in section("columns").iter() {
        let column = key_text(column);
        let mut attributes = match attributes {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        };
        if let Some((_, req)) = required.iter().find(|(n, _)| *n == column) {
            attributes.insert("not null", Value::Bool(*req));
        }
        fields.insert(
            dedicated_column_name(field, &column).as_str(),
            Value::Array(attributes),
        );
    }
    let mut data = arr(&[
        (
            "description",
            s(&format!("Data storage for {entity} field {field}.")),
        ),
        ("fields", Value::Array(fields)),
        (
            "primary key",
            list(&["entity_id", "deleted", "delta", "langcode"]),
        ),
        (
            "indexes",
            Value::Array(arr(&[
                ("bundle", list(&["bundle"])),
                ("revision_id", list(&["revision_id"])),
            ])),
        ),
    ]);
    let column_list = |columns: &Value| {
        let mut out = PhpArray::new();
        if let Value::Array(cs) = columns {
            for (_, c) in cs.iter() {
                match c {
                    Value::Array(pair) => {
                        let mut p = PhpArray::new();
                        p.push(s(&dedicated_column_name(
                            field,
                            pair.get(0).and_then(Value::as_str).unwrap_or_default(),
                        )));
                        p.push(pair.get(1).cloned().unwrap_or(Value::Null));
                        out.push(Value::Array(p));
                    }
                    other => {
                        out.push(s(&dedicated_column_name(
                            field,
                            other.as_str().unwrap_or_default(),
                        )));
                    }
                }
            }
        }
        out
    };
    for key in ["indexes", "unique keys"] {
        let entries = section(key);
        if entries.is_empty() {
            continue;
        }
        let mut target = match data.get(key) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        for (name, columns) in entries.iter() {
            target.insert(
                format!("{field}_{}", key_text(name)).as_str(),
                Value::Array(column_list(columns)),
            );
        }
        data.insert(key, Value::Array(target));
    }
    let foreign = section("foreign keys");
    if !foreign.is_empty() {
        let mut target = PhpArray::new();
        for (name, spec) in foreign.iter() {
            let Value::Array(spec) = spec else { continue };
            let mut columns = PhpArray::new();
            if let Some(Value::Array(cs)) = spec.get("columns") {
                for (c, referenced) in cs.iter() {
                    columns.insert(
                        dedicated_column_name(field, &key_text(c)).as_str(),
                        referenced.clone(),
                    );
                }
            }
            target.insert(
                format!("{field}_{}", key_text(name)).as_str(),
                Value::Array(arr(&[
                    ("table", spec.get("table").cloned().unwrap_or(Value::Null)),
                    ("columns", Value::Array(columns)),
                ])),
            );
        }
        data.insert("foreign keys", Value::Array(target));
    }
    let table = |revision| dedicated_table_name("", entity, field, &storage.uuid, revision);
    let mut out = vec![(table(false), data.clone())];
    if entity_type.revisionable {
        let mut revision = data;
        revision.insert(
            "description",
            s(&format!(
                "Revision archive storage for {entity} field {field}."
            )),
        );
        revision.insert(
            "primary key",
            list(&["entity_id", "revision_id", "deleted", "delta", "langcode"]),
        );
        if let Some(Value::Array(fields)) = revision.get("fields").cloned() {
            let mut fields = fields;
            if let Some(Value::Array(rid)) = fields.get("revision_id").cloned() {
                let mut rid = rid;
                rid.insert("not null", Value::Bool(true));
                rid.insert(
                    "description",
                    s("The entity revision id this data is attached to"),
                );
                fields.insert("revision_id", Value::Array(rid));
            }
            revision.insert("fields", Value::Array(fields));
        }
        out.push((table(true), revision));
    }
    out
}

// Schema API arrays as `rupal-database` table specs (moved here from
// rupal-installer so that field storage creation can run the DDL).

fn bool_of(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::String(s) => !(s.is_empty() || s.as_slice() == b"0"),
        _ => false,
    }
}

fn u32_of(v: &Value) -> Option<u32> {
    match v {
        Value::Int(i) => u32::try_from(*i).ok(),
        Value::String(s) => std::str::from_utf8(s).ok()?.parse().ok(),
        _ => None,
    }
}

fn key_columns(v: &Value) -> Vec<KeyColumn> {
    let mut out = Vec::new();
    if let Value::Array(cols) = v {
        for (_, c) in cols.iter() {
            match c {
                Value::Array(pair) => {
                    let mut it = pair.iter().map(|(_, v)| v);
                    let name = it.next().and_then(Value::as_str).unwrap_or_default();
                    let len = it.next().and_then(u32_of);
                    out.push(KeyColumn {
                        name: name.to_owned(),
                        length: len,
                    });
                }
                v => out.push(KeyColumn::new(v.as_str().unwrap_or_default())),
            }
        }
    }
    out
}

fn named_keys(v: Option<&Value>) -> Vec<(String, Vec<KeyColumn>)> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .map(|(k, c)| (key_text(k), key_columns(c)))
            .collect(),
        _ => Vec::new(),
    }
}

fn field_spec(spec: &PhpArray) -> Result<FieldSpec, String> {
    let mut f = FieldSpec::default();
    for (k, v) in spec.iter() {
        let key = key_text(k);
        match key.as_str() {
            "type" => {
                let name = v.as_str().unwrap_or_default();
                f.type_ = Some(
                    ColumnType::from_name(name)
                        .ok_or_else(|| format!("unknown column type {name:?}"))?,
                );
            }
            "size" => {
                f.size = Some(match v.as_str().unwrap_or_default() {
                    "tiny" => ColumnSize::Tiny,
                    "small" => ColumnSize::Small,
                    "medium" => ColumnSize::Medium,
                    "big" => ColumnSize::Big,
                    _ => ColumnSize::Normal,
                });
            }
            "not null" => f.not_null = Some(bool_of(v)),
            "default" => {
                f.default = Some(match v {
                    Value::Int(i) => DefaultValue::Int(*i),
                    Value::Bool(b) => DefaultValue::Int(i64::from(*b)),
                    Value::Float(x) => DefaultValue::Float(*x),
                    Value::String(s) => DefaultValue::Str(String::from_utf8_lossy(s).into_owned()),
                    _ => DefaultValue::Null,
                });
            }
            "length" => f.length = u32_of(v),
            "unsigned" => f.unsigned = Some(bool_of(v)),
            "precision" => f.precision = u32_of(v),
            "scale" => f.scale = u32_of(v),
            "binary" => f.binary = Some(bool_of(v)),
            "description" => f.description = v.as_str().map(str::to_owned),
            "serialize" => f.serialize = Some(bool_of(v)),
            "mysql_type" => f.mysql_type = v.as_str().map(str::to_owned),
            "pgsql_type" => f.pgsql_type = v.as_str().map(str::to_owned),
            "sqlite_type" => f.sqlite_type = v.as_str().map(str::to_owned),
            _ => {}
        }
    }
    Ok(f)
}

/// A Schema API table array (`hook_schema()` form) as a [`TableSpec`].
///
/// # Errors
///
/// An unknown column type.
pub fn table_spec(schema: &PhpArray) -> Result<TableSpec, String> {
    let mut spec = TableSpec {
        description: schema
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned),
        ..TableSpec::default()
    };
    if let Some(Value::Array(fields)) = schema.get("fields") {
        for (name, f) in fields.iter() {
            let f = f.as_array().cloned().unwrap_or_default();
            spec.fields.push((key_text(name), field_spec(&f)?));
        }
    }
    if let Some(pk) = schema.get("primary key") {
        spec.primary_key = key_columns(pk);
    }
    spec.unique_keys = named_keys(schema.get("unique keys"));
    spec.indexes = named_keys(schema.get("indexes"));
    spec.mysql_engine = schema
        .get("mysql_engine")
        .and_then(Value::as_str)
        .map(str::to_owned);
    spec.mysql_character_set = schema
        .get("mysql_character_set")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(spec)
}
