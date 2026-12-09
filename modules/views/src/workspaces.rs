//! workspaces' `ViewsOperations::viewsQueryAlter()`: in an active workspace, a views query of a supported entity
//! type reads the revisions that the workspace tracks.
//!
//! For each entity type of the query's base table and relationships that
//! workspaces supports:
//! - the dedicated field tables joined on `entity_id` are swapped for their
//!   revision tables, joined on `revision_id` =
//!   `COALESCE(workspace_association.target_entity_revision_id, <rel>.<revision key>)`;
//! - the fields and the where conditions on revisionable columns of the
//!   entity's base (data) table read the revision (data) table, joined the
//!   same way;
//! - the `workspace_association` table is joined (`LEFT`) on the entity ID,
//!   the entity type and the workspace, before the tables that use it.
//!
//! The sorts, group by and having clauses are not altered (PHP's `@todo`,
//! drupal.org/node/2968165), so the order of a view in a workspace follows
//! the Live values like PHP.
//!
//! The alteration needs the table mapping of each entity type (the storage
//! reads the configurable fields): [`prepare`] reads it before the build,
//! [`alter`] changes the built query.

use rupal_database::Connection;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::table_mapping::{TableMapping, requires_dedicated_table_storage};

use crate::ViewsError;
use crate::data::{JoinExtra, JoinExtraValue, ViewsData};
use crate::query::{Join, JoinType, QueuedTable, SqlQuery, WhereClause};

/// `workspace_association`.
const ASSOCIATION: &str = rupal_entity::workspaces::TABLE;

/// The facts of one supported entity type that `alterQueryForEntityType()`
/// reads from the entity type, its table mapping and its field storages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEntityType {
    /// The entity type ID.
    pub id: String,
    /// `WorkspaceTracker::getIdField()`: `target_entity_id` for an integer
    /// ID, `target_entity_id_string` otherwise.
    pub association_id_field: String,
    /// `getKey('revision')`.
    pub revision_key: String,
    /// `getKey('langcode')`.
    pub langcode_key: Option<String>,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// The data table of a translatable type, else the base table.
    pub base_entity_table: String,
    /// The revision data table of a translatable type, else the revision
    /// table.
    pub base_revision_table: String,
    /// The columns of the revisionable fields of `base_entity_table`.
    pub revisionable_columns: Vec<String>,
    /// The dedicated field tables: (data table, revision table).
    pub dedicated_tables: Vec<(String, String)>,
}

impl WorkspaceEntityType {
    /// The facts of `entity_type` from its table mapping.
    #[must_use]
    pub fn from_mapping(entity_type: &EntityTypeDefinition, mapping: &TableMapping) -> Self {
        let base_entity_table = if entity_type.translatable {
            entity_type.data_table.unwrap_or(entity_type.base_table)
        } else {
            entity_type.base_table
        };
        let base_revision_table = if entity_type.translatable {
            entity_type.revision_data_table
        } else {
            entity_type.revision_table
        }
        .unwrap_or_default();
        let revisionable_columns = mapping
            .table(base_entity_table)
            .map(|t| {
                t.fields
                    .iter()
                    .filter(|f| mapping.storage(f).is_some_and(|s| s.revisionable))
                    .flat_map(|f| mapping.column_names(f).into_iter().map(|(_, c)| c))
                    .collect()
            })
            .unwrap_or_default();
        let dedicated_tables = mapping
            .storages()
            .iter()
            .filter(|s| requires_dedicated_table_storage(s))
            .map(|s| {
                (
                    mapping.dedicated_data_table_name(s),
                    mapping.dedicated_revision_table_name(s),
                )
            })
            .collect();
        let id_key = entity_type.key("id").unwrap_or("id");
        let integer_id = entity_type
            .base_field_definitions()
            .iter()
            .find(|f| f.name == id_key)
            .is_some_and(|f| f.field_type == "integer");
        Self {
            id: entity_type.id.to_owned(),
            association_id_field: if integer_id {
                "target_entity_id".into()
            } else {
                "target_entity_id_string".into()
            },
            revision_key: entity_type.key("revision").unwrap_or_default().to_owned(),
            langcode_key: entity_type.key("langcode").map(str::to_owned),
            translatable: entity_type.translatable,
            base_entity_table: base_entity_table.to_owned(),
            base_revision_table: base_revision_table.to_owned(),
            revisionable_columns,
            dedicated_tables,
        }
    }
}

