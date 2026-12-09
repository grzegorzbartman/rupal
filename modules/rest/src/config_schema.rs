//! Config schema of `rest` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "rest",
    kind: Module,
    file: "rest.schema",
    types: {
        "rest_resource.method": {
            type: "mapping",
            mapping: {
                HEAD: { type: "rest_request", label: "HEAD method settings" },
                GET: { type: "rest_request", label: "GET method settings" },
                POST: { type: "rest_request", label: "POST method settings" },
                PUT: { type: "rest_request", label: "PUT method settings" },
                DELETE: { type: "rest_request", label: "DELETE method settings" },
                TRACE: { type: "rest_request", label: "TRACE method settings" },
                OPTIONS: { type: "rest_request", label: "OPTIONS method settings" },
                CONNECT: { type: "rest_request", label: "CONNECT method settings" },
                PATCH: { type: "rest_request", label: "PATCH method settings" },
            },
        },
        "rest_resource.resource": {
            type: "mapping",
            mapping: {
                methods: {
                    type: "sequence",
                    label: "Supported methods",
                    sequence: { type: "string", label: "HTTP method" },
                },
                formats: {
                    type: "sequence",
                    label: "Supported formats",
                    sequence: { type: "string", label: "Format" },
                },
                authentication: {
                    type: "sequence",
                    label: "Supported authentication providers",
                    sequence: { type: "string", label: "Authentication provider" },
                },
            },
        },
        rest_request: {
            type: "mapping",
            mapping: {
                supported_formats: {
                    type: "sequence",
                    label: "Supported format",
                    sequence: { type: "string", label: "Format" },
                },
                supported_auth: {
                    type: "sequence",
                    label: "Supported authentication",
                    sequence: { type: "string", label: "Authentication" },
                },
            },
        },
        "rest.resource.*": {
            type: "config_entity",
            label: "REST resource config",
            mapping: {
                id: { type: "string", label: "REST resource config ID" },
                plugin_id: {
                    type: "string",
                    label: "REST resource plugin id",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.rest",
                            interface: "Drupal\\rest\\Plugin\\ResourceInterface",
                        },
                    },
                },
                granularity: {
                    type: "string",
                    label: "REST resource configuration granularity",
                },
                configuration: {
                    type: "rest_resource.[%parent.granularity]",
                    label: "REST resource configuration",
                },
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "rest",
    kind: Module,
    file: "rest.views.schema",
    types: {
        "views.display.rest_export": {
            type: "views_display_path",
            label: "REST display options",
            mapping: {
                auth: {
                    type: "sequence",
                    label: "Authentication",
                    sequence: { type: "string", label: "Authentication Provider" },
                },
            },
        },
        "views.row.data_field": {
            type: "views_row",
            label: "Field row",
            mapping: {
                field_options: {
                    type: "sequence",
                    label: "Options",
                    sequence: {
                        type: "mapping",
                        label: "Row",
                        mapping: {
                            alias: { type: "string", label: "Alias for ID" },
                            raw_output: { type: "boolean", label: "Raw output for ID" },
                        },
                    },
                },
            },
        },
        "views.style.serializer": {
            type: "views_style",
            label: "Serialized output format",
            mapping: {
                formats: {
                    type: "sequence",
                    label: "Formats",
                    sequence: { type: "string", label: "Format" },
                },
            },
        },
    },
}
