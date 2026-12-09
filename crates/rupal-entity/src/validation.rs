//! Entity validation (`ContentEntityBase::validate()`): the `entity:*` typed
//! data (`EntityAdapter`), the entity and field constraints of node, user and
//! taxonomy term, and a database-backed [`ValidationEnvironment`].
//!
//! The validator itself is synchronous, so [`EntityValidationEnvironment::prepare`]
//! reads everything the constraints can ask for (reference targets, unique
//! values, stored values, text formats) from the database first.
//!
//! Golden data: `tests/fixtures/save/validation.mysql.json` (74 cases from
//! PHP `$entity->validate()`), test `tests/live_validate.rs`.

use std::collections::BTreeMap;

use rupal_database::{Args, Value as DbValue};
use rupal_php_compat::{ArrayKey, PhpArray, Value, unserialize};
use rupal_typed_data::{
    DataDefinition, ExecutionContext, Name, TypedData, TypedDataManager, ValidationEnvironment,
    ValidationError, ValidationReport, validate,
};

use crate::base_field::BaseFieldDefinition;
use crate::entity_type::entity_type;
use crate::field_type::field_type_info;
use crate::save::ContentEntity;
use crate::sql::{SqlContentEntityStorage, SqlStorageError};

/// The config name prefix of the config entity types that content
/// references point to (`<provider>.<config_prefix>.`).
fn config_prefix(entity_type: &str) -> Option<&'static str> {
    Some(match entity_type {
        "node_type" => "node.type.",
        "taxonomy_vocabulary" => "taxonomy.vocabulary.",
        "user_role" => "user.role.",
        "filter_format" => "filter.format.",
        "block_content_type" => "block_content.type.",
        "menu" => "system.menu.",
        "comment_type" => "comment.type.",
        "media_type" => "media.type.",
        _ => return None,
    })
}

fn db_to_php(v: &DbValue) -> Value {
    match v {
        DbValue::Null => Value::Null,
        DbValue::Int(i) => Value::Int(*i),
        DbValue::Float(f) => Value::Float(*f),
        DbValue::Str(s) => Value::str(s),
        DbValue::Bytes(b) => Value::String(b.clone()),
    }
}

fn php_key(v: &Value) -> Option<String> {
    match v {
        Value::Int(i) => Some(i.to_string()),
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Float(f) if f.fract() == 0.0 => Some(format!("{f:.0}")),
        _ => None,
    }
}

/// What the entity constraints need from the database, read before the
/// validation (see the module documentation).
#[derive(Debug, Default)]
pub struct EntityValidationEnvironment {
    /// (entity type, ID) => exists.
    exists: BTreeMap<(String, String), bool>,
    /// (entity type, field, lower-case value, excluded ID) => taken.
    taken: BTreeMap<(String, String, String, Option<String>), bool>,
    /// (entity type, ID) => stored `changed` across translations.
    changed: BTreeMap<(String, String), i64>,
    /// (entity type, ID, field) => stored main value.
    stored: BTreeMap<(String, String, String), Option<Value>>,
    /// Enabled text formats.
    formats: Vec<String>,
    /// The site default language.
    default_langcode: String,
    /// The IDs of the `language.entity.*` config entities (the language
    /// module's languages, locked ones included); empty without it.
    languages: Vec<String>,
    /// The current user ID (user 1 has every permission).
    current_user: i64,
}

/// The fields whose value must be unique: (field, case-insensitive).
const UNIQUE_FIELDS: &[(&str, &str)] = &[("user", "name"), ("user", "mail")];

