//! Entity query, SQL backend (`Drupal\Core\Entity\Query\Sql\Query`,
//! `Condition`, `Tables`): conditions on base and configurable fields
//! (`field_tags.target_id`, `body.value`), condition groups, `exists`,
//! `notExists`, sorts, range and count, on `rupal-database`.
//!
//! The SQL follows PHP: `base_table` is the base table; a shared-table field
//! joins the data table (or the base table again) once per condition group
//! prefix, a dedicated field joins `<entity>__<field>` on `entity_id` and
//! `deleted = 0`; joins are `INNER` inside `AND` groups and `LEFT` inside
//! `OR` groups, for `IS NULL` and for sorts. A query with a range or count on
//! an entity type with a data table groups by the ID columns; a sort column
//! that is not grouped is sorted by `MIN()`/`MAX()`. String properties with
//! `case_sensitive: FALSE` turn `=`/`<>` into `LIKE`/`NOT LIKE`
//! (`translateCondition()`).
//!
//! Relationships (`uid.entity:user.name`, `field_tags.entity.name`,
//! `field_tags.0.target_id`) follow `Tables::addField()`: the target's base
//! table is `LEFT OUTER` joined on the reference column, then its tables;
//! the `tableIndexPrefix` of `AND` groups gives a multi-value field one join
//! per group (golden: `tests/fixtures/relationship_query`).
//!
//! Not ported yet: `allRevisions()`,
//! `latestRevision()`, `langcode` arguments, aggregation, pagers, and the
//! access check: [`EntityQuery::access_check`] only adds the
//! `<entity_type>_access` tag; no query alter runs (node grants: phase 3.8).

use std::collections::BTreeMap;

use rupal_database::{Args, CondValue, Condition, Select, Value as DbValue, escape_like};
use rupal_php_compat::Value;

use crate::base_field::FieldStorage;
use crate::field_type::{FieldTypeContext, field_type_info};
use crate::sql::{SqlContentEntityStorage, SqlStorageError};
use crate::table_mapping::requires_dedicated_table_storage;

/// A condition value: one value or a list (`IN`, `BETWEEN`).
#[derive(Debug, Clone, PartialEq)]
pub enum QueryValue {
    /// One value.
    One(DbValue),
    /// A list of values.
    List(Vec<DbValue>),
    /// No value (`IS NULL`, `IS NOT NULL`).
    None,
}

/// One condition of a group.
#[derive(Debug, Clone, PartialEq)]
pub enum QueryCondition {
    /// `condition($field, $value, $operator)`.
    Field {
        /// The field specifier (`title`, `body.value`, `field_tags.target_id`).
        field: String,
        /// The value.
        value: QueryValue,
        /// The operator (`=` when empty).
        operator: String,
    },
    /// A nested condition group.
    Group(ConditionGroup),
}

/// `andConditionGroup()` / `orConditionGroup()`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionGroup {
    or: bool,
    conditions: Vec<QueryCondition>,
}

impl ConditionGroup {
    /// An `AND` group.
    #[must_use]
    pub fn and() -> Self {
        Self {
            or: false,
            conditions: Vec::new(),
        }
    }

    /// An `OR` group.
    #[must_use]
    pub fn or() -> Self {
        Self {
            or: true,
            conditions: Vec::new(),
        }
    }

    /// `condition($field, $value, $operator)`.
    pub fn condition(&mut self, field: &str, value: QueryValue, operator: &str) -> &mut Self {
        self.conditions.push(QueryCondition::Field {
            field: field.to_owned(),
            value: value.clone(),
            operator: if operator.is_empty() {
                // PHP: `IN` for an array value, `=` otherwise.
                if matches!(value, QueryValue::List(_)) {
                    "IN".to_owned()
                } else {
                    "=".to_owned()
                }
            } else {
                operator.to_uppercase()
            },
        });
        self
    }

    /// `exists($field)`.
    pub fn exists(&mut self, field: &str) -> &mut Self {
        self.condition(field, QueryValue::None, "IS NOT NULL")
    }

    /// `notExists($field)`.
    pub fn not_exists(&mut self, field: &str) -> &mut Self {
        self.condition(field, QueryValue::None, "IS NULL")
    }

    /// `condition($group)`.
    pub fn group(&mut self, group: ConditionGroup) -> &mut Self {
        self.conditions.push(QueryCondition::Group(group));
        self
    }
}

/// The result of an entity query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryResult {
    /// Entity IDs in result order (`execute()` keyed by revision ID; the
    /// values in key order).
    Ids(Vec<i64>),
    /// `count()->execute()`.
    Count(i64),
}

/// `\Drupal::entityQuery($entity_type)`.
#[derive(Debug, Clone)]
pub struct EntityQuery {
    conditions: ConditionGroup,
    sorts: Vec<(String, String)>,
    range: Option<(u64, u64)>,
    count: bool,
    access_check: Option<bool>,
}

impl Default for EntityQuery {
    fn default() -> Self {
        Self::new()
    }
}

/// The storages of the entity types that relationship specifiers
/// (`uid.entity:user.name`) reach, by entity type ID.
pub type RelatedStorages<'c> = BTreeMap<String, SqlContentEntityStorage<'c>>;

