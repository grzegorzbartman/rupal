//! Config schema of `dblog` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "dblog",
    kind: Module,
    file: "dblog.schema",
    types: {
        "dblog.settings": {
            type: "config_object",
            label: "Database logging settings",
            mapping: {
                row_limit: {
                    type: "integer",
                    label: "Database log messages to keep",
                    constraints: { PositiveOrZero: null },
                },
            },
            constraints: { FullyValidatable: null },
        },
    },
}

rupal_config::config_schema! {
    provider: "dblog",
    kind: Module,
    file: "dblog.views.schema",
    types: {
        "views.field.dblog_message": {
            type: "views_field",
            label: "Log event message",
            mapping: {
                replace_variables: { type: "boolean", label: "Replace variables" },
            },
        },
        "views.field.dblog_operations": { type: "views_field", label: "Operation link markup" },
        "views.filter.dblog_types": { type: "views.filter.in_operator", label: "Types" },
    },
}