impl EntityValidationEnvironment {
    /// Reads the data for validating `entity` with `storage`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn prepare(
        storage: &SqlContentEntityStorage<'_>,
        entity: &ContentEntity,
        current_user: i64,
        default_langcode: &str,
    ) -> Result<Self, SqlStorageError> {
        let conn = storage.connection();
        let t = storage.entity_type();
        let mut env = Self {
            default_langcode: default_langcode.to_owned(),
            current_user,
            ..Self::default()
        };
        // ConfigurableLanguageManager::getLanguages(): the language module's
        // config entities, when there are any.
        if let Ok(rows) = conn
            .fetch_all(
                "SELECT [name] FROM {config} WHERE [collection] = '' AND [name] LIKE 'language.entity.%' ORDER BY [name]",
                &rupal_database::Args::default(),
            )
            .await
        {
            env.languages = rows
                .iter()
                .filter_map(|r| r.get("name").and_then(DbValue::to_php_string))
                .filter_map(|n| n.strip_prefix("language.entity.").map(str::to_owned))
                .collect();
        }
        // Reference targets.
        for (name, items) in entity.values() {
            let Some(s) = storage.table_mapping().storage(name) else {
                continue;
            };
            if !matches!(s.field_type.as_str(), "entity_reference" | "file" | "image") {
                continue;
            }
            let Some(target) = s.settings.get("target_type").and_then(Value::as_str) else {
                continue;
            };
            for item in items {
                let Some(id) = item
                    .iter()
                    .find(|(k, _)| k == "target_id")
                    .and_then(|(_, v)| v.to_php_string())
                else {
                    continue;
                };
                let exists = entity_exists(conn, target, &id).await?;
                env.exists.insert((target.to_owned(), id), exists);
            }
        }
        // Unique values.
        let id = entity.id();
        for (et, field) in UNIQUE_FIELDS {
            if *et != t.id {
                continue;
            }
            let Some(value) = entity
                .get_value(field, "value")
                .and_then(DbValue::to_php_string)
            else {
                continue;
            };
            let Some(table) = t.data_table.or(Some(t.base_table)) else {
                continue;
            };
            let id_key = t.key("id").unwrap_or("id");
            let mut q = conn.select(table, Some("t"));
            q.add_field("t", id_key, None);
            q.condition(
                &format!("t.{field}"),
                rupal_database::escape_like(&value),
                "LIKE",
            );
            if let Some(id) = id {
                q.condition(&format!("t.{id_key}"), id, "<>");
            }
            q.range(0, 1);
            let taken = !conn.execute_select(&q).await?.is_empty();
            env.taken.insert(
                (
                    (*et).to_owned(),
                    (*field).to_owned(),
                    value.to_lowercase(),
                    id.map(|i| i.to_string()),
                ),
                taken,
            );
        }
        // Stored values of a saved entity.
        if let Some(id) = id
            && let Some(original) = storage.load(id).await?
        {
            let key = (t.id.to_owned(), id.to_string());
            for (field, items) in &original {
                let main = storage
                    .table_mapping()
                    .storage(field)
                    .and_then(|s| field_type_info(&s.field_type))
                    .and_then(|i| i.main_property)
                    .unwrap_or("value");
                let v = items
                    .first()
                    .and_then(|i| i.iter().find(|(k, _)| k == main))
                    .map(|(_, v)| db_to_php(v))
                    .filter(|v| !matches!(v, Value::Null));
                if field == "changed"
                    && let Some(c) = v.as_ref().and_then(php_key).and_then(|s| s.parse().ok())
                {
                    env.changed.insert(key.clone(), c);
                }
                env.stored
                    .insert((key.0.clone(), key.1.clone(), field.clone()), v);
            }
        }
        // Text formats (filter_formats() of user 1: all enabled formats).
        let mut args = Args::new();
        args.add(":name", "filter.format.%");
        args.add(":collection", "");
        for row in conn
            .fetch_all(
                "SELECT name, data FROM {config} WHERE collection = :collection AND name LIKE :name ORDER BY name",
                &args,
            )
            .await?
        {
            let name = row.get("name").and_then(DbValue::to_php_string).unwrap_or_default();
            let bytes = match row.get("data") {
                Some(DbValue::Bytes(b)) => b.clone(),
                Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
                None => Vec::new(),
            };
            let enabled = unserialize(&bytes)
                .ok()
                .and_then(|d| d.get("status").cloned())
                .is_some_and(|s| matches!(s, Value::Bool(true) | Value::Int(1)));
            if enabled && let Some(id) = name.strip_prefix("filter.format.") {
                env.formats.push(id.to_owned());
            }
        }
        Ok(env)
    }
}

