//! `UPDATE`, `DELETE`, `TRUNCATE`, upsert and merge queries.

use crate::condition::{CondValue, Condition, Ctx};
use crate::driver::{Driver, escape_field, escape_table, make_comment};
use crate::query::insert::placeholder_fragment;
use crate::query::{Insert, Select};
use crate::value::{Args, Value};
use crate::{Error, Result};

/// The value of an update expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    /// SQL text with its own placeholders.
    Sql(String, Args),
    /// A subquery.
    Subquery(Box<Select>),
}

/// An `UPDATE` query builder (Drupal: `Query\Update`).
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    driver: Driver,
    table: String,
    fields: Vec<(String, Value)>,
    expressions: Vec<(String, Expression)>,
    condition: Condition,
    comments: Vec<String>,
}

fn set_pair<T>(list: &mut Vec<(String, T)>, key: &str, value: T) {
    if let Some(slot) = list.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        list.push((key.to_owned(), value));
    }
}

/// PostgreSQL binds blob columns as `bytea` (Drupal: `PDO::PARAM_LOB` for
/// `blob_fields`): text values of those fields become bytes.
pub(crate) fn blob(field: &str, value: &mut Value, blob_fields: &[String]) {
    if blob_fields.iter().any(|b| b == field)
        && let Value::Str(s) = value
    {
        *value = Value::Bytes(std::mem::take(s).into_bytes());
    }
}

impl Update {
    /// The table name.
    pub fn table(&self) -> &str {
        &self.table
    }

    pub(crate) fn convert_blobs(&mut self, blob_fields: &[String]) {
        for (f, v) in &mut self.fields {
            blob(f, v, blob_fields);
        }
    }

    /// `$connection->update($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            fields: Vec::new(),
            expressions: Vec::new(),
            condition: Condition::and(),
            comments: Vec::new(),
        }
    }

    /// `fields([...])`: replaces the field values.
    pub fn fields<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        self.fields = pairs
            .into_iter()
            .map(|(k, v)| (k.as_ref().to_owned(), v.into()))
            .collect();
        self
    }

    /// `expression($field, $expression, $arguments)`.
    pub fn expression(&mut self, field: &str, expression: &str, args: Args) -> &mut Self {
        set_pair(
            &mut self.expressions,
            field,
            Expression::Sql(expression.to_owned(), args),
        );
        self
    }

    /// `expression($field, $select)`.
    pub fn expression_query(&mut self, field: &str, query: Select) -> &mut Self {
        set_pair(
            &mut self.expressions,
            field,
            Expression::Subquery(Box::new(query)),
        );
        self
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

    /// Adds a condition group.
    pub fn condition_group(&mut self, group: Condition) -> &mut Self {
        self.condition.group(group);
        self
    }

    /// The condition group.
    pub fn conditions_mut(&mut self) -> &mut Condition {
        &mut self.condition
    }

    /// `comment($comment)`.
    pub fn comment(&mut self, comment: &str) -> &mut Self {
        self.comments.push(comment.to_owned());
        self
    }

    /// The SQL text and all arguments that `execute()` binds (expression
    /// arguments, `:db_update_placeholder_N`, condition arguments).
    pub fn to_sql(&self) -> Result<(String, Args)> {
        let mut ctx = Ctx::new(self.driver);
        let mut update_fields = Vec::new();
        let mut args = Args::new();
        for (field, expr) in &self.expressions {
            match expr {
                Expression::Sql(sql, a) => {
                    args.merge(a);
                    update_fields.push(format!("{}={sql}", escape_field(field)));
                }
                Expression::Subquery(q) => {
                    let (s, a) = q.compile_with(&mut ctx)?;
                    args.merge(&a);
                    update_fields.push(format!("{}= ({s})", escape_field(field)));
                }
            }
        }
        let mut n = 0;
        for (field, value) in &self.fields {
            if self.expressions.iter().any(|(f, _)| f == field) {
                continue;
            }
            let p = format!(":db_update_placeholder_{n}");
            n += 1;
            args.add(p.clone(), value.clone());
            update_fields.push(format!("{}={p}", escape_field(field)));
        }
        let mut sql = format!(
            "{}UPDATE {{{}}} SET {}",
            make_comment(&self.comments),
            escape_table(&self.table),
            update_fields.join(", ")
        );
        if !self.condition.is_empty() {
            let (c, a) = self.condition.compile(&mut ctx)?;
            args.merge(&a);
            sql.push_str("\nWHERE ");
            sql.push_str(&c);
        }
        Ok((sql, args))
    }
}

