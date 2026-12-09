//! Shared helpers of the rupal-theme fixture tests.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::value_from_json;
use rupal_theme::hook_theme::{ExtensionPath, RegistrySources, ThemeSource};
use rupal_theme::registry::{GLOBAL_PREPROCESS, PREPROCESS_INVOKES};
use rupal_theme::{Registry, RegistryInput, TemplateFile};
use serde_json::Value as Json;

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn load(name: &str) -> Json {
    serde_json::from_str(&std::fs::read_to_string(fixtures().join(name)).unwrap()).unwrap()
}

pub fn array(j: &Json) -> PhpArray {
    match value_from_json(j) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

fn strings(j: &Json) -> Vec<String> {
    j.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

// The module crates register their hook_theme() data:
// link them into this test binary.
use rupal_module_block as _;
use rupal_module_filter as _;
use rupal_module_image as _;
use rupal_module_layout_discovery as _;
use rupal_module_link as _;
use rupal_module_node as _;
use rupal_module_system as _;
use rupal_module_user as _;

/// The registry inputs for one theme: the enabled modules of the reference
/// site (`registry.json`), the hook_theme() registrations of the module
/// crates and the stand-ins, and the template files of the theme folder (in
/// PHP's scan order).
pub fn registry_input(data: &Json, theme: &str) -> RegistryInput {
    let t = &data["themes"][theme];
    let templates = t["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| TemplateFile {
            filename: f["filename"].as_str().unwrap().to_owned(),
            uri: f["uri"].as_str().unwrap().to_owned(),
        })
        .collect();
    let paths: BTreeMap<String, String> = data["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["module"].as_str().unwrap().to_owned(),
                m["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let modules = strings(&data["module_list"])
        .into_iter()
        .map(|name| ExtensionPath {
            path: paths
                .get(&name)
                .cloned()
                .unwrap_or_else(|| format!("core/modules/{name}")),
            name,
        })
        .collect();
    RegistrySources {
        modules,
        engine: t["engine"].as_str().map(str::to_owned),
        base_themes: Vec::new(),
        theme: Some(ThemeSource {
            name: theme.to_owned(),
            path: t["path"].as_str().unwrap().to_owned(),
            templates,
        }),
    }
    .input()
    .unwrap()
}

/// The registry of a theme, built in Rust from the fixture inputs.
pub fn build_registry(theme: &str) -> Registry {
    let data = load("registry.json");
    Registry::build(&registry_input(&data, theme))
}

pub const SPECIAL_KEYS: [&str; 2] = [PREPROCESS_INVOKES, GLOBAL_PREPROCESS];