async fn entity_exists(
    conn: &rupal_database::Connection,
    entity_type_id: &str,
    id: &str,
) -> Result<bool, SqlStorageError> {
    let mut args = Args::new();
    if let Some(prefix) = config_prefix(entity_type_id) {
        args.add(":name", format!("{prefix}{id}"));
        args.add(":collection", "");
        let row = conn
            .fetch_field(
                "SELECT 1 FROM {config} WHERE collection = :collection AND name = :name",
                &args,
            )
            .await?;
        return Ok(row.is_some());
    }
    let Some(t) = entity_type(entity_type_id) else {
        return Ok(false);
    };
    let Ok(id) = id.parse::<i64>() else {
        return Ok(false);
    };
    args.add(":id", id);
    let key = t.key("id").unwrap_or("id");
    let row = conn
        .fetch_field(
            &format!("SELECT 1 FROM {{{}}} WHERE [{key}] = :id", t.base_table),
            &args,
        )
        .await?;
    Ok(row.is_some())
}

/// `DateTimeZone::listIdentifiers()` (approximation: the canonical
/// `Area/Location` names of the bundled tzdb, plus `UTC`).
/// `User::getAllowedTimezones()` (`DateTimeZone::listIdentifiers()`: the
/// canonical zones and `UTC`, without the backward-compatible links such
/// as `Etc/UTC`).
#[must_use]
pub fn allowed_timezones() -> Vec<Value> {
    timezones()
}

fn timezones() -> Vec<Value> {
    const LEGACY: &[&str] = &[
        "Etc/", "US/", "SystemV/", "posix/", "right/", "Canada/", "Mexico/", "Brazil/", "Chile/",
    ];
    let mut out: Vec<String> = jiff::tz::db()
        .available()
        .map(|n| n.as_str().to_owned())
        .filter(|n| n.contains('/') && !LEGACY.iter().any(|p| n.starts_with(p)))
        .collect();
    out.push("UTC".to_owned());
    out.sort();
    out.into_iter().map(|s| Value::str(&s)).collect()
}

impl ValidationEnvironment for EntityValidationEnvironment {
    fn settable_values(&self, data: &TypedData<'_>) -> Option<Vec<Value>> {
        match data.definition.data_type.as_str() {
            "filter_format" => Some(self.formats.iter().map(|f| Value::str(f)).collect()),
            // LanguageItem::getSettableValues(): the languages of all states
            // (no language module: the default language, und, zxx).
            "field_item:language" if !self.languages.is_empty() => {
                Some(self.languages.iter().map(|l| Value::str(l)).collect())
            }
            "field_item:language" => Some(
                [self.default_langcode.as_str(), "und", "zxx"]
                    .iter()
                    .map(|l| Value::str(l))
                    .collect(),
            ),
            // BooleanItem::getSettableValues().
            "field_item:boolean" => Some(vec![Value::Int(0), Value::Int(1)]),
            _ => None,
        }
    }

    fn entity_exists(&self, entity_type: &str, id: &Value) -> Option<bool> {
        let id = php_key(id)?;
        self.exists.get(&(entity_type.to_owned(), id)).copied()
    }

    fn field_value_taken(
        &self,
        entity_type: &str,
        field: &str,
        value: &Value,
        exclude_id: Option<&Value>,
    ) -> Option<bool> {
        let value = php_key(value)?.to_lowercase();
        let exclude = exclude_id.and_then(php_key);
        self.taken
            .get(&(entity_type.to_owned(), field.to_owned(), value, exclude))
            .copied()
    }

    fn stored_changed_time(&self, entity_type: &str, id: &Value, _langcode: &str) -> Option<i64> {
        self.changed
            .get(&(entity_type.to_owned(), php_key(id)?))
            .copied()
    }

    fn has_permission(&self, _permission: &str) -> Option<bool> {
        // User 1 has every permission; roles and permissions: phase 3.8.
        (self.current_user == 1).then_some(true)
    }

