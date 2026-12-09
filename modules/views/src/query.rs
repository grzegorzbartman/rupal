//! The `views_query` query plugin (`Drupal\views\Plugin\views\query\Sql`):
//! collects tables, fields, conditions and sorts from the handlers and builds
//! one `rupal_database::Select` (`Sql::query()`).

use rupal_database::query::{JoinOn, TableRef};
use rupal_database::{Args, CondValue, Condition, Driver, Select};

use crate::ViewsError;
use crate::data::ViewsData;

/// `INNER` or `LEFT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinType {
    /// `INNER JOIN`.
    Inner,
    /// `LEFT JOIN` (the default of `JoinPluginBase`).
    Left,
}

impl JoinType {
    fn sql(self) -> &'static str {
        match self {
            Self::Inner => "INNER",
            Self::Left => "LEFT",
        }
    }
}

/// A `standard` join plugin (`JoinPluginBase`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Join {
    /// The joined table.
    pub table: String,
    /// The joined column.
    pub field: String,
    /// The alias of the left table.
    pub left_table: String,
    /// The left column.
    pub left_field: String,
    /// The join type.
    pub kind: JoinType,
    /// `extra` conditions.
    pub extra: Vec<crate::data::JoinExtra>,
    /// `extraOperator` `OR` (the `not` operator of `ManyToOneHelper`):
    /// the extras joined by `OR` instead of `AND`.
    pub extra_or: bool,
    /// `left_formula`: an SQL formula in place of `left_table.left_field`
    /// (workspaces' `COALESCE(...)` of the revision table joins).
    pub left_formula: Option<String>,
    /// `table formula`: a subquery joined instead of the table.
    pub formula: Option<JoinFormula>,
}

/// A `table formula` of a join (a subquery in place of the table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoinFormula {
    /// `LatestTranslationAffectedRevision::query()`: the highest revision
    /// ID of each entity and language among the revisions that affected the
    /// translation (`MAX(base_table.<revision>)`, grouped by the ID and
    /// `langcode`, `revision_translation_affected = '1'`).
    LatestTranslationAffectedRevision {
        /// The revision table (`node_field_revision`).
        table: String,
        /// The ID key (`nid`).
        id: String,
        /// The revision key (`vid`).
        revision: String,
    },
    /// `NodeTermData::query()` with vocabularies: the terms of the
    /// vocabularies with the node IDs of `taxonomy_index`
    /// (`SELECT td.*, tn.nid AS nid FROM taxonomy_term_field_data td LEFT
    /// JOIN taxonomy_index tn ON tn.tid = td.tid WHERE td.vid IN (...)`).
    NodeTermData {
        /// The vocabulary IDs.
        vids: Vec<String>,
        /// The relationship is required: `INNER` (`addJoin($def['type'])`).
        inner: bool,
    },
}

impl JoinFormula {
    fn select(&self, driver: Driver) -> Select {
        match self {
            Self::LatestTranslationAffectedRevision {
                table,
                id,
                revision,
            } => {
                let mut sub = Select::new(driver, table, Some("base_table"));
                sub.add_expression(
                    &format!("MAX(base_table.{revision})"),
                    Some(revision),
                    Args::new(),
                );
                sub.fields("base_table", &[id.as_str(), "langcode"]);
                sub.group_by(&format!("base_table.{id}"));
                sub.group_by("base_table.langcode");
                sub.condition("base_table.revision_translation_affected", "1", "=");
                sub
            }
            Self::NodeTermData { vids, inner } => {
                let mut sub = Select::new(driver, "taxonomy_term_field_data", Some("td"));
                sub.fields("td", &[]);
                sub.add_join(
                    Some(if *inner { "INNER" } else { "LEFT" }),
                    TableRef::Name("taxonomy_index".into()),
                    Some("tn"),
                    Some(JoinOn::Sql("[tn].[tid] = [td].[tid]".into())),
                    Args::new(),
                );
                sub.add_field("tn", "nid", Some("nid"));
                sub.condition(
                    "td.vid",
                    CondValue::List(
                        vids.iter()
                            .map(|v| rupal_database::Value::Str(v.clone()))
                            .collect(),
                    ),
                    "IN",
                );
                sub
            }
        }
    }
}

