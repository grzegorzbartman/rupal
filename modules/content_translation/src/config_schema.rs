//! Config schema of `content_translation` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "content_translation",
    kind: Module,
    file: "content_translation.schema",
    types: {
        content_translation_field_third_party_settings: {
            type: "mapping",
            label: "Content translation field settings",
            mapping: {
                translation_sync: {
                    type: "sequence",
                    label: "Field properties for which to synchronize translations",
                    sequence: {
                        type: "string",
                        label: "Field column for which to synchronize translations",
                    },
                },
            },
        },
        "core.base_field_override.*.*.*.third_party.content_translation": { type: "content_translation_field_third_party_settings" },
        "field.field.*.*.*.third_party.content_translation": { type: "content_translation_field_third_party_settings" },
        "language.content_settings.*.*.third_party.content_translation": {
            type: "mapping",
            label: "Content translation content settings",
            mapping: {
                enabled: { type: "boolean", label: "Content translation enabled" },
                bundle_settings: {
                    type: "sequence",
                    label: "Content translation bundle settings",
                    sequence: { type: "string", label: "Bundle settings values" },
                },
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "content_translation",
    kind: Module,
    file: "content_translation.views.schema",
    types: {
        "views.field.content_translation_link": { type: "views.field.entity_link", label: "Content translation link" },
    },
}