    fn callback_values(&self, callback: &str) -> Option<Vec<Value>> {
        match callback {
            "Drupal\\user\\Entity\\User::getAllowedTimezones" => Some(timezones()),
            // The configurable (not locked: und, zxx) languages.
            "Drupal\\user\\Entity\\User::getAllowedConfigurableLanguageCodes"
                if !self.languages.is_empty() =>
            {
                Some(
                    self.languages
                        .iter()
                        .filter(|l| !matches!(l.as_str(), "und" | "zxx"))
                        .map(|l| Value::str(l))
                        .collect(),
                )
            }
            "Drupal\\user\\Entity\\User::getAllowedConfigurableLanguageCodes" => {
                Some(vec![Value::str(&self.default_langcode)])
            }
            _ => None,
        }
    }

    fn stored_field_value(
        &self,
        entity_type: &str,
        id: &Value,
        field: &str,
    ) -> Option<Option<Value>> {
        self.stored
            .get(&(entity_type.to_owned(), php_key(id)?, field.to_owned()))
            .cloned()
    }

    fn current_user_id(&self) -> Option<i64> {
        Some(self.current_user)
    }
}

/// The definitions of the configurable fields of a bundle
/// (`field.field.<entity_type>.<bundle>.*` over the field storages).
///
/// # Errors
///
/// A database error.
pub async fn bundle_field_definitions(
    storage: &SqlContentEntityStorage<'_>,
    bundle: &str,
) -> Result<Vec<BaseFieldDefinition>, SqlStorageError> {
    let conn = storage.connection();
    let t = storage.entity_type();
    let prefix = format!("field.field.{}.{bundle}.", t.id);
    let mut args = Args::new();
    args.add(":name", rupal_database::like_prefix(&prefix));
    args.add(":collection", "");
    let mut out = Vec::new();
    for row in conn
        .fetch_all(
            &format!(
                "SELECT name, data FROM {{config}} WHERE collection = :collection AND name LIKE :name{} ORDER BY name",
                conn.driver().like_escape()
            ),
            &args,
        )
        .await?
    {
        let bytes = match row.get("data") {
            Some(DbValue::Bytes(b)) => b.clone(),
            Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
            None => Vec::new(),
        };
        let Ok(data) = unserialize(&bytes) else {
            continue;
        };
        let name = data.get("field_name").and_then(Value::as_str).unwrap_or_default();
        let Some(s) = storage.table_mapping().storage(name) else {
            continue;
        };
        let Some(info) = field_type_info(&s.field_type) else {
            continue;
        };
        let mut def = BaseFieldDefinition::create(info.id)
            .name(name)
            .cardinality(s.cardinality)
            .required(matches!(
                data.get("required"),
                Some(Value::Bool(true) | Value::Int(1))
            ))
            .translatable(true)
            .revisionable(true);
        if let Some(label) = data.get("label").and_then(Value::as_str) {
            def = def.label(label);
        }
        for (k, v) in s.settings.iter() {
            def.setting_overrides.insert(k.clone(), v.clone());
        }
        if let Some(Value::Array(settings)) = data.get("settings") {
            for (k, v) in settings.iter() {
                def.setting_overrides.insert(k.clone(), v.clone());
            }
        }
        out.push(def);
    }
    Ok(out)
}

/// The `entity:<type>:<bundle>` data definition (`EntityDataDefinition`):
/// the field list definitions as properties; constraints `EntityType`,
/// `Bundle` and the entity type's constraints.
#[must_use]
pub fn entity_data_definition(
    storage: &SqlContentEntityStorage<'_>,
    bundle: &str,
    bundle_fields: &[BaseFieldDefinition],
) -> DataDefinition {
    let t = storage.entity_type();
    let mut properties = Vec::new();
    for s in storage.table_mapping().storages() {
        let def = if s.base_field {
            t.base_field(&s.name)
        } else {
            bundle_fields.iter().find(|f| f.name == s.name).cloned()
        };
        if let Some(def) = def {
            properties.push((s.name.clone(), def.list_definition()));
        }
    }
    let mut def = DataDefinition::complex(&format!("entity:{}:{bundle}", t.id), properties);
    def.constraints.insert("EntityType", Value::str(t.id));
    let mut bundles = PhpArray::new();
    bundles.push(Value::str(bundle));
    // PHP passes the list as the default option `bundle`.
    let mut options = PhpArray::new();
    options.insert("bundle", Value::Array(bundles));
    def.constraints.insert("Bundle", Value::Array(options));
    for (k, v) in (t.constraints)().iter() {
        def.constraints.insert(k.clone(), v.clone());
    }
    def
}