/// A `DELETE` query builder (Drupal: `Query\Delete`).
#[derive(Debug, Clone, PartialEq)]
pub struct Delete {
    driver: Driver,
    table: String,
    condition: Condition,
    comments: Vec<String>,
}

impl Delete {
    /// `$connection->delete($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            condition: Condition::and(),
            comments: Vec::new(),
        }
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

    /// Adds a condition group.
    pub fn condition_group(&mut self, group: Condition) -> &mut Self {
        self.condition.group(group);
        self
    }

    /// `comment($comment)`.
    pub fn comment(&mut self, comment: &str) -> &mut Self {
        self.comments.push(comment.to_owned());
        self
    }

    /// The SQL text and arguments.
    pub fn to_sql(&self) -> Result<(String, Args)> {
        let mut sql = format!(
            "{}DELETE FROM {{{}}} ",
            make_comment(&self.comments),
            escape_table(&self.table)
        );
        let mut args = Args::new();
        if !self.condition.is_empty() {
            let mut ctx = Ctx::new(self.driver);
            let (c, a) = self.condition.compile(&mut ctx)?;
            args = a;
            sql.push_str("\nWHERE ");
            sql.push_str(&c);
        }
        Ok((sql, args))
    }
}

/// A `TRUNCATE` query builder (Drupal: `Query\Truncate`).
#[derive(Debug, Clone, PartialEq)]
pub struct Truncate {
    driver: Driver,
    table: String,
    comments: Vec<String>,
}

impl Truncate {
    /// `$connection->truncate($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            comments: Vec::new(),
        }
    }

    /// The SQL text. MySQL uses `DELETE FROM` inside a transaction (TRUNCATE
    /// commits implicitly); SQLite always uses `DELETE FROM`.
    pub fn to_sql(&self, in_transaction: bool) -> String {
        let c = make_comment(&self.comments);
        let t = escape_table(&self.table);
        match self.driver {
            Driver::Sqlite => format!("{c}DELETE FROM {{{t}}} "),
            Driver::PgSql => format!("{c}TRUNCATE {{{t}}} "),
            Driver::MySql if in_transaction => format!("{c}DELETE FROM {{{t}}}"),
            Driver::MySql => format!("{c}TRUNCATE {{{t}}} "),
        }
    }
}

/// An upsert query builder (Drupal: `Query\Upsert`, driver `Upsert`).
#[derive(Debug, Clone, PartialEq)]
pub struct Upsert {
    driver: Driver,
    table: String,
    key: Vec<String>,
    insert_fields: Vec<String>,
    default_fields: Vec<String>,
    values: Vec<Vec<Value>>,
    update_expressions: Vec<(String, String, Args)>,
    comments: Vec<String>,
}

impl Upsert {
    /// The table name.
    pub fn table(&self) -> &str {
        &self.table
    }

    pub(crate) fn convert_blobs(&mut self, blob_fields: &[String]) {
        // Rows hold the insert field values only (no default fields).
        for row in &mut self.values {
            for (f, v) in self.insert_fields.iter().zip(row.iter_mut()) {
                blob(f, v, blob_fields);
            }
        }
    }