/// `Tables::addField()` result: a column, or PHP's `0` for `%delta` on a
/// single-value base field.
enum Added {
    Column(String),
    Zero,
}

/// The join state of one query (`Tables`, one instance for the conditions
/// and the sorts).
struct Tables<'s, 'c> {
    base: &'s SqlContentEntityStorage<'c>,
    related: &'s RelatedStorages<'c>,
    /// `entityTables`: `<index prefix><base table alias>.<table>` => alias.
    entity_tables: BTreeMap<String, String>,
    /// `fieldTables`: `<index prefix><field>[.<delta>]` => alias.
    field_tables: BTreeMap<String, String>,
    /// `nextBaseTables`: `<table>.<column>` => alias.
    next_base_tables: BTreeMap<String, String>,
    /// `caseSensitiveFields`.
    case_sensitive: BTreeMap<String, Option<bool>>,
    /// The `simple_query` metadata (TRUE after `prepare()`).
    simple_query: bool,
    /// `$this->sqlQuery->alwaysFalse()` was called.
    always_false: bool,
    /// workspaces' `Tables`: the active
    /// workspace of a query of a supported entity type
    /// (`active_workspace_id` metadata). `addField()` then runs with
    /// `all_revisions` set.
    workspace: Option<String>,
    /// `contentWorkspaceTables`: base table alias => `workspace_association`
    /// alias.
    content_workspace_tables: BTreeMap<String, String>,
    /// `baseTablesEntityType`: base table alias => entity type ID.
    base_tables_entity_type: BTreeMap<String, &'static str>,
}

/// PHP `is_numeric()` for an entity query specifier (digits only in
/// practice; signs and decimals are accepted like PHP).
fn is_numeric(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-'))
        && s.parse::<f64>().is_ok()
}

/// The property definitions of a field storage (`getPropertyDefinitions()`).
fn property_definitions(s: &FieldStorage) -> Vec<(String, rupal_typed_data::DataDefinition)> {
    field_type_info(&s.field_type)
        .map(|i| {
            (i.properties)(FieldTypeContext {
                settings: &s.settings,
                label: None,
            })
        })
        .unwrap_or_default()
}

/// The target entity type of a data reference property (`entity`):
/// `getTargetDefinition()->getEntityTypeId()` (the `EntityType` constraint).
fn reference_target(d: &rupal_typed_data::DataDefinition) -> Option<Option<String>> {
    if d.data_type != "entity_reference" {
        return None;
    }
    Some(
        d.constraints
            .get("EntityType")
            .and_then(|c| match c {
                Value::Array(a) => a.get("type").and_then(Value::as_str).map(str::to_owned),
                other => other.as_str().map(str::to_owned),
            })
            .filter(|t| !t.is_empty()),
    )
}

/// `DefaultTableMapping::getFieldColumnName()`.
fn field_column_name(
    mapping: &crate::table_mapping::TableMapping,
    s: &FieldStorage,
    property: &str,
) -> String {
    if crate::table_mapping::RESERVED_COLUMNS.contains(&property) {
        return property.to_owned();
    }
    let dedicated = requires_dedicated_table_storage(s);
    if dedicated && property == "%delta" {
        return "delta".to_owned();
    }
    if let Some((_, c)) = mapping
        .column_names(&s.name)
        .into_iter()
        .find(|(p, _)| p == property)
    {
        return c;
    }
    if dedicated {
        crate::table_mapping::dedicated_column_name(&s.name, property)
    } else if s.columns.len() == 1 {
        s.name.clone()
    } else {
        format!("{}__{property}", s.name)
    }
}

fn has_column(s: Option<&FieldStorage>, name: &str) -> bool {
    s.is_some_and(|s| s.column_names().iter().any(|c| c == name))
        || crate::table_mapping::RESERVED_COLUMNS.contains(&name)
}

impl<'s, 'c> Tables<'s, 'c> {
    fn new(
        base: &'s SqlContentEntityStorage<'c>,
        related: &'s RelatedStorages<'c>,
        workspace: Option<String>,
    ) -> Self {
        let mut entity_tables = BTreeMap::new();
        let base_table = base.entity_type().base_table;
        entity_tables.insert(format!("base_table.{base_table}"), "base_table".to_owned());
        // The join of the first `workspace_association` table is made by
        // `QueryTrait::prepare()` (`EntityQuery::build_in()`).
        let mut content_workspace_tables = BTreeMap::new();
        let mut base_tables_entity_type = BTreeMap::new();
        if workspace.is_some() {
            content_workspace_tables
                .insert("base_table".to_owned(), crate::workspaces::TABLE.to_owned());
            base_tables_entity_type.insert("base_table".to_owned(), base.entity_type().id);
        }
        Self {
            base,
            related,
            entity_tables,
            field_tables: BTreeMap::new(),
            next_base_tables: BTreeMap::new(),
            case_sensitive: BTreeMap::new(),
            simple_query: true,
            always_false: false,
            workspace,
            content_workspace_tables,
            base_tables_entity_type,
        }
    }