/// The typed data value of an entity: field name => list of items. The
/// computed `path` field has one item with the langcode
/// (`PathFieldItemList::computeValue()`).
#[must_use]
pub fn entity_value(entity: &ContentEntity, definition: &DataDefinition) -> Value {
    let mut out = PhpArray::new();
    let langcode = entity.langcode();
    let fields: Vec<(String, Vec<String>)> = match &definition.kind {
        rupal_typed_data::DefinitionKind::Complex { properties, .. } => properties
            .iter()
            .map(|(n, d)| (n.clone(), map_properties(d)))
            .collect(),
        _ => Vec::new(),
    };
    for (name, maps) in fields {
        let mut list = PhpArray::new();
        let items = entity.get(&name);
        if name == "path" && items.is_empty() {
            let mut item = PhpArray::new();
            item.insert("langcode", Value::str(&langcode));
            list.push(Value::Array(item));
        }
        for item in items {
            let mut a = PhpArray::new();
            for (k, v) in item {
                // A `map` property (link `options`) is stored as PHP
                // serialize() bytes: its typed value is the array.
                let value = match v {
                    DbValue::Str(_) | DbValue::Bytes(_) if maps.iter().any(|m| m == k) => {
                        let bytes = match v {
                            DbValue::Str(s) => s.as_bytes().to_vec(),
                            DbValue::Bytes(b) => b.clone(),
                            _ => Vec::new(),
                        };
                        unserialize(&bytes).unwrap_or_else(|_| db_to_php(v))
                    }
                    _ => db_to_php(v),
                };
                a.insert(ArrayKey::str(k), value);
            }
            list.push(Value::Array(a));
        }
        out.insert(ArrayKey::str(&name), Value::Array(list));
    }
    Value::Array(out)
}

/// The `map` properties of a field list definition's items.
fn map_properties(field: &DataDefinition) -> Vec<String> {
    let rupal_typed_data::DefinitionKind::List { item } = &field.kind else {
        return Vec::new();
    };
    match &item.kind {
        rupal_typed_data::DefinitionKind::Complex { properties, .. } => properties
            .iter()
            .filter(|(_, d)| d.data_type == "map")
            .map(|(n, _)| n.clone())
            .collect(),
        _ => Vec::new(),
    }
}

/// `$entity->validate()`.
///
/// # Errors
///
/// A database error, or a validator that throws.
pub async fn validate_entity(
    storage: &SqlContentEntityStorage<'_>,
    entity: &ContentEntity,
    env: &(dyn ValidationEnvironment + Sync),
) -> Result<Result<ValidationReport, ValidationError>, SqlStorageError> {
    let bundle = entity.bundle();
    let t = storage.entity_type();
    // TypedDataManager: no `entity:<type>:<bundle>` data type for a bundle
    // that does not exist.
    if let Some(bundle_type) = t.bundle_entity_type
        && !entity_exists(storage.connection(), bundle_type, &bundle).await?
    {
        return Ok(Err(ValidationError(format!(
            "Drupal\\Component\\Plugin\\Exception\\PluginNotFoundException: The \"entity:{}:{bundle}\" plugin does not exist.",
            t.id
        ))));
    }
    let bundle_fields = bundle_field_definitions(storage, &bundle).await?;
    let definition = entity_data_definition(storage, &bundle, &bundle_fields);
    let value = entity_value(entity, &definition);
    let data = match TypedDataManager::create(&definition, value) {
        Ok(d) => d,
        Err(e) => return Ok(Err(ValidationError(e.to_string()))),
    };
    Ok(validate(&data, env))
}

// ---- Constraint plugins ------------------------------------------------------

