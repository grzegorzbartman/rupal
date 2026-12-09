//! Config schema of `field_ui` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "field_ui",
    kind: Module,
    file: "field_ui.schema",
    types: {
        "field_ui.settings": {
            type: "config_object",
            label: "Field UI settings",
            constraints: { FullyValidatable: null },
            mapping: {
                field_prefix: {
                    type: "string",
                    label: "The prefix for new fields created via Field UI",
                    constraints: {
                        Regex: {
                            pattern: "/^[_a-z]+[_a-z0-9]*$/",
                            message: "The %value prefix is not valid.",
                        },
                        Length: { max: 30 },
                    },
                },
            },
        },
    },
}
