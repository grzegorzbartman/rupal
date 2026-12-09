//! Config schema of `path` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

crate::config_schema! {
    provider: "path",
    kind: Module,
    file: "path.schema",
    types: {
        "field.widget.settings.path": { type: "mapping", label: "Link format settings" },
    },
}
