//! `INSERT` queries (Drupal: `Query\Insert`, `InsertTrait`, driver `Insert`).

use crate::driver::{Driver, escape_field, make_comment};
use crate::query::Select;
use crate::value::{Args, Value};
use crate::{Error, Result};

/// An `INSERT` query builder.
#[derive(Debug, Clone, PartialEq)]
pub struct Insert {
    pub(crate) driver: Driver,
    pub(crate) table: String,
    pub(crate) insert_fields: Vec<String>,
    pub(crate) default_fields: Vec<String>,
    pub(crate) values: Vec<Vec<Value>>,
    pub(crate) from: Option<Select>,
    pub(crate) comments: Vec<String>,
    /// PostgreSQL: the serial column for `RETURNING` (Drupal reads it from
    /// `queryTableInformation()`).
    pub(crate) returning: Option<String>,
}

/// The SQL statements of one insert.
#[derive(Debug, Clone, PartialEq)]
pub struct InsertSql {
    /// SQL with `{table}` and `:placeholders` (SQLite: `?`).
    pub sql: String,
    /// For named placeholders: one set of arguments. For SQLite (`?`): one
    /// set for each row, in field order, named `0`, `1`, ...
    pub args: Vec<Args>,
}

impl Insert {
    /// `$connection->insert($table)`.
    pub fn new(driver: Driver, table: &str) -> Self {
        Self {
            driver,
            table: table.to_owned(),
            insert_fields: Vec::new(),
            default_fields: Vec::new(),
            values: Vec::new(),
            from: None,
            comments: Vec::new(),
            returning: None,
        }
    }