/// The input of [`alter`]: the active workspace and the supported entity
/// types of the view's tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceViewsAlter {
    /// The active workspace ID.
    pub workspace: String,
    /// `LanguageManager::isMultilingual()`: the revision table joins match
    /// the `langcode` of translatable types.
    pub multilingual: bool,
    /// The supported entity types (`WorkspaceInformation::isEntityTypeSupported()`).
    pub entity_types: Vec<WorkspaceEntityType>,
}

/// The alteration input of a view whose base table and relationships are
/// `tables`, in the active workspace (`None` in Live: no alteration).
///
/// # Errors
///
/// A database error (the configurable field storages).
pub async fn prepare(
    conn: &Connection,
    data: &ViewsData,
    tables: &[&str],
    multilingual: bool,
) -> Result<Option<WorkspaceViewsAlter>, ViewsError> {
    let Some(workspace) = rupal_entity::workspaces::active_id() else {
        return Ok(None);
    };
    let mut entity_types: Vec<WorkspaceEntityType> = Vec::new();
    for table in tables {
        let Some(id) = data.table(table).and_then(|t| t.entity_type.clone()) else {
            continue;
        };
        if entity_types.iter().any(|t| t.id == id) {
            continue;
        }
        let Some(et) = rupal_entity::entity_type::entity_type(&id) else {
            continue;
        };
        if !rupal_entity::workspaces::is_entity_type_supported(et) {
            continue;
        }
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, et)
            .await
            .map_err(|e| ViewsError::NotPorted(e.to_string()))?;
        entity_types.push(WorkspaceEntityType::from_mapping(
            et,
            storage.table_mapping(),
        ));
    }
    Ok(Some(WorkspaceViewsAlter {
        workspace,
        multilingual,
        entity_types,
    }))
}

