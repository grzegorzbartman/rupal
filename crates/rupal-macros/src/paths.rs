//! The path of a Rupal crate in the code that a macro emits.
//!
//! A module crate can depend on `rupal-hook` (and `rupal-service`,
//! `rupal-plugin`) directly, or only on the `rupal` facade, which re-exports
//! them as `rupal::hook`, `rupal::service`, `rupal::plugin`. The macro reads
//! the `Cargo.toml` of the crate that it expands in (`CARGO_MANIFEST_DIR`)
//! and picks the path that exists there:
//!
//! 1. a dependency on the crate itself (also renamed): `::rupal_hook`;
//! 2. else a dependency on the facade `rupal`: `::rupal::hook`;
//! 3. else `::rupal_hook` (inside the crate itself, which declares
//!    `extern crate self as rupal_hook;`).

use proc_macro2::{Span, TokenStream};
use quote::quote;
use std::cell::RefCell;
use std::collections::HashMap;
use syn::Ident;

/// Dependency names (as the code sees them) by package name.
type DepMap = HashMap<String, String>;

thread_local! {
    static MANIFESTS: RefCell<HashMap<String, DepMap>> = RefCell::new(HashMap::new());
}

fn collect(table: Option<&toml::Value>, out: &mut DepMap) {
    let Some(toml::Value::Table(deps)) = table else {
        return;
    };
    for (key, spec) in deps {
        let package = spec
            .get("package")
            .and_then(toml::Value::as_str)
            .unwrap_or(key);
        out.entry(package.to_owned())
            .or_insert_with(|| key.replace('-', "_"));
    }
}

fn dependencies() -> DepMap {
    let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") else {
        return DepMap::new();
    };
    MANIFESTS.with_borrow_mut(|cache| {
        cache
            .entry(dir.clone())
            .or_insert_with(|| {
                let mut out = DepMap::new();
                let path = std::path::Path::new(&dir).join("Cargo.toml");
                let Ok(text) = std::fs::read_to_string(path) else {
                    return out;
                };
                let Ok(manifest) = text.parse::<toml::Table>() else {
                    return out;
                };
                for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                    collect(manifest.get(section), &mut out);
                }
                if let Some(toml::Value::Table(targets)) = manifest.get("target") {
                    for target in targets.values() {
                        for section in ["dependencies", "dev-dependencies"] {
                            collect(target.get(section), &mut out);
                        }
                    }
                }
                out
            })
            .clone()
    })
}

/// The root path of `package` (for example `rupal-hook`), which the facade
/// re-exports as `rupal::<facade_module>`.
pub(crate) fn crate_root(package: &str, facade_module: &str) -> TokenStream {
    let deps = dependencies();
    if let Some(name) = deps.get(package) {
        let name = Ident::new(name, Span::call_site());
        return quote!(::#name);
    }
    if let Some(name) = deps.get("rupal") {
        let name = Ident::new(name, Span::call_site());
        let module = Ident::new(facade_module, Span::call_site());
        return quote!(::#name::#module);
    }
    let name = Ident::new(&package.replace('-', "_"), Span::call_site());
    quote!(::#name)
}
