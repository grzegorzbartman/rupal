//! Config schema of `announcements_feed` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "announcements_feed",
    kind: Module,
    file: "announcements_feed.schema",
    types: {
        "announcements_feed.settings": {
            type: "config_object",
            label: "Announcements Settings",
            constraints: { FullyValidatable: null },
            mapping: {
                max_age: {
                    type: "integer",
                    label: "Cache announcements for max-age seconds.",
                    constraints: { PositiveOrZero: null },
                },
                cron_interval: {
                    type: "integer",
                    label: "Cron interval for fetching announcements in seconds.",
                    constraints: { PositiveOrZero: null },
                },
                limit: {
                    type: "integer",
                    label: "Number of announcements that will be displayed.",
                    constraints: { PositiveOrZero: null },
                },
            },
        },
    },
}
