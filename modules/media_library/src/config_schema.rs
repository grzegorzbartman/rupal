//! Config schema of `media_library` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "media_library",
    kind: Module,
    file: "media_library.schema",
    types: {
        "field.widget.settings.media_library_widget": {
            type: "mapping",
            label: "Media library widget settings",
            mapping: {
                media_types: {
                    type: "sequence",
                    label: "Allowed media types, in display order",
                    sequence: { type: "string", label: "Media type ID" },
                },
            },
        },
        "media_library.settings": {
            type: "config_object",
            label: "Media library settings",
            mapping: {
                advanced_ui: { type: "boolean", label: "Enable advanced UI" },
            },
        },
    },
}
