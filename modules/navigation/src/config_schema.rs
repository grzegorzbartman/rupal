//! Config schema of `navigation` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "navigation",
    kind: Module,
    file: "navigation.schema",
    types: {
        "navigation.settings": {
            type: "config_object",
            label: "Navigation settings",
            constraints: { FullyValidatable: null },
            mapping: {
                logo: {
                    type: "mapping",
                    label: "Logo settings",
                    mapping: {
                        provider: {
                            type: "string",
                            label: "Select Navigation logo handling",
                            constraints: {
                                Choice: {
                                    choices: ["default", "hide", "custom"],
                                },
                            },
                        },
                        path: {
                            type: "string",
                            label: "Path",
                            constraints: {
                                NotNull: {},
                            },
                        },
                        max: {
                            type: "mapping",
                            label: "Logo maximum settings",
                            mapping: {
                                filesize: {
                                    type: "integer",
                                    label: "Maximum file sizes (bytes)",
                                    constraints: {
                                        NotNull: {},
                                        PositiveOrZero: null,
                                    },
                                },
                                height: {
                                    type: "integer",
                                    label: "Logo expected height",
                                    constraints: {
                                        NotNull: {},
                                        PositiveOrZero: null,
                                    },
                                },
                                width: {
                                    type: "integer",
                                    label: "Logo expected width",
                                    constraints: {
                                        NotNull: {},
                                        PositiveOrZero: null,
                                    },
                                },
                            },
                            constraints: {
                                ValidKeys: { allowedKeys: "<infer>" },
                            },
                        },
                    },
                    constraints: {
                        ValidKeys: { allowedKeys: "<infer>" },
                    },
                },
            },
        },
        "navigation.block_layout": {
            type: "config_object",
            mapping: {
                sections: {
                    type: "sequence",
                    sequence: { type: "layout_builder.section" },
                },
            },
        },
        "block.settings.navigation_menu:*": {
            type: "block_settings",
            label: "Menu block",
            mapping: {
                level: { type: "integer", label: "Starting level" },
                depth: { type: "integer", label: "Maximum number of levels" },
            },
        },
        "block.settings.navigation_link": {
            type: "block_settings",
            label: "Link block",
            mapping: {
                title: { type: "label", label: "Link title" },
                uri: { type: "string", label: "URL" },
                icon_class: {
                    type: "string",
                    label: "Icon CSS Class",
                    constraints: {
                        Regex: {
                            pattern: "/^[a-z0-9_-]+$/",
                            message: "The %value icon CSS class is not valid.",
                        },
                    },
                },
            },
            constraints: { FullyValidatable: null },
        },
    },
}
