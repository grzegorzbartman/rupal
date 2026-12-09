//! Config schema of `stark` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

crate::config_schema! {
    provider: "stark",
    kind: Theme,
    file: "stark.schema",
    types: {
        "stark.settings": { type: "theme_settings", label: "Stark settings" },
    },
}
