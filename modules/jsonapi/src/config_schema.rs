//! Config schema of `jsonapi` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "jsonapi",
    kind: Module,
    file: "jsonapi.schema",
    types: {
        "jsonapi.settings": {
            type: "config_object",
            label: "JSON:API settings",
            mapping: {
                read_only: {
                    type: "boolean",
                    label: "Restrict JSON:API to only read operations",
                },
                maintenance_header_retry_seconds: {
                    type: "mapping",
                    label: "Maintenance mode Retry-After header settings",
                    mapping: {
                        min: {
                            type: "integer",
                            label: "Minimum value for Retry-After header in seconds",
                        },
                        max: {
                            type: "integer",
                            label: "Maximum value for Retry-After header in seconds",
                        },
                    },
                },
            },
        },
    },
}