/// The entity root of the current node and its entity type ID.
fn root_entity<'t, 'd>(ctx: &ExecutionContext<'t, 'd>) -> Option<(&'t TypedData<'d>, String)> {
    let root = ctx.root()?;
    let et = root
        .definition
        .data_type
        .strip_prefix("entity:")?
        .split(':')
        .next()?
        .to_owned();
    Some((root, et))
}

/// The main value of the first item of a field of the root entity.
fn root_field_value(root: &TypedData<'_>, field: &str, property: &str) -> Option<Value> {
    let list = root.get(field)?;
    let Value::Array(items) = list.value() else {
        return None;
    };
    let (_, first) = items.iter().next()?;
    first
        .get(property)
        .cloned()
        .filter(|v| !matches!(v, Value::Null))
}

fn root_id(root: &TypedData<'_>, entity_type_id: &str) -> Option<Value> {
    let key = entity_type(entity_type_id)?.key("id")?;
    root_field_value(root, key, "value")
}

fn first_value(value: &Value, property: &str) -> Option<Value> {
    let Value::Array(items) = value else {
        return None;
    };
    let (_, first) = items.iter().next()?;
    match first {
        Value::Array(a) => a
            .get(property)
            .cloned()
            .filter(|v| !matches!(v, Value::Null)),
        _ => None,
    }
}

fn no_op(
    _: &PhpArray,
    _: &TypedData<'_>,
    _: &Value,
    _: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    Ok(())
}

/// `EntityTypeConstraint`, `BundleConstraint`: the definition is made from
/// the entity itself, so they always pass. `EntityUntranslatableFields`,
/// `MenuSettings`, `TaxonomyHierarchy`: they only report for non-default
/// translations or revisions, which Rupal does not make yet.
fn passes(
    options: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    no_op(options, data, value, ctx)
}

/// `EntityChangedConstraintValidator`.
fn entity_changed(
    _: &PhpArray,
    data: &TypedData<'_>,
    _: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let Some((_, et)) = root_entity(ctx) else {
        return Ok(());
    };
    let Some(id) = root_id(data, &et) else {
        return Ok(());
    };
    let langcode = root_field_value(data, "langcode", "value")
        .and_then(|v| php_key(&v))
        .unwrap_or_default();
    let Some(stored) = ctx.env().stored_changed_time(&et, &id, &langcode) else {
        ctx.unsupported("EntityChanged");
        return Ok(());
    };
    let current =
        root_field_value(data, "changed", "value").map_or(0, |v| rupal_typed_data::php::to_int(&v));
    if stored > current {
        ctx.add_violation(
            "The content has either been modified by another user, or you have already submitted modifications. As a result, your changes cannot be saved.",
            &[],
            None,
        );
    }
    Ok(())
}

/// `ValidReferenceConstraintValidator` (existence; selection handler
/// bundle and access filters: phase 3.8).
fn valid_reference<'t, 'd>(
    _: &PhpArray,
    data: &'t TypedData<'d>,
    value: &Value,
    ctx: &mut ExecutionContext<'t, 'd>,
) -> Result<(), ValidationError> {
    let Some(item_def) = data.definition.item_definition() else {
        return Ok(());
    };
    let Some(target) = item_def.settings.get("target_type").and_then(Value::as_str) else {
        return Ok(());
    };
    let Value::Array(items) = value else {
        return Ok(());
    };
    for (delta, (_, item)) in items.iter().enumerate() {
        let Some(id) = item.get("target_id") else {
            continue;
        };
        // NULL, 0 and '' are not checked.
        if matches!(id, Value::Null) || php_key(id).is_none_or(|s| s.is_empty() || s == "0") {
            continue;
        }
        match ctx.env().entity_exists(target, id) {
            None => ctx.unsupported("ValidReference"),
            Some(true) => {}
            Some(false) => ctx.add_violation_at_sub(
                &format!("{delta}.target_id"),
                "The referenced entity (%type: %id) does not exist.",
                &[
                    ("%type", target.to_owned()),
                    ("%id", php_key(id).unwrap_or_default()),
                ],
                None,
            ),
        }
    }
    Ok(())
}