    fn storage(
        &self,
        entity_type_id: &str,
    ) -> Result<&'s SqlContentEntityStorage<'c>, SqlStorageError> {
        if self.base.entity_type().id == entity_type_id {
            return Ok(self.base);
        }
        self.related
            .get(entity_type_id)
            .ok_or_else(|| SqlStorageError::RelatedStorage(entity_type_id.to_owned()))
    }

    /// `Tables::addJoin()`. In a workspace (workspaces' `Tables::addJoin()`),
    /// a join on the revision key of a base table of a supported entity type
    /// (or on `revision_id`) takes the workspace's revision:
    /// `COALESCE(<association>.target_entity_revision_id, <base>.<key>)`.
    fn add_join(
        &self,
        query: &mut Select,
        join_type: &str,
        table: &str,
        on: String,
        delta: Option<&str>,
    ) -> String {
        let mut on = on;
        if self.workspace.is_some()
            && let Some((left, right)) = on.split_once(" = ")
        {
            let stripped = right.replace(['[', ']'], "");
            if let Some((base_table, id_field)) = stripped.split_once('.')
                && let Some(type_id) = self.base_tables_entity_type.get(base_table)
                && let Some(wa) = self.content_workspace_tables.get(base_table)
            {
                let revision_key = crate::entity_type::entity_type(type_id)
                    .and_then(|t| t.key("revision"))
                    .unwrap_or_default();
                if id_field == revision_key || id_field == "revision_id" {
                    on = format!("{left} = COALESCE({wa}.target_entity_revision_id, {right})");
                }
            }
        }
        let mut args = Args::new();
        if let Some(d) = delta {
            let placeholder = format!(":delta{}", query.next_placeholder());
            on.push_str(&format!(" AND [%alias].[delta] = {placeholder}"));
            args.add(&placeholder, DbValue::Str(d.to_owned()));
        }
        query.add_join(
            Some(join_type),
            rupal_database::query::TableRef::Name(table.to_owned()),
            None,
            Some(rupal_database::query::JoinOn::Sql(on)),
            args,
        )
    }

    /// workspaces' `Tables::addWorkspaceTrackerJoin()`: `LEFT JOIN
    /// workspace_association` for the base table alias of a supported
    /// entity type.
    fn add_workspace_tracker_join(
        &mut self,
        query: &mut Select,
        entity_type: &'static crate::entity_type::EntityTypeDefinition,
        base_table_alias: &str,
    ) -> String {
        if let Some(a) = self.content_workspace_tables.get(base_table_alias) {
            return a.clone();
        }
        let ws = self.workspace.clone().unwrap_or_default();
        let alias = query.left_join(
            crate::workspaces::TABLE,
            None,
            &crate::workspaces::association_join(entity_type, base_table_alias, &ws),
            Args::new(),
        );
        self.content_workspace_tables
            .insert(base_table_alias.to_owned(), alias.clone());
        self.base_tables_entity_type
            .insert(base_table_alias.to_owned(), entity_type.id);
        alias
    }