    /// `$connection->upsert($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            key: Vec::new(),
            insert_fields: Vec::new(),
            default_fields: Vec::new(),
            values: Vec::new(),
            update_expressions: Vec::new(),
            comments: Vec::new(),
        }
    }

    /// `key($field)`: the unique key field. Replaces the key.
    pub fn key(&mut self, field: &str) -> &mut Self {
        self.key = vec![field.to_owned()];
        self
    }

    /// `key([$field1, $field2])`: a unique key of more than one field
    /// (Drupal 12 `Upsert::key(string|array $field)`). Replaces the key.
    pub fn keys(&mut self, fields: &[&str]) -> &mut Self {
        self.key = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// `fields([...])`.
    pub fn fields(&mut self, fields: &[&str]) -> &mut Self {
        self.insert_fields = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// `values([...])` in field order.
    pub fn values(&mut self, row: Vec<Value>) -> &mut Self {
        self.values.push(row);
        self
    }

    /// `useDefaults([...])`.
    pub fn use_defaults(&mut self, fields: &[&str]) -> &mut Self {
        self.default_fields = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// `onConflictDoUpdateExpression($field, $expression, $arguments)`.
    pub fn update_expression(&mut self, field: &str, expression: &str, args: Args) -> &mut Self {
        self.update_expressions
            .push((field.to_owned(), expression.to_owned(), args));
        self
    }

    /// The SQL text and arguments.
    pub fn to_sql(&self) -> Result<(String, Args)> {
        if self.key.is_empty() {
            return Err(Error::InvalidQuery(
                "There is no unique field specified.".into(),
            ));
        }
        let comments = make_comment(&self.comments);
        let all: Vec<&String> = self
            .default_fields
            .iter()
            .chain(&self.insert_fields)
            .collect();
        let escaped: Vec<String> = all.iter().map(|f| escape_field(f)).collect();
        let (frag, mut args) = placeholder_fragment(&self.values, self.default_fields.len());
        for (_, _, a) in &self.update_expressions {
            args.merge(a);
        }
        let expr_for = |escaped_field: &str| {
            self.update_expressions
                .iter()
                .find(|(f, _, _)| escape_field(f) == escaped_field)
                .map(|(_, e, _)| e.clone())
        };
        let update_fields: Vec<&String> = all
            .iter()
            .copied()
            .filter(|f| !self.key.contains(f))
            .collect();
        let t = &self.table;
        let sql = match self.driver {
            Driver::MySql => {
                let mut q = format!("{comments}INSERT ");
                if update_fields.is_empty() {
                    q.push_str("IGNORE ");
                }
                q.push_str(&format!(
                    "INTO {{{t}}} ({}) VALUES {}",
                    escaped.join(", "),
                    frag.join(", ")
                ));
                if !update_fields.is_empty() {
                    let u: Vec<String> = update_fields
                        .iter()
                        .map(|f| {
                            let e = escape_field(f);
                            match expr_for(&e) {
                                Some(x) => format!("{e} = {x}"),
                                None => format!("{e} = VALUES({e})"),
                            }
                        })
                        .collect();
                    q.push_str(" ON DUPLICATE KEY UPDATE ");
                    q.push_str(&u.join(", "));
                }
                q
            }
            Driver::PgSql | Driver::Sqlite => {
                let mut q = format!(
                    "{comments}INSERT INTO {{{t}}} ({}) VALUES {}",
                    escaped.join(", "),
                    frag.join(", ")
                );
                let u: Vec<String> = update_fields
                    .iter()
                    .map(|f| {
                        let e = escape_field(f);
                        match expr_for(&e) {
                            Some(x) => format!("{e} = {x}"),
                            None => format!("{e} = EXCLUDED.{e}"),
                        }
                    })
                    .collect();
                let keys: Vec<String> = self.key.iter().map(|k| escape_field(k)).collect();
                q.push_str(&format!(" ON CONFLICT ({}) DO ", keys.join(", ")));
                if u.is_empty() {
                    q.push_str("NOTHING");
                } else {
                    q.push_str("UPDATE SET ");
                    q.push_str(&u.join(", "));
                }
                q
            }
        };
        Ok((sql, args))
    }
}

/// The result of a merge (Drupal: `Merge::STATUS_INSERT`, `STATUS_UPDATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeStatus {
    /// A row was inserted.
    Insert,
    /// A row was updated.
    Update,
}

/// A merge query builder (Drupal: `Query\Merge`, pgsql native `MERGE`).
#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    pub(crate) driver: Driver,
    pub(crate) table: String,
    pub(crate) insert_fields: Vec<(String, Value)>,
    pub(crate) update_fields: Vec<(String, Value)>,
    pub(crate) default_fields: Vec<String>,
    pub(crate) expressions: Vec<(String, String, Args)>,
    pub(crate) condition: Condition,
    pub(crate) needs_update: bool,
    pub(crate) comments: Vec<String>,
}

impl Merge {
    pub(crate) fn convert_blobs(&mut self, blob_fields: &[String]) {
        for (f, v) in self
            .insert_fields
            .iter_mut()
            .chain(self.update_fields.iter_mut())
        {
            blob(f, v, blob_fields);
        }
    }

