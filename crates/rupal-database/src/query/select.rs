//! `SELECT` queries (Drupal: `Query\Select`, driver `Select` classes).

use crate::condition::{CondValue, Condition, Ctx};
use crate::driver::{Driver, escape_alias, escape_field, escape_table, make_comment};
use crate::value::Args;
use crate::{Error, Result};

/// The table of a `FROM` or `JOIN` entry.
#[derive(Debug, Clone, PartialEq)]
pub enum TableRef {
    /// A table name (without prefix and braces).
    Name(String),
    /// A subquery.
    Subquery(Box<Select>),
}

/// The `ON` part of a join.
#[derive(Debug, Clone, PartialEq)]
pub enum JoinOn {
    /// A raw SQL snippet (with `[ident]` quoting and `:placeholders`).
    Sql(String),
    /// A condition object.
    Condition(Condition),
}

#[derive(Debug, Clone, PartialEq)]
struct TableEntry {
    join_type: Option<String>,
    table: TableRef,
    alias: String,
    condition: Option<JoinOn>,
    arguments: Args,
    all_fields: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct FieldEntry {
    field: String,
    table: Option<String>,
    alias: String,
}

#[derive(Debug, Clone, PartialEq)]
struct ExpressionEntry {
    expression: String,
    alias: String,
    arguments: Args,
}

/// A `SELECT` query builder.
#[derive(Debug, Clone, PartialEq)]
pub struct Select {
    driver: Driver,
    tables: Vec<TableEntry>,
    fields: Vec<FieldEntry>,
    expressions: Vec<ExpressionEntry>,
    condition: Condition,
    having: Condition,
    group: Vec<String>,
    order: Vec<(String, String)>,
    range: Option<(u64, u64)>,
    distinct: bool,
    union: Vec<(String, Select)>,
    for_update: bool,
    comments: Vec<String>,
    tags: Vec<String>,
    metadata: Vec<(String, String)>,
    /// Placeholders handed out by [`Select::next_placeholder`] before the
    /// query is compiled (the views join plugin's extra conditions).
    placeholder: u32,
}

fn unique_alias<T>(items: &[T], alias: &str, get: impl Fn(&T) -> &str) -> String {
    let exists = |a: &str| items.iter().any(|t| get(t) == a);
    let mut candidate = alias.to_owned();
    let mut count = 2;
    while exists(&candidate) {
        candidate = format!("{alias}_{count}");
        count += 1;
    }
    candidate
}

impl Select {
    /// `$connection->select($table, $alias)`.
    pub fn new(driver: Driver, table: &str, alias: Option<&str>) -> Self {
        let mut s = Self::empty(driver);
        s.add_join(
            None,
            TableRef::Name(table.to_owned()),
            alias,
            None,
            Args::new(),
        );
        s
    }

    /// `$connection->select($subquery, $alias)`.
    pub fn from_subquery(driver: Driver, query: Select, alias: Option<&str>) -> Self {
        let mut s = Self::empty(driver);
        s.add_join(
            None,
            TableRef::Subquery(Box::new(query)),
            alias,
            None,
            Args::new(),
        );
        s
    }

    fn empty(driver: Driver) -> Self {
        Self {
            driver,
            tables: Vec::new(),
            fields: Vec::new(),
            expressions: Vec::new(),
            condition: Condition::and(),
            having: Condition::and(),
            group: Vec::new(),
            order: Vec::new(),
            range: None,
            distinct: false,
            union: Vec::new(),
            for_update: false,
            comments: Vec::new(),
            tags: Vec::new(),
            metadata: Vec::new(),
            placeholder: 0,
        }
    }

    /// `nextPlaceholder()`: a placeholder number of this query; the
    /// condition placeholders of [`Select::to_sql`] continue after it.
    pub fn next_placeholder(&mut self) -> u32 {
        let n = self.placeholder;
        self.placeholder += 1;
        n
    }

    /// The driver.
    pub fn driver(&self) -> Driver {
        self.driver
    }

    /// `addField($table_alias, $field, $alias)`: returns the alias.
    pub fn add_field(&mut self, table_alias: &str, field: &str, alias: Option<&str>) -> String {
        let mut alias = alias.filter(|a| !a.is_empty()).unwrap_or(field).to_owned();
        if self.fields.iter().any(|f| f.alias == alias) {
            alias = format!("{table_alias}_{field}");
        }
        let alias = unique_alias(&self.fields, &alias, |f| &f.alias);
        self.fields.push(FieldEntry {
            field: field.to_owned(),
            table: Some(table_alias.to_owned()),
            alias: alias.clone(),
        });
        alias
    }