    /// `Tables::addField($field, $type, $langcode)` (no langcode, no
    /// `allRevisions()`): joins the tables of the field, following entity
    /// reference specifiers (`uid.entity:user.name`, `field_tags.entity.name`,
    /// `field_tags.0.target_id`), and returns the SQL column `alias.column`.
    #[allow(clippy::too_many_lines)]
    fn add_field(
        &mut self,
        query: &mut Select,
        field: &str,
        join: &str,
    ) -> Result<Added, SqlStorageError> {
        let (join_type, condition_prefix) = join.split_once(':').unwrap_or((join, ""));
        let specifiers: Vec<&str> = field.split('.').collect();
        let count = specifiers.len() - 1;
        let mut base_table = "base_table".to_owned();
        let mut index_prefix = String::new();
        let mut property_defs: Vec<(String, rupal_typed_data::DataDefinition)> = Vec::new();
        let mut relationship_specifier = String::new();
        let mut next_index_prefix = String::new();
        let mut storage = self.base;
        let mut table = String::new();
        let mut sql_column = String::new();
        let mut key = 0;
        while key <= count {
            let et = storage.entity_type();
            let mapping = storage.table_mapping();
            let specifier = specifiers[key];
            let fs: Option<&FieldStorage> =
                mapping.storage(specifier).filter(|s| !s.custom_storage);
            let mut column: Option<String> = fs.map(|s| {
                field_type_info(&s.field_type)
                    .and_then(|i| i.main_property)
                    .unwrap_or("value")
                    .to_owned()
            });
            // workspaces' `Tables::addField()` sets `all_revisions`: a
            // revisionable field (or the revision key) is read from the
            // revision tables, joined on the revision key.
            let all_revisions = self.workspace.is_some();
            let query_revisions = all_revisions
                && fs
                    .is_some_and(|s| s.revisionable || et.key("revision") == Some(s.name.as_str()));
            let (entity_id_field, field_id_field) = if query_revisions {
                (et.key("revision").unwrap_or("revision_id"), "revision_id")
            } else {
                (et.key("id").unwrap_or("id"), "entity_id")
            };
            match fs {
                Some(s) if requires_dedicated_table_storage(s) => {
                    let mut delta: Option<String> = None;
                    if key < count {
                        let mut next = specifiers.get(key + 1).copied().unwrap_or_default();
                        if is_numeric(next) {
                            delta = Some(next.to_owned());
                            index_prefix.push_str(&format!(".{next}"));
                            key += 1;
                            next = specifiers.get(key + 1).copied().unwrap_or_default();
                        } else if next == "%delta" {
                            index_prefix.push_str("%delta");
                            key += 1;
                            if key < count {
                                next = specifiers.get(key + 1).copied().unwrap_or_default();
                            } else {
                                column = Some("%delta".to_owned());
                            }
                        }
                        if has_column(Some(s), next) {
                            column = Some(next.to_owned());
                            key += 1;
                        }
                        if key < count {
                            relationship_specifier = specifiers
                                .get(key + 1)
                                .copied()
                                .unwrap_or_default()
                                .to_owned();
                            property_defs = property_definitions(s);
                            next_index_prefix = format!(
                                "{relationship_specifier}.{}",
                                column.as_deref().unwrap_or_default()
                            );
                        }
                    }
                    if index_prefix.is_empty() && s.cardinality != 1 {
                        index_prefix = condition_prefix.to_owned();
                    }
                    // ensureFieldTable().
                    let key_name = format!(
                        "{index_prefix}{}{}",
                        s.name,
                        delta
                            .as_deref()
                            .map(|d| format!(".{d}"))
                            .unwrap_or_default()
                    );
                    table = match self.field_tables.get(&key_name) {
                        Some(a) => a.clone(),
                        None => {
                            let dedicated = if all_revisions {
                                mapping.dedicated_revision_table_name(s)
                            } else {
                                mapping.dedicated_data_table_name(s)
                            };
                            if s.cardinality != 1 {
                                self.simple_query = false;
                            }
                            let alias = self.add_join(
                                query,
                                join_type,
                                &dedicated,
                                format!(
                                    "[%alias].[{field_id_field}] = [{base_table}].[{entity_id_field}]"
                                ),
                                delta.as_deref(),
                            );
                            self.field_tables.insert(key_name, alias.clone());
                            alias
                        }
                    };
                    sql_column =
                        field_column_name(mapping, s, column.as_deref().unwrap_or_default());
                }
                _ => {
                    // Shared tables: the data table first, then the revision
                    // table of revision metadata fields, then the base table.
                    let mut entity_tables: Vec<&str> = Vec::new();
                    let (data_table, entity_base_table) = if query_revisions {
                        (
                            et.revision_data_table,
                            et.revision_table.unwrap_or(et.base_table),
                        )
                    } else {
                        (et.data_table, et.base_table)
                    };
                    if let Some(d) = data_table {
                        self.simple_query = false;
                        entity_tables.push(d);
                    }
                    if !query_revisions
                        && let (Some(s), Some(rt)) = (fs, et.revision_table)
                        && s.revisionable
                        && crate::workspaces::is_revision_metadata_field(et, &s.name)
                    {
                        entity_tables.push(rt);
                    }
                    entity_tables.push(entity_base_table);
                    sql_column = specifier.to_owned();
                    if key < count {
                        let mut next = specifiers.get(key + 1).copied().unwrap_or_default();
                        if next == "%delta" {
                            key += 1;
                            if key < count {
                                next = specifiers.get(key + 1).copied().unwrap_or_default();
                            } else {
                                return Ok(Added::Zero);
                            }
                        }
                        if is_numeric(next) {
                            if next.parse::<f64>().unwrap_or(0.0) > 0.0 {
                                self.always_false = true;
                            }
                            key += 1;
                            next = specifiers.get(key + 1).copied().unwrap_or_default();
                        }
                        if has_column(fs, next) {
                            if let Some(s) = fs {
                                sql_column = field_column_name(mapping, s, next);
                            }
                            key += 1;
                        }
                    } else if let (Some(s), Some(c)) = (fs, column.as_deref())
                        && s.column_names().iter().any(|x| x == c)
                    {
                        sql_column = field_column_name(mapping, s, c);
                    }
                    // ensureEntityTable().
                    let mut found = None;
                    for t in entity_tables {
                        if mapping.all_columns(t).contains(&sql_column) {
                            let k = format!("{index_prefix}{base_table}.{t}");
                            let alias = match self.entity_tables.get(&k) {
                                Some(a) => a.clone(),
                                None => {
                                    let alias = self.add_join(
                                        query,
                                        join_type,
                                        t,
                                        format!(
                                            "[%alias].[{entity_id_field}] = [{base_table}].[{entity_id_field}]"
                                        ),
                                        None,
                                    );
                                    self.entity_tables.insert(k, alias.clone());
                                    alias
                                }
                            };
                            found = Some(alias);
                            break;
                        }
                    }
                    table = found.ok_or_else(|| {
                        SqlStorageError::Query(format!("'{sql_column}' not found"))
                    })?;
                }
            }
            // The case sensitivity of the field's column.
            if let (Some(s), Some(c)) = (fs, column.as_deref())
                && let Some((_, d)) = property_definitions(s).into_iter().find(|(p, _)| p == c)
            {
                let cs = d
                    .settings
                    .get("case_sensitive")
                    .map(rupal_typed_data::php::to_bool);
                self.case_sensitive.insert(field.to_owned(), cs);
            }
            // More specifiers: a relationship.
            if let Some(s) = fs
                && key < count
            {
                if property_defs.is_empty() {
                    property_defs = property_definitions(s);
                    relationship_specifier = specifiers
                        .get(key + 1)
                        .copied()
                        .unwrap_or_default()
                        .to_owned();
                    next_index_prefix = relationship_specifier.clone();
                }
                let (name, explicit_target) = match relationship_specifier.split_once(':') {
                    Some((n, t)) => (n.to_owned(), Some(t.to_owned())),
                    None => (relationship_specifier.clone(), None),
                };
                let target = property_defs
                    .iter()
                    .find(|(p, _)| *p == name)
                    .and_then(|(_, d)| reference_target(d));
                let Some(definition_target) = target else {
                    return Err(SqlStorageError::Query(format!(
                        "Invalid specifier '{name}'"
                    )));
                };
                let Some(target_id) = explicit_target.or(definition_target) else {
                    return Err(SqlStorageError::Query(format!(
                        "Cannot determine entity type for relationship '{name}' for field '{field}'"
                    )));
                };
                let next_storage = self.storage(&target_id)?;
                // addNextBaseTable().
                let k = format!("{table}.{sql_column}");
                let target_et = next_storage.entity_type();
                base_table = match self.next_base_tables.get(&k) {
                    Some(a) => a.clone(),
                    None => {
                        let alias = query.left_join(
                            target_et.base_table,
                            None,
                            &format!(
                                "[%alias].[{}] = [{table}].[{sql_column}]",
                                target_et.key("id").unwrap_or("id")
                            ),
                            Args::new(),
                        );
                        self.next_base_tables.insert(k, alias.clone());
                        alias
                    }
                };
                // workspaces' `Tables::addNextBaseTable()`.
                if self.workspace.is_some()
                    && crate::workspaces::is_entity_type_supported(target_et)
                {
                    self.add_workspace_tracker_join(query, target_et, &base_table);
                }
                storage = next_storage;
                property_defs = Vec::new();
                key += 1;
                index_prefix.push_str(&format!("{next_index_prefix}."));
            }
            key += 1;
        }
        Ok(Added::Column(format!("{table}.{sql_column}")))
    }
}

