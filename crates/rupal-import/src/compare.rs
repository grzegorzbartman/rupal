//! Compares the installed definitions of a PHP site
//! ([`crate::definitions`]) and its installed storage schema
//! (`entity.storage_schema.sql`) with what Rupal computes from code and
//! config for the same entity types and fields:
//! `rupal-entity` (content entity types, base fields, table mapping,
//! storage schema), `rupal-config` (config entity types) and `rupal-field`
//! through `rupal-installer` (dedicated tables).
//!
//! A difference means the site's tables were made from other definitions
//! than the ones Rupal uses (a contrib module that alters a base field, an
//! entity type Rupal does not define, an update PHP has not run): Rupal
//! still reads and writes the tables by its own definitions.

use crate::definitions::{
    EntityTypeKind, FieldStorageKind, InstalledDefinition, InstalledEntityType,
    InstalledFieldStorage, php_of,
};
use rupal_entity::base_field::{BaseFieldDefinition, FieldStorage};
use rupal_entity::entity_type::{EntityTypeDefinition, entity_type};
use rupal_entity::field_type::{FieldTypeContext, field_type_info};
use rupal_entity::storage_schema::{StorageSchema, field_schema_identifier_name};
use rupal_entity::table_mapping::{TableMapping, allows_shared_table_storage};
use rupal_php_compat::{PhpArray, Value as Php};
use rupal_typed_data::php::to_json;
use serde::Serialize;
use serde_json::{Value as J, json};
use std::collections::{BTreeMap, BTreeSet};

/// The result of [`compare`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Comparison {
    /// Entity types compared with a Rupal definition.
    pub entity_types: u64,
    /// Field storages compared with a Rupal definition.
    pub field_storages: u64,
    /// `entity.storage_schema.sql` rows compared with Rupal's schema.
    pub schema_rows: u64,
    /// Installed entity types or fields that Rupal does not define (data
    /// kept; Rupal does not serve them).
    pub not_in_rupal: Vec<String>,
    /// Differences (`<item>: <what>: rupal <x>, installed <y>`).
    pub mismatches: Vec<String>,
}

/// Order-insensitive maps, `{}` equal to `[]` (PHP's empty array).
fn norm(v: &J) -> J {
    match v {
        J::Object(m) if m.is_empty() => J::Array(Vec::new()),
        J::Object(m) => {
            let sorted: BTreeMap<&String, J> = m.iter().map(|(k, v)| (k, norm(v))).collect();
            J::Object(sorted.into_iter().map(|(k, v)| (k.clone(), v)).collect())
        }
        J::Array(a) => J::Array(a.iter().map(norm).collect()),
        other => other.clone(),
    }
}

struct Diff<'a> {
    item: String,
    out: &'a mut Vec<String>,
}

impl Diff<'_> {
    fn check(&mut self, what: &str, rupal: &J, installed: &J) {
        let (r, i) = (norm(rupal), norm(installed));
        if r != i {
            let mut paths = Vec::new();
            deep_diff("", &r, &i, &mut paths);
            let shown: Vec<String> = paths.iter().take(4).cloned().collect();
            let more = paths.len().saturating_sub(shown.len());
            self.out.push(format!(
                "{}: {what}: {}{}",
                self.item,
                shown.join("; "),
                if more > 0 {
                    format!(" (+{more} more)")
                } else {
                    String::new()
                }
            ));
        }
    }
}

/// The paths where two normalized values differ, with both values.
fn deep_diff(path: &str, r: &J, i: &J, out: &mut Vec<String>) {
    match (r, i) {
        (J::Object(a), J::Object(b)) => {
            for (k, v) in a {
                let sub = format!("{path}/{k}");
                match b.get(k) {
                    Some(w) => deep_diff(&sub, v, w, out),
                    None => out.push(format!("{sub}: rupal {}, installed missing", short(v))),
                }
            }
            for (k, w) in b {
                if !a.contains_key(k) {
                    out.push(format!("{path}/{k}: rupal missing, installed {}", short(w)));
                }
            }
        }
        _ if r != i => out.push(format!(
            "{}: rupal {}, installed {}",
            if path.is_empty() { "value" } else { path },
            short(r),
            short(i)
        )),
        _ => {}
    }
}

