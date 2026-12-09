//! Config schema of `block` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "block",
    kind: Module,
    file: "block.schema",
    types: {
        "block.block.*": {
            type: "config_entity",
            label: "Block",
            constraints: { FullyValidatable: null },
            mapping: {
                id: {
                    type: "machine_name",
                    label: "ID",
                    constraints: {
                        Regex: {
                            pattern: "/^(?!\\.)[a-z0-9_.]+$/",
                            message: "The %value machine name is not valid.",
                        },
                    },
                },
                theme: {
                    type: "string",
                    label: "Theme",
                    constraints: {
                        NotBlank: {},
                        ExtensionName: {},
                        ExtensionExists: { type: "theme" },
                    },
                },
                region: {
                    type: "string",
                    label: "Region",
                    constraints: {
                        Sequentially: {
                            constraints: [
                                {
                                    NotBlank: {},
                                },
                                {
                                    Callback: {
                                        callback: [
                                            "\\Drupal\\block\\Entity\\Block",
                                            "validateRegion",
                                        ],
                                    },
                                },
                            ],
                        },
                    },
                },
                weight: { type: "weight", label: "Weight" },
                provider: { nullable: true, type: "string", label: "Provider" },
                plugin: {
                    type: "string",
                    label: "Plugin",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.block",
                            interface: "Drupal\\Core\\Block\\BlockPluginInterface",
                            allowFallback: true,
                        },
                    },
                },
                settings: { type: "block.settings.[%parent.plugin]" },
                visibility: {
                    type: "sequence",
                    label: "Visibility Conditions",
                    sequence: {
                        type: "condition.plugin.[id]",
                        label: "Visibility Condition",
                    },
                },
            },
        },
    },
}