fn db_values(v: &QueryValue) -> CondValue {
    match v {
        QueryValue::One(v) => CondValue::from(v.clone()),
        QueryValue::List(l) => CondValue::list(l.clone()),
        QueryValue::None => CondValue::from(DbValue::Null),
    }
}

/// `Condition::compile()` of one group into `out` (the query's `WHERE` for
/// the top group, a nested database condition otherwise). `prefix` is the
/// group's `tableIndexPrefix`: a multi-value field gets its own join in each
/// `AND` group.
fn compile(
    group: &ConditionGroup,
    prefix: &str,
    nested_inside_or: bool,
    query: &mut Select,
    tables: &mut Tables<'_, '_>,
    out: &mut Condition,
) -> Result<(), SqlStorageError> {
    for (key, c) in group.conditions.iter().enumerate() {
        match c {
            QueryCondition::Group(g) => {
                // andConditionGroup()/orConditionGroup(): lower case.
                let mut nested = Condition::new(if g.or { "or" } else { "and" });
                let child_prefix = if group.or {
                    prefix.to_owned()
                } else {
                    format!("{prefix}.{key}")
                };
                compile(
                    g,
                    &child_prefix,
                    nested_inside_or || group.or,
                    query,
                    tables,
                    &mut nested,
                )?;
                // An empty group adds no SQL (database `Condition::compile()`).
                if !nested.is_empty() {
                    out.group(nested);
                }
            }
            QueryCondition::Field {
                field,
                value,
                operator,
            } => {
                let join = if nested_inside_or || group.or || operator == "IS NULL" {
                    "LEFT"
                } else {
                    "INNER"
                };
                let join = if prefix.is_empty() {
                    join.to_owned()
                } else {
                    format!("{join}:{prefix}")
                };
                let column = match tables.add_field(query, field, &join)? {
                    Added::Column(c) => c,
                    Added::Zero => {
                        let zero = match value {
                            QueryValue::One(v) => v.to_php_string().is_some_and(|s| {
                                s.trim().parse::<f64>().map_or(s.is_empty(), |n| n == 0.0)
                            }),
                            _ => true,
                        };
                        if !zero {
                            out.always_false();
                        }
                        continue;
                    }
                };
                let case_sensitive = tables.case_sensitive.get(field).copied().flatten();
                let (value, operator) = translate_condition(value, operator, case_sensitive);
                match operator.as_str() {
                    "IS NULL" => {
                        out.is_null(column);
                    }
                    "IS NOT NULL" => {
                        out.is_not_null(column);
                    }
                    op => {
                        out.condition(column, db_values(&value), op);
                    }
                }
            }
        }
    }
    Ok(())
}

