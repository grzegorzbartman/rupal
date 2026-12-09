//! Config schema of `contextual` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "contextual",
    kind: Module,
    file: "contextual.views.schema",
    types: {
        "views.field.contextual_links": {
            type: "views_field",
            label: "Contextual link",
            mapping: {
                fields: {
                    type: "sequence",
                    label: "Fields",
                    sequence: { type: "string", label: "Link" },
                },
                destination: { type: "boolean", label: "Include destination" },
            },
        },
    },
}