fn short(v: &J) -> String {
    let s = v.to_string();
    if s.chars().count() > 160 {
        format!("{}...", s.chars().take(160).collect::<String>())
    } else {
        s
    }
}

fn pairs(p: &[(&str, &str)]) -> J {
    J::Object(p.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect())
}

fn php(a: &PhpArray) -> J {
    to_json(&Php::Array(a.clone()))
}

/// Generic installed JSON as Rupal's JSON form of the same PHP value (the
/// markup objects become their strings, as `to_json` does not know them).
fn installed_json(v: &J) -> J {
    fn strip(v: &Php) -> Php {
        match v {
            Php::Object(o) => o.prop("string").cloned().unwrap_or(Php::Null),
            Php::Array(a) => {
                let mut out = PhpArray::new();
                for (k, x) in a.iter() {
                    out.insert(k.clone(), strip(x));
                }
                Php::Array(out)
            }
            other => other.clone(),
        }
    }
    to_json(&strip(&php_of(v)))
}

fn compare_content_type(t: &EntityTypeDefinition, i: &InstalledEntityType, out: &mut Vec<String>) {
    let mut d = Diff {
        item: format!("entity type {}", i.id),
        out,
    };
    d.check("provider", &json!(t.provider), &json!(i.provider));
    d.check("label", &json!(t.label), &json!(i.label.as_str()));
    // Rupal lists the keys with the defaults of ContentEntityType; the
    // installed object keeps the empty ones too.
    let installed_keys: serde_json::Map<String, J> = i
        .entity_keys
        .iter()
        .filter(|(_, v)| v.as_str().is_none_or(|s| !s.is_empty()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let rupal_keys: Vec<(&str, &str)> = t
        .keys
        .iter()
        .copied()
        .filter(|(_, v)| !v.is_empty())
        .collect();
    d.check(
        "entity keys",
        &pairs(&rupal_keys),
        &J::Object(installed_keys),
    );
    d.check(
        "revision metadata keys",
        &pairs(t.revision_metadata_keys),
        &i.revision_metadata_keys
            .clone()
            .map_or(J::Array(Vec::new()), J::Object),
    );
    d.check("base table", &json!(t.base_table), &json!(i.base_table));
    d.check("data table", &json!(t.data_table), &json!(i.data_table));
    d.check(
        "revision table",
        &json!(t.revision_table),
        &json!(i.revision_table),
    );
    d.check(
        "revision data table",
        &json!(t.revision_data_table),
        &json!(i.revision_data_table),
    );
    d.check(
        "translatable",
        &json!(t.translatable),
        &json!(i.translatable),
    );
    d.check(
        "revisionable",
        &json!(t.revisionable),
        &json!(i.revisionable()),
    );
    d.check(
        "bundle entity type",
        &json!(t.bundle_entity_type),
        &json!(i.bundle_entity_type),
    );
    d.check(
        "admin permission",
        &json!(t.admin_permission),
        &json!(i.admin_permission),
    );
    d.check(
        "constraints",
        &php(&(t.constraints)()),
        &installed_json(&i.constraints),
    );
}

fn compare_config_type(
    t: &rupal_config::entity::ConfigEntityType,
    i: &InstalledEntityType,
    out: &mut Vec<String>,
) {
    let mut d = Diff {
        item: format!("entity type {}", i.id),
        out,
    };
    d.check("class", &json!(t.class()), &json!(i.class));
    d.check("provider", &json!(t.provider()), &json!(i.provider));
    d.check("label", &json!(t.label()), &json!(i.label.as_str()));
    d.check(
        "config prefix",
        &json!(t.config_prefix().ok()),
        &json!(format!(
            "{}.{}",
            i.provider,
            i.config_prefix.as_deref().unwrap_or(&i.id)
        )),
    );
    // The declared keys must be installed with the same values; the
    // installed object adds the defaults (`uuid`, `langcode`, ...).
    for (k, v) in t.keys() {
        d.check(
            &format!("entity key {k}"),
            &json!(v),
            i.entity_keys.get(k).unwrap_or(&J::Null),
        );
    }
    let export: Vec<J> = t
        .config_export()
        .iter()
        .map(|(k, v)| k.as_ref().map_or_else(|| json!(v), |k| json!({k: v})))
        .collect();
    let installed_export: Vec<J> = match i.config_export.as_ref().map(norm) {
        Some(J::Array(a)) => a,
        Some(J::Object(m)) => m
            .iter()
            .map(|(k, v)| {
                if k.parse::<usize>().is_ok() {
                    v.clone()
                } else {
                    json!({k: v})
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    d.check(
        "config export",
        &J::Array(export),
        &J::Array(installed_export),
    );
}

fn compare_base_field(
    et: &str,
    f: &BaseFieldDefinition,
    i: &InstalledFieldStorage,
    out: &mut Vec<String>,
) {
    let mut d = Diff {
        item: format!("field {et}.{}", i.field_name),
        out,
    };
    d.check("kind", &json!("base"), &json!(i.kind));
    d.check("type", &json!(f.field_type), &json!(i.field_type));
    d.check("provider", &json!(f.provider), &json!(i.provider));
    d.check("cardinality", &json!(f.cardinality), &json!(i.cardinality));
    d.check(
        "translatable",
        &json!(f.translatable),
        &json!(i.translatable),
    );
    d.check(
        "revisionable",
        &json!(f.revisionable),
        &json!(i.is_revisionable()),
    );
    d.check("required", &json!(f.required), &json!(i.required));
    d.check("read-only", &json!(f.read_only), &json!(i.read_only));
    d.check("computed", &json!(f.computed), &json!(i.computed));
    d.check(
        "custom storage",
        &json!(f.custom_storage),
        &json!(i.custom_storage),
    );
    d.check(
        "label",
        &json!(f.label),
        &json!(i.label.as_ref().map(|t| t.as_str())),
    );
    d.check(
        "description",
        &json!(f.description),
        &json!(i.description.as_ref().map(|t| t.as_str())),
    );
    let settings = f.settings();
    d.check("settings", &php(&settings), &installed_json(&i.settings));
    if let (Some(t), Some(schema)) = (f.type_info(), &i.schema) {
        let rupal = t.schema(FieldTypeContext {
            settings: &settings,
            label: f.label.as_deref(),
        });
        d.check("schema", &php(&rupal), &installed_json(schema));
    }
}

fn compare_config_field(i: &InstalledFieldStorage, out: &mut Vec<String>) {
    let d = Diff {
        item: format!("field {}.{}", i.entity_type, i.field_name),
        out,
    };
    if field_type_info(&i.field_type).is_none() {
        d.out.push(format!(
            "{}: type {} is not a Rupal field type",
            d.item, i.field_type
        ));
    }
}

/// The storage of an installed field as `rupal-entity` sees it.
fn storage_of(et: &EntityTypeDefinition, i: &InstalledFieldStorage) -> Option<FieldStorage> {
    match i.kind {
        FieldStorageKind::Base => et
            .base_field(&i.field_name)
            .map(|f| FieldStorage::from_base_field(et.id, &f)),
        FieldStorageKind::Config => {
            let settings = match php_of(&i.settings) {
                Php::Array(a) => a,
                _ => PhpArray::new(),
            };
            Some(FieldStorage::configurable(
                &i.field_name,
                &i.field_type,
                i.cardinality,
                &settings,
                i.uuid.as_deref().unwrap_or_default(),
            ))
        }
    }
}

/// The config array of an installed `FieldStorageConfig` (for
/// `rupal-field`).
fn storage_config(i: &InstalledFieldStorage) -> PhpArray {
    let mut a = PhpArray::new();
    a.insert("uuid", Php::str(i.uuid.as_deref().unwrap_or_default()));
    a.insert("field_name", Php::str(&i.field_name));
    a.insert("entity_type", Php::str(&i.entity_type));
    a.insert("type", Php::str(&i.field_type));
    a.insert("module", Php::str(&i.provider));
    a.insert("settings", php_of(&i.settings));
    a.insert("cardinality", Php::Int(i.cardinality));
    a.insert("translatable", Php::Bool(i.translatable));
    a.insert("indexes", php_of(&i.indexes));
    a.insert("custom_storage", Php::Bool(i.custom_storage));
    for k in ["locked", "persist_with_no_fields"] {
        if let Some(v) = i.other.get(k) {
            a.insert(k, php_of(v));
        }
    }
    a
}

/// `processFieldStorageSchema()`: no `initial`/`initial_from_field`.
fn process_field_schema(tables: &mut [(String, PhpArray)]) {
    for (_, schema) in tables.iter_mut() {
        if let Some(Php::Array(fields)) = schema.get_mut("fields") {
            for (_, spec) in fields.iter_mut() {
                if let Php::Array(spec) = spec {
                    spec.remove("initial");
                    spec.remove("initial_from_field");
                }
            }
        }
    }
}

fn as_object(tables: &[(String, PhpArray)]) -> J {
    J::Object(tables.iter().map(|(n, s)| (n.clone(), php(s))).collect())
}

/// `getEntitySchemaData()`: the table-level keys of the shared tables
/// without the field schema identifiers.
fn entity_schema_data(
    et: &EntityTypeDefinition,
    mapping: &TableMapping,
    schema: &[(String, PhpArray)],
) -> J {
    let mut identifiers = BTreeSet::new();
    for s in mapping.storages() {
        if allows_shared_table_storage(s) {
            identifiers.insert(field_schema_identifier_name(et.id, &s.name, None));
            for c in s.column_names() {
                identifiers.insert(field_schema_identifier_name(et.id, &s.name, Some(&c)));
            }
        }
    }
    let mut out = serde_json::Map::new();
    for (table, t) in schema {
        let mut kept = serde_json::Map::new();
        for (k, v) in t.iter() {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            if matches!(key.as_str(), "description" | "fields" | "foreign keys") {
                continue;
            }
            let mut v = v.clone();
            if matches!(key.as_str(), "indexes" | "unique keys")
                && let Php::Array(a) = &mut v
            {
                a.retain(|k, _| {
                    !identifiers.contains(&String::from_utf8_lossy(&k.to_php_string()).into_owned())
                });
            }
            let empty = match &v {
                Php::Array(a) => a.is_empty(),
                Php::Null | Php::Bool(false) => true,
                Php::String(s) => s.is_empty() || s == b"0",
                Php::Int(0) => true,
                _ => false,
            };
            if !empty {
                kept.insert(key, to_json(&v));
            }
        }
        out.insert(table.clone(), J::Object(kept));
    }
    J::Object(out)
}

fn compare_schema_rows(
    et: &EntityTypeDefinition,
    storages: &[&InstalledFieldStorage],
    rows: &BTreeMap<String, J>,
    c: &mut Comparison,
) {
    let mut mapped = Vec::new();
    for i in storages {
        if let Some(s) = storage_of(et, i) {
            mapped.push(s);
        }
    }
    let mapping = TableMapping::create(et, mapped, "");
    let schema = StorageSchema::new(et, &mapping);
    let mut entity_tables = schema.entity_schema();
    entity_tables.extend(schema.extra_tables());
    let prefix = format!("{}.", et.id);
    for (name, installed) in rows {
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        let rupal = if rest == "entity_schema_data" {
            entity_schema_data(et, &mapping, &entity_tables)
        } else if let Some(field) = rest.strip_prefix("field_schema_data.") {
            let Some(storage) = mapping.storage(field) else {
                c.not_in_rupal
                    .push(format!("storage schema {name}: no Rupal storage {field}"));
                continue;
            };
            let mut tables: Vec<(String, PhpArray)> = Vec::new();
            if allows_shared_table_storage(storage) {
                for t in mapping.tables() {
                    if t.extra_columns.is_empty() && t.fields.iter().any(|f| f == field) {
                        tables.push((
                            t.name.clone(),
                            schema.shared_table_field_schema(storage, &t.name),
                        ));
                    }
                }
            } else if !storage.custom_storage {
                let installed_storage = storages.iter().find(|s| s.field_name == field);
                let result = match installed_storage {
                    Some(s) if s.kind == FieldStorageKind::Config => {
                        rupal_installer::schema::field_storage_tables(
                            et.id,
                            &format!("field.storage.{}.{}", et.id, field),
                            &storage_config(s),
                        )
                    }
                    _ => rupal_installer::schema::entity_type_tables(et).map(|all| {
                        all.into_iter()
                            .filter(|(n, _)| {
                                *n == mapping.dedicated_data_table_name(storage)
                                    || *n == mapping.dedicated_revision_table_name(storage)
                            })
                            .collect()
                    }),
                };
                match result {
                    Ok(t) => tables = t,
                    Err(e) => {
                        c.mismatches.push(format!("storage schema {name}: {e}"));
                        continue;
                    }
                }
            }
            process_field_schema(&mut tables);
            as_object(&tables)
        } else {
            continue;
        };
        c.schema_rows += 1;
        let mut d = Diff {
            item: format!("storage schema {name}"),
            out: &mut c.mismatches,
        };
        d.check("tables", &rupal, installed);
    }
}

/// Compares the installed definitions and the installed storage schema rows
/// (`name => JSON of the PHP array`) with Rupal's.
#[must_use]
pub fn compare(
    definitions: &[(String, InstalledDefinition)],
    schema_rows: &BTreeMap<String, J>,
) -> Comparison {
    let mut c = Comparison::default();
    let mut storages: BTreeMap<&str, Vec<&InstalledFieldStorage>> = BTreeMap::new();
    for (name, def) in definitions {
        match def {
            InstalledDefinition::EntityType(i) => match i.kind {
                EntityTypeKind::Content => match entity_type(&i.id) {
                    Some(t) => {
                        c.entity_types += 1;
                        compare_content_type(t, i, &mut c.mismatches);
                    }
                    None => c.not_in_rupal.push(format!("content entity type {}", i.id)),
                },
                EntityTypeKind::Config => {
                    match rupal_config::entity::core_config_entity_type(&i.id) {
                        Some(t) => {
                            c.entity_types += 1;
                            compare_config_type(&t, i, &mut c.mismatches);
                        }
                        None => c.not_in_rupal.push(format!("config entity type {}", i.id)),
                    }
                }
            },
            InstalledDefinition::FieldStorageDefinitions(list) => {
                let et_id = name.trim_end_matches(".field_storage_definitions");
                let Some(et) = entity_type(et_id) else {
                    continue; // listed with its entity type
                };
                for i in list {
                    storages.entry(et.id).or_default().push(i);
                    match i.kind {
                        FieldStorageKind::Base => match et.base_field(&i.field_name) {
                            Some(f) => {
                                c.field_storages += 1;
                                compare_base_field(et.id, &f, i, &mut c.mismatches);
                            }
                            None => c
                                .not_in_rupal
                                .push(format!("base field {et_id}.{}", i.field_name)),
                        },
                        FieldStorageKind::Config => {
                            c.field_storages += 1;
                            compare_config_field(i, &mut c.mismatches);
                        }
                    }
                }
                let installed: BTreeSet<&str> =
                    list.iter().map(|i| i.field_name.as_str()).collect();
                // getFieldStorageDefinitions() has no computed base fields.
                for f in et.base_field_definitions() {
                    if !f.computed && !installed.contains(f.name.as_str()) {
                        c.mismatches.push(format!(
                            "field {et_id}.{}: a Rupal base field that is not installed",
                            f.name
                        ));
                    }
                }
            }
        }
    }
    for (et_id, list) in &storages {
        if let Some(et) = entity_type(et_id) {
            compare_schema_rows(et, list, schema_rows, &mut c);
        }
    }
    c
}
