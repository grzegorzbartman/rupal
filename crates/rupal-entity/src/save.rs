//! Create and save content entities on `rupal-database`
//! (`ContentEntityStorageBase::create()`/`save()`,
//! `SqlContentEntityStorage::doSaveFieldItems()`).
//!
//! The rows are the rows PHP Drupal writes for the same values and the same
//! request time (`tests/live_save.rs` compares every row of the entity tables
//! on MySQL, PostgreSQL and SQLite). What is ported:
//!
//! - defaults: literal default values, `getDefaultEntityOwner`, `created`,
//!   `changed`, `uuid` and `language` item defaults;
//! - `preSave()`: `ChangedItem` (request time when the translation changed),
//!   `Node` (owner 0 when empty, revision user = owner), `Term` (parent 0);
//! - storage: `revision_default`, `revision_translation_affected`
//!   (`populateAffectedRevisionTranslations()`), `castValue()`, base,
//!   revision, data, revision data and dedicated tables, new revisions;
//! - side effects whose rows belong to core infrastructure modules:
//!   `taxonomy_index` (taxonomy `hook_node_insert/update`) and `file_usage`
//!   (`FileFieldItemList::postSave()`).
//!
//! Not ported (documented in `docs/guides/entity-typed-data.md`):
//! translations other than the default one, path aliases of the computed
//! `path` field, `file_managed.status` changes when a usage count drops to
//! zero, node access grants (no `hook_node_grants` module is enabled),
//! password hashing in `User::preSave()`, cache tag invalidation.

use rupal_database::{Args, Connection, Value as DbValue};
use rupal_kernel::TimeInterface;
use rupal_php_compat::Value;

use crate::base_field::FieldStorage;
use crate::entity_type::EntityTypeDefinition;
use crate::field_type::field_type_info;
use crate::sql::{EntityValues, Item, SqlContentEntityStorage, SqlStorageError};
use crate::table_mapping::{allows_shared_table_storage, requires_dedicated_table_storage};

/// The request data that saves depend on.
#[derive(Debug, Clone, Copy)]
pub struct SaveContext<'a> {
    /// `datetime.time`.
    pub time: &'a dyn TimeInterface,
    /// The current user ID (`getDefaultEntityOwner()`).
    pub current_user: i64,
    /// The site default language (`LanguageItem::applyDefaultValue()`).
    pub default_langcode: &'a str,
}

/// A content entity in memory: the values of its fields in the active
/// translation (`getTranslation($langcode)`; the default translation unless
/// [`ContentEntity::switch_translation`] chose another) and the values it was
/// loaded with, plus its other translations. Untranslatable fields have the same values in every
/// translation ([`ContentEntity::set`] keeps them equal).
#[derive(Debug, Clone)]
pub struct ContentEntity {
    entity_type: &'static EntityTypeDefinition,
    fields: EntityValues,
    original: Option<EntityValues>,
    new_revision: bool,
    rta_enforced: bool,
    /// The inactive translations.
    others: Vec<Translation>,
    /// Translations removed since the load (`removeTranslation()`).
    removed: Vec<String>,
    /// The fields that all translations share (`!isTranslatable()`).
    untranslatable: Vec<String>,
    /// `isDefaultRevision()`.
    default_revision: bool,
    /// The value set on content_moderation's computed `moderation_state`
    /// field (`None`: not set, computed on save).
    moderation_state: Option<String>,
    /// `isSyncing()` (workspace publishing).
    syncing: bool,
    /// `isDefaultTranslationAffectedOnly()`: the bundle's
    /// `untranslatable_fields.default_translation_affected` (a moderated
    /// bundle, or content_translation's `untranslatable_fields_hide`):
    /// changes of untranslatable fields affect the default translation only.
    default_translation_affected_only: bool,
}

/// One inactive translation of a [`ContentEntity`].
#[derive(Debug, Clone)]
struct Translation {
    fields: EntityValues,
    original: Option<EntityValues>,
    rta_enforced: bool,
}

fn values_langcode(t: &EntityTypeDefinition, fields: &EntityValues) -> String {
    t.key("langcode")
        .and_then(|k| fields.iter().find(|(n, _)| n == k))
        .and_then(|(_, items)| items.first())
        .and_then(|i| prop(i, "value"))
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

fn values_is_default(t: &EntityTypeDefinition, fields: &EntityValues) -> bool {
    t.key("default_langcode")
        .and_then(|k| fields.iter().find(|(n, _)| n == k))
        .and_then(|(_, items)| items.first())
        .and_then(|i| prop(i, "value"))
        .and_then(loose)
        .is_none_or(|v| v != "0")
}

/// One field item from a PHP value, like `$entity->set($name, $value)`: a
/// scalar is the main property, an array with string keys is one item, a
/// list is a list of items.
#[must_use]
pub fn items_from_php(value: &Value, main_property: &str) -> Vec<Item> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(a)
            if a.iter()
                .all(|(k, _)| matches!(k, rupal_php_compat::ArrayKey::Int(_))) =>
        {
            a.iter()
                .flat_map(|(_, v)| items_from_php(v, main_property))
                .collect()
        }
        Value::Array(a) => vec![
            a.iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        db_value(v),
                    )
                })
                .collect(),
        ],
        v => vec![vec![(main_property.to_owned(), db_value(v))]],
    }
}

/// The name of content_moderation's computed field.
pub const MODERATION_STATE: &str = "moderation_state";

/// The state of a PHP value of the computed `moderation_state` field (a
/// string, an item or a list of items): the first item's `value`, `""` for
/// an empty list.
#[must_use]
pub fn moderation_state_of(value: &Value) -> String {
    items_from_php(value, "value")
        .first()
        .and_then(|item| item.iter().find(|(k, _)| k == "value"))
        .and_then(|(_, v)| v.to_php_string())
        .unwrap_or_default()
}

/// A PHP scalar as a database value (`TRUE` is 1).
#[must_use]
pub fn db_value(v: &Value) -> DbValue {
    match v {
        Value::Bool(b) => DbValue::Int(i64::from(*b)),
        Value::Int(i) => DbValue::Int(*i),
        Value::Float(f) => DbValue::Float(*f),
        Value::String(s) => DbValue::Str(String::from_utf8_lossy(s).into_owned()),
        _ => DbValue::Null,
    }
}

fn prop<'i>(item: &'i Item, name: &str) -> Option<&'i DbValue> {
    item.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// The text of a value for PHP loose comparison of field values.
fn loose(v: &DbValue) -> Option<String> {
    let s = v.to_php_string()?;
    // PHP 8: numeric strings compare as numbers ("1" == "1.0").
    Some(match s.parse::<f64>() {
        Ok(f) if !s.trim().is_empty() => format!("{f}"),
        _ => s,
    })
}