    /// `fields($table_alias, $fields)`. An empty list selects `alias.*`.
    pub fn fields(&mut self, table_alias: &str, fields: &[&str]) -> &mut Self {
        if fields.is_empty() {
            if let Some(t) = self.tables.iter_mut().find(|t| t.alias == table_alias) {
                t.all_fields = true;
            }
        } else {
            for f in fields {
                self.add_field(table_alias, f, None);
            }
        }
        self
    }

    /// `addExpression($expression, $alias, $arguments)`: returns the alias.
    pub fn add_expression(
        &mut self,
        expression: &str,
        alias: Option<&str>,
        arguments: Args,
    ) -> String {
        let alias = alias.filter(|a| !a.is_empty()).unwrap_or("expression");
        let alias = unique_alias(&self.expressions, alias, |e| &e.alias);
        self.expressions.push(ExpressionEntry {
            expression: expression.to_owned(),
            alias: alias.clone(),
            arguments,
        });
        alias
    }

    /// `addJoin($type, $table, $alias, $condition, $arguments)`: returns the alias.
    /// `%alias` in a string condition is replaced with the final alias.
    pub fn add_join(
        &mut self,
        join_type: Option<&str>,
        table: TableRef,
        alias: Option<&str>,
        condition: Option<JoinOn>,
        arguments: Args,
    ) -> String {
        let alias = match alias.filter(|a| !a.is_empty()) {
            Some(a) => a.to_owned(),
            None => match &table {
                TableRef::Subquery(_) => "subquery".to_owned(),
                TableRef::Name(n) => n.clone(),
            },
        };
        let alias = unique_alias(&self.tables, &alias, |t| &t.alias);
        let condition = condition.map(|c| match c {
            JoinOn::Sql(s) => JoinOn::Sql(s.replace("%alias", &alias)),
            other => other,
        });
        self.tables.push(TableEntry {
            join_type: join_type.map(str::to_owned),
            table,
            alias: alias.clone(),
            condition,
            arguments,
            all_fields: false,
        });
        alias
    }

    /// `join()` / `innerJoin()` with a SQL condition.
    pub fn inner_join(&mut self, table: &str, alias: Option<&str>, on: &str, args: Args) -> String {
        self.add_join(
            Some("INNER"),
            TableRef::Name(table.to_owned()),
            alias,
            Some(JoinOn::Sql(on.to_owned())),
            args,
        )
    }

    /// `leftJoin()` with a SQL condition.
    pub fn left_join(&mut self, table: &str, alias: Option<&str>, on: &str, args: Args) -> String {
        self.add_join(
            Some("LEFT OUTER"),
            TableRef::Name(table.to_owned()),
            alias,
            Some(JoinOn::Sql(on.to_owned())),
            args,
        )
    }

    /// `condition($field, $value, $operator)`.
    pub fn condition(
        &mut self,
        field: &str,
        value: impl Into<CondValue>,
        operator: &str,
    ) -> &mut Self {
        self.condition.condition(field, value, operator);
        self
    }

    /// Adds a condition group (`condition($group)`).
    pub fn condition_group(&mut self, group: Condition) -> &mut Self {
        self.condition.group(group);
        self
    }

    /// The `WHERE` condition group, for direct changes.
    pub fn conditions_mut(&mut self) -> &mut Condition {
        &mut self.condition
    }

    /// `isNull($field)`.
    pub fn is_null(&mut self, field: &str) -> &mut Self {
        self.condition.is_null(field);
        self
    }

    /// `isNotNull($field)`.
    pub fn is_not_null(&mut self, field: &str) -> &mut Self {
        self.condition.is_not_null(field);
        self
    }

    /// `exists($select)`.
    pub fn exists(&mut self, query: Select) -> &mut Self {
        self.condition.exists(query);
        self
    }

    /// `notExists($select)`.
    pub fn not_exists(&mut self, query: Select) -> &mut Self {
        self.condition.not_exists(query);
        self
    }

    /// `where($snippet, $args)`.
    pub fn where_(&mut self, snippet: &str, args: Args) -> &mut Self {
        self.condition.where_(snippet, args);
        self
    }

    /// `having($snippet, $args)`.
    pub fn having(&mut self, snippet: &str, args: Args) -> &mut Self {
        self.having.where_(snippet, args);
        self
    }

    /// `havingCondition($field, $value, $operator)`.
    pub fn having_condition(
        &mut self,
        field: &str,
        value: impl Into<CondValue>,
        operator: &str,
    ) -> &mut Self {
        self.having.condition(field, value, operator);
        self
    }

