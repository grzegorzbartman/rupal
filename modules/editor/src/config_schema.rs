//! Config schema of `editor` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "editor",
    kind: Module,
    file: "editor.schema",
    types: {
        "editor.editor.*": {
            type: "config_entity",
            label: "Text editor",
            mapping: {
                format: {
                    type: "string",
                    label: "Name",
                    constraints: {
                        ConfigExists: { prefix: "filter.format." },
                    },
                },
                editor: {
                    type: "string",
                    label: "Text editor",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.editor",
                            interface: "Drupal\\editor\\Plugin\\EditorPluginInterface",
                        },
                    },
                },
                settings: { type: "editor.settings.[%parent.editor]" },
                image_upload: { type: "editor.image_upload_settings.[status]" },
            },
            constraints: { FullyValidatable: null },
        },
        "editor.image_upload_settings.*": {
            type: "mapping",
            label: "Image uploads",
            constraints: { FullyValidatable: null },
            mapping: {
                status: { type: "boolean", label: "Status" },
            },
        },
        "editor.image_upload_settings.1": {
            type: "editor.image_upload_settings.*",
            label: "Image upload settings",
            constraints: { FullyValidatable: null },
            mapping: {
                scheme: {
                    type: "string",
                    label: "File storage",
                    constraints: {
                        Choice: {
                            callback: "\\Drupal\\editor\\Entity\\Editor::getValidStreamWrappers",
                            message: "The file storage you selected is not a visible, readable and writable stream wrapper. Possible choices: %choices.",
                        },
                    },
                },
                directory: {
                    type: "string",
                    label: "Upload directory",
                    nullable: true,
                    constraints: {
                        NotBlank: { allowNull: true },
                        Regex: {
                            pattern: "/([^\\PC])/u",
                            match: false,
                            message: "The image upload directory is not allowed to span multiple lines or contain control characters.",
                        },
                    },
                },
                max_size: { type: "bytes", label: "Maximum file size", nullable: true },
                max_dimensions: {
                    type: "mapping",
                    label: "Maximum dimensions",
                    mapping: {
                        width: {
                            type: "integer",
                            nullable: true,
                            label: "Maximum width",
                            constraints: {
                                Range: { min: 1, max: 99999 },
                            },
                        },
                        height: {
                            type: "integer",
                            nullable: true,
                            label: "Maximum height",
                            constraints: {
                                Range: { min: 1, max: 99999 },
                            },
                        },
                    },
                },
            },
        },
    },
}