impl ContentEntity {
    /// The entity type.
    #[must_use]
    pub fn entity_type(&self) -> &'static EntityTypeDefinition {
        self.entity_type
    }

    /// All field values in field definition order.
    #[must_use]
    pub fn values(&self) -> &EntityValues {
        &self.fields
    }

    /// The items of a field (empty if the field does not exist).
    #[must_use]
    pub fn get(&self, field: &str) -> &[Item] {
        self.fields
            .iter()
            .find(|(n, _)| n == field)
            .map_or(&[], |(_, items)| items.as_slice())
    }

    /// The main value of the first item of a field.
    #[must_use]
    pub fn get_value(&self, field: &str, property: &str) -> Option<&DbValue> {
        self.get(field)
            .first()
            .and_then(|i| prop(i, property))
            .filter(|v| !v.is_null())
    }

    /// Sets the items of a field. Unknown fields are ignored, as PHP throws
    /// for them only at `set()`. An untranslatable field gets the items in
    /// every translation.
    pub fn set(&mut self, field: &str, items: Vec<Item>) {
        if field == "revision_translation_affected" {
            self.rta_enforced = true;
        }
        if self.untranslatable.iter().any(|f| f == field) {
            for t in &mut self.others {
                if let Some((_, v)) = t.fields.iter_mut().find(|(n, _)| n == field) {
                    v.clone_from(&items);
                }
            }
        }
        if let Some((_, v)) = self.fields.iter_mut().find(|(n, _)| n == field) {
            *v = items;
        }
    }

    /// `isNew()`.
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.original.is_none() && self.others.iter().all(|t| t.original.is_none())
    }

    /// `isNewTranslation()`: the active translation is not stored yet, on a
    /// stored entity.
    #[must_use]
    pub fn is_new_translation(&self) -> bool {
        self.original.is_none() && !self.is_new()
    }

    /// `isDefaultTranslation()` of the active translation.
    #[must_use]
    pub fn is_default_translation(&self) -> bool {
        values_is_default(self.entity_type, &self.fields)
    }

    /// The langcodes of the translations (`getTranslationLanguages()`): the
    /// default translation first, then the others in langcode order.
    #[must_use]
    pub fn translation_langcodes(&self) -> Vec<String> {
        let t = self.entity_type;
        let mut all: Vec<(bool, String)> = self
            .others
            .iter()
            .map(|o| {
                (
                    values_is_default(t, &o.fields),
                    values_langcode(t, &o.fields),
                )
            })
            .collect();
        all.push((self.is_default_translation(), self.langcode()));
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        all.into_iter().map(|(_, lc)| lc).collect()
    }

    /// `hasTranslation($langcode)`.
    #[must_use]
    pub fn has_translation(&self, langcode: &str) -> bool {
        self.translation_langcodes().iter().any(|l| l == langcode)
    }

    /// The langcode of the default translation (`getUntranslated()`).
    #[must_use]
    pub fn default_translation_langcode(&self) -> String {
        if self.is_default_translation() {
            return self.langcode();
        }
        self.others
            .iter()
            .find(|o| values_is_default(self.entity_type, &o.fields))
            .map(|o| values_langcode(self.entity_type, &o.fields))
            .unwrap_or_default()
    }

    /// The fields that all translations share.
    #[must_use]
    pub fn untranslatable_fields(&self) -> &[String] {
        &self.untranslatable
    }

    /// Sets the fields that all translations share (the storage sets them
    /// on load and create).
    pub fn set_untranslatable_fields(&mut self, fields: Vec<String>) {
        self.untranslatable = fields;
    }

    /// Sets `isDefaultTranslationAffectedOnly()` (content_translation's
    /// `untranslatable_fields_hide` bundle setting; the storage sets it for
    /// moderated bundles).
    pub fn set_default_translation_affected_only(&mut self, value: bool) {
        self.default_translation_affected_only = value;
    }

    /// Makes `langcode` the active translation (`getTranslation()`); false
    /// (nothing changes) when the entity has no such translation.
    pub fn switch_translation(&mut self, langcode: &str) -> bool {
        if self.langcode() == langcode {
            return true;
        }
        let t = self.entity_type;
        let Some(pos) = self
            .others
            .iter()
            .position(|o| values_langcode(t, &o.fields) == langcode)
        else {
            return false;
        };
        let target = self.others.remove(pos);
        let previous = Translation {
            fields: std::mem::replace(&mut self.fields, target.fields),
            original: std::mem::replace(&mut self.original, target.original),
            rta_enforced: std::mem::replace(&mut self.rta_enforced, target.rta_enforced),
        };
        self.others.push(previous);
        true
    }

    /// Makes the default translation the active one.
    pub fn switch_to_default(&mut self) {
        let lc = self.default_translation_langcode();
        self.switch_translation(&lc);
    }

    /// `addTranslation($langcode, $source->toArray())`: a new translation
    /// with the values of the active translation, `langcode` set and not
    /// the default one; it becomes the active translation. False when the
    /// translation exists.
    pub fn add_translation(&mut self, langcode: &str) -> bool {
        if self.has_translation(langcode) {
            return false;
        }
        let t = self.entity_type;
        let mut fields = self.fields.clone();
        for (name, items) in &mut fields {
            if Some(name.as_str()) == t.key("langcode") {
                *items = vec![vec![(
                    "value".to_owned(),
                    DbValue::Str(langcode.to_owned()),
                )]];
            } else if Some(name.as_str()) == t.key("default_langcode") {
                *items = vec![vec![("value".to_owned(), DbValue::Int(0))]];
            } else if name == "path" {
                // The computed path item belongs to the source language.
                *items = vec![vec![(
                    "langcode".to_owned(),
                    DbValue::Str(langcode.to_owned()),
                )]];
            }
        }
        let previous = Translation {
            fields: std::mem::replace(&mut self.fields, fields),
            original: self.original.take(),
            rta_enforced: std::mem::replace(&mut self.rta_enforced, false),
        };
        self.others.push(previous);
        self.removed.retain(|l| l != langcode);
        true
    }

    /// `removeTranslation($langcode)` of a translation other than the
    /// default one; the default translation becomes the active one when the
    /// removed one was active. False when there is no such translation.
    pub fn remove_translation(&mut self, langcode: &str) -> bool {
        if self.langcode() == langcode {
            if self.is_default_translation() {
                return false;
            }
            self.switch_to_default();
        }
        let t = self.entity_type;
        let Some(pos) = self.others.iter().position(|o| {
            values_langcode(t, &o.fields) == langcode && !values_is_default(t, &o.fields)
        }) else {
            return false;
        };
        let removed = self.others.remove(pos);
        if removed.original.is_some() {
            self.removed.push(langcode.to_owned());
        }
        true
    }

    /// Copies the untranslatable fields of the default translation into the
    /// other translations (PHP shares one field object).
    fn sync_untranslatable(&mut self) {
        if self.others.is_empty() || self.untranslatable.is_empty() {
            return;
        }
        let t = self.entity_type;
        let default: EntityValues = if self.is_default_translation() {
            self.fields.clone()
        } else {
            match self.others.iter().find(|o| values_is_default(t, &o.fields)) {
                Some(o) => o.fields.clone(),
                None => return,
            }
        };
        let shared: Vec<(String, Vec<Item>)> = default
            .into_iter()
            .filter(|(n, _)| self.untranslatable.contains(n))
            .collect();
        let mut targets: Vec<&mut EntityValues> = self
            .others
            .iter_mut()
            .filter(|o| !values_is_default(t, &o.fields))
            .map(|o| &mut o.fields)
            .collect();
        if !values_is_default(t, &self.fields) {
            targets.push(&mut self.fields);
        }
        for fields in targets {
            for (name, items) in fields.iter_mut() {
                if let Some((_, v)) = shared.iter().find(|(n, _)| n == name) {
                    items.clone_from(v);
                }
            }
        }
    }

    /// The translations removed since the load.
    #[must_use]
    pub fn removed_translations(&self) -> &[String] {
        &self.removed
    }

    /// `isSyncing()`.
    #[must_use]
    pub fn is_syncing(&self) -> bool {
        self.syncing
    }

    /// `setSyncing()`.
    pub fn set_syncing(&mut self, syncing: bool) {
        self.syncing = syncing;
    }

    /// `isDefaultRevision()`.
    #[must_use]
    pub fn is_default_revision(&self) -> bool {
        self.default_revision
    }

    /// `isDefaultRevision($new_value)`: a new entity is always the default
    /// revision.
    pub fn set_default_revision(&mut self, default: bool) {
        self.default_revision = default || self.is_new();
    }

    /// The value set on the computed `moderation_state` field, if any.
    #[must_use]
    pub fn moderation_state(&self) -> Option<&str> {
        self.moderation_state.as_deref()
    }

    /// `$entity->set('moderation_state', $state)` (content_moderation's
    /// computed field).
    pub fn set_moderation_state(&mut self, state: Option<String>) {
        self.moderation_state = state;
    }

    /// `getLoadedRevisionId()`: the revision ID the entity was loaded with.
    #[must_use]
    pub fn loaded_revision_id(&self) -> Option<i64> {
        let rev = self.entity_type.key("revision")?;
        self.original
            .as_ref()?
            .iter()
            .find(|(n, _)| n == rev)
            .and_then(|(_, i)| i.first())
            .and_then(|i| prop(i, "value"))
            .and_then(DbValue::as_i64)
    }

    /// `setNewRevision()`.
    pub fn set_new_revision(&mut self, new_revision: bool) {
        self.new_revision = new_revision && self.entity_type.revisionable;
    }

    /// `isNewRevision()`.
    #[must_use]
    pub fn is_new_revision(&self) -> bool {
        self.new_revision
    }

    fn key_value(&self, key: &str) -> Option<&DbValue> {
        let field = self.entity_type.key(key)?;
        self.get_value(field, "value")
    }

    /// `id()`.
    #[must_use]
    pub fn id(&self) -> Option<i64> {
        self.key_value("id").and_then(DbValue::as_i64)
    }

    /// `getRevisionId()`.
    #[must_use]
    pub fn revision_id(&self) -> Option<i64> {
        self.key_value("revision").and_then(DbValue::as_i64)
    }

    /// `bundle()`.
    #[must_use]
    pub fn bundle(&self) -> String {
        let Some(field) = self.entity_type.key("bundle") else {
            return self.entity_type.id.to_owned();
        };
        self.get(field)
            .first()
            .and_then(|i| i.first())
            .and_then(|(_, v)| v.to_php_string())
            .unwrap_or_default()
    }

    /// The langcode of the default translation.
    #[must_use]
    pub fn langcode(&self) -> String {
        self.key_value("langcode")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    }

    fn set_value(&mut self, field: &str, property: &str, value: DbValue) {
        self.set(field, vec![vec![(property.to_owned(), value)]]);
    }

    fn set_key(&mut self, key: &str, value: DbValue) {
        if let Some(field) = self.entity_type.key(key) {
            self.set_value(field, "value", value);
        }
    }
}

/// `FieldItemInterface::isEmpty()` for the core field types: the main
/// property is NULL (or `''` for text types).
fn item_is_empty(field_type: &str, item: &Item) -> bool {
    // DateRangeItem::isEmpty(): start and end are NULL or ''.
    if field_type == "daterange" {
        let empty = |p: &str| match prop(item, p) {
            None | Some(DbValue::Null) => true,
            Some(DbValue::Str(s)) => s.is_empty(),
            _ => false,
        };
        return empty("value") && empty("end_value");
    }
    let main = field_type_info(field_type)
        .and_then(|t| t.main_property)
        .unwrap_or("value");
    match prop(item, main) {
        None | Some(DbValue::Null) => true,
        // `NumericItemBase::isEmpty()`, `ListItemBase::isEmpty()`:
        // `empty($value) && (string) $value !== '0'`.
        Some(DbValue::Str(s)) if s.is_empty() => matches!(
            field_type,
            "string"
                | "string_long"
                | "text"
                | "text_long"
                | "email"
                | "language"
                | "password"
                | "integer"
                | "decimal"
                | "float"
                | "list_integer"
                | "list_float"
                | "list_string"
        ),
        _ => false,
    }
}

/// `FieldItemList::equals()`: property values without NULLs, loosely equal.
fn items_equal(a: &[Item], b: &[Item]) -> bool {
    let norm = |items: &[Item]| -> Vec<Vec<(String, String)>> {
        items
            .iter()
            .map(|i| {
                let mut v: Vec<(String, String)> = i
                    .iter()
                    .filter_map(|(k, v)| loose(v).map(|s| (k.clone(), s)))
                    .collect();
                v.sort();
                v
            })
            .collect()
    };
    if a.is_empty() && b.is_empty() {
        return true;
    }
    norm(a) == norm(b)
}

/// `SqlContentEntityStorageSchema::castValue()`: NULL stays NULL in
/// nullable columns; `int`/`serial` become integers, `float` floats, all
/// other types strings.
fn cast_value(info: Option<&Value>, value: DbValue) -> DbValue {
    let get = |k: &str| info.and_then(|i| i.get(k));
    let not_null = get("not null").is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1)));
    if value.is_null() && !not_null {
        return DbValue::Null;
    }
    let ty = get("type").and_then(Value::as_str).unwrap_or("varchar");
    match ty {
        "int" | "serial" => DbValue::Int(match &value {
            DbValue::Int(i) => *i,
            DbValue::Float(f) => *f as i64,
            DbValue::Null => 0,
            v => v
                .to_php_string()
                .and_then(|s| php_int_prefix(&s))
                .unwrap_or(0),
        }),
        "float" => DbValue::Float(match &value {
            DbValue::Int(i) => *i as f64,
            DbValue::Float(f) => *f,
            v => v
                .to_php_string()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0.0),
        }),
        _ => match value {
            DbValue::Bytes(b) if ty == "blob" => DbValue::Bytes(b),
            v => DbValue::Str(v.to_php_string().unwrap_or_default()),
        },
    }
}

/// PHP `(int) "12abc"` = 12 (leading numeric part).
fn php_int_prefix(s: &str) -> Option<i64> {
    let t = s.trim_start();
    if let Ok(i) = t.parse::<i64>() {
        return Some(i);
    }
    if let Ok(f) = t.parse::<f64>() {
        return Some(f as i64);
    }
    let end = t
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
        .map_or(t.len(), |(i, _)| i);
    t[..end].parse().ok().or(Some(0))
}

