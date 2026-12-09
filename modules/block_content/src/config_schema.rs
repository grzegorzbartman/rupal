//! Config schema of `block_content` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "block_content",
    kind: Module,
    file: "block_content.schema",
    types: {
        "block_content.type.*": {
            type: "config_entity",
            label: "Block type settings",
            mapping: {
                id: { type: "machine_name", label: "ID" },
                label: { type: "required_label", label: "Label" },
                revision: {
                    type: "boolean",
                    label: "Whether a new revision should be created by default",
                },
                description: {
                    type: "text",
                    label: "Description",
                    nullable: true,
                    constraints: {
                        NotBlank: { allowNull: true },
                    },
                },
            },
            constraints: { FullyValidatable: null },
        },
        "block.settings.block_content:*": {
            type: "block_settings",
            label: "Content block",
            constraints: { FullyValidatable: null },
            mapping: {
                view_mode: {
                    type: "string",
                    label: "View mode",
                    constraints: {
                        ConfigExists: { prefix: "core.entity_view_mode.block_content." },
                    },
                },
            },
        },
    },
}