/// `Condition::translateCondition()`.
fn translate_condition(
    value: &QueryValue,
    operator: &str,
    case_sensitive: Option<bool>,
) -> (QueryValue, String) {
    let QueryValue::One(v) = value else {
        return (value.clone(), operator.to_owned());
    };
    let text = || escape_like(&v.to_php_string().unwrap_or_default());
    let like = |s: String| QueryValue::One(DbValue::Str(s));
    let insensitive = case_sensitive == Some(false);
    let like_op = if case_sensitive == Some(true) {
        "LIKE BINARY"
    } else {
        "LIKE"
    };
    match operator {
        "=" if insensitive => (like(text()), "LIKE".to_owned()),
        "<>" if insensitive => (like(text()), "NOT LIKE".to_owned()),
        "STARTS_WITH" => (like(format!("{}%", text())), like_op.to_owned()),
        "CONTAINS" => (like(format!("%{}%", text())), like_op.to_owned()),
        "ENDS_WITH" => (like(format!("%{}", text())), like_op.to_owned()),
        _ => (value.clone(), operator.to_owned()),
    }
}

impl EntityQuery {
    /// A query without conditions (`accessCheck()` not called yet).
    #[must_use]
    pub fn new() -> Self {
        Self {
            conditions: ConditionGroup::and(),
            sorts: Vec::new(),
            range: None,
            count: false,
            access_check: None,
        }
    }

    /// `condition($field, $value, $operator)` on the query's `AND` group.
    pub fn condition(&mut self, field: &str, value: QueryValue, operator: &str) -> &mut Self {
        self.conditions.condition(field, value, operator);
        self
    }

    /// `exists($field)`.
    pub fn exists(&mut self, field: &str) -> &mut Self {
        self.conditions.exists(field);
        self
    }

    /// `notExists($field)`.
    pub fn not_exists(&mut self, field: &str) -> &mut Self {
        self.conditions.not_exists(field);
        self
    }

    /// `condition($group)`.
    pub fn group(&mut self, group: ConditionGroup) -> &mut Self {
        self.conditions.group(group);
        self
    }

    /// `sort($field, $direction)`.
    pub fn sort(&mut self, field: &str, direction: &str) -> &mut Self {
        self.sorts
            .push((field.to_owned(), direction.to_uppercase()));
        self
    }

    /// `range($start, $length)`.
    pub fn range(&mut self, start: u64, length: u64) -> &mut Self {
        self.range = Some((start, length));
        self
    }

    /// `count()`.
    pub fn count(&mut self) -> &mut Self {
        self.count = true;
        self
    }

    /// `accessCheck($flag)`. PHP throws `QueryException` when a content
    /// entity query runs without it; so does [`Self::execute`].
    pub fn access_check(&mut self, check: bool) -> &mut Self {
        self.access_check = Some(check);
        self
    }

    /// Builds the SQL query (`prepare()`, `compile()`, `addSort()`,
    /// `finish()`) without relationships to other entity types.
    ///
    /// # Errors
    ///
    /// An unknown field, no `accessCheck()`, or a relationship
    /// ([`SqlStorageError::RelatedStorage`]: use [`Self::build_with`]).
    pub fn build(&self, storage: &SqlContentEntityStorage<'_>) -> Result<Select, SqlStorageError> {
        self.build_with(storage, &RelatedStorages::new())
    }

