//! The entity storage schema handler, shared tables part
//! (`SqlContentEntityStorageSchema::getEntitySchema()` with the
//! `NodeStorageSchema`, `UserStorageSchema` and `PathAliasStorageSchema`
//! overrides): the Schema API arrays of the base, revision, data and revision
//! data tables of a content entity type, in PHP order.
//!
//! The dedicated tables of multi-value base fields (`user__roles`) are the
//! field storage handler's (`rupal_field::schema::dedicated_table_schema`).
//! The installer (`rupal-installer`) creates the tables from these arrays;
//! `crates/rupal-installer/tests/fixtures/schemas.json` is the PHP golden.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::base_field::FieldStorage;
use crate::entity_type::EntityTypeDefinition;
use crate::field_type::{FieldTypeContext, field_type_info};
use crate::table_mapping::{TableMapping, allows_shared_table_storage};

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

fn columns_map(pairs: &[(&str, &str)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, s(v));
    }
    Value::Array(a)
}

fn foreign_key(table: &str, column: &str, foreign: &str) -> Value {
    let mut fk = PhpArray::new();
    fk.insert("table", s(table));
    fk.insert("columns", columns_map(&[(column, foreign)]));
    Value::Array(fk)
}

/// Runs `f` on `$schema[$key]` (an empty array when missing); the key keeps
/// its position.
fn with_sub(schema: &mut PhpArray, key: &str, f: impl FnOnce(&mut PhpArray)) {
    let mut a = match schema.get(key) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    f(&mut a);
    schema.insert(key, Value::Array(a));
}

/// `$schema['fields'][$field][$key] = $value` (creates the levels).
fn set_field_prop(schema: &mut PhpArray, field: &str, key: &str, value: Value) {
    with_sub(schema, "fields", |fields| {
        with_sub(fields, field, |a| a.insert(key, value));
    });
}

/// `$schema += ['fields' => [], 'unique keys' => [], 'indexes' => [], 'foreign keys' => []]`.
fn add_table_defaults(schema: &mut PhpArray) {
    for k in ["fields", "unique keys", "indexes", "foreign keys"] {
        if !schema.contains_key(k) {
            schema.insert(k, Value::Array(PhpArray::new()));
        }
    }
}

/// PHP `array_merge_recursive($a, $b)` for schema arrays: string keys merge
/// recursively (arrays) or become lists (scalars), integer keys append.
fn merge_recursive(a: &mut PhpArray, b: &PhpArray) {
    for (k, v) in b.iter() {
        match k {
            ArrayKey::Int(_) => {
                a.push(v.clone());
            }
            ArrayKey::Str(_) => match (a.get_mut(k.clone()), v) {
                (Some(Value::Array(existing)), Value::Array(new)) => merge_recursive(existing, new),
                (Some(existing), new) => {
                    let mut l = PhpArray::new();
                    match existing.clone() {
                        Value::Array(e) => {
                            for (_, x) in e {
                                l.push(x);
                            }
                        }
                        x => {
                            l.push(x);
                        }
                    }
                    match new {
                        Value::Array(n) => {
                            for (_, x) in n.iter() {
                                l.push(x.clone());
                            }
                        }
                        x => {
                            l.push(x.clone());
                        }
                    }
                    *existing = Value::Array(l);
                }
                (None, new) => a.insert(k.clone(), new.clone()),
            },
        }
    }
}

fn index_name(entity_type: &EntityTypeDefinition, index: &str) -> String {
    format!("{}__{index}", entity_type.id)
}

/// `getFieldSchemaIdentifierName()`.
#[must_use]
pub fn field_schema_identifier_name(
    entity_type_id: &str,
    field: &str,
    key: Option<&str>,
) -> String {
    let real = match key {
        Some(k) => format!("{entity_type_id}_field__{field}__{k}"),
        None => format!("{entity_type_id}_field__{field}"),
    };
    if real.len() > 48 {
        use sha2::Digest;
        let hash = sha2::Sha256::digest(real.as_bytes());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        let et: String = entity_type_id.chars().take(36).collect();
        return format!("{et}__{}", &hex[..10]);
    }
    real
}

