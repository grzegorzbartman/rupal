//! Schema API: table definitions and DDL per driver.
//!
//! The operations that need a database (`createTable`, `addField`,
//! `tableExists` ...) are methods of [`crate::Connection`] (`connection::schema`).

mod definition;
pub mod sql;

pub use definition::{
    Column, ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, Table, TableSpec,
};
pub use sql::{create_table_sql, field_sql, quote_literal};
