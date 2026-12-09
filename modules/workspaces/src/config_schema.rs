//! Config schema of `workspaces` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "workspaces",
    kind: Module,
    file: "workspaces.schema",
    types: {
        "entity_reference_selection.default:workspace": {
            type: "entity_reference_selection.default",
            label: "Workspace selection handler settings",
            mapping: {
                provider: { type: "string", label: "The workspace provider to filter by." },
            },
        },
    },
}