fn key_name(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// The field type schema of a storage (`getSchema()`).
fn storage_schema(storage: &FieldStorage) -> PhpArray {
    field_type_info(&storage.field_type).map_or_else(PhpArray::new, |t| {
        t.schema(FieldTypeContext {
            settings: &storage.settings,
            label: None,
        })
    })
}

/// `getFieldSchemaData()` for `indexes` / `unique keys`.
fn field_schema_data(
    entity_type_id: &str,
    field: &str,
    field_schema: &PhpArray,
    columns: &[(String, String)],
    schema_key: &str,
) -> PhpArray {
    let mut data = PhpArray::new();
    let column = |p: &str| {
        columns
            .iter()
            .find(|(prop, _)| prop == p)
            .map_or_else(|| p.to_owned(), |(_, c)| c.clone())
    };
    if let Some(Value::Array(keys)) = field_schema.get(schema_key) {
        for (key, cols) in keys.iter() {
            let real = field_schema_identifier_name(entity_type_id, field, Some(&key_name(key)));
            let mut out = PhpArray::new();
            if let Value::Array(cols) = cols {
                for (_, c) in cols.iter() {
                    match c {
                        Value::Array(pair) => {
                            let mut it = pair.iter().map(|(_, v)| v.clone());
                            let name = it.next().and_then(|v| v.as_str().map(column));
                            let len = it.next().unwrap_or(Value::Null);
                            let mut p = PhpArray::new();
                            p.push(name.map_or(Value::Null, |n| s(&n)));
                            p.push(len);
                            out.push(Value::Array(p));
                        }
                        v => {
                            out.push(v.as_str().map_or(Value::Null, |n| s(&column(n))));
                        }
                    }
                }
            }
            data.insert(real.as_str(), Value::Array(out));
        }
    }
    data
}

/// `getFieldForeignKeys()`.
fn field_foreign_keys(
    entity_type_id: &str,
    field: &str,
    field_schema: &PhpArray,
    columns: &[(String, String)],
) -> PhpArray {
    let mut out = PhpArray::new();
    if let Some(Value::Array(fks)) = field_schema.get("foreign keys") {
        for (specifier, spec) in fks.iter() {
            let real =
                field_schema_identifier_name(entity_type_id, field, Some(&key_name(specifier)));
            let mut new_spec = PhpArray::new();
            if let Some(t) = spec.get("table") {
                new_spec.insert("table", t.clone());
            }
            let mut cols = PhpArray::new();
            if let Some(Value::Array(c)) = spec.get("columns") {
                for (column, referenced) in c.iter() {
                    let prop = key_name(column);
                    let mapped = columns
                        .iter()
                        .find(|(p, _)| *p == prop)
                        .map_or(prop.clone(), |(_, c)| c.clone());
                    cols.insert(mapped.as_str(), referenced.clone());
                }
            }
            new_spec.insert("columns", Value::Array(cols));
            out.insert(real.as_str(), Value::Array(new_spec));
        }
    }
    out
}

/// One storage schema handler: the entity type and its table mapping.
#[derive(Debug)]
pub struct StorageSchema<'a> {
    entity_type: &'a EntityTypeDefinition,
    mapping: &'a TableMapping,
}

impl<'a> StorageSchema<'a> {
    /// The handler of `entity_type` with `mapping`
    /// (`TableMapping::create($entity_type, $storages, '')`).
    #[must_use]
    pub fn new(entity_type: &'a EntityTypeDefinition, mapping: &'a TableMapping) -> Self {
        Self {
            entity_type,
            mapping,
        }
    }