    /// Builds the SQL query with the storages of the entity types that the
    /// relationship specifiers reach ([`Self::related_storages`]).
    ///
    /// # Errors
    ///
    /// An unknown field or specifier, no `accessCheck()`, or a missing
    /// related storage.
    pub fn build_with<'c>(
        &self,
        storage: &SqlContentEntityStorage<'c>,
        related: &RelatedStorages<'c>,
    ) -> Result<Select, SqlStorageError> {
        let workspace = crate::workspaces::active_id()
            .filter(|_| crate::workspaces::is_entity_type_supported(storage.entity_type()));
        self.build_in(
            storage,
            related,
            storage.connection().driver(),
            workspace.as_deref(),
        )
    }

    /// [`Self::build_with`] for a database driver and a workspace (`None`:
    /// Live): workspaces' `Query`, `QueryTrait` and `Tables` when `workspace` is set. The caller checks that the
    /// entity type is supported (`WorkspaceInformation`).
    ///
    /// # Errors
    ///
    /// See [`Self::build_with`].
    #[allow(clippy::too_many_lines)]
    pub fn build_in<'c>(
        &self,
        storage: &SqlContentEntityStorage<'c>,
        related: &RelatedStorages<'c>,
        driver: rupal_database::Driver,
        workspace: Option<&str>,
    ) -> Result<Select, SqlStorageError> {
        let Some(access_check) = self.access_check else {
            return Err(SqlStorageError::Query(format!(
                "Entity queries must explicitly set whether the query should be access checked or not. See Drupal\\Core\\Entity\\Query\\QueryInterface::accessCheck(). ({})",
                storage.entity_type().id
            )));
        };
        let t = storage.entity_type();
        let mut query = Select::new(driver, t.base_table, Some("base_table"));
        let id_key = t.key("id").unwrap_or("id");
        // `sqlFields`: key => (table, field).
        let mut fields: Vec<(String, String, String)> = Vec::new();
        match t.key("revision") {
            Some(rev) => {
                fields.push((format!("base_table.{rev}"), "base_table".into(), rev.into()));
                fields.push((
                    format!("base_table.{id_key}"),
                    "base_table".into(),
                    id_key.into(),
                ));
            }
            None => {
                fields.push((
                    format!("base_table.{id_key}"),
                    "base_table".into(),
                    id_key.into(),
                ));
                fields.push((
                    format!("base_table.{id_key}_1"),
                    "base_table".into(),
                    id_key.into(),
                ));
            }
        }
        if access_check {
            query.add_tag(&format!("{}_access", t.id));
        }
        query.add_tag("entity_query");
        query.add_tag(&format!("entity_query_{}", t.id));
        // workspaces' `QueryTrait::prepare()` and `Query::prepare()`: `LEFT
        // JOIN workspace_association` on the base table, the key fields of
        // fetchAllKeyed() as expressions (the revision ID of the workspace),
        // grouped, and never a simple query.
        let mut group_by: Vec<String> = Vec::new();
        if let Some(ws) = workspace {
            query.add_meta_data("active_workspace_id", ws);
            query.left_join(
                crate::workspaces::TABLE,
                Some(crate::workspaces::TABLE),
                &crate::workspaces::association_join(t, "base_table", ws),
                Args::new(),
            );
            let rev = t.key("revision").unwrap_or("revision_id");
            fields.clear();
            query.add_expression(
                &format!(
                    "COALESCE([workspace_association].[target_entity_revision_id], [base_table].[{rev}])"
                ),
                Some(rev),
                Args::new(),
            );
            query.add_expression(
                &format!("[base_table].[{id_key}]"),
                Some(id_key),
                Args::new(),
            );
            group_by.push("workspace_association.target_entity_revision_id".to_owned());
            group_by.push(format!("base_table.{id_key}"));
            group_by.push(format!("base_table.{rev}"));
        }
        let mut tables = Tables::new(storage, related, workspace.map(str::to_owned));
        // compile(): the top group writes into the query's `WHERE` (`AND`).
        let mut condition = Condition::and();
        compile(
            &self.conditions,
            "",
            false,
            &mut query,
            &mut tables,
            &mut condition,
        )?;
        // addSort().
        let sorts = if self.count {
            Vec::new()
        } else {
            self.sorts.clone()
        };
        let mut sort_columns = Vec::new();
        for (field, _) in &sorts {
            // getSqlField(): a field of `sqlFields` needs no join.
            let base_property = format!("base_table.{field}");
            if fields.iter().any(|(k, _, _)| *k == base_property) {
                sort_columns.push(base_property);
                continue;
            }
            match tables.add_field(&mut query, field, "LEFT")? {
                Added::Column(c) => sort_columns.push(c),
                Added::Zero => sort_columns.push("0".to_owned()),
            }
        }
        // isSimpleQuery(): no pager; a range of one row from 0 is simple.
        let simple_range = self
            .range
            .is_none_or(|(start, length)| start == 0 && length == 1);
        let simple = workspace.is_none() && ((simple_range && !self.count) || tables.simple_query);
        if !simple {
            for (_, a, f) in &fields {
                let g = format!("{a}.{f}");
                if !group_by.contains(&g) {
                    group_by.push(g);
                }
            }
        }
        for ((_, direction), column) in sorts.iter().zip(&sort_columns) {
            if simple || group_by.contains(column) {
                query.order_by(column, direction);
                if !fields.iter().any(|(k, _, _)| k == column)
                    && let Some((a, f)) = column.split_once('.')
                {
                    fields.push((column.clone(), a.to_owned(), f.to_owned()));
                }
            } else {
                let function = if direction == "ASC" { "min" } else { "max" };
                let alias =
                    query.add_expression(&format!("{function}({column})"), None, Args::new());
                query.order_by(&alias, direction);
            }
        }
        if !condition.is_empty() {
            *query.conditions_mut() = condition;
        }
        if tables.always_false {
            query.conditions_mut().always_false();
        }
        // finish().
        if let Some((start, length)) = self.range {
            query.range(start, length);
        }
        for g in &group_by {
            query.group_by(g);
        }
        // The second ID column of a non-revisionable type gets the alias
        // `<id>_1` (`addField()` makes aliases unique).
        for (_, a, f) in &fields {
            query.add_field(a, f, None);
        }
        Ok(query)
    }

    /// The storages of the entity types that the query's relationship
    /// specifiers reach (`uid.entity:user.name` needs `user`), loaded until
    /// the query builds.
    ///
    /// # Errors
    ///
    /// A database error; the build errors other than a missing storage.
    pub async fn related_storages<'c>(
        &self,
        storage: &SqlContentEntityStorage<'c>,
    ) -> Result<RelatedStorages<'c>, SqlStorageError> {
        let mut related = RelatedStorages::new();
        loop {
            match self.build_with(storage, &related) {
                Err(SqlStorageError::RelatedStorage(id)) if !related.contains_key(&id) => {
                    let t = crate::entity_type::entity_type(&id).ok_or_else(|| {
                        SqlStorageError::Query(format!("The \"{id}\" entity type does not exist."))
                    })?;
                    let s = SqlContentEntityStorage::new(storage.connection(), t).await?;
                    related.insert(id, s);
                }
                _ => return Ok(related),
            }
        }
    }

    /// `execute()`.
    ///
    /// # Errors
    ///
    /// See [`Self::build_with`]; a database error.
    pub async fn execute(
        &self,
        storage: &SqlContentEntityStorage<'_>,
    ) -> Result<QueryResult, SqlStorageError> {
        let related = self.related_storages(storage).await?;
        let query = self.build_with(storage, &related)?;
        self.run(storage, &query).await
    }

    /// `execute()` for `account` (PHP: the current user), with the access
    /// query alters of the `<entity type>_access` tag: for `node` with
    /// `accessCheck(TRUE)`, `query_node_access_alter` (operation `view`, the
    /// `node_access` grants). The other core entity types have no
    /// access query alter.
    ///
    /// # Errors
    ///
    /// See [`Self::build_with`]; a database error.
    pub async fn execute_for(
        &self,
        storage: &SqlContentEntityStorage<'_>,
        ctx: &crate::access::EntityAccessContext<'_>,
        account: &rupal_access::Account,
    ) -> Result<QueryResult, SqlStorageError> {
        let related = self.related_storages(storage).await?;
        let mut query = self.build_with(storage, &related)?;
        if self.access_check == Some(true) && storage.entity_type().id == "node" {
            let exists = crate::access::node_access_query_condition(
                ctx,
                "view",
                account,
                "base_table",
                None,
            )
            .await
            .map_err(|e| match e {
                crate::access::EntityAccessError::Database(d) => SqlStorageError::Database(d),
                other => SqlStorageError::Query(other.to_string()),
            })?;
            if let Some(sub) = exists {
                query.exists(sub);
            }
        }
        self.run(storage, &query).await
    }

    async fn run(
        &self,
        storage: &SqlContentEntityStorage<'_>,
        query: &Select,
    ) -> Result<QueryResult, SqlStorageError> {
        let conn = storage.connection();
        if self.count {
            let rows = conn.execute_select(&query.count_query()).await?;
            let n = rows
                .first()
                .and_then(|r| r.columns().first().map(|(_, v)| v.clone()))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            return Ok(QueryResult::Count(n));
        }
        let rows = conn.execute_select(query).await?;
        // fetchAllKeyed(): key = first column, value = second; a repeated
        // key keeps its first position.
        let mut keys: Vec<String> = Vec::new();
        let mut values: BTreeMap<String, i64> = BTreeMap::new();
        for row in rows {
            let cols = row.columns();
            let (Some((_, k)), Some((_, v))) = (cols.first(), cols.get(1)) else {
                continue;
            };
            let k = k.to_php_string().unwrap_or_default();
            if !values.contains_key(&k) {
                keys.push(k.clone());
            }
            values.insert(k, v.as_i64().unwrap_or(0));
        }
        Ok(QueryResult::Ids(
            keys.iter().filter_map(|k| values.get(k).copied()).collect(),
        ))
    }
}