    /// `groupBy($field)`.
    pub fn group_by(&mut self, field: &str) -> &mut Self {
        if !self.group.iter().any(|g| g == field) {
            self.group.push(field.to_owned());
        }
        self
    }

    /// `orderBy($field, $direction)`. PostgreSQL adds `NULLS FIRST/LAST`.
    pub fn order_by(&mut self, field: &str, direction: &str) -> &mut Self {
        let desc = direction.eq_ignore_ascii_case("DESC");
        let dir = match (self.driver, desc) {
            (Driver::PgSql, true) => "DESC NULLS LAST",
            (Driver::PgSql, false) => "ASC NULLS FIRST",
            (_, true) => "DESC",
            (_, false) => "ASC",
        };
        if let Some(slot) = self.order.iter_mut().find(|(f, _)| f == field) {
            slot.1 = dir.to_owned();
        } else {
            self.order.push((field.to_owned(), dir.to_owned()));
        }
        self
    }

    /// `range($start, $length)`.
    pub fn range(&mut self, start: u64, length: u64) -> &mut Self {
        self.range = Some((start, length));
        self
    }

    /// `distinct()`.
    pub fn distinct(&mut self) -> &mut Self {
        self.distinct = true;
        self
    }

    /// `union($query, $type)`: `""`/`DISTINCT` gives `UNION`, `ALL` gives `UNION ALL`.
    pub fn union(&mut self, query: Select, kind: &str) -> &mut Self {
        let kind = match kind {
            "" | "DISTINCT" => "UNION".to_owned(),
            "ALL" => "UNION ALL".to_owned(),
            other => other.to_owned(),
        };
        self.union.push((kind, query));
        self
    }

    /// `forUpdate()` (ignored by SQLite).
    pub fn for_update(&mut self) -> &mut Self {
        if self.driver != Driver::Sqlite {
            self.for_update = true;
        }
        self
    }

    /// `comment($comment)`.
    pub fn comment(&mut self, comment: &str) -> &mut Self {
        self.comments.push(comment.to_owned());
        self
    }

    /// `addTag($tag)`.
    pub fn add_tag(&mut self, tag: &str) -> &mut Self {
        if !self.has_tag(tag) {
            self.tags.push(tag.to_owned());
        }
        self
    }

    /// `hasTag($tag)`.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// `hasAllTags(...)`.
    pub fn has_all_tags(&self, tags: &[&str]) -> bool {
        tags.iter().all(|t| self.has_tag(t))
    }

    /// `hasAnyTag(...)`.
    pub fn has_any_tag(&self, tags: &[&str]) -> bool {
        tags.iter().any(|t| self.has_tag(t))
    }

    /// The tags in the order they were added.
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// `addMetaData($key, $object)` (string values only for now).
    pub fn add_meta_data(&mut self, key: &str, value: &str) -> &mut Self {
        if let Some(slot) = self.metadata.iter_mut().find(|(k, _)| k == key) {
            slot.1 = value.to_owned();
        } else {
            self.metadata.push((key.to_owned(), value.to_owned()));
        }
        self
    }

