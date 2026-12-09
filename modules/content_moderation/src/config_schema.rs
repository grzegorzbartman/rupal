//! Config schema of `content_moderation` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "content_moderation",
    kind: Module,
    file: "content_moderation.schema",
    types: {
        "content_moderation.state": {
            type: "workflows.state",
            mapping: {
                published: { type: "boolean", label: "Is published" },
                default_revision: { type: "boolean", label: "Is default revision" },
            },
        },
        "workflow.type_settings.content_moderation": {
            type: "mapping",
            mapping: {
                states: {
                    type: "sequence",
                    label: "Content moderation states",
                    orderby: "key",
                    sequence: { type: "content_moderation.state", label: "States" },
                },
                transitions: {
                    type: "sequence",
                    orderby: "key",
                    sequence: { type: "workflows.transition", label: "Transitions" },
                },
                entity_types: {
                    type: "sequence",
                    label: "Entity types",
                    sequence: {
                        type: "sequence",
                        label: "Bundles",
                        sequence: { type: "string", label: "Bundle ID" },
                    },
                },
                default_moderation_state: { type: "string", label: "Default moderation state" },
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "content_moderation",
    kind: Module,
    file: "content_moderation.views.schema",
    types: {
        "views.filter.moderation_state_filter": { type: "views.filter.in_operator", label: "Moderation state filter" },
        "views.sort.moderation_state_sort": { type: "views_sort", label: "Moderation state sort" },
        "views.field.moderation_state_field": { type: "views.field.field", label: "Moderation state field" },
    },
}