fn unique_value(
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
    message: &str,
) {
    let Some((root, et)) = root_entity(ctx) else {
        return;
    };
    let field = match &data.name {
        Name::Property(p) => p.clone(),
        _ => return,
    };
    let Some(v) = first_value(value, "value") else {
        return;
    };
    let id = root_id(root, &et);
    match ctx.env().field_value_taken(&et, &field, &v, id.as_ref()) {
        None => ctx.unsupported("UniqueField"),
        Some(false) => {}
        Some(true) => ctx.add_violation(
            message,
            &[("%value", php_key(&v).unwrap_or_default())],
            None,
        ),
    }
}

/// `UserNameUnique` (`UniqueFieldValueValidator`).
fn user_name_unique(
    _: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    unique_value(data, value, ctx, "The username %value is already taken.");
    Ok(())
}

/// `UserMailUnique` (`UniqueFieldValueValidator`).
fn user_mail_unique(
    _: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    unique_value(
        data,
        value,
        ctx,
        "The email address %value is already taken.",
    );
    Ok(())
}

/// `UserNameConstraintValidator`.
fn user_name(
    _: &PhpArray,
    _: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let name = first_value(value, "value")
        .map(|v| match v {
            Value::String(s) => s,
            v => php_key(&v).unwrap_or_default().into_bytes(),
        })
        .unwrap_or_default();
    // `!$items->value`: NULL, '' and '0' are empty.
    if name.is_empty() || name == b"0" {
        ctx.add_violation("You must enter a username.", &[], None);
        return Ok(());
    }
    if name.starts_with(b" ") {
        ctx.add_violation("The username cannot begin with a space.", &[], None);
    }
    if name.ends_with(b" ") {
        ctx.add_violation("The username cannot end with a space.", &[], None);
    }
    if name.windows(2).any(|w| w == b"  ") {
        ctx.add_violation(
            "The username cannot contain multiple spaces in a row.",
            &[],
            None,
        );
    }
    // '/[^\x{80}-\x{F7} a-z0-9@+_.\'-]/i' on bytes, then the /u character
    // classes on code points.
    let bad_byte = name.iter().any(|b| {
        !((0x80..=0xF7).contains(b)
            || *b == b' '
            || b.is_ascii_alphanumeric()
            || b"@+_.'-".contains(b))
    });
    let text = String::from_utf8_lossy(&name);
    let bad_char = text.chars().any(|c| {
        let c = c as u32;
        (0x80..=0xA0).contains(&c)
            || c == 0xAD
            || (0x2000..=0x200F).contains(&c)
            || (0x2028..=0x202F).contains(&c)
            || (0x205F..=0x206F).contains(&c)
            || c == 0xFEFF
            || (0xFF01..=0xFF60).contains(&c)
            || (0xFFF9..=0xFFFD).contains(&c)
            || c <= 0x1F
    });
    if bad_byte || bad_char {
        ctx.add_violation("The username contains an invalid character.", &[], None);
    }
    if text.chars().count() > 60 {
        ctx.add_violation(
            "The username %name is too long: it must be %max characters or less.",
            &[("%name", text.into_owned()), ("%max", "60".to_owned())],
            None,
        );
    }
    Ok(())
}

/// `UserMailRequiredValidator`.
fn user_mail_required(
    _: &PhpArray,
    data: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let Some((root, et)) = root_entity(ctx) else {
        return Ok(());
    };
    let existing = match root_id(root, &et) {
        Some(id) => match ctx.env().stored_field_value(&et, &id, "mail") {
            Some(v) => v,
            None => {
                ctx.unsupported("UserMailRequired");
                return Ok(());
            }
        },
        None => None,
    };
    let Some(admin) = ctx.env().has_permission("administer users") else {
        ctx.unsupported("UserMailRequired");
        return Ok(());
    };
    let required = !(existing.is_none() && admin);
    let empty =
        first_value(value, "value").is_none_or(|v| php_key(&v).is_some_and(|s| s.is_empty()));
    if required && empty {
        let label = data.definition.label.clone().unwrap_or_default();
        ctx.add_violation("@name field is required.", &[("@name", label)], None);
    }
    Ok(())
}