    fn key(&self, k: &str) -> Option<&'static str> {
        self.entity_type.key(k)
    }

    fn initialize_base_table(&self) -> PhpArray {
        let t = self.entity_type;
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            s(&format!("The base table for {} entities.", t.id)),
        );
        schema.insert("primary key", list(&[self.key("id").unwrap_or_default()]));
        schema.insert("indexes", Value::Array(PhpArray::new()));
        schema.insert("foreign keys", Value::Array(PhpArray::new()));
        if let Some(revision) = self.key("revision") {
            with_sub(&mut schema, "unique keys", |a| {
                a.insert(index_name(t, revision).as_str(), list(&[revision]));
            });
            with_sub(&mut schema, "foreign keys", |a| {
                a.insert(
                    format!("{}__revision", t.id).as_str(),
                    foreign_key(t.revision_table.unwrap_or_default(), revision, revision),
                );
            });
        }
        add_table_defaults(&mut schema);
        schema
    }

    fn initialize_revision_table(&self) -> PhpArray {
        let t = self.entity_type;
        let id = self.key("id").unwrap_or_default();
        let revision = self.key("revision").unwrap_or_default();
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            s(&format!("The revision table for {} entities.", t.id)),
        );
        schema.insert("primary key", list(&[revision]));
        schema.insert("indexes", Value::Array(PhpArray::new()));
        let mut fks = PhpArray::new();
        fks.insert(
            format!("{}__revisioned", t.id).as_str(),
            foreign_key(t.base_table, id, id),
        );
        schema.insert("foreign keys", Value::Array(fks));
        with_sub(&mut schema, "indexes", |a| {
            a.insert(index_name(t, id).as_str(), list(&[id]));
        });
        add_table_defaults(&mut schema);
        schema
    }

    fn id_langcode_index(&self) -> PhpArray {
        let mut indexes = PhpArray::new();
        indexes.insert(
            format!("{}__id__default_langcode__langcode", self.entity_type.id).as_str(),
            list(&[
                self.key("id").unwrap_or_default(),
                self.key("default_langcode").unwrap_or_default(),
                self.key("langcode").unwrap_or_default(),
            ]),
        );
        indexes
    }

    fn initialize_data_table(&self) -> PhpArray {
        let t = self.entity_type;
        let id = self.key("id").unwrap_or_default();
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            s(&format!("The data table for {} entities.", t.id)),
        );
        schema.insert(
            "primary key",
            list(&[id, self.key("langcode").unwrap_or_default()]),
        );
        schema.insert("indexes", Value::Array(self.id_langcode_index()));
        let mut fks = PhpArray::new();
        fks.insert(t.id, foreign_key(t.base_table, id, id));
        schema.insert("foreign keys", Value::Array(fks));
        if let Some(revision) = self.key("revision") {
            with_sub(&mut schema, "indexes", |a| {
                a.insert(index_name(t, revision).as_str(), list(&[revision]));
            });
        }
        add_table_defaults(&mut schema);
        schema
    }

    fn initialize_revision_data_table(&self) -> PhpArray {
        let t = self.entity_type;
        let id = self.key("id").unwrap_or_default();
        let revision = self.key("revision").unwrap_or_default();
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            s(&format!("The revision data table for {} entities.", t.id)),
        );
        schema.insert(
            "primary key",
            list(&[revision, self.key("langcode").unwrap_or_default()]),
        );
        schema.insert("indexes", Value::Array(self.id_langcode_index()));
        let mut fks = PhpArray::new();
        fks.insert(t.id, foreign_key(t.base_table, id, id));
        fks.insert(
            format!("{}__revision", t.id).as_str(),
            foreign_key(t.revision_table.unwrap_or_default(), revision, revision),
        );
        schema.insert("foreign keys", Value::Array(fks));
        add_table_defaults(&mut schema);
        schema
    }

    /// `getSharedTableFieldSchema()` with the entity type overrides.
    #[must_use]
    pub fn shared_table_field_schema(&self, storage: &FieldStorage, table: &str) -> PhpArray {
        let t = self.entity_type;
        let columns = self.mapping.column_names(&storage.name);
        let field_schema = storage_schema(storage);
        let field = storage.name.as_str();
        let base_table = t.base_table;
        let revision_table = t.revision_table.unwrap_or_default();
        let mut not_null_keys: Vec<&str> = t
            .keys
            .iter()
            .filter(|(k, _)| *k != "label" && *k != "revision_translation_affected")
            .filter(|(k, _)| !(table == base_table && *k == "revision"))
            .map(|(_, v)| *v)
            .collect();
        not_null_keys.retain(|v| !v.is_empty());
        let mut schema = PhpArray::new();
        let field_columns = field_schema.get("columns").and_then(Value::as_array);
        for (prop, column) in &columns {
            let mut spec = field_columns
                .and_then(|c| c.get(prop.as_str()))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            spec.insert("not null", Value::Bool(not_null_keys.contains(&field)));
            with_sub(&mut schema, "fields", |a| {
                a.insert(column.as_str(), Value::Array(spec));
            });
        }
        let non_empty = |k: &str| {
            field_schema
                .get(k)
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
        };
        if non_empty("indexes") {
            schema.insert(
                "indexes",
                Value::Array(field_schema_data(
                    t.id,
                    field,
                    &field_schema,
                    &columns,
                    "indexes",
                )),
            );
        }
        if non_empty("unique keys") {
            schema.insert(
                "unique keys",
                Value::Array(field_schema_data(
                    t.id,
                    field,
                    &field_schema,
                    &columns,
                    "unique keys",
                )),
            );
        }
        if non_empty("foreign keys") {
            schema.insert(
                "foreign keys",
                Value::Array(field_foreign_keys(t.id, field, &field_schema, &columns)),
            );
        }
        if (table == base_table && Some(field) == self.key("id"))
            || (table == revision_table && Some(field) == self.key("revision"))
        {
            process_identifier_schema(&mut schema, field);
        }
        self.alter_shared_table_field_schema(&mut schema, storage, table);
        schema
    }

    fn add_shared_table_field_index(&self, schema: &mut PhpArray, field: &str, not_null: bool) {
        let real = field_schema_identifier_name(self.entity_type.id, field, None);
        with_sub(schema, "indexes", |a| {
            a.insert(real.as_str(), list(&[field]));
        });
        if not_null {
            set_field_prop(schema, field, "not null", Value::Bool(true));
        }
    }

    /// `NodeStorageSchema` / `UserStorageSchema::getSharedTableFieldSchema()`.
    fn alter_shared_table_field_schema(
        &self,
        schema: &mut PhpArray,
        storage: &FieldStorage,
        table: &str,
    ) {
        let field = storage.name.as_str();
        match (self.entity_type.id, table, field) {
            ("node", "node_revision", "langcode") => {
                self.add_shared_table_field_index(schema, field, true);
            }
            ("node", "node_revision", "revision_uid") => {
                let real = field_schema_identifier_name("node", field, None);
                with_sub(schema, "foreign keys", |a| {
                    a.insert(real.as_str(), foreign_key("users", field, "uid"));
                });
            }
            ("node", "node_field_data", "promote" | "status" | "sticky" | "title") => {
                set_field_prop(schema, field, "not null", Value::Bool(true));
            }
            ("node", "node_field_data", "changed" | "created") => {
                self.add_shared_table_field_index(schema, field, true);
            }
            ("user", "users_field_data", "name") => {
                set_field_prop(schema, field, "not null", Value::Bool(true));
                // UserInterface::USERNAME_MAX_LENGTH
                set_field_prop(schema, field, "length", Value::Int(60));
            }
            ("user", "users_field_data", "mail") => {
                self.add_shared_table_field_index(schema, field, false);
            }
            ("user", "users_field_data", "access" | "created") => {
                self.add_shared_table_field_index(schema, field, true);
            }
            // BlockContentStorageSchema
            ("block_content", "block_content_field_data", "reusable") => {
                self.add_shared_table_field_index(schema, field, false);
            }
            // FileStorageSchema
            ("file", "file_managed", "status" | "changed" | "uri") => {
                self.add_shared_table_field_index(schema, field, true);
            }
            // MenuLinkContentStorageSchema
            ("menu_link_content", "menu_link_content", "rediscover") => {
                self.add_shared_table_field_index(schema, field, true);
            }
            // CommentStorageSchema
            ("comment", "comment_field_data", _) => {
                with_sub(schema, "indexes", |a| {
                    a.remove("comment_field__pid__target_id");
                    a.remove("comment_field__entity_id__target_id");
                });
                if schema
                    .get("indexes")
                    .and_then(Value::as_array)
                    .is_some_and(PhpArray::is_empty)
                {
                    schema.remove("indexes");
                }
                match field {
                    "thread" => set_field_prop(schema, field, "not null", Value::Bool(true)),
                    // Required fields are storage-required.
                    "entity_type" | "field_name" => {
                        set_field_prop(schema, field, "not null", Value::Bool(true));
                    }
                    "created" => self.add_shared_table_field_index(schema, field, true),
                    "uid" => {
                        let real = field_schema_identifier_name("comment", field, None);
                        with_sub(schema, "foreign keys", |a| {
                            a.insert(real.as_str(), foreign_key("users", field, "uid"));
                        });
                    }
                    _ => {}
                }
            }
            // TermStorageSchema
            ("taxonomy_term", "taxonomy_term_field_data", _) => {
                with_sub(schema, "indexes", |a| {
                    a.remove("taxonomy_term_field__vid__target_id");
                    a.remove("taxonomy_term_field__description__format");
                });
                if schema
                    .get("indexes")
                    .and_then(Value::as_array)
                    .is_some_and(PhpArray::is_empty)
                {
                    schema.remove("indexes");
                }
                match field {
                    "weight" => set_field_prop(schema, field, "not null", Value::Bool(true)),
                    "name" => self.add_shared_table_field_index(schema, field, true),
                    _ => {}
                }
            }
            _ => {}
        }
        // FileStorageSchema: NULL is a valid `uid` of a file.
        if self.entity_type.id == "file" && field == "uid" {
            set_field_prop(schema, field, "not null", Value::Bool(false));
        }
    }

    /// `getEntitySchema()`: the shared tables (base, revision, data,
    /// revision data) and their Schema API arrays.
    #[must_use]
    pub fn entity_schema(&self) -> Vec<(String, PhpArray)> {
        let t = self.entity_type;
        let mut tables: Vec<(String, PhpArray)> =
            vec![(t.base_table.to_owned(), self.initialize_base_table())];
        if let Some(r) = t.revision_table.filter(|_| t.revisionable) {
            tables.push((r.to_owned(), self.initialize_revision_table()));
        }
        if let Some(d) = t.data_table.filter(|_| t.translatable) {
            tables.push((d.to_owned(), self.initialize_data_table()));
        }
        if let Some(rd) = t
            .revision_data_table
            .filter(|_| t.translatable && t.revisionable)
        {
            tables.push((rd.to_owned(), self.initialize_revision_data_table()));
        }
        for mapped in self.mapping.tables() {
            if !mapped.extra_columns.is_empty() {
                continue; // dedicated table
            }
            let pos = match tables.iter().position(|(n, _)| *n == mapped.name) {
                Some(p) => p,
                None => {
                    tables.push((mapped.name.clone(), PhpArray::new()));
                    tables.len() - 1
                }
            };
            for field in &mapped.fields {
                let Some(storage) = self.mapping.storage(field) else {
                    continue;
                };
                if allows_shared_table_storage(storage) {
                    let field_schema = self.shared_table_field_schema(storage, &mapped.name);
                    merge_recursive(&mut tables[pos].1, &field_schema);
                }
            }
        }
        let set_not_null = |tables: &mut Vec<(String, PhpArray)>, table: Option<&str>| {
            if let Some(table) = table
                && let Some((_, schema)) = tables.iter_mut().find(|(n, _)| n == table)
            {
                set_field_prop(
                    schema,
                    self.key("default_langcode").unwrap_or_default(),
                    "not null",
                    Value::Bool(true),
                );
            }
        };
        if t.translatable {
            set_not_null(&mut tables, t.data_table);
            if t.revisionable {
                set_not_null(&mut tables, t.revision_data_table);
            }
        }
        if let Some(published) = self.key("published")
            && let Some(storage) = self.mapping.storage(published)
            && !storage.custom_storage
        {
            let id = self.key("id").unwrap_or_default();
            let (key, columns) = match self.key("bundle") {
                Some(bundle) => (format!("{published}_{bundle}"), vec![published, bundle, id]),
                None => (published.to_owned(), vec![published, id]),
            };
            let table = self.field_table_name(published);
            if let Some((_, schema)) = tables.iter_mut().find(|(n, _)| *n == table) {
                with_sub(schema, "indexes", |a| {
                    a.insert(index_name(t, &key).as_str(), list(&columns));
                });
            }
        }
        self.alter_entity_schema(&mut tables);
        tables
    }

    /// `getFieldTableName()`: the data table when the field is there, else
    /// the base table.
    fn field_table_name(&self, field: &str) -> String {
        let t = self.entity_type;
        for candidate in [t.data_table, Some(t.base_table)].into_iter().flatten() {
            if self
                .mapping
                .table(candidate)
                .is_some_and(|m| m.fields.iter().any(|f| f == field))
            {
                return candidate.to_owned();
            }
        }
        t.base_table.to_owned()
    }

    /// The `getEntitySchema()` overrides of the core storage schema classes.
    fn alter_entity_schema(&self, tables: &mut [(String, PhpArray)]) {
        let table = |tables: &mut [(String, PhpArray)], name: &str| -> Option<usize> {
            tables.iter().position(|(n, _)| n == name)
        };
        let add = |schema: &mut PhpArray, key: &str, entries: &[(&str, Value)]| {
            with_sub(schema, key, |a| {
                for (k, v) in entries {
                    if !a.contains_key(*k) {
                        a.insert(*k, v.clone());
                    }
                }
            });
        };
        let mut title_type = PhpArray::new();
        title_type.push(s("title"));
        let mut type4 = PhpArray::new();
        type4.push(s("type"));
        type4.push(Value::Int(4));
        title_type.push(Value::Array(type4));
        match self.entity_type.id {
            "node" => {
                if let Some(i) = table(tables, "node_field_data") {
                    add(
                        &mut tables[i].1,
                        "indexes",
                        &[
                            (
                                "node__frontpage",
                                list(&["promote", "status", "sticky", "created"]),
                            ),
                            ("node__title_type", Value::Array(title_type)),
                        ],
                    );
                }
            }
            "user" => {
                if let Some(i) = table(tables, "users_field_data") {
                    add(
                        &mut tables[i].1,
                        "unique keys",
                        &[("user__name", list(&["name", "langcode"]))],
                    );
                }
            }
            "path_alias" => {
                if let Some(i) = table(tables, "path_alias") {
                    add(
                        &mut tables[i].1,
                        "indexes",
                        &[
                            (
                                "path_alias__alias_langcode_id_status",
                                list(&["alias", "langcode", "id", "status"]),
                            ),
                            (
                                "path_alias__path_langcode_id_status",
                                list(&["path", "langcode", "id", "status"]),
                            ),
                        ],
                    );
                    with_sub(&mut tables[i].1, "indexes", |a| {
                        a.remove("path_alias__status");
                    });
                }
                if let Some(i) = table(tables, "path_alias_revision") {
                    add(
                        &mut tables[i].1,
                        "indexes",
                        &[
                            (
                                "path_alias_revision__alias_langcode_id_status",
                                list(&["alias", "langcode", "id", "status"]),
                            ),
                            (
                                "path_alias_revision__path_langcode_id_status",
                                list(&["path", "langcode", "id", "status"]),
                            ),
                        ],
                    );
                }
            }
            "comment" => {
                if let Some(i) = table(tables, "comment_field_data") {
                    add(
                        &mut tables[i].1,
                        "indexes",
                        &[
                            ("comment__status_pid", list(&["pid", "status"])),
                            (
                                "comment__num_new",
                                list(&[
                                    "entity_id",
                                    "entity_type",
                                    "comment_type",
                                    "status",
                                    "created",
                                    "cid",
                                    "thread",
                                ]),
                            ),
                            (
                                "comment__entity_langcode",
                                list(&[
                                    "entity_id",
                                    "entity_type",
                                    "comment_type",
                                    "default_langcode",
                                ]),
                            ),
                        ],
                    );
                }
            }
            // `ContentModerationStateStorageSchema::getEntitySchema()`.
            "content_moderation_state" => {
                for name in [
                    "content_moderation_state_field_data",
                    "content_moderation_state_field_revision",
                ] {
                    if let Some(i) = table(tables, name) {
                        add(
                            &mut tables[i].1,
                            "unique keys",
                            &[(
                                "content_moderation_state__lookup",
                                list(&[
                                    "content_entity_type_id",
                                    "content_entity_id",
                                    "content_entity_revision_id",
                                    "workflow",
                                    "langcode",
                                ]),
                            )],
                        );
                        add(
                            &mut tables[i].1,
                            "indexes",
                            &[(
                                "content_moderation_state__moderation_state",
                                list(&["moderation_state"]),
                            )],
                        );
                    }
                }
            }
            "taxonomy_term" => {
                if let Some(i) = table(tables, "taxonomy_term_field_data") {
                    add(
                        &mut tables[i].1,
                        "indexes",
                        &[
                            ("taxonomy_term__tree", list(&["vid", "weight", "name"])),
                            ("taxonomy_term__vid_name", list(&["vid", "name"])),
                        ],
                    );
                }
            }
            _ => {}
        }
    }

    /// `TermStorageSchema::getEntitySchema()` adds `taxonomy_index`, which is
    /// not a table of the entity type's table mapping.
    #[must_use]
    pub fn extra_tables(&self) -> Vec<(String, PhpArray)> {
        if self.entity_type.id != "taxonomy_term" {
            return Vec::new();
        }
        let field = |description: &str, extra: &[(&str, Value)]| {
            let mut f = PhpArray::new();
            f.insert("description", s(description));
            f.insert("type", s("int"));
            for (k, v) in extra {
                f.insert(*k, v.clone());
            }
            Value::Array(f)
        };
        let mut fields = PhpArray::new();
        fields.insert(
            "nid",
            field(
                "The {node}.nid this record tracks.",
                &[
                    ("unsigned", Value::Bool(true)),
                    ("not null", Value::Bool(true)),
                    ("default", Value::Int(0)),
                ],
            ),
        );
        fields.insert(
            "tid",
            field(
                "The term ID.",
                &[
                    ("unsigned", Value::Bool(true)),
                    ("not null", Value::Bool(true)),
                    ("default", Value::Int(0)),
                ],
            ),
        );
        fields.insert(
            "status",
            field(
                "Boolean indicating whether the node is published (visible to non-administrators).",
                &[("not null", Value::Bool(true)), ("default", Value::Int(1))],
            ),
        );
        fields.insert(
            "sticky",
            field(
                "Boolean indicating whether the node is sticky.",
                &[
                    ("not null", Value::Bool(false)),
                    ("default", Value::Int(0)),
                    ("size", s("tiny")),
                ],
            ),
        );
        fields.insert(
            "created",
            field(
                "The Unix timestamp when the node was created.",
                &[("not null", Value::Bool(true)), ("default", Value::Int(0))],
            ),
        );
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            s("Maintains denormalized information about node/term relationships."),
        );
        schema.insert("fields", Value::Array(fields));
        schema.insert("primary key", list(&["nid", "tid"]));
        let mut indexes = PhpArray::new();
        indexes.insert("term_node", list(&["tid", "status", "sticky", "created"]));
        schema.insert("indexes", Value::Array(indexes));
        let mut fks = PhpArray::new();
        fks.insert("tracked_node", foreign_key("node", "nid", "nid"));
        fks.insert("term", foreign_key("taxonomy_term_data", "tid", "tid"));
        schema.insert("foreign keys", Value::Array(fks));
        vec![("taxonomy_index".to_owned(), schema)]
    }
}

/// `processIdentifierSchema()`: an `int` ID becomes `serial`, `not null`, no default.
fn process_identifier_schema(schema: &mut PhpArray, key: &str) {
    with_sub(schema, "fields", |fields| {
        if let Some(Value::Array(f)) = fields.get_mut(key) {
            if f.get("type").and_then(Value::as_str) == Some("int") {
                f.insert("type", s("serial"));
            }
            f.insert("not null", Value::Bool(true));
            f.remove("default");
        }
    });
}
