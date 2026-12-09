//! The PHP `schemaDefinition()` of each runtime table, as `hook_schema()`
//! arrays. The fixture test compares `createTableSql()` of PHP with the DDL
//! of these specs on MySQL, MariaDB, PostgreSQL and SQLite.

use rupal_database::schema::{
    ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
};

fn field(type_: ColumnType, description: &str) -> FieldSpec {
    FieldSpec {
        description: Some(description.to_owned()),
        ..FieldSpec::of(type_)
    }
}

fn varchar_ascii(length: u32, description: &str) -> FieldSpec {
    field(ColumnType::VarcharAscii, description)
        .length(length)
        .not_null(true)
        .default_value(DefaultValue::Str(String::new()))
}

fn keys(names: &[&str]) -> Vec<KeyColumn> {
    names.iter().map(|n| KeyColumn::new(n)).collect()
}

/// `DatabaseStorage::schemaDefinition()` (`key_value`).
pub fn key_value() -> TableSpec {
    TableSpec {
        description: Some(
            "Generic key-value storage table. See the state system for an example.".into(),
        ),
        fields: vec![
            (
                "collection".into(),
                varchar_ascii(128, "A named collection of key and value pairs."),
            ),
            (
                "name".into(),
                varchar_ascii(
                    128,
                    "The key of the key-value pair. As KEY is a SQL reserved keyword, name was chosen instead.",
                ),
            ),
            (
                "value".into(),
                field(ColumnType::Blob, "The value.")
                    .not_null(true)
                    .size(ColumnSize::Big),
            ),
        ],
        primary_key: keys(&["collection", "name"]),
        ..TableSpec::default()
    }
}

/// `DatabaseStorageExpirable::schemaDefinition()` (`key_value_expire`).
pub fn key_value_expire() -> TableSpec {
    TableSpec {
        description: Some("Generic key/value storage table with an expiration.".into()),
        fields: vec![
            (
                "collection".into(),
                varchar_ascii(128, "A named collection of key and value pairs."),
            ),
            (
                "name".into(),
                varchar_ascii(128, "The key of the key/value pair."),
            ),
            (
                "value".into(),
                field(ColumnType::Blob, "The value of the key/value pair.")
                    .not_null(true)
                    .size(ColumnSize::Big),
            ),
            (
                "expire".into(),
                field(
                    ColumnType::Int,
                    "The time since Unix epoch in seconds when this item expires. Defaults to the maximum possible time.",
                )
                .not_null(true)
                .default_value(DefaultValue::Int(2_147_483_647)),
            ),
        ],
        primary_key: keys(&["collection", "name"]),
        indexes: vec![("expire".into(), keys(&["expire"]))],
        ..TableSpec::default()
    }
}

/// `DatabaseLockBackend::schemaDefinition()` (`semaphore`).
pub fn semaphore() -> TableSpec {
    TableSpec {
        description: Some(
            "Table for holding semaphores, locks, flags, etc. that cannot be stored as state since they must not be cached."
                .into(),
        ),
        fields: vec![
            ("name".into(), varchar_ascii(255, "Primary Key: Unique name.")),
            ("value".into(), varchar_ascii(255, "A value for the semaphore.")),
            (
                "expire".into(),
                field(
                    ColumnType::Float,
                    "A Unix timestamp with microseconds indicating when the semaphore should expire.",
                )
                .size(ColumnSize::Big)
                .not_null(true),
            ),
        ],
        indexes: vec![
            ("value".into(), keys(&["value"])),
            ("expire".into(), keys(&["expire"])),
        ],
        primary_key: keys(&["name"]),
        ..TableSpec::default()
    }
}

/// `DatabaseQueue::schemaDefinition()` (`queue`).
pub fn queue() -> TableSpec {
    TableSpec {
        description: Some("Stores items in queues.".into()),
        fields: vec![
            (
                "item_id".into(),
                field(ColumnType::Serial, "Primary Key: Unique item ID.")
                    .unsigned(true)
                    .not_null(true),
            ),
            ("name".into(), varchar_ascii(255, "The queue name.")),
            (
                "data".into(),
                FieldSpec {
                    serialize: Some(true),
                    ..field(ColumnType::Blob, "The arbitrary data for the item.")
                        .not_null(false)
                        .size(ColumnSize::Big)
                },
            ),
            (
                "expire".into(),
                field(
                    ColumnType::Int,
                    "Timestamp when the claim lease expires on the item.",
                )
                .not_null(true)
                .default_value(DefaultValue::Int(0))
                .size(ColumnSize::Big),
            ),
            (
                "created".into(),
                field(ColumnType::Int, "Timestamp when the item was created.")
                    .not_null(true)
                    .default_value(DefaultValue::Int(0))
                    .size(ColumnSize::Big),
            ),
        ],
        primary_key: keys(&["item_id"]),
        indexes: vec![
            ("name_created".into(), keys(&["name", "created"])),
            ("expire".into(), keys(&["expire"])),
        ],
        ..TableSpec::default()
    }
}

/// Flood `DatabaseBackend::schemaDefinition()` (`flood`).
pub fn flood() -> TableSpec {
    TableSpec {
        description: Some(
            "Flood controls the threshold of events, such as the number of contact attempts."
                .into(),
        ),
        fields: vec![
            (
                "fid".into(),
                field(ColumnType::Serial, "Unique flood event ID.").not_null(true),
            ),
            (
                "event".into(),
                varchar_ascii(64, "Name of event (e.g. contact)."),
            ),
            (
                "identifier".into(),
                varchar_ascii(
                    128,
                    "Identifier of the visitor, such as an IP address or hostname.",
                ),
            ),
            (
                "timestamp".into(),
                field(ColumnType::Int, "Timestamp of the event.")
                    .not_null(true)
                    .default_value(DefaultValue::Int(0))
                    .size(ColumnSize::Big),
            ),
            (
                "expiration".into(),
                field(
                    ColumnType::Int,
                    "Expiration timestamp. Expired events are purged on cron run.",
                )
                .not_null(true)
                .default_value(DefaultValue::Int(0))
                .size(ColumnSize::Big),
            ),
        ],
        primary_key: keys(&["fid"]),
        indexes: vec![
            ("allow".into(), keys(&["event", "identifier", "timestamp"])),
            ("purge".into(), keys(&["expiration"])),
        ],
        ..TableSpec::default()
    }
}
