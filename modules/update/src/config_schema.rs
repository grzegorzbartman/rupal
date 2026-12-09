//! Config schema of `update` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "update",
    kind: Module,
    file: "update.schema",
    types: {
        "update.settings": {
            type: "config_object",
            label: "Update settings",
            constraints: { FullyValidatable: null },
            mapping: {
                check: {
                    type: "mapping",
                    label: "Check settings",
                    mapping: {
                        disabled_extensions: {
                            type: "boolean",
                            label: "Check for updates of uninstalled modules and themes",
                        },
                        interval_days: {
                            type: "integer",
                            label: "Days since last check",
                            constraints: {
                                Choice: {
                                    choices: [1, 7],
                                },
                            },
                        },
                    },
                },
                fetch: {
                    type: "mapping",
                    label: "Fetch settings",
                    mapping: {
                        url: {
                            type: "uri",
                            nullable: true,
                            label: "URL for fetching available update data",
                        },
                        max_attempts: {
                            type: "integer",
                            label: "Maximum attempts",
                            constraints: {
                                Range: { min: 1 },
                            },
                        },
                        timeout: {
                            type: "integer",
                            label: "Timeout in seconds",
                            constraints: {
                                Range: { min: 1 },
                            },
                        },
                    },
                },
                notification: {
                    type: "mapping",
                    label: "Notification settings",
                    mapping: {
                        emails: {
                            type: "sequence",
                            label: "Email addresses to notify when updates are available",
                            sequence: { type: "email", label: "Email" },
                        },
                        threshold: {
                            type: "string",
                            label: "Email notification threshold",
                            constraints: {
                                Choice: {
                                    choices: ["all", "security"],
                                },
                            },
                        },
                    },
                },
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "update",
    kind: Module,
    file: "update.source.schema",
    types: {
        "migrate.source.update_settings": {
            type: "migrate_source_sql",
            label: "Drupal update settings",
            mapping: {
                variables: {
                    type: "sequence",
                    label: "Variables",
                    sequence: { type: "string", label: "Variable" },
                },
            },
        },
    },
}
