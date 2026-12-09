//! Config schema of `syslog` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

crate::config_schema! {
    provider: "syslog",
    kind: Module,
    file: "syslog.schema",
    types: {
        "syslog.settings": {
            type: "config_object",
            label: "Syslog settings",
            mapping: {
                identity: { type: "string", label: "Identity" },
                facility: { type: "integer", label: "Facility" },
                format: { type: "string", label: "Format" },
            },
        },
    },
}