    /// `$connection->merge($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            insert_fields: Vec::new(),
            update_fields: Vec::new(),
            default_fields: Vec::new(),
            expressions: Vec::new(),
            condition: Condition::and(),
            needs_update: false,
            comments: Vec::new(),
        }
    }

    /// `key($field, $value)`.
    pub fn key(&mut self, field: &str, value: impl Into<Value>) -> &mut Self {
        let value = value.into();
        set_pair(&mut self.insert_fields, field, value.clone());
        self.condition.condition(field, value, "=");
        self
    }

    /// `keys([...])`.
    pub fn keys<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        for (k, v) in pairs {
            self.key(k.as_ref(), v);
        }
        self
    }

    /// `fields([...])`: values for insert and update.
    pub fn fields<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        for (k, v) in pairs {
            let v = v.into();
            set_pair(&mut self.insert_fields, k.as_ref(), v.clone());
            set_pair(&mut self.update_fields, k.as_ref(), v);
        }
        self.needs_update = true;
        self
    }

    /// `insertFields([...])`: replaces the insert values.
    pub fn insert_fields<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        self.insert_fields = pairs
            .into_iter()
            .map(|(k, v)| (k.as_ref().to_owned(), v.into()))
            .collect();
        self
    }

    /// `updateFields([...])`: replaces the update values.
    pub fn update_fields<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        self.update_fields = pairs
            .into_iter()
            .map(|(k, v)| (k.as_ref().to_owned(), v.into()))
            .collect();
        self.needs_update = true;
        self
    }

    /// `expression($field, $expression, $arguments)`.
    pub fn expression(&mut self, field: &str, expression: &str, args: Args) -> &mut Self {
        if let Some(slot) = self.expressions.iter_mut().find(|(f, _, _)| f == field) {
            slot.1 = expression.to_owned();
            slot.2 = args;
        } else {
            self.expressions
                .push((field.to_owned(), expression.to_owned(), args));
        }
        self.needs_update = true;
        self
    }

    /// `useDefaults([...])`.
    pub fn use_defaults(&mut self, fields: &[&str]) -> &mut Self {
        self.default_fields = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// The `SELECT 1` query that checks for an existing row.
    pub fn select_query(&self) -> Result<Select> {
        if self.condition.is_empty() {
            return Err(Error::InvalidQuery(
                "Invalid merge query: no conditions".into(),
            ));
        }
        let mut s = Select::new(self.driver, &self.table, None);
        s.condition_group(self.condition.clone());
        s.add_expression("1", None, Args::new());
        Ok(s)
    }

    /// The insert query of the generic merge.
    pub fn insert_query(&self) -> Insert {
        let mut i = Insert::new(self.driver, &self.table);
        let names: Vec<&str> = self.insert_fields.iter().map(|(k, _)| k.as_str()).collect();
        i.fields(&names);
        if !self.insert_fields.is_empty() {
            i.values(self.insert_fields.iter().map(|(_, v)| v.clone()).collect());
        }
        if !self.default_fields.is_empty() {
            let d: Vec<&str> = self.default_fields.iter().map(String::as_str).collect();
            i.use_defaults(&d);
        }
        i
    }

    /// The update query of the generic merge, if the merge updates.
    pub fn update_query(&self) -> Option<Update> {
        if !self.needs_update {
            return None;
        }
        let mut u = Update::new(self.driver, &self.table);
        u.fields = self.update_fields.clone();
        for (f, e, a) in &self.expressions {
            u.expression(f, e, a.clone());
        }
        u.condition_group(self.condition.clone());
        Some(u)
    }

    /// PostgreSQL: `true` when the native `MERGE` statement is used.
    pub fn is_native(&self) -> bool {
        self.driver == Driver::PgSql
            && (!self.insert_fields.is_empty() || !self.default_fields.is_empty())
    }

    /// PostgreSQL native `MERGE ... RETURNING merge_action()`.
    pub fn native_sql(&self) -> Result<(String, Args)> {
        let mut ctx = Ctx::new(self.driver);
        let (cond, cargs) = self.condition.compile(&mut ctx)?;
        let mut args = Args::new();
        let mut sql = format!(
            "{}MERGE INTO {{{}}} USING (SELECT 1) AS drupal_merge_source ON ({cond})",
            make_comment(&self.comments),
            self.table
        );
        if self.needs_update {
            let mut set = Vec::new();
            for (f, e, a) in &self.expressions {
                args.merge(a);
                set.push(format!("{} = {e}", escape_field(f)));
            }
            let mut n = 0;
            for (f, v) in &self.update_fields {
                if self.expressions.iter().any(|(x, _, _)| x == f) {
                    continue;
                }
                let p = format!(":db_update_placeholder_{n}");
                n += 1;
                args.add(p.clone(), v.clone());
                set.push(format!("{} = {p}", escape_field(f)));
            }
            sql.push_str(" WHEN MATCHED THEN UPDATE SET ");
            sql.push_str(&set.join(", "));
        }
        let mut fields = Vec::new();
        let mut values = Vec::new();
        for (n, (f, v)) in self.insert_fields.iter().enumerate() {
            let p = format!(":db_insert_placeholder_{n}");
            args.add(p.clone(), v.clone());
            fields.push(escape_field(f));
            values.push(p);
        }
        for f in &self.default_fields {
            fields.push(escape_field(f));
            values.push("DEFAULT".to_owned());
        }
        args.merge(&cargs);
        sql.push_str(&format!(
            " WHEN NOT MATCHED THEN INSERT ({}) VALUES ({}) RETURNING merge_action()",
            fields.join(", "),
            values.join(", ")
        ));
        Ok((sql, args))
    }
}