/// One entry of `$tableQueue`.
#[derive(Debug, Clone)]
pub(crate) struct QueuedTable {
    pub(crate) table: String,
    pub(crate) alias: String,
    pub(crate) join: Option<Join>,
    /// `'relationship'`: the alias of the relationship the table belongs to
    /// (the base table's name for the base relationship).
    pub(crate) relationship: String,
}

/// One where clause (`addWhere()` / `addWhereExpression()`).
#[derive(Debug, Clone)]
pub enum WhereClause {
    /// `$sub_group->condition($field, $value, $operator)`.
    Condition {
        /// `table.column`.
        field: String,
        /// The value.
        value: CondValue,
        /// The operator (`=`, `IN`, `LIKE`).
        operator: String,
    },
    /// `$sub_group->condition($condition_group)`: a nested group of
    /// conditions (`StringFilter::opContainsWord()`).
    Group {
        /// `OR` or `AND`.
        conjunction: String,
        /// `(field, value, operator)`.
        conditions: Vec<(String, CondValue, String)>,
    },
    /// `$sub_group->condition($condition)` with any nested condition
    /// object (`ModerationStateFilter::opSimple()`).
    Nested(Condition),
    /// `$sub_group->where($snippet, $args)` (operator `formula`).
    Formula {
        /// The SQL snippet (substitutions applied at build time).
        snippet: String,
        /// Its arguments.
        args: Args,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct WhereGroup {
    id: i64,
    conjunction: String,
    pub(crate) clauses: Vec<WhereClause>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FieldInfo {
    pub(crate) table: String,
    pub(crate) field: String,
    alias: String,
    /// `params['function']`: an aggregation function (`sum`, `min`).
    function: Option<String>,
    /// `addField(NULL, $formula, $alias)`: `field` is an SQL formula
    /// (`DATE_FORMAT(...)` of a date sort), an expression of the select.
    formula: bool,
}

/// An entity table of the query (`getEntityTableInfo()`): its alias and ID
/// column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityTable {
    /// The table alias.
    pub alias: String,
    /// The entity type.
    pub entity_type: String,
    /// The ID column (`getKey('id')`).
    pub id_field: String,
    /// The relationship ID (`none` for the base table).
    pub relationship: String,
}

/// The query plugin of one view.
#[derive(Debug, Clone)]
pub struct SqlQuery {
    /// `base_table` of the view.
    pub base_table: String,
    /// `base_field` of the view.
    pub base_field: String,
    pub(crate) tables: Vec<QueuedTable>,
    /// Relationship ID => (alias, base table).
    pub(crate) relationships: Vec<(String, String, String)>,
    pub(crate) fields: Vec<FieldInfo>,
    group_operator: String,
    pub(crate) groups: Vec<WhereGroup>,
    orderby: Vec<(String, String)>,
    tags: Vec<String>,
    /// `setLimit()`.
    pub limit: u64,
    /// `setOffset()`.
    pub offset: u64,
    /// The entity tables (base table first, then relationships).
    pub entity_tables: Vec<EntityTable>,
    /// `$display->getOption('group_by')`: aggregation is on (`GROUP BY`
    /// of the non-aggregated fields, `MIN()` of the entity IDs).
    pub group_by: bool,
    /// `Sql::placeholder()` counters (PHP counts per process, Rupal per
    /// query: the names differ only by the number suffix).
    placeholders: Vec<(String, usize)>,
    /// `$view->many_to_one_count`: the `<table>_value_N` aliases.
    many_to_one_count: Vec<(String, usize)>,
    /// A MySQL date formula is in the query (`MysqlDateSql`; the other
    /// drivers' date SQL is not ported).
    pub mysql_only: bool,
    /// `$this->groupby`: the aliases of `addGroupBy()` (argument
    /// summaries), grouped before the non-aggregated fields.
    groupby: Vec<String>,
}

impl SqlQuery {
    /// `Sql::init()`: the base table is the first table of the queue.
    #[must_use]
    pub fn new(base_table: &str, base_field: &str) -> Self {
        Self {
            base_table: base_table.to_owned(),
            base_field: base_field.to_owned(),
            tables: vec![QueuedTable {
                table: base_table.to_owned(),
                alias: base_table.to_owned(),
                join: None,
                relationship: base_table.to_owned(),
            }],
            relationships: Vec::new(),
            fields: Vec::new(),
            group_operator: "AND".into(),
            groups: Vec::new(),
            orderby: Vec::new(),
            tags: Vec::new(),
            limit: 0,
            offset: 0,
            entity_tables: Vec::new(),
            group_by: false,
            placeholders: Vec::new(),
            many_to_one_count: Vec::new(),
            mysql_only: false,
            groupby: Vec::new(),
        }
    }

    /// `clearFields()`: no fields (an argument summary adds its own).
    pub fn clear_fields(&mut self) {
        self.fields.clear();
    }

    /// `addGroupBy($clause)`.
    pub fn add_group_by(&mut self, clause: &str) {
        if !self.groupby.iter().any(|g| g == clause) {
            self.groupby.push(clause.to_owned());
        }
    }

    /// `setGroupOperator()`.
    pub fn set_group_operator(&mut self, operator: &str) {
        self.group_operator = operator.to_uppercase();
    }

    /// `setWhereGroup($type, $group)`.
    pub fn set_where_group(&mut self, conjunction: &str, id: i64) {
        let conjunction = conjunction.to_uppercase();
        match self.groups.iter_mut().find(|g| g.id == id) {
            Some(g) => g.conjunction = conjunction,
            None => self.groups.push(WhereGroup {
                id,
                conjunction,
                clauses: Vec::new(),
            }),
        }
    }

    fn group_mut(&mut self, id: i64) -> &mut WhereGroup {
        if !self.groups.iter().any(|g| g.id == id) {
            self.set_where_group("AND", id);
        }
        let i = self.groups.iter().position(|g| g.id == id).unwrap_or(0);
        &mut self.groups[i]
    }

    /// `addWhere($group, $field, $value, $operator)`.
    pub fn add_where(&mut self, group: i64, field: &str, value: CondValue, operator: &str) {
        self.group_mut(group).clauses.push(WhereClause::Condition {
            field: field.to_owned(),
            value,
            operator: operator.to_owned(),
        });
    }

    /// `addWhere($group, $condition)` with a condition object.
    pub fn add_where_group(
        &mut self,
        group: i64,
        conjunction: &str,
        conditions: Vec<(String, CondValue, String)>,
    ) {
        self.group_mut(group).clauses.push(WhereClause::Group {
            conjunction: conjunction.to_owned(),
            conditions,
        });
    }

    /// `addWhere($group, $condition)` with a nested condition object.
    pub fn add_where_condition(&mut self, group: i64, condition: Condition) {
        self.group_mut(group)
            .clauses
            .push(WhereClause::Nested(condition));
    }

    /// `addTable($table, NULL, $join)` of a table of the base relationship
    /// that is already in the query (the `table formula` join of
    /// `latest_translation_affected_revision`): `markTable()` counts the
    /// table again and the alias is the table name with the count
    /// (`node_field_revision2`).
    pub fn add_table_join(&mut self, table: &str, join: Join) -> String {
        let count = self.tables.iter().filter(|t| t.table == table).count() + 1;
        let alias = format!("{table}{count}");
        self.tables.push(QueuedTable {
            table: table.to_owned(),
            alias: alias.clone(),
            join: Some(join),
            relationship: self.base_table.clone(),
        });
        alias
    }

    /// `addWhereExpression($group, $snippet, $args)`.
    pub fn add_where_expression(&mut self, group: i64, snippet: &str, args: Args) {
        self.group_mut(group).clauses.push(WhereClause::Formula {
            snippet: snippet.to_owned(),
            args,
        });
    }

    /// The alias of a relationship (`$this->relationships[$id]['alias']`).
    pub fn relationship_alias(&self, relationship: &str) -> Option<&str> {
        self.relationships
            .iter()
            .find(|(id, _, _)| id == relationship)
            .map(|(_, alias, _)| alias.as_str())
    }

    /// `addRelationship($alias, $join, $base, $link_point)`: queues the join
    /// under a free alias and returns it.
    pub fn add_relationship(&mut self, id: &str, alias: &str, join: Join, base: &str) -> String {
        let mut alias = alias.to_owned();
        let base_alias = alias.clone();
        let mut count = 1;
        while self.relationships.iter().any(|(_, a, _)| *a == alias) {
            alias = format!("{base_alias}_{count}");
            count += 1;
        }
        self.tables.push(QueuedTable {
            table: join.table.clone(),
            alias: alias.clone(),
            relationship: join.left_table.clone(),
            join: Some(join),
        });
        self.relationships
            .push((id.to_owned(), alias.clone(), base.to_owned()));
        alias
    }

    /// `ensureTable($table, $relationship)`: the alias of `table` for the
    /// relationship (`none`: the base table). A table that is the
    /// relationship's own base table is the relationship alias; another
    /// table is joined with the views data join to the left table.
    ///
    /// # Errors
    ///
    /// No join from the relationship's table to `table`.
    pub fn ensure_table(
        &mut self,
        data: &ViewsData,
        table: &str,
        relationship: &str,
    ) -> Result<String, ViewsError> {
        let (left_alias, left_table) = if relationship == "none" {
            (self.base_table.clone(), self.base_table.clone())
        } else {
            let (_, alias, base) = self
                .relationships
                .iter()
                .find(|(id, _, _)| id == relationship)
                .ok_or_else(|| ViewsError::Config(format!("no relationship {relationship}")))?;
            (alias.clone(), base.clone())
        };
        if table == left_table {
            return Ok(left_alias);
        }
        // queueTable(): the table name, prefixed by the relationship alias
        // for tables of a relationship.
        let alias = if relationship == "none" {
            table.to_owned()
        } else {
            format!("{left_alias}__{table}")
        };
        if self.tables.iter().any(|t| t.alias == alias) {
            return Ok(alias);
        }
        let join = data
            .table(table)
            .and_then(|t| t.join.iter().find(|(l, _)| *l == left_table))
            .map(|(_, j)| j.clone())
            .ok_or_else(|| ViewsError::NotPorted(format!("join {left_table} -> {table}")))?;
        self.tables.push(QueuedTable {
            table: table.to_owned(),
            alias: alias.clone(),
            relationship: left_alias.clone(),
            join: Some(Join {
                table: table.to_owned(),
                field: join.field,
                left_table: left_alias,
                left_field: join.left_field,
                kind: join.kind,
                extra: join.extra,
                extra_or: false,
                left_formula: None,
                formula: None,
            }),
        });
        Ok(alias)
    }

    /// `addField($table, $field, $alias)`: the alias of the field.
    pub fn add_field(&mut self, table: &str, field: &str, alias: &str) -> String {
        self.add_field_fn(table, field, alias, None)
    }

    /// `addField($table, $field, $alias, ['function' => $function])`: an
    /// aggregated field (`SUM(table.field)`) under its own alias.
    pub fn add_field_fn(
        &mut self,
        table: &str,
        field: &str,
        alias: &str,
        function: Option<&str>,
    ) -> String {
        let mut alias = if alias.is_empty() {
            if table == self.base_table && field == self.base_field {
                self.base_field.clone()
            } else if table.is_empty() {
                field.to_owned()
            } else {
                format!("{table}_{field}")
            }
        } else {
            alias.to_owned()
        };
        alias = alias.chars().take(60).collect::<String>().to_lowercase();
        let info = FieldInfo {
            table: table.to_owned(),
            field: field.to_owned(),
            alias: alias.clone(),
            function: function.map(str::to_owned),
            formula: false,
        };
        let base = alias.clone();
        let mut counter = 0;
        loop {
            match self.fields.iter().find(|f| f.alias == alias) {
                Some(existing)
                    if *existing
                        == FieldInfo {
                            alias: alias.clone(),
                            ..info.clone()
                        } =>
                {
                    return alias;
                }
                Some(_) => {
                    counter += 1;
                    alias = format!("{base}_{counter}");
                }
                None => break,
            }
        }
        self.fields.push(FieldInfo {
            alias: alias.clone(),
            ..info
        });
        alias
    }

    /// `addOrderBy($table, $field, $order, $alias)`: with a table and field
    /// the field is added and the order uses its alias; without, `alias` is
    /// a formula (`node_field_data.title`).
    pub fn add_order_by(
        &mut self,
        table: Option<&str>,
        field: Option<&str>,
        order: &str,
        alias: &str,
    ) {
        let order = order.to_uppercase();
        let target = match (table, field) {
            (Some(t), Some(f)) => {
                let as_ = if alias.is_empty() {
                    format!("{t}_{f}")
                } else {
                    alias.to_owned()
                };
                self.add_field(t, f, &as_)
            }
            _ => alias.to_owned(),
        };
        self.orderby.push((target, order));
    }

    /// `addField(NULL, $formula, $alias)`: an SQL formula as a field (an
    /// expression of the select under `alias`).
    pub fn add_field_formula(&mut self, formula: &str, alias: &str) -> String {
        let alias: String = alias.chars().take(60).collect::<String>().to_lowercase();
        if !self.fields.iter().any(|f| f.alias == alias) {
            self.fields.push(FieldInfo {
                table: String::new(),
                field: formula.to_owned(),
                alias: alias.clone(),
                function: None,
                formula: true,
            });
        }
        alias
    }

    /// `addOrderBy(NULL, $formula, $order, $alias)`: the formula as a field
    /// and the order by its alias (the date sort's granularity).
    pub fn add_order_by_formula(&mut self, formula: &str, order: &str, alias: &str) {
        let alias = self.add_field_formula(formula, alias);
        self.orderby.push((alias, order.to_uppercase()));
    }

    /// `addOrderBy('rand')`: `Select::orderRandom()` at build time
    /// (`RAND() AS random_field`).
    pub fn add_order_random(&mut self) {
        self.orderby.push((RANDOM.to_owned(), "ASC".to_owned()));
    }

    /// The conjunction of a where group (`$this->where[$group]['type']`).
    #[must_use]
    pub fn group_conjunction(&self, id: i64) -> Option<&str> {
        self.groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.conjunction.as_str())
    }

    /// `getJoin()` of a handler: the views data join from the
    /// relationship's table to `table`, with the left table's alias.
    ///
    /// # Errors
    ///
    /// No relationship of that ID, or no join in the views data.
    pub fn views_join(
        &self,
        data: &ViewsData,
        table: &str,
        relationship: &str,
    ) -> Result<Join, ViewsError> {
        let (left_alias, left_table) = self.relationship_tables(relationship)?;
        let join = data
            .table(table)
            .and_then(|t| t.join.iter().find(|(l, _)| *l == left_table))
            .map(|(_, j)| j.clone())
            .ok_or_else(|| ViewsError::NotPorted(format!("join {left_table} -> {table}")))?;
        Ok(Join {
            table: table.to_owned(),
            field: join.field,
            left_table: left_alias,
            left_field: join.left_field,
            kind: join.kind,
            extra: join.extra,
            extra_or: false,
            left_formula: None,
            formula: None,
        })
    }

    /// `ensureTable($table, $relationship, $join)` with a join of the
    /// handler (`ManyToOneHelper`: an `INNER` join): the existing alias, or
    /// the table queued with that join.
    ///
    /// # Errors
    ///
    /// No relationship of that ID.
    pub fn ensure_table_join(
        &mut self,
        table: &str,
        relationship: &str,
        join: Join,
    ) -> Result<String, ViewsError> {
        let (left_alias, left_table) = self.relationship_tables(relationship)?;
        if table == left_table {
            return Ok(left_alias);
        }
        let alias = if relationship == "none" {
            table.to_owned()
        } else {
            format!("{left_alias}__{table}")
        };
        if self.tables.iter().any(|t| t.alias == alias) {
            return Ok(alias);
        }
        self.tables.push(QueuedTable {
            table: table.to_owned(),
            alias: alias.clone(),
            join: Some(join),
            relationship: left_alias,
        });
        Ok(alias)
    }

    /// `addTable($table, $relationship, $join, $alias)`: queues the table
    /// again under `alias` (default: the table name, prefixed by the
    /// relationship alias).
    ///
    /// # Errors
    ///
    /// No relationship of that ID.
    pub fn add_table(
        &mut self,
        table: &str,
        relationship: &str,
        join: Join,
        alias: Option<&str>,
    ) -> Result<String, ViewsError> {
        let (left_alias, _) = self.relationship_tables(relationship)?;
        let alias = match alias {
            Some(a) => a.to_owned(),
            None if relationship == "none" => table.to_owned(),
            None => format!("{left_alias}__{table}"),
        };
        if !self.tables.iter().any(|t| t.alias == alias) {
            self.tables.push(QueuedTable {
                table: table.to_owned(),
                alias: alias.clone(),
                join: Some(join),
                relationship: left_alias,
            });
        }
        Ok(alias)
    }

    /// The alias and the table of a relationship (`none`: the base table).
    fn relationship_tables(&self, relationship: &str) -> Result<(String, String), ViewsError> {
        if relationship == "none" {
            return Ok((self.base_table.clone(), self.base_table.clone()));
        }
        self.relationships
            .iter()
            .find(|(id, _, _)| id == relationship)
            .map(|(_, alias, base)| (alias.clone(), base.clone()))
            .ok_or_else(|| ViewsError::Config(format!("no relationship {relationship}")))
    }

    /// `Sql::placeholder($base)`: `:base`, then `:base1`, `:base2`, ...
    pub fn placeholder(&mut self, base: &str) -> String {
        match self.placeholders.iter_mut().find(|(b, _)| b == base) {
            Some((_, n)) => {
                *n += 1;
                format!(":{base}{n}")
            }
            None => {
                self.placeholders.push((base.to_owned(), 0));
                format!(":{base}")
            }
        }
    }

    /// The next `<table>_value_N` alias of a many-to-one handler
    /// (`$view->many_to_one_count[$table]++`).
    pub fn many_to_one_alias(&mut self, table: &str) -> String {
        let n = match self.many_to_one_count.iter_mut().find(|(t, _)| t == table) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                self.many_to_one_count.push((table.to_owned(), 0));
                0
            }
        };
        format!("{table}_value_{n}")
    }

    /// `addTag()`.
    pub fn add_tag(&mut self, tag: &str) {
        if !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_owned());
        }
    }

    /// `hasTag()`.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// The order by clauses (field or alias, direction).
    pub fn orderby(&self) -> &[(String, String)] {
        &self.orderby
    }

    /// `Sql::query()`: the select query (without the range; `execute()` adds
    /// it). `entity_tables` must be set (the entity ID fields are added
    /// last, like PHP).
    ///
    /// # Errors
    ///
    /// None yet (unported features fail earlier, in the handlers).
    pub fn build(&mut self, driver: Driver) -> Result<Select, ViewsError> {
        if self.mysql_only && driver != Driver::MySql {
            return Err(ViewsError::NotPorted(format!(
                "views date SQL on {driver:?} (MysqlDateSql only)"
            )));
        }
        // getNonAggregates() (before the entity IDs are added) and
        // `hasAggregate`: an aggregated field or the display's `group_by`.
        let has_aggregate = self.group_by || self.fields.iter().any(|f| f.function.is_some());
        // array_unique(array_merge($this->groupby, $non_aggregates)).
        let groupby: Vec<String> = if has_aggregate {
            let mut g = self.groupby.clone();
            for f in self.fields.iter().filter(|f| f.function.is_none()) {
                if !g.contains(&f.alias) {
                    g.push(f.alias.clone());
                }
            }
            g
        } else {
            Vec::new()
        };
        let entity_tables = self.entity_tables.clone();
        for t in &entity_tables {
            // With aggregation: the minimum entity ID of each group.
            let function = has_aggregate.then_some("min");
            self.add_field_fn(&t.alias, &t.id_field, "", function);
        }
        let mut select = Select::new(driver, &self.base_table, Some(&self.base_table));
        for t in &self.tables {
            if let Some(j) = &t.join {
                // buildJoin(): `left_formula` instead of the left column.
                let left = j
                    .left_formula
                    .clone()
                    .unwrap_or_else(|| format!("{}.{}", j.left_table, j.left_field));
                let mut on = format!("{left} = {}.{}", t.alias, j.field);
                let mut args = Args::new();
                if !j.extra.is_empty() {
                    // JoinPluginBase::joinAddExtra(): every extra takes a
                    // placeholder number of the query.
                    let mut parts = Vec::new();
                    for e in &j.extra {
                        let placeholder =
                            format!(":views_join_condition_{}", select.next_placeholder());
                        // buildExtra(): the extra's `table` (the left
                        // table's alias when it is the left table).
                        let column_table = match &e.table {
                            None => t.alias.clone(),
                            Some(table) => {
                                let left_is = self
                                    .tables
                                    .iter()
                                    .any(|l| l.alias == j.left_table && l.table == *table)
                                    || (j.left_table == self.base_table
                                        && *table == self.base_table);
                                if left_is {
                                    j.left_table.clone()
                                } else {
                                    table.clone()
                                }
                            }
                        };
                        match &e.value {
                            crate::data::JoinExtraValue::Int(v) => {
                                parts.push(format!("{column_table}.{} = {placeholder}", e.field));
                                args.add(placeholder, *v);
                            }
                            crate::data::JoinExtraValue::Str(v) => {
                                parts.push(format!("{column_table}.{} = {placeholder}", e.field));
                                args.add(placeholder, v.as_str());
                            }
                            crate::data::JoinExtraValue::LeftField(l) => {
                                parts.push(format!(
                                    "{}.{} = {}.{l}",
                                    t.alias, e.field, j.left_table
                                ));
                            }
                        }
                    }
                    // joinAddExtra(): one extra without parentheses.
                    let glue = if j.extra_or { " OR " } else { " AND " };
                    on = if parts.len() == 1 {
                        format!("{on} AND {}", parts[0])
                    } else {
                        format!("{on} AND ({})", parts.join(glue))
                    };
                }
                let table = match &j.formula {
                    Some(f) => TableRef::Subquery(Box::new(f.select(driver))),
                    None => TableRef::Name(t.table.clone()),
                };
                select.add_join(
                    Some(j.kind.sql()),
                    table,
                    Some(&t.alias),
                    Some(JoinOn::Sql(on)),
                    args,
                );
            }
        }
        for f in &self.fields {
            let table = if f.table.is_empty() {
                self.base_table.as_str()
            } else {
                f.table.as_str()
            };
            if f.formula {
                select.add_expression(&f.field, Some(&f.alias), Args::new());
                continue;
            }
            match &f.function {
                // aggregationMethodSimple(): `SUM(table.field)`.
                Some(function) => {
                    let expression = format!("{}({table}.{})", function.to_uppercase(), f.field);
                    select.add_expression(&expression, Some(&f.alias), Args::new());
                }
                None => {
                    select.add_field(table, &f.field, Some(&f.alias));
                }
            }
        }
        for field in &groupby {
            // The base field alone is ambiguous: `base_table.base_field`.
            if *field == self.base_field {
                select.group_by(&format!("{}.{field}", self.base_table));
            } else {
                select.group_by(field);
            }
        }
        for (field, direction) in &self.orderby {
            if field == RANDOM {
                // Select::orderRandom().
                select.add_expression("RAND()", Some("random_field"), Args::new());
                select.order_by("random_field", "ASC");
                continue;
            }
            select.order_by(field, direction);
        }
        let mut main = Condition::new(&self.group_operator);
        let mut groups: Vec<&WhereGroup> = self.groups.iter().collect();
        groups.sort_by_key(|g| g.id);
        for g in groups {
            let mut sub = Condition::new(&g.conjunction);
            for c in &g.clauses {
                match c {
                    WhereClause::Condition {
                        field,
                        value,
                        operator,
                    } => {
                        sub.condition(field.clone(), value.clone(), operator);
                    }
                    WhereClause::Formula { snippet, args } => {
                        sub.where_(snippet.clone(), args.clone());
                    }
                    WhereClause::Nested(condition) => {
                        sub.group(condition.clone());
                    }
                    WhereClause::Group {
                        conjunction,
                        conditions,
                    } => {
                        let mut inner = Condition::new(conjunction);
                        for (field, value, operator) in conditions {
                            inner.condition(field.clone(), value.clone(), operator);
                        }
                        sub.group(inner);
                    }
                }
            }
            if !sub.is_empty() {
                main.group(sub);
            }
        }
        if !main.is_empty() {
            select.condition_group(main);
        }
        for tag in &self.tags {
            select.add_tag(tag);
        }
        Ok(select)
    }
}

/// The order by key of `addOrderBy('rand')` (`rand_`).
const RANDOM: &str = "rand_";

/// `views_query_substitutions` of views and node: replaces the
/// `***CURRENT_USER***`-style tokens in where snippets.
#[must_use]
pub fn substitute(snippet: &str, substitutions: &[(String, String)]) -> String {
    let mut out = snippet.to_owned();
    for (k, v) in substitutions {
        out = out.replace(k.as_str(), v);
    }
    out
}
