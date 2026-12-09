//! Config schema of `menu_ui` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "menu_ui",
    kind: Module,
    file: "menu_ui.schema",
    types: {
        "menu_ui.settings": {
            type: "config_object",
            label: "Menu settings",
            constraints: { FullyValidatable: null },
            mapping: {
                override_parent_selector: { type: "boolean", label: "Override parent selector" },
            },
        },
        "node.type.*.third_party.menu_ui": {
            type: "mapping",
            label: "Per-content type menu settings",
            mapping: {
                available_menus: {
                    type: "sequence",
                    label: "Available menus",
                    sequence: { type: "string", label: "Menu machine name" },
                },
                parent: { type: "string", label: "Parent" },
            },
        },
    },
}