    /// `getMetaData($key)`.
    pub fn get_meta_data(&self, key: &str) -> Option<&str> {
        self.metadata
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// `countQuery()`.
    pub fn count_query(&self) -> Select {
        let count = self.prepare_count_query();
        let mut q = Select::from_subquery(self.driver, count, None);
        q.add_expression("COUNT(*)", None, Args::new());
        q
    }

    fn prepare_count_query(&self) -> Select {
        let mut count = self.clone();
        if !count.distinct && count.having.is_empty() {
            let group = count.group.clone();
            count.fields.retain(|f| group.contains(&f.alias));
            count.expressions.retain(|e| group.contains(&e.alias));
            for t in &mut count.tables {
                t.all_fields = false;
            }
        }
        count.add_expression("1", None, Args::new());
        count.order.clear();
        if count.distinct && !count.group.is_empty() {
            count.distinct = false;
        }
        count.union = count
            .union
            .into_iter()
            .map(|(k, q)| (k, q.prepare_count_query()))
            .collect();
        count
    }

    /// The SQL text with `{table}` and `:placeholders`, and its arguments
    /// (Drupal: `(string) $query` and `arguments()`).
    pub fn to_sql(&self) -> Result<(String, Args)> {
        let mut ctx = Ctx::starting_at(self.driver, self.placeholder);
        self.compile_with(&mut ctx)
    }

    /// Compiles with the placeholder counter of an outer query.
    pub(crate) fn compile_with(&self, ctx: &mut Ctx) -> Result<(String, Args)> {
        // Drupal compiles in this order: WHERE, HAVING, tables, unions.
        let (where_sql, where_args) = self.condition.compile(ctx)?;
        let (having_sql, having_args) = self.having.compile(ctx)?;
        let mut table_sql = Vec::with_capacity(self.tables.len());
        let mut table_args = Vec::with_capacity(self.tables.len());
        for t in &self.tables {
            let sub = match &t.table {
                TableRef::Subquery(q) => Some(q.compile_with(ctx)?),
                TableRef::Name(_) => None,
            };
            let on = match &t.condition {
                Some(JoinOn::Condition(c)) => Some(c.compile(ctx)?),
                Some(JoinOn::Sql(s)) => Some((s.clone(), Args::new())),
                None => None,
            };
            table_sql.push((sub.clone(), on.clone()));
            table_args.push((sub.map(|s| s.1), on.map(|o| o.1)));
        }
        let mut union_sql = Vec::with_capacity(self.union.len());
        for (kind, q) in &self.union {
            union_sql.push((kind.clone(), q.compile_with(ctx)?));
        }

        // Arguments (Drupal: Select::arguments()).
        let mut args = where_args;
        args.merge(&having_args);
        for (t, (sub_args, on_args)) in self.tables.iter().zip(&table_args) {
            args.merge(&t.arguments);
            if let Some(a) = sub_args {
                args.merge(a);
            }
            if matches!(t.condition, Some(JoinOn::Condition(_)))
                && let Some(a) = on_args
            {
                args.merge(a);
            }
        }
        for e in &self.expressions {
            args.merge(&e.arguments);
        }
        for (_, (_, a)) in &union_sql {
            args.merge(a);
        }

        // SQL text (Drupal: Select::__toString()).
        let mut sql = make_comment(&self.comments);
        sql.push_str("SELECT ");
        if self.distinct {
            sql.push_str("DISTINCT ");
        }
        let mut fields = Vec::new();
        for t in &self.tables {
            if t.all_fields {
                fields.push(format!("{}.*", escape_alias(&t.alias)));
            }
        }
        for f in &self.fields {
            let name = match &f.table {
                Some(t) if !t.is_empty() => format!("{t}.{}", f.field),
                _ => f.field.clone(),
            };
            fields.push(format!(
                "{} AS {}",
                escape_field(&name),
                escape_alias(&f.alias)
            ));
        }
        for e in &self.expressions {
            fields.push(format!("{} AS {}", e.expression, escape_alias(&e.alias)));
        }
        sql.push_str(&fields.join(", "));
        sql.push_str("\nFROM");
        for (t, (sub, on)) in self.tables.iter().zip(&table_sql) {
            sql.push('\n');
            if let Some(j) = &t.join_type {
                sql.push_str(j);
                sql.push_str(" JOIN ");
            }
            let table_string = match (&t.table, sub) {
                (TableRef::Subquery(_), Some((s, _))) => format!("({s})"),
                (TableRef::Name(n), _) => {
                    let e = escape_table(n);
                    if e.contains('.') {
                        e
                    } else {
                        format!("{{{e}}}")
                    }
                }
                (TableRef::Subquery(_), None) => {
                    return Err(Error::InvalidQuery("subquery was not compiled".into()));
                }
            };
            sql.push_str(&table_string);
            sql.push(' ');
            sql.push_str(&escape_alias(&t.alias));
            if let Some((on_sql, _)) = on
                && !on_sql.is_empty()
            {
                sql.push_str(" ON ");
                sql.push_str(on_sql);
            }
        }
        if !self.condition.is_empty() {
            sql.push_str("\nWHERE ");
            sql.push_str(&where_sql);
        }
        if !self.group.is_empty() {
            let g: Vec<String> = self.group.iter().map(|f| escape_field(f)).collect();
            sql.push_str("\nGROUP BY ");
            sql.push_str(&g.join(", "));
        }
        if !self.having.is_empty() {
            sql.push_str("\nHAVING ");
            sql.push_str(&having_sql);
        }
        for (kind, (s, _)) in &union_sql {
            sql.push(' ');
            sql.push_str(kind);
            sql.push(' ');
            sql.push_str(s);
        }
        if !self.order.is_empty() {
            let o: Vec<String> = self
                .order
                .iter()
                .map(|(f, d)| format!("{} {d}", escape_field(f)))
                .collect();
            sql.push_str("\nORDER BY ");
            sql.push_str(&o.join(", "));
        }
        if let Some((start, length)) = self.range {
            sql.push_str(&format!("\nLIMIT {length} OFFSET {start}"));
        }
        if self.for_update {
            sql.push_str(" FOR UPDATE");
        }
        Ok((sql, args))
    }
}