    /// `fields(['a', 'b'])`: the field names.
    pub fn fields(&mut self, fields: &[&str]) -> &mut Self {
        self.insert_fields = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// `fields(['a' => 1, 'b' => 2])`: field names and one row.
    pub fn set<K: AsRef<str>, V: Into<Value>>(
        &mut self,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> &mut Self {
        let (names, row): (Vec<String>, Vec<Value>) = pairs
            .into_iter()
            .map(|(n, v)| (n.as_ref().to_owned(), v.into()))
            .unzip();
        self.insert_fields = names;
        self.values.push(row);
        self
    }

    /// `values([...])`: one row in field order.
    pub fn values(&mut self, row: Vec<Value>) -> &mut Self {
        self.values.push(row);
        self
    }

    /// `values(['a' => 1, ...])`: one row by field name.
    pub fn values_named(&mut self, row: &[(&str, Value)]) -> Result<&mut Self> {
        let mut out = Vec::with_capacity(self.insert_fields.len());
        for f in &self.insert_fields {
            let v = row
                .iter()
                .find(|(n, _)| n == f)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| Error::InvalidQuery(format!("missing value for field {f}")))?;
            out.push(v);
        }
        self.values.push(out);
        Ok(self)
    }

    /// `useDefaults(['a'])`.
    pub fn use_defaults(&mut self, fields: &[&str]) -> &mut Self {
        self.default_fields = fields.iter().map(|f| (*f).to_owned()).collect();
        self
    }

    /// `from($select)`.
    pub fn from_query(&mut self, query: Select) -> &mut Self {
        self.from = Some(query);
        self
    }

    /// `comment($comment)`.
    pub fn comment(&mut self, comment: &str) -> &mut Self {
        self.comments.push(comment.to_owned());
        self
    }

    /// PostgreSQL: the serial column for `RETURNING` (set by the connection
    /// from the table information).
    pub fn returning(&mut self, serial: Option<&str>) -> &mut Self {
        self.returning = serial.map(str::to_owned);
        self
    }

    /// The table name.
    pub fn table(&self) -> &str {
        &self.table
    }

    /// The insert field names.
    pub fn insert_fields(&self) -> &[String] {
        &self.insert_fields
    }

    /// The rows.
    pub fn rows(&self) -> &[Vec<Value>] {
        &self.values
    }

    fn check(&self) -> Result<()> {
        if self.insert_fields.is_empty() && self.default_fields.is_empty() && self.from.is_none() {
            return Err(Error::InvalidQuery(
                "There are no fields available to insert with.".into(),
            ));
        }
        if self
            .insert_fields
            .iter()
            .any(|f| self.default_fields.contains(f))
        {
            return Err(Error::InvalidQuery(
                "You may not specify the same field to have a value and a schema-default value."
                    .into(),
            ));
        }
        for row in &self.values {
            if row.len() != self.insert_fields.len() {
                return Err(Error::InvalidQuery(
                    "The number of values does not match the number of fields.".into(),
                ));
            }
        }
        Ok(())
    }

    /// The SQL text and arguments (Drupal: driver `Insert::__toString()` and
    /// the arguments that `execute()` binds).
    pub fn to_sql(&self) -> Result<InsertSql> {
        self.check()?;
        let comments = make_comment(&self.comments);
        let table = &self.table;
        if self.driver == Driver::Sqlite {
            let fields: Vec<String> = self.insert_fields.iter().map(|f| escape_field(f)).collect();
            if let Some(from) = &self.from {
                let (fsql, fargs) = from.to_sql()?;
                let fs = if fields.is_empty() {
                    " ".to_owned()
                } else {
                    format!(" ({}) ", fields.join(", "))
                };
                return Ok(InsertSql {
                    sql: format!("{comments}INSERT INTO {{{table}}}{fs}{fsql}"),
                    args: vec![fargs],
                });
            }
            if self.insert_fields.is_empty() {
                return Ok(InsertSql {
                    sql: format!("INSERT INTO {{{table}}} DEFAULT VALUES"),
                    args: vec![Args::new()],
                });
            }
            let ph = vec!["?"; fields.len()].join(", ");
            let args = self
                .values
                .iter()
                .map(|row| {
                    row.iter()
                        .enumerate()
                        .map(|(i, v)| (i.to_string(), v.clone()))
                        .collect()
                })
                .collect();
            return Ok(InsertSql {
                sql: format!(
                    "{comments}INSERT INTO {{{table}}} ({}) VALUES ({ph})",
                    fields.join(", ")
                ),
                args,
            });
        }
        let all: Vec<String> = self
            .default_fields
            .iter()
            .chain(&self.insert_fields)
            .map(|f| escape_field(f))
            .collect();
        let (mut sql, args) = if let Some(from) = &self.from {
            let (fsql, fargs) = from.to_sql()?;
            let fs = if all.is_empty() {
                " ".to_owned()
            } else {
                format!(" ({}) ", all.join(", "))
            };
            (
                format!("{comments}INSERT INTO {{{table}}}{fs}{fsql}"),
                fargs,
            )
        } else {
            let (frag, args) = placeholder_fragment(&self.values, self.default_fields.len());
            (
                format!(
                    "{comments}INSERT INTO {{{table}}} ({}) VALUES {}",
                    all.join(", "),
                    frag.join(", ")
                ),
                args,
            )
        };
        if self.driver == Driver::PgSql
            && let Some(serial) = &self.returning
        {
            sql.push_str(" RETURNING ");
            sql.push_str(serial);
        }
        Ok(InsertSql {
            sql,
            args: vec![args],
        })
    }
}

/// `InsertTrait::getInsertPlaceholderFragment()` plus the arguments.
pub(crate) fn placeholder_fragment(rows: &[Vec<Value>], defaults: usize) -> (Vec<String>, Args) {
    let mut out = Vec::new();
    let mut args = Args::new();
    let mut n = 0;
    if rows.is_empty() {
        out.push(format!("({})", vec!["default"; defaults].join(", ")));
        return (out, args);
    }
    for row in rows {
        let mut ph: Vec<String> = vec!["default".to_owned(); defaults];
        for v in row {
            let p = format!(":db_insert_placeholder_{n}");
            n += 1;
            args.add(p.clone(), v.clone());
            ph.push(p);
        }
        out.push(format!("({})", ph.join(", ")));
    }
    (out, args)
}
