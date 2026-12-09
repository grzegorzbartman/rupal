//! Config schema of `automated_cron` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "automated_cron",
    kind: Module,
    file: "automated_cron.schema",
    types: {
        "automated_cron.settings": {
            type: "config_object",
            label: "Automated cron settings",
            constraints: { FullyValidatable: null },
            mapping: {
                interval: {
                    type: "integer",
                    label: "Run cron every",
                    constraints: { PositiveOrZero: null },
                },
            },
        },
    },
}