/// The revisions that the active workspace tracks of the entities `ids` of
/// `entity_type` (ID => revision ID; empty in Live): the rows that the
/// views' own row loaders read from the revision tables, like the entity
/// loads (`EntityOperations::entityPreload()`).
///
/// # Errors
///
/// A database error.
pub async fn tracked_revisions(
    conn: &Connection,
    entity_type: &str,
    ids: &[i64],
) -> Result<std::collections::HashMap<i64, i64>, rupal_database::Error> {
    let mut out = std::collections::HashMap::new();
    let Some(workspace) = rupal_entity::workspaces::active_id() else {
        return Ok(out);
    };
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select(ASSOCIATION, Some("wa"));
    q.fields("wa", &["target_entity_id", "target_entity_revision_id"]);
    q.condition("wa.workspace", workspace.as_str(), "=");
    q.condition("wa.target_entity_type_id", entity_type, "=");
    q.condition(
        "wa.target_entity_id",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    for row in conn.execute_select(&q).await? {
        let int = |c: &str| row.get(c).and_then(rupal_database::Value::as_i64);
        if let (Some(id), Some(revision)) =
            (int("target_entity_id"), int("target_entity_revision_id"))
        {
            out.insert(id, revision);
        }
    }
    Ok(out)
}

/// `ViewsOperations::viewsQueryAlter()` on a built query.
pub fn alter(query: &mut SqlQuery, data: &ViewsData, input: &WorkspaceViewsAlter) {
    // The entity types of `$query->relationships` (the base table first).
    let mut ids: Vec<String> = Vec::new();
    let bases = std::iter::once(query.base_table.clone())
        .chain(query.relationships.iter().map(|(_, _, base)| base.clone()));
    for base in bases {
        if let Some(id) = data.table(&base).and_then(|t| t.entity_type.clone())
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    let mut state = Alter {
        query,
        data,
        input,
        adjusted: Vec::new(),
    };
    for id in ids {
        if let Some(t) = input.entity_types.iter().find(|t| t.id == id) {
            state.entity_type(t);
        }
    }
}

struct Alter<'a> {
    query: &'a mut SqlQuery,
    data: &'a ViewsData,
    input: &'a WorkspaceViewsAlter,
    /// `$this->adjustedTables`: the aliases of the revision table joins this
    /// alteration made.
    adjusted: Vec<String>,
}

impl Alter<'_> {
    /// `alterQueryForEntityType()`.
    fn entity_type(&mut self, t: &WorkspaceEntityType) {
        // The dedicated field tables joined on `entity_id` (the queue is
        // walked while it grows, up to the first `workspace_association`).
        let mut moves: Vec<(String, String)> = Vec::new();
        let mut i = 0;
        while i < self.query.tables.len() {
            let entry = &self.query.tables[i];
            if entry.table == ASSOCIATION {
                break;
            }
            let revision_table = t
                .dedicated_tables
                .iter()
                .find(|(data, _)| *data == entry.table)
                .map(|(_, revision)| revision.clone());
            let joined_on_entity_id = entry.join.as_ref().is_some_and(|j| j.field == "entity_id");
            if let (Some(revision_table), true) = (revision_table, joined_on_entity_id) {
                let relationship = entry.relationship.clone();
                let alias = entry.alias.clone();
                let association = self.ensure_association(t, &relationship);
                let entry = &mut self.query.tables[i];
                if let Some(join) = &mut entry.join {
                    join.left_formula = Some(format!(
                        "COALESCE({association}.target_entity_revision_id, {relationship}.{})",
                        t.revision_key
                    ));
                    join.table.clone_from(&revision_table);
                    join.field = "revision_id".into();
                }
                entry.table = revision_table;
                if !moves.iter().any(|(a, _)| *a == association) {
                    moves.push((association, alias));
                }
            }
            i += 1;
        }
        for (association, alias) in moves {
            self.move_before(&association, &alias);
        }

        // The fields of revisionable columns of the base entity table.
        for f in 0..self.query.fields.len() {
            let field = &self.query.fields[f];
            if field.table.is_empty() {
                continue;
            }
            let Some(entry) = self.query.tables.iter().find(|q| q.alias == field.table) else {
                continue;
            };
            if entry.table == t.base_entity_table && t.revisionable_columns.contains(&field.field) {
                let relationship = entry.alias.clone();
                let alias = self.ensure_revision_table(t, &relationship);
                self.query.fields[f].table = alias;
            }
        }

        // The where conditions on `<relationship>.<revisionable column>` of
        // the relationships whose base is the base entity table.
        let mut relationships = Vec::new();
        if self.query.base_table == t.base_entity_table {
            relationships.push(self.query.base_table.clone());
        }
        for (_, alias, base) in &self.query.relationships {
            if *base == t.base_entity_table {
                relationships.push(alias.clone());
            }
        }
        for g in 0..self.query.groups.len() {
            for c in 0..self.query.groups[g].clauses.len() {
                for relationship in &relationships {
                    for column in &t.revisionable_columns {
                        let wanted = format!("{relationship}.{column}");
                        let matches = match &self.query.groups[g].clauses[c] {
                            WhereClause::Condition { field, .. } => *field == wanted,
                            // addWhereExpression() keeps the snippet as the
                            // condition's `field`.
                            WhereClause::Formula { snippet, .. } => *snippet == wanted,
                            WhereClause::Group { .. } | WhereClause::Nested(_) => false,
                        };
                        if matches {
                            let alias = self.ensure_revision_table(t, relationship);
                            let new = format!("{alias}.{column}");
                            match &mut self.query.groups[g].clauses[c] {
                                WhereClause::Condition { field, .. } => *field = new,
                                WhereClause::Formula { snippet, .. } => *snippet = new,
                                WhereClause::Group { .. } | WhereClause::Nested(_) => {}
                            }
                        }
                    }
                }
            }
        }
    }

    /// The alias `queueTable()` gives the first `table` of `relationship`
    /// (`markTable()`): the table name for the base relationship, else
    /// `<relationship>__<table>`.
    fn first_alias(&self, relationship: &str, table: &str) -> String {
        if relationship == self.query.base_table {
            table.to_owned()
        } else {
            format!("{relationship}__{table}")
        }
    }

    /// `ensureWorkspaceAssociationTable()`.
    fn ensure_association(&mut self, t: &WorkspaceEntityType, relationship: &str) -> String {
        let alias = self.first_alias(relationship, ASSOCIATION);
        if self
            .query
            .tables
            .iter()
            .any(|q| q.alias == alias && q.table == ASSOCIATION)
        {
            return alias;
        }
        let base = if relationship == self.query.base_table {
            self.query.base_table.clone()
        } else {
            self.query
                .relationships
                .iter()
                .find(|(_, a, _)| a == relationship)
                .map(|(_, _, b)| b.clone())
                .unwrap_or_default()
        };
        let left_field = self
            .data
            .table(&base)
            .and_then(|d| d.base.as_ref())
            .map(|b| b.field.clone())
            .unwrap_or_default();
        let join = Join {
            table: ASSOCIATION.into(),
            field: t.association_id_field.clone(),
            left_table: relationship.to_owned(),
            left_field,
            kind: JoinType::Left,
            extra: vec![
                JoinExtra {
                    field: "target_entity_type_id".into(),
                    value: JoinExtraValue::Str(t.id.clone()),
                    table: None,
                },
                JoinExtra {
                    field: "workspace".into(),
                    value: JoinExtraValue::Str(self.input.workspace.clone()),
                    table: None,
                },
            ],
            extra_or: false,
            left_formula: None,
            formula: None,
        };
        self.query.tables.push(QueuedTable {
            table: ASSOCIATION.into(),
            alias: alias.clone(),
            join: Some(join),
            relationship: relationship.to_owned(),
        });
        alias
    }

    /// `ensureRevisionTable()`.
    fn ensure_revision_table(&mut self, t: &WorkspaceEntityType, relationship: &str) -> String {
        let association = self.ensure_association(t, relationship);
        let table = t.base_revision_table.clone();
        let first = self.first_alias(relationship, &table);
        let marked = self
            .query
            .tables
            .iter()
            .filter(|q| q.table == table && q.relationship == relationship)
            .count();
        if let Some(i) = self
            .query
            .tables
            .iter()
            .position(|q| q.alias == first && q.table == table)
            && self.query.tables[i]
                .join
                .as_ref()
                .is_some_and(|j| j.field == t.revision_key)
        {
            // A revision table join of the query that this alteration did
            // not make: replaced, and `workspace_association` before it.
            if !self.adjusted.contains(&first) {
                self.query.tables[i].join =
                    Some(self.revision_join(t, relationship, &table, &association));
                self.adjusted.push(first.clone());
                self.move_before(&association, &first);
            }
            return first;
        }
        // queueTable(): the first alias, or the alias with the count.
        let alias = if marked == 0 {
            first
        } else {
            format!("{first}{}", marked + 1)
        };
        let join = self.revision_join(t, relationship, &table, &association);
        self.query.tables.push(QueuedTable {
            table,
            alias: alias.clone(),
            join: Some(join),
            relationship: relationship.to_owned(),
        });
        self.adjusted.push(alias.clone());
        alias
    }

    /// `getRevisionTableJoin()`.
    fn revision_join(
        &self,
        t: &WorkspaceEntityType,
        relationship: &str,
        table: &str,
        association: &str,
    ) -> Join {
        let field = &t.revision_key;
        let extra = match (&t.langcode_key, t.translatable && self.input.multilingual) {
            (Some(langcode), true) => vec![JoinExtra {
                field: langcode.clone(),
                value: JoinExtraValue::LeftField(langcode.clone()),
                table: None,
            }],
            _ => Vec::new(),
        };
        Join {
            table: table.to_owned(),
            field: field.clone(),
            left_table: relationship.to_owned(),
            left_field: String::new(),
            kind: JoinType::Left,
            extra,
            extra_or: false,
            left_formula: Some(format!(
                "COALESCE({association}.target_entity_revision_id, {relationship}.{field})"
            )),
            formula: None,
        }
    }

    /// `moveEntityTable()`: `association` right before `alias` unless it is
    /// already before it.
    fn move_before(&mut self, association: &str, alias: &str) {
        let tables = &mut self.query.tables;
        let (Some(current), Some(index)) = (
            tables.iter().position(|q| q.alias == association),
            tables.iter().position(|q| q.alias == alias),
        ) else {
            return;
        };
        if current < index {
            return;
        }
        let entry = tables.remove(current);
        tables.insert(index, entry);
    }
}