/// `ProtectedUserFieldConstraintValidator`: only for the current user's own
/// account without `administer users` (password check: not ported).
fn protected_user_field(
    _: &PhpArray,
    _: &TypedData<'_>,
    _: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let Some((root, et)) = root_entity(ctx) else {
        return Ok(());
    };
    let Some(id) = root_id(root, &et) else {
        return Ok(());
    };
    let own = ctx
        .env()
        .current_user_id()
        .is_some_and(|u| php_key(&id) == Some(u.to_string()));
    if own && ctx.env().has_permission("administer users") != Some(true) {
        ctx.unsupported("ProtectedUserField");
    }
    Ok(())
}

/// Constraints whose validators need entity access or file validators
/// (phase 3.8): reported as unsupported.
fn unsupported_constraint(
    _: &PhpArray,
    _: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    if !matches!(value, Value::Null) {
        let name = ctx.constraint_name().to_owned();
        ctx.unsupported(name);
    }
    Ok(())
}

/// `PathAliasConstraintValidator`: nothing to check without an alias.
fn path_alias(
    _: &PhpArray,
    _: &TypedData<'_>,
    value: &Value,
    ctx: &mut ExecutionContext<'_, '_>,
) -> Result<(), ValidationError> {
    let alias = match value {
        Value::Array(a) => a.get("alias").and_then(php_key).unwrap_or_default(),
        _ => String::new(),
    };
    if !alias.trim().is_empty() {
        ctx.unsupported("PathAlias");
    }
    Ok(())
}

rupal_typed_data::simple_constraint!(
    EntityTypeConstraint,
    "EntityType",
    "Entity type",
    "core",
    passes
);
rupal_typed_data::simple_constraint!(BundleConstraint, "Bundle", "Bundle", "core", passes);
rupal_typed_data::simple_constraint!(
    EntityUntranslatableFieldsConstraint,
    "EntityUntranslatableFields",
    "Entity untranslatable fields",
    "core",
    passes
);
rupal_typed_data::simple_constraint!(
    MenuSettingsConstraint,
    "MenuSettings",
    "Menu settings",
    "menu_ui",
    passes
);
rupal_typed_data::simple_constraint!(
    TaxonomyHierarchyConstraint,
    "TaxonomyHierarchy",
    "Taxonomy term hierarchy",
    "taxonomy",
    passes
);
rupal_typed_data::simple_constraint!(
    EntityChangedConstraint,
    "EntityChanged",
    "Entity changed",
    "core",
    entity_changed
);
rupal_typed_data::simple_constraint!(
    ValidReferenceConstraint,
    "ValidReference",
    "Entity Reference valid reference",
    "core",
    valid_reference
);
rupal_typed_data::simple_constraint!(
    UserNameConstraint,
    "UserName",
    "User name",
    "user",
    user_name
);
rupal_typed_data::simple_constraint!(
    UserNameUniqueConstraint,
    "UserNameUnique",
    "User name unique",
    "user",
    user_name_unique
);
rupal_typed_data::simple_constraint!(
    UserMailUniqueConstraint,
    "UserMailUnique",
    "User email unique",
    "user",
    user_mail_unique
);
rupal_typed_data::simple_constraint!(
    UserMailRequiredConstraint,
    "UserMailRequired",
    "User email required",
    "user",
    user_mail_required
);
rupal_typed_data::simple_constraint!(
    ProtectedUserFieldConstraint,
    "ProtectedUserField",
    "Password required for protected field change",
    "user",
    protected_user_field
);
rupal_typed_data::simple_constraint!(
    ReferenceAccessConstraint,
    "ReferenceAccess",
    "Entity Reference reference access",
    "core",
    unsupported_constraint
);
rupal_typed_data::simple_constraint!(
    FileValidationConstraint,
    "FileValidation",
    "File Validation",
    "file",
    unsupported_constraint
);
rupal_typed_data::simple_constraint!(
    PathAliasConstraint,
    "PathAlias",
    "Path alias",
    "path",
    path_alias
);
