//! Rupal Database API: the Drupal 12 Database API on sqlx.
//!
//! - [`Connection`]: one database (MySQL/MariaDB, PostgreSQL or SQLite), table
//!   prefix, nested transactions with savepoints, query execution.
//! - Query builders ([`query`]): `Select`, `Insert`, `Update`, `Delete`,
//!   `Merge`, `Upsert`, `Truncate`. They produce the same SQL text as Drupal
//!   (`{table}` braces, `"ident"` quotes, `:name` placeholders); the golden
//!   fixtures in `tests/fixtures/` prove it per driver.
//! - Schema API ([`schema`]): typed table definitions (`SchemaDefinition`
//!   value objects and the `hook_schema()` array form) and DDL per driver.
//!
//! See `docs/guides/database.md`.

pub mod condition;
pub mod connection;
pub mod driver;
pub mod placeholder;
pub mod query;
pub mod schema;
pub mod scope;
pub mod value;

pub use condition::{CondValue, Condition};
pub use connection::{Connection, ConnectionOptions, ExecResult, QueryAlter, Row};
pub use driver::{
    Driver, Prefix, escape_alias, escape_field, escape_like, escape_table, like_prefix,
};
pub use query::{Delete, Insert, Merge, MergeStatus, Select, Truncate, Update, Upsert};
pub use scope::DatabaseScope;
pub use value::{Args, Value};

/// An error of the database layer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A query that Drupal also refuses (`InvalidQueryException`).
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    /// A schema definition or schema operation error (`SchemaException`).
    #[error("schema: {0}")]
    Schema(String),
    /// The table or field already exists (`SchemaObjectExistsException`).
    #[error("{0}")]
    SchemaObjectExists(String),
    /// The table or field does not exist (`SchemaObjectDoesNotExistException`).
    #[error("{0}")]
    SchemaObjectDoesNotExist(String),
    /// A transaction error (`TransactionException`).
    #[error("transaction: {0}")]
    Transaction(String),
    /// The URL or driver is not supported by this build.
    #[error("connection: {0}")]
    Connection(String),
    /// A unique or foreign key violation (`IntegrityConstraintViolationException`).
    #[error("integrity constraint violation: {0}")]
    IntegrityConstraintViolation(sqlx::Error),
    /// Any other database error.
    #[error("database: {0}")]
    Sql(sqlx::Error),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        let integrity = e.as_database_error().is_some_and(|d| {
            d.is_unique_violation() || d.is_foreign_key_violation() || d.is_check_violation()
        });
        if integrity {
            Error::IntegrityConstraintViolation(e)
        } else {
            Error::Sql(e)
        }
    }
}

impl Error {
    /// Whether the database refused the statement because a table it names
    /// does not exist: MySQL and MariaDB SQLSTATE `42S02`, PostgreSQL
    /// `42P01`, SQLite `no such table`. Use [`Connection::missing_table`]
    /// for PHP's `catchException()` decision: the error says what the
    /// statement found, a later `tableExists()` only what is there now.
    #[must_use]
    pub fn is_missing_table(&self) -> bool {
        let Error::Sql(e) = self else {
            return false;
        };
        let Some(d) = e.as_database_error() else {
            return false;
        };
        matches!(d.code().as_deref(), Some("42S02" | "42P01"))
            || d.message().starts_with("no such table")
    }
}

/// A result of the database layer.
pub type Result<T, E = Error> = std::result::Result<T, E>;