/// A PHP condition value as a [`QueryValue`].
#[must_use]
pub fn query_value(v: &Value) -> QueryValue {
    match v {
        Value::Null => QueryValue::None,
        Value::Array(a) => {
            QueryValue::List(a.iter().map(|(_, v)| crate::save::db_value(v)).collect())
        }
        v => QueryValue::One(crate::save::db_value(v)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> QueryValue {
        QueryValue::One(DbValue::Str(s.to_owned()))
    }

    /// `Condition::translateCondition()` (PHP core).
    #[test]
    fn translate_condition_like_php() {
        assert_eq!(
            translate_condition(&one("A_b"), "=", Some(false)),
            (one("A\\_b"), "LIKE".to_owned())
        );
        assert_eq!(
            translate_condition(&one("x"), "=", None),
            (one("x"), "=".to_owned())
        );
        assert_eq!(
            translate_condition(&one("x"), "<>", Some(false)),
            (one("x"), "NOT LIKE".to_owned())
        );
        assert_eq!(
            translate_condition(&one("5%"), "CONTAINS", Some(false)),
            (one("%5\\%%"), "LIKE".to_owned())
        );
        assert_eq!(
            translate_condition(&one("a"), "STARTS_WITH", Some(true)),
            (one("a%"), "LIKE BINARY".to_owned())
        );
        assert_eq!(
            translate_condition(&one("a"), "ENDS_WITH", None),
            (one("%a"), "LIKE".to_owned())
        );
        let list = QueryValue::List(vec![DbValue::Int(1)]);
        assert_eq!(
            translate_condition(&list, "IN", Some(false)),
            (list.clone(), "IN".to_owned())
        );
    }

    #[test]
    fn default_operator_is_in_for_lists() {
        let mut g = ConditionGroup::and();
        g.condition("nid", QueryValue::List(vec![DbValue::Int(1)]), "");
        g.condition("nid", QueryValue::One(DbValue::Int(1)), "");
        let ops: Vec<&str> = g
            .conditions
            .iter()
            .map(|c| match c {
                QueryCondition::Field { operator, .. } => operator.as_str(),
                QueryCondition::Group(_) => "",
            })
            .collect();
        assert_eq!(ops, ["IN", "="]);
    }
}