impl SqlContentEntityStorage<'_> {
    fn bundle_storages(&self, bundle_fields: &[String]) -> Vec<FieldStorage> {
        self.table_mapping()
            .storages()
            .iter()
            .filter(|s| s.base_field || bundle_fields.contains(&s.name))
            .cloned()
            .collect()
    }

    /// `create($values)`: a new entity with the given values (PHP values,
    /// see [`items_from_php`]) and the defaults of the other fields.
    ///
    /// # Errors
    ///
    /// A database error (reading the bundle's fields).
    pub async fn create(
        &self,
        values: &[(String, Value)],
        ctx: &SaveContext<'_>,
    ) -> Result<ContentEntity, SqlStorageError> {
        self.create_in(values, ctx, "UTC").await
    }

    /// [`Self::create`] with `date_default_timezone_get()`: the time zone
    /// of the date only default values of `datetime` fields (the user's
    /// time zone in an entity form).
    ///
    /// # Errors
    ///
    /// A database error (reading the bundle's fields).
    pub async fn create_in(
        &self,
        values: &[(String, Value)],
        ctx: &SaveContext<'_>,
        timezone: &str,
    ) -> Result<ContentEntity, SqlStorageError> {
        let t = self.entity_type();
        let bundle = t
            .key("bundle")
            .and_then(|k| values.iter().find(|(n, _)| n == k))
            .and_then(|(_, v)| match v {
                Value::Array(a) => a.iter().next().and_then(|(_, v)| match v {
                    Value::Array(i) => i.iter().next().map(|(_, v)| v.clone()),
                    v => Some(v.clone()),
                }),
                v => Some(v.clone()),
            })
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| t.id.to_owned());
        let bundle_fields =
            crate::sql::bundle_field_names(self.connection(), t.id, &bundle).await?;
        // FieldConfigBase::getDefaultValue() of the configurable fields.
        let config_defaults =
            crate::sql::bundle_field_defaults(self.connection(), t.id, &bundle).await?;
        let mut fields = EntityValues::new();
        for s in self.bundle_storages(&bundle_fields) {
            let main = field_type_info(&s.field_type)
                .and_then(|i| i.main_property)
                .unwrap_or("value");
            let config_default = (!s.base_field)
                .then(|| config_defaults.iter().find(|(n, _, _)| *n == s.name))
                .flatten();
            let items = match values.iter().find(|(n, _)| *n == s.name) {
                Some((_, v)) => items_from_php(v, main),
                // A `default_value_callback` of a configurable field is
                // code of a module: none of Field UI's fields has one.
                None => match config_default {
                    Some((_, default, callback)) if callback.is_empty() => {
                        let processed = crate::default_value::process_default_value(
                            &s.field_type,
                            &s.settings,
                            default,
                            ctx.time.current_time(),
                            timezone,
                        );
                        items_from_php(&Value::Array(processed), main)
                    }
                    _ => self.default_items(&s, ctx),
                },
            };
            fields.push((s.name.clone(), items));
        }
        let untranslatable = if t.translatable {
            crate::sql::untranslatable_fields(self.connection(), t, &bundle).await?
        } else {
            Vec::new()
        };
        // content_moderation's computed `moderation_state` (no storage): the
        // value of `create(['moderation_state' => ...])`, an empty list as
        // the empty string (the `ModerationState` constraint's NotNull
        // message).
        let moderation_state = values
            .iter()
            .find(|(n, _)| n == MODERATION_STATE)
            .map(|(_, v)| moderation_state_of(v));
        Ok(ContentEntity {
            entity_type: t,
            fields,
            original: None,
            new_revision: t.revisionable,
            rta_enforced: values
                .iter()
                .any(|(n, _)| n == "revision_translation_affected"),
            others: Vec::new(),
            removed: Vec::new(),
            untranslatable,
            default_revision: true,
            moderation_state,
            syncing: false,
            default_translation_affected_only: false,
        })
    }

    /// `$entity->set($field, $value)` with a PHP value (see [`items_from_php`]).
    pub fn set_php(&self, entity: &mut ContentEntity, field: &str, value: &Value) {
        let main = self
            .table_mapping()
            .storage(field)
            .and_then(|s| field_type_info(&s.field_type))
            .and_then(|t| t.main_property)
            .unwrap_or("value");
        entity.set(field, items_from_php(value, main));
    }

    /// `applyDefaultValue()` of a field.
    fn default_items(&self, s: &FieldStorage, ctx: &SaveContext<'_>) -> Vec<Item> {
        let one = |p: &str, v: DbValue| vec![vec![(p.to_owned(), v)]];
        let def = self.entity_type().base_field(&s.name).or_else(|| {
            crate::translation::metadata_fields(self.entity_type().id)
                .into_iter()
                .find(|f| f.name == s.name)
        });
        if s.base_field
            && let Some(def) = def
        {
            if let Some(cb) = def.default_value_callback {
                if cb.ends_with("::getDefaultEntityOwner") || cb.ends_with("::getDefaultOwnerId") {
                    return one("target_id", DbValue::Int(ctx.current_user));
                }
                // `Media::getRequestTime()` (the `created` field of media).
                if cb.ends_with("::getRequestTime") {
                    return one("value", DbValue::Int(ctx.time.request_time()));
                }
                return Vec::new();
            }
            if !def.default_value.is_empty() {
                return items_from_php(&Value::Array(def.default_value.clone()), "value");
            }
        }
        match s.field_type.as_str() {
            "created" | "changed" => one("value", DbValue::Int(ctx.time.request_time())),
            "uuid" => one("value", DbValue::Str(rupal_component::uuid::generate())),
            "language" => one("value", DbValue::Str(ctx.default_langcode.to_owned())),
            _ => Vec::new(),
        }
    }

    /// Loads a revision (`loadRevision($vid)`), default translation; `None`
    /// if the revision does not exist.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_revision_entity(
        &self,
        revision_id: i64,
    ) -> Result<Option<ContentEntity>, SqlStorageError> {
        let Some(values) = self.load_revision(revision_id).await? else {
            return Ok(None);
        };
        // `isDefaultRevision()` of a loaded revision: the base table points
        // to it.
        let t = self.entity_type();
        let mut default_revision = true;
        if let (Some(rev_key), Some(id_key)) = (t.key("revision"), t.key("id")) {
            let id = values
                .iter()
                .find(|(n, _)| n == id_key)
                .and_then(|(_, i)| i.first())
                .and_then(|i| prop(i, "value"))
                .and_then(DbValue::as_i64)
                .unwrap_or(0);
            let sql = format!(
                "SELECT [{rev_key}] FROM {{{}}} WHERE [{id_key}] = :id",
                t.base_table
            );
            let base_vid = self
                .connection()
                .fetch_field(&sql, &rupal_database::args![":id" => id])
                .await?
                .and_then(|v| v.to_php_string())
                .and_then(|v| v.parse::<i64>().ok());
            default_revision = base_vid == Some(revision_id);
        }
        let mut entity = self.with_translations(values, Some(revision_id)).await?;
        entity.default_revision = default_revision;
        Ok(Some(entity))
    }

    /// `ContentEntityStorageBase::createRevision($revision)` (default
    /// `$default = TRUE`): a copy of a loaded revision that saves as a new
    /// default revision (the revert forms). Its original values are the
    /// default revision's (`doPreSave()` loads `original` unchanged), its
    /// `revision_translation_affected` is set and enforced.
    ///
    /// # Errors
    ///
    /// [`SqlStorageError::NotImplemented`] for a translated entity (the
    /// merge of the other translations of the default revision is not
    /// ported); a database error.
    pub async fn create_revision(
        &self,
        revision: &ContentEntity,
    ) -> Result<ContentEntity, SqlStorageError> {
        let t = self.entity_type();
        let id = revision
            .id()
            .ok_or_else(|| SqlStorageError::Query("createRevision of a new entity".into()))?;
        let default = self.load_entity(id).await?.ok_or_else(|| {
            SqlStorageError::Query(format!("{} {id} has no default revision", t.id))
        })?;
        if t.translatable
            && (!revision.others.is_empty() || !default.others.is_empty())
            && !revision.default_revision
        {
            return Err(SqlStorageError::NotImplemented(
                "createRevision() of a translated entity (the merge of the default revision's translations)".into(),
            ));
        }
        let mut entity = revision.clone();
        entity.original = default.original.clone();
        entity.new_revision = t.revisionable;
        entity.default_revision = true;
        if let Some(key) = t.key("revision_translation_affected") {
            entity.set_value(key, "value", DbValue::Int(1));
            entity.rta_enforced = true;
        }
        Ok(entity)
    }

    /// `EditorHooks::entityDelete()`: every
    /// `editor` usage (`deleteFileUsage($uuids, $entity, 0)`: the rows, not
    /// one count) of the files that the formatted text fields of entity `id`
    /// reference by `data-entity-uuid`. Called before the rows of the entity
    /// are deleted; nothing when no such entity.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn editor_entity_delete(&self, id: i64) -> Result<(), SqlStorageError> {
        // _editor_get_formatted_text_fields(): the TextItemBase field types.
        let text_field = |s: &FieldStorage| {
            matches!(
                s.field_type.as_str(),
                "text" | "text_long" | "text_with_summary"
            )
        };
        if !self.table_mapping().storages().iter().any(text_field) {
            return Ok(());
        }
        let Some(entity) = self.load_entity(id).await? else {
            return Ok(());
        };
        let t = self.entity_type();
        let conn = self.connection();
        let mut text = String::new();
        for s in self.table_mapping().storages() {
            if !text_field(s) {
                continue;
            }
            for item in entity.get(&s.name) {
                for p in ["value", "summary"] {
                    if let Some(v) = prop(item, p).and_then(DbValue::to_php_string) {
                        text.push_str(&v);
                    }
                }
            }
        }
        for uuid in editor_file_uuids(&text) {
            if let Some(fid) = file_by_uuid(conn, &uuid).await? {
                let mut args = Args::new();
                args.add(":fid", fid);
                args.add(":type", t.id);
                args.add(":id", id.to_string());
                conn.query(
                    "DELETE FROM {file_usage} WHERE [fid] = :fid AND [module] = 'editor' AND [type] = :type AND [id] = :id",
                    &args,
                )
                .await?;
            }
        }
        Ok(())
    }

    /// `ContentEntityStorageBase::deleteRevision($revision_id)`: the rows of
    /// a revision that is not the default one in the revision, revision data
    /// and dedicated revision tables, with the `deleteRevision()` field
    /// method of file and image fields (one `file_usage` count less per
    /// referenced file) and editor's `hook_entity_revision_delete()` (the
    /// `editor` usages of the revision's formatted text). `Ok(None)`: no such
    /// revision; else the deleted revision.
    ///
    /// # Errors
    ///
    /// [`SqlStorageError::Query`] for the default revision (PHP's
    /// `EntityStorageException`), [`SqlStorageError::NotImplemented`] for a
    /// moderated revision (content_moderation's revision delete hook), a
    /// database error.
    pub async fn delete_revision(
        &self,
        revision_id: i64,
    ) -> Result<Option<ContentEntity>, SqlStorageError> {
        let t = self.entity_type();
        let Some(revision) = self.load_revision_entity(revision_id).await? else {
            return Ok(None);
        };
        if revision.is_default_revision() {
            return Err(SqlStorageError::Query(
                "Default revision can not be deleted".into(),
            ));
        }
        let conn = self.connection();
        let id = revision.id().unwrap_or(0);
        if conn.table_exists("content_moderation_state").await?
            && conn
                .fetch_field(
                    "SELECT 1 FROM {content_moderation_state_field_revision} WHERE [content_entity_type_id] = :t AND [content_entity_id] = :id AND [content_entity_revision_id] = :rev",
                    &rupal_database::args![":t" => t.id, ":id" => id, ":rev" => revision_id],
                )
                .await?
                .is_some()
        {
            return Err(SqlStorageError::NotImplemented(
                "deleting a moderated revision (content_moderation's hook_entity_revision_delete())"
                    .into(),
            ));
        }
        let mapping = self.table_mapping();
        // invokeFieldMethod('deleteRevision'): FileFieldItemList.
        for (name, items) in &revision.fields {
            let Some(s) = mapping.storage(name) else {
                continue;
            };
            if !matches!(s.field_type.as_str(), "file" | "image") {
                continue;
            }
            for fid in items
                .iter()
                .filter_map(|i| prop(i, "target_id").and_then(DbValue::as_i64))
            {
                let exists = conn
                    .fetch_field(
                        "SELECT 1 FROM {file_managed} WHERE [fid] = :fid",
                        &rupal_database::args![":fid" => fid],
                    )
                    .await?
                    .is_some();
                if exists {
                    file_usage_delete(conn, fid, "file", t.id, id).await?;
                }
            }
        }
        // EditorHooks::entityRevisionDelete(): `_editor_delete_file_usage()`
        // with count 1 for the files of the revision's formatted text.
        for s in mapping.storages() {
            if !matches!(
                s.field_type.as_str(),
                "text" | "text_long" | "text_with_summary"
            ) {
                continue;
            }
            let mut text = String::new();
            for item in revision.get(&s.name) {
                for p in ["value", "summary"] {
                    if let Some(v) = prop(item, p).and_then(DbValue::to_php_string) {
                        text.push_str(&v);
                    }
                }
            }
            for uuid in editor_file_uuids(&text) {
                if let Some(fid) = file_by_uuid(conn, &uuid).await? {
                    file_usage_delete(conn, fid, "editor", t.id, id).await?;
                }
            }
        }
        // SqlContentEntityStorage::doDeleteRevisionFieldItems().
        let rev_key = t.key("revision").unwrap_or("revision_id");
        let mut tables: Vec<(String, &str)> = Vec::new();
        for table in t.revision_table.into_iter().chain(t.revision_data_table) {
            tables.push((table.to_owned(), rev_key));
        }
        for s in mapping.storages() {
            if requires_dedicated_table_storage(s) {
                let table = mapping.dedicated_revision_table_name(s);
                if mapping.table(&table).is_some() {
                    tables.push((table, "revision_id"));
                }
            }
        }
        let tx = conn.start_transaction(None).await?;
        for (table, column) in tables.iter().rev() {
            let mut q = conn.delete(table);
            q.condition(column, revision_id, "=");
            if let Err(e) = conn.execute_delete(&q).await {
                let _ = tx.rollback(conn).await;
                return Err(e.into());
            }
        }
        tx.commit(conn).await?;
        Ok(Some(revision))
    }

    /// The revision IDs of an entity, newest first (`getQuery()->
    /// allRevisions()->condition(<id>, $id)->sort(<revision>, 'DESC')`),
    /// for a translatable type only the revisions that affected `langcode`
    /// (`revision_translation_affected = 1`), at most `limit` from `offset`
    /// (the pager of the revision lists); and the count of all of them.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn revision_ids(
        &self,
        id: i64,
        langcode: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<i64>, usize), SqlStorageError> {
        let t = self.entity_type();
        let (Some(rev_key), Some(id_key)) = (t.key("revision"), t.key("id")) else {
            return Ok((Vec::new(), 0));
        };
        let mut args = Args::new();
        args.add(":id", id);
        let (table, filter) = match (langcode, t.revision_data_table) {
            (Some(l), Some(data)) => {
                args.add(":langcode", l);
                let rta = t
                    .key("revision_translation_affected")
                    .unwrap_or("revision_translation_affected");
                let lk = t.key("langcode").unwrap_or("langcode");
                (data, format!(" AND [{lk}] = :langcode AND [{rta}] = 1"))
            }
            _ => (t.revision_table.unwrap_or(t.base_table), String::new()),
        };
        let rows = self
            .connection()
            .fetch_all(
                &format!(
                    "SELECT [{rev_key}] FROM {{{table}}} WHERE [{id_key}] = :id{filter} ORDER BY [{rev_key}] DESC"
                ),
                &args,
            )
            .await?;
        let all: Vec<i64> = rows
            .iter()
            .filter_map(|r| r.get(rev_key).and_then(DbValue::as_i64))
            .collect();
        let total = all.len();
        Ok((all.into_iter().skip(offset).take(limit).collect(), total))
    }

    /// Loads an entity for an update (`load($id)`); its loaded values are
    /// the original values of the next save.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_entity(&self, id: i64) -> Result<Option<ContentEntity>, SqlStorageError> {
        // In a workspace: the tracked revision.
        if let Some(rev) =
            crate::workspaces::active_revision(self.connection(), self.entity_type(), id).await?
        {
            return self.load_revision_entity(rev).await;
        }
        let Some(values) = self.load(id).await? else {
            return Ok(None);
        };
        self.with_translations(values, None).await.map(Some)
    }

    /// A loaded entity: the default translation's values and the other
    /// translations of the default revision (`revision: None`) or of a
    /// revision.
    async fn with_translations(
        &self,
        values: EntityValues,
        revision: Option<i64>,
    ) -> Result<ContentEntity, SqlStorageError> {
        let t = self.entity_type();
        let mut entity = Self::loaded_entity(t, values);
        if !t.translatable {
            return Ok(entity);
        }
        entity.untranslatable =
            crate::sql::untranslatable_fields(self.connection(), t, &entity.bundle()).await?;
        let Some(id) = entity.id() else {
            return Ok(entity);
        };
        let langcodes = self.translation_langcodes(id, revision).await?;
        self.add_translations(&mut entity, id, revision, langcodes)
            .await?;
        Ok(entity)
    }

    /// A loaded entity of the default translation's values, without its
    /// other translations.
    fn loaded_entity(t: &'static EntityTypeDefinition, values: EntityValues) -> ContentEntity {
        ContentEntity {
            entity_type: t,
            fields: values.clone(),
            original: Some(values),
            new_revision: false,
            rta_enforced: false,
            others: Vec::new(),
            removed: Vec::new(),
            untranslatable: Vec::new(),
            default_revision: true,
            moderation_state: None,
            syncing: false,
            default_translation_affected_only: false,
        }
    }

    /// Adds the translations `langcodes` of the default revision
    /// (`revision: None`) or of a revision to a loaded entity.
    async fn add_translations(
        &self,
        entity: &mut ContentEntity,
        id: i64,
        revision: Option<i64>,
        langcodes: Vec<String>,
    ) -> Result<(), SqlStorageError> {
        for langcode in langcodes {
            if let Some(values) = self
                .load_translation_values(id, revision, &langcode, &entity.untranslatable)
                .await?
            {
                entity.others.push(Translation {
                    fields: values.clone(),
                    original: Some(values),
                    rta_enforced: false,
                });
            }
        }
        Ok(())
    }

    /// `loadMultiple($ids)` of entities: the entities of `ids` that exist,
    /// in the order of `ids` (duplicates once), each equal to
    /// [`Self::load_entity`]'s. The values come from
    /// [`SqlContentEntityStorage::load_multiple`] (one statement per table),
    /// the translations' langcodes from one statement, the untranslatable
    /// fields once per bundle. In a workspace each entity loads alone.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_entities(&self, ids: &[i64]) -> Result<Vec<ContentEntity>, SqlStorageError> {
        let t = self.entity_type();
        if crate::workspaces::active().is_some() && crate::workspaces::is_entity_type_supported(t) {
            let mut out: Vec<ContentEntity> = Vec::new();
            for id in ids {
                if out.iter().any(|e| e.id() == Some(*id)) {
                    continue;
                }
                if let Some(e) = self.load_entity(*id).await? {
                    out.push(e);
                }
            }
            return Ok(out);
        }
        let loaded = self.load_multiple(ids).await?;
        if !t.translatable {
            return Ok(loaded
                .into_iter()
                .map(|(_, values)| Self::loaded_entity(t, values))
                .collect());
        }
        let found: Vec<i64> = loaded.iter().map(|(id, _)| *id).collect();
        let mut others = self.translation_langcodes_multiple(&found).await?;
        let mut untranslatable: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        let mut out = Vec::with_capacity(loaded.len());
        for (id, values) in loaded {
            let mut entity = Self::loaded_entity(t, values);
            let bundle = entity.bundle();
            if !untranslatable.contains_key(&bundle) {
                let fields =
                    crate::sql::untranslatable_fields(self.connection(), t, &bundle).await?;
                untranslatable.insert(bundle.clone(), fields);
            }
            entity.untranslatable = untranslatable.get(&bundle).cloned().unwrap_or_default();
            // `with_translations()` reads the translations of `entity.id()`.
            let Some(entity_id) = entity.id() else {
                out.push(entity);
                continue;
            };
            let langcodes = if entity_id == id {
                others.remove(&id).unwrap_or_default()
            } else {
                self.translation_langcodes(entity_id, None).await?
            };
            self.add_translations(&mut entity, entity_id, None, langcodes)
                .await?;
            out.push(entity);
        }
        Ok(out)
    }

    /// [`Self::translation_langcodes`] of the default revisions of several
    /// entities with one statement per 500 (entities without translations
    /// are missing from the map).
    pub(crate) async fn translation_langcodes_multiple(
        &self,
        ids: &[i64],
    ) -> Result<std::collections::HashMap<i64, Vec<String>>, SqlStorageError> {
        let t = self.entity_type();
        let mut out: std::collections::HashMap<i64, Vec<String>> = std::collections::HashMap::new();
        let (Some(langcode), Some(default), Some(table), Some(id_key)) = (
            t.key("langcode"),
            t.key("default_langcode"),
            t.data_table,
            t.key("id"),
        ) else {
            return Ok(out);
        };
        // The request's memory cache first (the persistent entity cache
        // fills it); the others are read and remembered.
        let mut query: Vec<i64> = Vec::new();
        for id in ids {
            match crate::memory_cache::langcodes(t.id, *id) {
                Some(l) if !l.is_empty() => {
                    out.insert(*id, l);
                }
                Some(_) => {}
                None => query.push(*id),
            }
        }
        for chunk in query.chunks(500) {
            let mut args = rupal_database::Args::new();
            let mut list = String::new();
            for (i, id) in chunk.iter().enumerate() {
                if i > 0 {
                    list.push_str(", ");
                }
                let p = format!(":ids__{i}");
                list.push_str(&p);
                args.add(p, *id);
            }
            let rows = self
                .connection()
                .fetch_all(
                    &format!(
                        "SELECT \"{id_key}\" AS id, \"{langcode}\" AS lc FROM {{{table}}} WHERE \"{id_key}\" IN ({list}) AND \"{default}\" = 0"
                    ),
                    &args,
                )
                .await?;
            for r in &rows {
                if let (Some(id), Some(lc)) = (
                    r.get("id").and_then(DbValue::as_i64),
                    r.get("lc").and_then(DbValue::to_php_string),
                ) {
                    out.entry(id).or_default().push(lc);
                }
            }
        }
        for langcodes in out.values_mut() {
            langcodes.sort();
        }
        for id in &query {
            let l = out.get(id).cloned().unwrap_or_default();
            crate::memory_cache::set_langcodes(t.id, *id, &l);
        }
        Ok(out)
    }

    /// `EntityRepository::getActive()` (`load_latest_revision`, which
    /// content_moderation sets on the entity form routes of moderated entity
    /// types; `getLatestTranslationAffectedRevision()`): the latest
    /// revision that affected the translation `langcode` (the content
    /// language; `None`: the entity's default language), unless it was a
    /// default revision that no longer is; else the latest revision. The
    /// caller switches to the translation (`getTranslationFromContext()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_active_entity(
        &self,
        id: i64,
        langcode: Option<&str>,
    ) -> Result<Option<ContentEntity>, SqlStorageError> {
        let Some(default) = self.load_entity(id).await? else {
            return Ok(None);
        };
        let t = self.entity_type();
        let (Some(rev_key), Some(id_key), Some(revision_table)) =
            (t.key("revision"), t.key("id"), t.revision_table)
        else {
            return Ok(Some(default));
        };
        let langcode = langcode.map_or_else(|| default.langcode(), str::to_owned);
        let fetch_vid = |sql: String, with_langcode: bool| {
            let args = if with_langcode {
                rupal_database::args![":id" => id, ":langcode" => langcode.clone()]
            } else {
                rupal_database::args![":id" => id]
            };
            async move {
                Ok::<_, SqlStorageError>(
                    self.connection()
                        .fetch_field(&sql, &args)
                        .await?
                        .and_then(|v| v.to_php_string())
                        .and_then(|v| v.parse::<i64>().ok()),
                )
            }
        };
        let mut revision = None;
        if let (Some(table), Some(affected)) = (
            t.revision_data_table,
            t.key("revision_translation_affected"),
        ) {
            let vid = fetch_vid(
                format!(
                    "SELECT MAX([{rev_key}]) FROM {{{table}}} WHERE [{id_key}] = :id AND [langcode] = :langcode AND [{affected}] = 1"
                ),
                true,
            )
            .await?;
            if let Some(vid) = vid {
                let loaded = if Some(vid) == default.revision_id() {
                    Some(default.clone())
                } else {
                    self.load_revision_entity(vid).await?
                };
                // `wasDefaultRevision() && !isDefaultRevision()`: a former
                // default revision is not active.
                let was_default = match t.revision_metadata_key("revision_default") {
                    Some(field) if Some(vid) != default.revision_id() => fetch_vid(
                        format!(
                            "SELECT [{field}] FROM {{{revision_table}}} WHERE [{rev_key}] = {vid} AND [{id_key}] = :id"
                        ),
                        false,
                    )
                    .await?
                    .is_some_and(|v| v != 0),
                    _ => false,
                };
                if let Some(r) = loaded
                    && !(was_default && !r.is_default_revision())
                {
                    revision = Some(r);
                }
            }
        }
        if let Some(r) = revision {
            return Ok(Some(r));
        }
        // getLatestRevisionId().
        let latest = fetch_vid(
            format!("SELECT MAX([{rev_key}]) FROM {{{revision_table}}} WHERE [{id_key}] = :id"),
            false,
        )
        .await?;
        match latest {
            Some(vid) if Some(vid) != default.revision_id() => {
                Ok(self.load_revision_entity(vid).await?.or(Some(default)))
            }
            _ => Ok(Some(default)),
        }
    }

    /// `hasTranslationChanges()` of the active translation: untranslatable
    /// fields count, unless the translation is not the default one and
    /// only the default translation is affected by them.
    fn has_translation_changes(&self, entity: &ContentEntity) -> bool {
        let Some(original) = &entity.original else {
            return true;
        };
        let t = self.entity_type();
        let mut skip: Vec<&str> = t.revision_metadata_keys.iter().map(|(_, v)| *v).collect();
        if crate::workspaces::is_entity_type_supported(t) {
            skip.push(crate::workspaces::FIELD);
        }
        skip.extend(t.key("revision"));
        skip.extend(t.key("revision_translation_affected"));
        // ContentModerationState::getFieldsToSkipFromTranslationChangesCheck():
        // the parent revision ID changes on every save.
        if t.id == "content_moderation_state" {
            skip.push("content_entity_revision_id");
        }
        let skip_untranslatable =
            !entity.is_default_translation() && entity.default_translation_affected_only;
        for (name, items) in &entity.fields {
            if skip.contains(&name.as_str())
                || (skip_untranslatable && entity.untranslatable.iter().any(|f| f == name))
            {
                continue;
            }
            let Some(s) = self.table_mapping().storage(name) else {
                continue;
            };
            // Computed fields and ChangedFieldItemList::hasAffectingChanges().
            if s.custom_storage || s.field_type == "changed" {
                continue;
            }
            let filter = |items: &[Item]| -> Vec<Item> {
                items
                    .iter()
                    .filter(|i| !item_is_empty(&s.field_type, i))
                    .cloned()
                    .collect()
            };
            let before = original
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, i)| filter(i))
                .unwrap_or_default();
            if !items_equal(&filter(items), &before) {
                return true;
            }
        }
        false
    }

    /// `preSave()` of the fields, of the entity class and of the storage.
    ///
    /// Runs on the active translation: the default translation runs every
    /// part, another translation the parts of its translatable fields
    /// (`invokeFieldMethod()` calls the field methods of untranslatable
    /// fields on the default translation only).
    fn pre_save(&self, entity: &mut ContentEntity, ctx: &SaveContext<'_>) {
        let t = self.entity_type();
        let now = DbValue::Int(ctx.time.request_time());
        let is_default = entity.is_default_translation();
        let untranslatable = entity.untranslatable.clone();
        let field_method = |name: &str| is_default || !untranslatable.iter().any(|f| f == name);
        // FieldItemList::preSave(): filterEmptyItems() on every field.
        for (name, items) in &mut entity.fields {
            if !field_method(name) {
                continue;
            }
            if let Some(s) = self.table_mapping().storage(name) {
                items.retain(|i| !item_is_empty(&s.field_type, i));
            }
        }
        // ChangedItem::preSave().
        let changed: Vec<String> = entity
            .fields
            .iter()
            .filter(|(n, _)| {
                field_method(n)
                    && self
                        .table_mapping()
                        .storage(n)
                        .is_some_and(|s| s.field_type == "changed")
            })
            .map(|(n, _)| n.clone())
            .collect();
        for name in changed {
            match entity.get_value(&name, "value").cloned() {
                None => entity.set_value(&name, "value", now.clone()),
                // Not while syncing (a migration sets `changed` itself).
                Some(v) if !entity.is_new() && !entity.syncing => {
                    let original = entity
                        .original
                        .as_ref()
                        .and_then(|o| o.iter().find(|(n, _)| *n == name))
                        .and_then(|(_, i)| i.first())
                        .and_then(|i| prop(i, "value"))
                        .and_then(loose);
                    if loose(&v) == original && self.has_translation_changes(entity) {
                        entity.set_value(&name, "value", now.clone());
                    }
                }
                Some(_) => {}
            }
        }
        // Entity class preSave().
        match t.id {
            "node" => {
                if entity.get_value("uid", "target_id").is_none() {
                    entity.set_value("uid", "target_id", DbValue::Int(0));
                }
                if is_default && entity.get_value("revision_uid", "target_id").is_none() {
                    let owner = entity
                        .get_value("uid", "target_id")
                        .cloned()
                        .unwrap_or(DbValue::Int(0));
                    entity.set_value("revision_uid", "target_id", owner);
                }
            }
            "taxonomy_term" if is_default && entity.get("parent").is_empty() => {
                entity.set_value("parent", "target_id", DbValue::Int(0));
            }
            _ => {}
        }
        // ContentEntityStorageBase::doPreSave(): the revision default flag, of
        // a new revision or of a resaved revision that becomes the default
        // one (the workspace publisher).
        if is_default
            && (entity.new_revision || entity.default_revision)
            && let Some(field) = t.revision_metadata_key("revision_default")
        {
            entity.set_value(
                field,
                "value",
                DbValue::Int(i64::from(entity.default_revision)),
            );
        }
        // populateAffectedRevisionTranslations().
        if t.translatable
            && t.revisionable
            && let Some(field) = t.key("revision_translation_affected")
        {
            let current = entity.get_value(field, "value").cloned();
            if current.is_none() || (entity.new_revision && !entity.rta_enforced) {
                let affected = if self.has_translation_changes(entity) {
                    DbValue::Int(1)
                } else {
                    DbValue::Null
                };
                if let Some((_, v)) = entity.fields.iter_mut().find(|(n, _)| n == field) {
                    *v = vec![vec![("value".to_owned(), affected)]];
                }
            }
        }
    }

    /// The record of a shared table (`mapToStorageRecord()`), without empty
    /// serial columns.
    fn record(&self, entity: &ContentEntity, table: &str) -> Vec<(String, DbValue)> {
        let mapping = self.table_mapping();
        let t = self.entity_type();
        let Some(mt) = mapping.table(table) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for field in &mt.fields {
            let Some(s) = mapping.storage(field) else {
                continue;
            };
            for (p, column) in mapping.column_names(field) {
                let raw = entity
                    .get(field)
                    .first()
                    .and_then(|i| prop(i, &p))
                    .cloned()
                    .unwrap_or(DbValue::Null);
                let value = cast_value(s.columns.get(p.as_str()), raw);
                let serial = (table == t.base_table && Some(column.as_str()) == t.key("id"))
                    || (Some(table) == t.revision_table
                        && Some(column.as_str()) == t.key("revision"));
                let empty = match &value {
                    DbValue::Null => true,
                    DbValue::Int(0) => {
                        !(t.id == "user" && entity.get_value(field, "value").is_some())
                    }
                    _ => false,
                };
                if serial && empty {
                    continue;
                }
                out.push((column, value));
            }
        }
        out
    }

    async fn insert(
        &self,
        table: &str,
        record: Vec<(String, DbValue)>,
    ) -> Result<Option<i64>, SqlStorageError> {
        let mut q = self.connection().insert(table);
        q.set(record);
        Ok(self.connection().execute_insert(&q).await?)
    }

    async fn update_row(
        &self,
        table: &str,
        record: Vec<(String, DbValue)>,
        key: &str,
        id: i64,
    ) -> Result<(), SqlStorageError> {
        let mut q = self.connection().update(table);
        q.fields(record).condition(key, id, "=");
        self.connection().execute_update(&q).await?;
        Ok(())
    }

    async fn delete_rows(
        &self,
        table: &str,
        conditions: &[(&str, i64)],
    ) -> Result<(), SqlStorageError> {
        let mut q = self.connection().delete(table);
        for (k, v) in conditions {
            q.condition(k, *v, "=");
        }
        self.connection().execute_delete(&q).await?;
        Ok(())
    }

    /// `save()`: writes the entity in one transaction and runs the side
    /// effects listed in the module documentation. Returns the entity ID.
    ///
    /// # Errors
    ///
    /// A database error; the transaction is rolled back. An entity of a
    /// bundle that a `content_moderation` workflow moderates runs
    /// content_moderation's presave and insert/update hooks in the same
    /// transaction ([`crate::moderation`]).
    pub async fn save(
        &self,
        entity: &mut ContentEntity,
        ctx: &SaveContext<'_>,
    ) -> Result<i64, SqlStorageError> {
        let conn = self.connection();
        let workflow =
            crate::access::moderation_workflow(conn, entity.entity_type.id, &entity.bundle())
                .await
                .map_err(|e| SqlStorageError::Query(format!("content moderation workflow: {e}")))?;
        let is_update = !entity.is_new();
        // ContentTranslationHooks::entityBundleInfoAlter(): a moderated
        // bundle's untranslatable fields affect the default translation only.
        if workflow.is_some() {
            entity.default_translation_affected_only = true;
        }
        // The storage works on the default translation (the others are
        // visited one by one); the caller's active translation comes back.
        let active = entity.langcode();
        entity.switch_to_default();
        let loaded_revision = entity.loaded_revision_id();
        // ContentEntityStorageBase::doPreSave(): a loaded revision that was a
        // default revision cannot be saved in place as a non-default one
        // (NodeBulkUpdate's reassign of older revisions hits this in PHP
        // 12.0.0-rc1).
        let was_default = entity
            .entity_type
            .revision_metadata_key("revision_default")
            .and_then(|k| {
                entity
                    .original
                    .as_ref()?
                    .iter()
                    .find(|(n, _)| n == k)
                    .and_then(|(_, i)| i.first())
                    .and_then(|i| prop(i, "value"))
                    .and_then(loose)
            })
            .is_none_or(|v| v != "0");
        if is_update
            && entity.entity_type.revisionable
            && entity.original.is_some()
            && was_default
            && !entity.default_revision
            && !entity.new_revision
        {
            entity.switch_translation(&active);
            return Err(SqlStorageError::Query(format!(
                "An existing default revision of the '{}' entity type can not be changed to a non-default revision.",
                entity.entity_type.id
            )));
        }
        if workflow.is_some() && crate::workspaces::active().is_some() {
            return Err(SqlStorageError::NotImplemented(
                "a moderated entity in a workspace".into(),
            ));
        }
        let tx = conn.start_transaction(None).await?;
        let result = async {
            // EntityOperations::entityPresave().
            let state = match &workflow {
                Some(w) => Some(crate::moderation::presave(conn, entity, w).await?),
                None => None,
            };
            // workspaces' EntityOperations::entityPresave(), after content_moderation's.
            let ws = crate::workspaces::presave(entity)?;
            let id = self.do_save(entity, ctx).await?;
            self.workspace_post_save(entity, ctx, &ws, is_update, loaded_revision)
                .await?;
            // EntityOperations::entityInsert()/entityUpdate().
            if let (Some(w), Some(state)) = (&workflow, &state) {
                crate::moderation::update_or_create_state(
                    conn,
                    entity,
                    &active,
                    loaded_revision,
                    w,
                    state,
                    ctx,
                )
                .await?;
            }
            Ok::<i64, SqlStorageError>(id)
        }
        .await;
        if result.is_err() {
            entity.switch_translation(&active);
        }
        match result {
            Ok(id) => {
                tx.commit(conn).await?;
                for o in &mut entity.others {
                    o.original = Some(o.fields.clone());
                    o.rta_enforced = false;
                }
                entity.removed.clear();
                let tags = save_cache_tags(entity.entity_type, &entity.bundle(), id, is_update);
                rupal_cache::invalidate_tags_now(conn, &tags)
                    .await
                    .map_err(|e| SqlStorageError::Config(format!("cache tags: {e}")))?;
                entity.original = Some(entity.fields.clone());
                entity.new_revision = false;
                entity.rta_enforced = false;
                // resetCache([$id]): the memory cache and PHP's persistent
                // cache item.
                crate::memory_cache::reset_cache(conn, entity.entity_type.id, &[id]).await;
                entity.switch_translation(&active);
                Ok(id)
            }
            Err(e) => {
                tx.rollback(conn).await?;
                Err(e)
            }
        }
    }

    /// workspaces' `entityInsert()`/`entityUpdate()`
    /// (`WorkspaceProviderBase`): track the new revision; a published entity
    /// created in a workspace gets a second, published pending revision.
    async fn workspace_post_save(
        &self,
        entity: &mut ContentEntity,
        ctx: &SaveContext<'_>,
        ws: &crate::workspaces::WorkspaceSave,
        is_update: bool,
        loaded_revision: Option<i64>,
    ) -> Result<(), SqlStorageError> {
        let Some(workspace) = &ws.workspace else {
            return Ok(());
        };
        if !crate::workspaces::is_entity_supported(entity) {
            return Ok(());
        }
        let t = self.entity_type();
        let (Some(id), Some(vid)) = (entity.id(), entity.revision_id()) else {
            return Ok(());
        };
        if is_update && loaded_revision == Some(vid) {
            return Ok(());
        }
        crate::workspaces::track_entity(
            self.connection(),
            workspace,
            t,
            id,
            vid,
            entity.is_default_revision(),
        )
        .await?;
        if ws.initial_published
            && let Some(key) = t.key("published")
        {
            // `$entity->setPublished(); setNewRevision(); isDefaultRevision(FALSE);
            // save()`: the loaded revision is the one just written.
            entity.original = Some(entity.fields.clone());
            entity.set(key, vec![vec![("value".to_owned(), DbValue::Int(1))]]);
            entity.new_revision = true;
            entity.default_revision = false;
            let again = crate::workspaces::presave(entity)?;
            self.do_save(entity, ctx).await?;
            if let (Some(workspace), Some(vid2)) = (&again.workspace, entity.revision_id())
                && Some(vid2) != Some(vid)
            {
                crate::workspaces::track_entity(
                    self.connection(),
                    workspace,
                    t,
                    id,
                    vid2,
                    entity.is_default_revision(),
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn do_save(
        &self,
        entity: &mut ContentEntity,
        ctx: &SaveContext<'_>,
    ) -> Result<i64, SqlStorageError> {
        let t = self.entity_type();
        let is_new = entity.is_new();
        if is_new {
            entity.new_revision = t.revisionable;
        }
        self.pre_save(entity, ctx);
        // The other translations (default first, then langcode order).
        let langcodes = entity.translation_langcodes();
        let default_lc = entity.langcode();
        let new_revision = entity.new_revision;
        for lc in langcodes.iter().filter(|l| **l != default_lc) {
            entity.switch_translation(lc);
            entity.new_revision = new_revision;
            self.pre_save(entity, ctx);
            entity.switch_translation(&default_lc);
        }
        entity.new_revision = new_revision;
        entity.sync_untranslatable();
        let id_key = t.key("id").unwrap_or_default();
        let rev_key = t.key("revision");
        // Base and revision tables.
        let id = if is_new {
            let record = self.record(entity, t.base_table);
            let id = match entity.id() {
                Some(id) => {
                    self.insert(t.base_table, record).await?;
                    id
                }
                None => self
                    .insert(t.base_table, record)
                    .await?
                    .ok_or_else(|| SqlStorageError::Config(format!("{}: no insert ID", t.id)))?,
            };
            entity.set_key("id", DbValue::Int(id));
            id
        } else {
            entity
                .id()
                .ok_or_else(|| SqlStorageError::Config(format!("{}: no ID", t.id)))?
        };
        if let (Some(rev_table), Some(rev_key)) = (t.revision_table, rev_key) {
            if entity.new_revision {
                let mut record = self.record(entity, rev_table);
                record.retain(|(c, _)| c != rev_key);
                let vid = self
                    .insert(rev_table, record)
                    .await?
                    .ok_or_else(|| SqlStorageError::Config(format!("{}: no revision ID", t.id)))?;
                entity.set_key("revision", DbValue::Int(vid));
            } else if let Some(vid) = entity.revision_id() {
                let record = self.record(entity, rev_table);
                self.update_row(rev_table, record, rev_key, vid).await?;
            }
        }
        // A pending (non-default) revision only writes the revision tables.
        let default = is_new || entity.default_revision;
        if default && (!is_new || t.revisionable) {
            let record: Vec<(String, DbValue)> = self
                .record(entity, t.base_table)
                .into_iter()
                .filter(|(c, _)| c != id_key)
                .collect();
            self.update_row(t.base_table, record, id_key, id).await?;
        }
        let vid = entity.revision_id().unwrap_or(id);
        // The revision and ID keys are set now: every translation gets them.
        entity.sync_untranslatable();
        // Data tables: one row per translation (saveToSharedTables()); a
        // pending revision keeps them.
        if let Some(table) = t.data_table
            && default
        {
            if !is_new {
                self.delete_rows(table, &[(id_key, id)]).await?;
            }
            for record in self.translation_records(entity, table, &langcodes) {
                self.insert(table, record).await?;
            }
        }
        if let (Some(table), Some(rev_key)) = (t.revision_data_table, rev_key) {
            if !is_new && !entity.new_revision {
                self.delete_rows(table, &[(rev_key, vid)]).await?;
            }
            for record in self.translation_records(entity, table, &langcodes) {
                self.insert(table, record).await?;
            }
        }
        self.save_dedicated(entity, id, vid, is_new).await?;
        self.post_save(entity, id, is_new, ctx.time.request_time())
            .await?;
        Ok(id)
    }

    /// The records of a shared table for each translation (`langcodes`,
    /// default first); the default translation is active before and after.
    fn translation_records(
        &self,
        entity: &mut ContentEntity,
        table: &str,
        langcodes: &[String],
    ) -> Vec<Vec<(String, DbValue)>> {
        let default_lc = entity.langcode();
        let mut out = vec![self.record(entity, table)];
        for lc in langcodes.iter().filter(|l| **l != default_lc) {
            if entity.switch_translation(lc) {
                out.push(self.record(entity, table));
                entity.switch_translation(&default_lc);
            }
        }
        out
    }

    /// `saveToDedicatedTables()`.
    async fn save_dedicated(
        &self,
        entity: &ContentEntity,
        id: i64,
        vid: i64,
        is_new: bool,
    ) -> Result<(), SqlStorageError> {
        let t = self.entity_type();
        let mapping = self.table_mapping();
        let bundle = entity.bundle();
        let langcode = entity.langcode();
        // Translatable fields: the items of every translation, each with its
        // langcode; untranslatable ones: the default translation's.
        let mut others: Vec<(String, EntityValues)> = Vec::new();
        for o in &entity.others {
            others.push((values_langcode(t, &o.fields), o.fields.clone()));
        }
        others.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, items) in &entity.fields {
            let Some(s) = mapping.storage(name) else {
                continue;
            };
            if !requires_dedicated_table_storage(s) || allows_shared_table_storage(s) {
                continue;
            }
            let table = mapping.dedicated_data_table_name(s);
            let revision_table = (t.revisionable && s.revisionable)
                .then(|| mapping.dedicated_revision_table_name(s));
            // `saveToDedicatedTables()`: a pending revision writes only the
            // revision table.
            let write_data = is_new || entity.default_revision || revision_table.is_none();
            if !is_new {
                if write_data {
                    self.delete_rows(&table, &[("entity_id", id)]).await?;
                }
                if let Some(rt) = &revision_table {
                    self.delete_rows(rt, &[("entity_id", id), ("revision_id", vid)])
                        .await?;
                }
            }
            let columns = mapping.column_names(name);
            let limit = usize::try_from(s.cardinality).unwrap_or(usize::MAX);
            let mut sets: Vec<(&str, &[Item])> = vec![(langcode.as_str(), items.as_slice())];
            if t.translatable && !entity.untranslatable.iter().any(|f| f == name) {
                for (lc, values) in &others {
                    if let Some((_, i)) = values.iter().find(|(n, _)| n == name) {
                        sets.push((lc.as_str(), i.as_slice()));
                    }
                }
            }
            for (lc, items) in sets {
                let kept = items.iter().filter(|i| !item_is_empty(&s.field_type, i));
                for (delta, item) in (0i64..).zip(kept.take(limit)) {
                    let mut record: Vec<(String, DbValue)> = vec![
                        ("entity_id".to_owned(), DbValue::Int(id)),
                        ("revision_id".to_owned(), DbValue::Int(vid)),
                        ("bundle".to_owned(), DbValue::Str(bundle.clone())),
                        ("delta".to_owned(), DbValue::Int(delta)),
                        ("langcode".to_owned(), DbValue::Str(lc.to_owned())),
                    ];
                    for (p, column) in &columns {
                        let raw = prop(item, p).cloned().unwrap_or(DbValue::Null);
                        record.push((column.clone(), cast_value(s.columns.get(p.as_str()), raw)));
                    }
                    if write_data {
                        self.insert(&table, record.clone()).await?;
                    }
                    if let Some(rt) = &revision_table {
                        self.insert(rt, record).await?;
                    }
                }
            }
        }
        Ok(())
    }

    /// `postSave()` side effects with rows: `file_usage`, `taxonomy_index`.
    async fn post_save(
        &self,
        entity: &ContentEntity,
        id: i64,
        is_new: bool,
        now: i64,
    ) -> Result<(), SqlStorageError> {
        let t = self.entity_type();
        let mapping = self.table_mapping();
        // FileFieldItemList::postSave().
        let new_revision_saved = entity.original.as_ref().is_some_and(|o| {
            let rev = t.key("revision").unwrap_or_default();
            let before = o
                .iter()
                .find(|(n, _)| n == rev)
                .and_then(|(_, i)| i.first())
                .and_then(|i| prop(i, "value"))
                .and_then(DbValue::as_i64);
            before != entity.revision_id()
        });
        for (name, items) in &entity.fields {
            let Some(s) = mapping.storage(name) else {
                continue;
            };
            if !matches!(s.field_type.as_str(), "file" | "image") {
                continue;
            }
            let ids: Vec<i64> = items
                .iter()
                .filter_map(|i| prop(i, "target_id").and_then(DbValue::as_i64))
                .collect();
            if is_new || new_revision_saved {
                for fid in &ids {
                    file_usage_add(self.connection(), *fid, "file", t.id, id).await?;
                    file_set_permanent(self.connection(), *fid, now).await?;
                }
                continue;
            }
            let original_ids: Vec<i64> = entity
                .original
                .as_ref()
                .and_then(|o| o.iter().find(|(n, _)| n == name))
                .map(|(_, items)| {
                    items
                        .iter()
                        .filter_map(|i| prop(i, "target_id").and_then(DbValue::as_i64))
                        .collect()
                })
                .unwrap_or_default();
            for fid in original_ids.iter().filter(|f| **f != 0 && !ids.contains(f)) {
                file_usage_delete(self.connection(), *fid, "file", t.id, id).await?;
            }
            for fid in ids.iter().filter(|f| !original_ids.contains(f)) {
                file_usage_add(self.connection(), *fid, "file", t.id, id).await?;
                file_set_permanent(self.connection(), *fid, now).await?;
            }
        }
        if t.id == "node" {
            self.taxonomy_index(entity, id, is_new).await?;
        }
        if is_new {
            self.comment_statistics_create(entity, id, now).await?;
        }
        self.editor_file_usage(entity, id, is_new || new_revision_saved, now)
            .await?;
        Ok(())
    }

    /// The editor module's `hook_entity_insert()` and `hook_entity_update()`
    /// (`EditorHooks::entityInsert()`/`entityUpdate()`): the files that the
    /// formatted text fields reference by `data-entity-uuid` become
    /// permanent and get an `editor` usage; on an update without a new
    /// revision only the added references count and the removed ones lose
    /// one usage. `all`: a new entity or a new revision (every reference
    /// counts).
    async fn editor_file_usage(
        &self,
        entity: &ContentEntity,
        id: i64,
        all: bool,
        now: i64,
    ) -> Result<(), SqlStorageError> {
        let t = self.entity_type();
        let mapping = self.table_mapping();
        // _editor_get_formatted_text_fields(): the TextItemBase field types.
        let fields: Vec<(&str, bool)> = mapping
            .storages()
            .iter()
            .filter(|s| {
                matches!(
                    s.field_type.as_str(),
                    "text" | "text_long" | "text_with_summary"
                )
            })
            .map(|s| (s.name.as_str(), s.field_type == "text_with_summary"))
            .collect();
        // getFileUuidsByField().
        let uuids_by_field = |values: &[(String, Vec<Item>)]| -> Vec<(String, Vec<String>)> {
            fields
                .iter()
                .map(|(name, summary)| {
                    let mut text = String::new();
                    if let Some((_, items)) = values.iter().find(|(n, _)| n == name) {
                        for item in items {
                            if let Some(v) = prop(item, "value").and_then(DbValue::to_php_string) {
                                text.push_str(&v);
                            }
                            if *summary
                                && let Some(v) =
                                    prop(item, "summary").and_then(DbValue::to_php_string)
                            {
                                text.push_str(&v);
                            }
                        }
                    }
                    ((*name).to_owned(), editor_file_uuids(&text))
                })
                .collect()
        };
        let current = uuids_by_field(&entity.fields);
        let original = entity.original.as_deref().map(uuids_by_field);
        let none = |l: &[(String, Vec<String>)]| l.iter().all(|(_, u)| u.is_empty());
        if none(&current) && original.as_deref().is_none_or(none) {
            return Ok(());
        }
        let conn = self.connection();
        if !module_installed(conn, "editor").await? {
            return Ok(());
        }
        let diff = |a: &[String], b: &[String]| -> Vec<String> {
            a.iter().filter(|u| !b.contains(u)).cloned().collect()
        };
        let mut add: Vec<String> = Vec::new();
        let mut remove: Vec<String> = Vec::new();
        match (&original, all) {
            (Some(original), false) => {
                for (field, uuids) in &current {
                    let before = original
                        .iter()
                        .find(|(f, _)| f == field)
                        .map(|(_, u)| u.as_slice())
                        .unwrap_or_default();
                    add.extend(diff(uuids, before));
                }
                for (field, uuids) in original {
                    let after = current
                        .iter()
                        .find(|(f, _)| f == field)
                        .map(|(_, u)| u.as_slice())
                        .unwrap_or_default();
                    remove.extend(diff(uuids, after));
                }
            }
            _ => {
                for (_, uuids) in &current {
                    add.extend(uuids.iter().cloned());
                }
            }
        }
        for uuid in add {
            // recordFileUsage(): a temporary file becomes permanent first.
            if let Some(fid) = file_by_uuid(conn, &uuid).await? {
                file_set_permanent(conn, fid, now).await?;
                file_usage_add(conn, fid, "editor", t.id, id).await?;
            }
        }
        for uuid in remove {
            // deleteFileUsage($uuids, $entity, 1).
            if let Some(fid) = file_by_uuid(conn, &uuid).await? {
                file_usage_delete(conn, fid, "editor", t.id, id).await?;
            }
        }
        Ok(())
    }

    /// comment `hook_entity_insert()` → `CommentStatistics::create()`: one
    /// `comment_entity_statistics` row per comment field the new entity has
    /// (no comment yet: `cid` 0, the entity's changed time and owner), while
    /// the state `comment.maintain_entity_statistics` is TRUE.
    async fn comment_statistics_create(
        &self,
        entity: &ContentEntity,
        id: i64,
        now: i64,
    ) -> Result<(), SqlStorageError> {
        let t = self.entity_type();
        let mapping = self.table_mapping();
        let fields: Vec<&str> = mapping
            .storages()
            .iter()
            .filter(|s| s.field_type == "comment")
            .map(|s| s.name.as_str())
            .filter(|name| entity.fields.iter().any(|(n, _)| n == name))
            .collect();
        if fields.is_empty() {
            return Ok(());
        }
        let conn = self.connection();
        let state = conn
            .fetch_all(
                "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = 'comment.maintain_entity_statistics'",
                &Args::new(),
            )
            .await?;
        // PHP format (`b:1;`) or, after an import, JSON (`true`).
        let maintain = state
            .first()
            .and_then(|r| r.get("value"))
            .and_then(DbValue::to_php_string)
            .and_then(|v| rupal_keyvalue::decode_stored_php(v.as_bytes()).ok())
            .is_some_and(|v| v == rupal_php_compat::Value::Bool(true));
        if !maintain {
            return Ok(());
        }
        let int = |field: &str, property: &str| {
            entity.get_value(field, property).and_then(DbValue::as_i64)
        };
        // EntityOwnerInterface::getOwnerId(); EntityChangedInterface:
        // getChangedTimeAcrossTranslations() (one translation here).
        let owner = t
            .key("owner")
            .or_else(|| t.key("uid"))
            .and_then(|k| int(k, "target_id"))
            .unwrap_or(0);
        let changed = int("changed", "value").unwrap_or(now);
        for field in fields {
            let mut args = Args::new();
            args.add(":id", id);
            args.add(":t", t.id);
            args.add(":f", field);
            args.add(":ts", changed);
            args.add(":uid", owner);
            conn.query(
                "INSERT INTO {comment_entity_statistics} ([entity_id], [entity_type], [field_name], [cid], [last_comment_timestamp], [last_comment_name], [last_comment_uid], [comment_count]) VALUES (:id, :t, :f, 0, :ts, NULL, :uid, 0)",
                &args,
            )
            .await?;
        }
        Ok(())
    }

    /// `taxonomy_build_node_index()` (taxonomy `hook_node_insert()` and
    /// `hook_node_update()` for the default revision), with
    /// `taxonomy.settings:maintain_index_table` = TRUE.
    async fn taxonomy_index(
        &self,
        entity: &ContentEntity,
        id: i64,
        is_new: bool,
    ) -> Result<(), SqlStorageError> {
        let conn = self.connection();
        // TaxonomyHooks::nodeUpdate(): a pending revision keeps the index.
        if !is_new && !entity.default_revision {
            return Ok(());
        }
        if !is_new {
            self.delete_rows("taxonomy_index", &[("nid", id)]).await?;
        }
        let int = |f: &str| {
            entity
                .get_value(f, "value")
                .and_then(DbValue::as_i64)
                .unwrap_or(0)
        };
        let status = int("status");
        if status == 0 {
            return Ok(());
        }
        let mut tids: Vec<i64> = Vec::new();
        for (name, items) in &entity.fields {
            let Some(s) = self.table_mapping().storage(name) else {
                continue;
            };
            let target = s.settings.get("target_type").and_then(Value::as_str);
            if !matches!(s.field_type.as_str(), "entity_reference")
                || target != Some("taxonomy_term")
            {
                continue;
            }
            for i in items {
                if let Some(tid) = prop(i, "target_id").and_then(DbValue::as_i64)
                    && !tids.contains(&tid)
                {
                    tids.push(tid);
                }
            }
        }
        for tid in tids {
            let mut q = conn.merge("taxonomy_index");
            q.keys([
                ("nid", DbValue::Int(id)),
                ("tid", DbValue::Int(tid)),
                ("status", DbValue::Int(status)),
            ])
            .fields([
                ("sticky", DbValue::Int(int("sticky"))),
                ("created", DbValue::Int(int("created"))),
            ]);
            conn.execute_merge(&q).await?;
        }
        Ok(())
    }
}

/// `_editor_parse_file_uuids($text)`: the `data-entity-uuid` of every
/// element with `data-entity-type="file"`, in document order, duplicates
/// kept.
#[must_use]
pub fn editor_file_uuids(text: &str) -> Vec<String> {
    if !text.contains("data-entity-uuid") {
        return Vec::new();
    }
    let document = rupal_component::html::load(text);
    rupal_component::html::elements(&document)
        .into_iter()
        .filter_map(|(_, attrs)| {
            let get = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
            (get("data-entity-type").as_deref() == Some("file"))
                .then(|| get("data-entity-uuid"))
                .flatten()
        })
        .collect()
}

/// The `fid` of the file with `uuid` (`loadEntityByUuid('file', $uuid)`).
///
/// # Errors
///
/// A database error.
pub async fn file_by_uuid(conn: &Connection, uuid: &str) -> Result<Option<i64>, SqlStorageError> {
    let mut args = Args::new();
    args.add(":uuid", uuid);
    Ok(conn
        .fetch_field(
            "SELECT [fid] FROM {file_managed} WHERE [uuid] = :uuid",
            &args,
        )
        .await?
        .as_ref()
        .and_then(DbValue::as_i64))
}

/// True if `module` is installed (`core.extension`, PHP format).
///
/// # Errors
///
/// A database error.
pub async fn module_installed(conn: &Connection, module: &str) -> Result<bool, SqlStorageError> {
    let data = conn
        .fetch_field(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = 'core.extension'",
            &Args::new(),
        )
        .await?;
    let text = match data {
        Some(DbValue::Bytes(b)) => String::from_utf8_lossy(&b).into_owned(),
        Some(v) => v.to_php_string().unwrap_or_default(),
        None => String::new(),
    };
    Ok(text.contains(&format!("s:{}:\"{module}\";i:", module.len())))
}

/// `DatabaseFileUsageBackend::add()` with count 1.
///
/// # Errors
///
/// A database error.
pub async fn file_usage_add(
    conn: &Connection,
    fid: i64,
    module: &str,
    entity_type: &str,
    id: i64,
) -> Result<(), SqlStorageError> {
    let mut q = conn.merge("file_usage");
    q.keys([
        ("fid", DbValue::Int(fid)),
        ("module", DbValue::Str(module.to_owned())),
        ("type", DbValue::Str(entity_type.to_owned())),
        ("id", DbValue::Str(id.to_string())),
    ])
    .fields([("count", DbValue::Int(1))]);
    let mut args = Args::new();
    args.add(":count", 1);
    q.expression("count", "[count] + :count", args);
    conn.execute_merge(&q).await?;
    Ok(())
}

/// `FileUsageBase::add()`: "Make sure that a used file is permanent"
/// (`$file->setPermanent(); $file->save();`): status 1, `changed` = the
/// request time, the tags `file:<fid>` and `file_list`.
///
/// # Errors
///
/// A database error.
pub async fn file_set_permanent(
    conn: &Connection,
    fid: i64,
    now: i64,
) -> Result<(), SqlStorageError> {
    let mut args = Args::new();
    args.add(":fid", fid);
    args.add(":now", now);
    let r = conn
        .query(
            "UPDATE {file_managed} SET [status] = 1, [changed] = :now WHERE [fid] = :fid AND [status] <> 1",
            &args,
        )
        .await?;
    if r.rows_affected > 0 {
        rupal_cache::invalidate_tags_now(conn, &[format!("file:{fid}"), "file_list".into()])
            .await
            .map_err(|e| SqlStorageError::Config(format!("cache tags: {e}")))?;
        crate::memory_cache::reset_cache(conn, "file", &[fid]).await;
    }
    Ok(())
}

/// `DatabaseFileUsageBackend::delete()` with count 1: decrements the usage
/// and removes the row at zero.
///
/// # Errors
///
/// A database error.
pub async fn file_usage_delete(
    conn: &Connection,
    fid: i64,
    module: &str,
    entity_type: &str,
    id: i64,
) -> Result<(), SqlStorageError> {
    let mut args = Args::new();
    args.add(":fid", fid);
    args.add(":module", module);
    args.add(":type", entity_type);
    args.add(":id", id.to_string());
    conn.query(
        "DELETE FROM {file_usage} WHERE [fid] = :fid AND [module] = :module AND [type] = :type AND [id] = :id AND [count] <= 1",
        &args,
    )
    .await?;
    conn.query(
        "UPDATE {file_usage} SET [count] = [count] - 1 WHERE [fid] = :fid AND [module] = :module AND [type] = :type AND [id] = :id AND [count] > 0",
        &args,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::PhpArray;

    fn info(ty: &str, not_null: bool) -> Value {
        let mut a = PhpArray::new();
        a.insert("type", Value::str(ty));
        a.insert("not null", Value::Bool(not_null));
        Value::Array(a)
    }

    /// `SqlContentEntityStorageSchema::castValue()`.
    #[test]
    fn cast_value_like_php() {
        let int = info("int", true);
        assert_eq!(cast_value(Some(&int), DbValue::Null), DbValue::Int(0));
        assert_eq!(
            cast_value(Some(&int), DbValue::Str("12abc".into())),
            DbValue::Int(12)
        );
        assert_eq!(cast_value(Some(&int), DbValue::Float(1.9)), DbValue::Int(1));
        let nullable = info("int", false);
        assert_eq!(cast_value(Some(&nullable), DbValue::Null), DbValue::Null);
        let text = info("varchar", true);
        assert_eq!(
            cast_value(Some(&text), DbValue::Null),
            DbValue::Str(String::new())
        );
        assert_eq!(
            cast_value(Some(&text), DbValue::Int(5)),
            DbValue::Str("5".into())
        );
        let float = info("float", false);
        assert_eq!(
            cast_value(Some(&float), DbValue::Int(2)),
            DbValue::Float(2.0)
        );
    }

    /// `$entity->set($name, $value)` shapes.
    #[test]
    fn items_from_php_shapes() {
        assert_eq!(
            items_from_php(&Value::Int(3), "target_id"),
            vec![vec![("target_id".to_owned(), DbValue::Int(3))]]
        );
        let mut item = PhpArray::new();
        item.insert("value", Value::str("x"));
        item.insert("format", Value::Null);
        let one = Value::Array(item.clone());
        assert_eq!(
            items_from_php(&one, "value"),
            vec![vec![
                ("value".to_owned(), DbValue::Str("x".into())),
                ("format".to_owned(), DbValue::Null)
            ]]
        );
        let mut list = PhpArray::new();
        list.push(Value::Bool(true));
        list.push(Value::Array(item));
        assert_eq!(items_from_php(&Value::Array(list), "value").len(), 2);
        assert!(items_from_php(&Value::Null, "value").is_empty());
    }

    #[test]
    fn empty_items() {
        let item = |v: DbValue| vec![("value".to_owned(), v)];
        assert!(item_is_empty("string", &item(DbValue::Str(String::new()))));
        // NumericItemBase::isEmpty(): `empty($value) && (string) $value !== '0'`.
        assert!(item_is_empty("integer", &item(DbValue::Str(String::new()))));
        assert!(!item_is_empty("integer", &item(DbValue::Str("0".into()))));
        assert!(!item_is_empty("integer", &item(DbValue::Int(0))));
        assert!(!item_is_empty("boolean", &item(DbValue::Int(0))));
        assert!(item_is_empty("boolean", &item(DbValue::Null)));
    }
}

/// Core content entity types with a `canonical` link template.
const CANONICAL_LINK_TYPES: [&str; 7] = [
    "node",
    "menu_link_content",
    "user",
    "taxonomy_term",
    "comment",
    "block_content",
    "media",
];

/// `EntityBase::invalidateTagsOnSave($update)`: the list cache tags
/// (`<type>_list`, `<type>_list:<bundle>`), `4xx-response` for types with a
/// canonical link, and on update the entity's own tag (`<type>:<id>`).
pub fn save_cache_tags(
    t: &EntityTypeDefinition,
    bundle: &str,
    id: i64,
    update: bool,
) -> Vec<String> {
    let mut tags = vec![format!("{}_list", t.id)];
    if t.key("bundle").is_some() {
        tags.push(format!("{}_list:{bundle}", t.id));
    }
    if CANONICAL_LINK_TYPES.contains(&t.id) {
        tags.push("4xx-response".to_owned());
    }
    if update {
        tags.push(format!("{}:{id}", t.id));
    }
    tags
}

#[cfg(test)]
mod cache_tag_tests {
    use super::*;

    #[test]
    fn invalidate_tags_on_save_like_php() {
        let node = crate::entity_type::entity_type("node").unwrap();
        assert_eq!(
            save_cache_tags(node, "article", 1, true),
            ["node_list", "node_list:article", "4xx-response", "node:1"]
        );
        // A new entity: only the list tags (and 4xx-response).
        assert_eq!(
            save_cache_tags(node, "article", 5, false),
            ["node_list", "node_list:article", "4xx-response"]
        );
    }
}
