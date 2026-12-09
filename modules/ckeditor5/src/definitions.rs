//! CKEditor 5 plugin definitions (`plugin.manager.ckeditor5.plugin`): the
//! declared plugin definitions of the enabled modules (PHP: `YamlDiscoveryDecorator`), with the defaults of the plugin attributes
//! (`DrupalAspectsOfCKEditor5Plugin`, `CKEditor5AspectsOfCKEditor5Plugin`).
//! Definitions whose `provider` is not enabled are removed
//! (`DefaultPluginManager::findDefinitions()`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use rupal_php_compat::{PhpArray, Value};

/// One CKEditor 5 plugin definition.
#[derive(Debug, Clone)]
pub struct Ckeditor5PluginDefinition {
    /// The plugin ID.
    pub id: String,
    /// `provider` (the module of the YAML file unless set).
    pub provider: String,
    /// `ckeditor5.plugins`.
    pub plugins: Vec<String>,
    /// `ckeditor5.config`.
    pub config: PhpArray,
    /// `drupal.class` without the leading backslash.
    pub class: String,
    /// `drupal.library` (`FALSE`: none).
    pub library: Option<String>,
    /// `drupal.elements` (`FALSE`: `None`).
    pub elements: Option<Vec<String>>,
    /// The keys of `drupal.toolbar_items`.
    pub toolbar_items: Vec<String>,
    /// `drupal.label`.
    pub label: String,
    /// `drupal.toolbar_items`: (item, label).
    pub toolbar_item_labels: Vec<(String, String)>,
    /// `drupal.conditions` (`FALSE`: `None`), in definition order.
    pub conditions: Option<Vec<(String, Value)>>,
}

/// The default plugin class.
pub const DEFAULT_CLASS: &str = "Drupal\\ckeditor5\\Plugin\\CKEditor5PluginDefault";

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_one(id: &str, module: &str, data: &PhpArray) -> Ckeditor5PluginDefinition {
    let section = |k: &str| match data.get(k) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let ck = section("ckeditor5");
    let drupal = section("drupal");
    let text = |a: &PhpArray, k: &str| a.get(k).and_then(rupal_typed_data::php::to_string);
    let is_false = |v: Option<&Value>| matches!(v, Some(Value::Bool(false)));
    Ckeditor5PluginDefinition {
        id: id.to_owned(),
        provider: text(data, "provider").unwrap_or_else(|| module.to_owned()),
        plugins: strings(ck.get("plugins")),
        config: match ck.get("config") {
            Some(Value::Array(c)) => c.clone(),
            _ => PhpArray::new(),
        },
        class: text(&drupal, "class")
            .map(|c| c.trim_start_matches('\\').to_owned())
            .unwrap_or_else(|| DEFAULT_CLASS.to_owned()),
        library: if is_false(drupal.get("library")) {
            None
        } else {
            text(&drupal, "library")
        },
        elements: match drupal.get("elements") {
            Some(Value::Bool(false)) | None => None,
            other => Some(strings(other)),
        },
        label: text(&drupal, "label").unwrap_or_default(),
        toolbar_item_labels: match drupal.get("toolbar_items") {
            Some(Value::Array(t)) => t
                .iter()
                .map(|(k, v)| {
                    let label = match v {
                        Value::Array(item) => text(item, "label").unwrap_or_default(),
                        _ => String::new(),
                    };
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        label,
                    )
                })
                .collect(),
            _ => Vec::new(),
        },
        toolbar_items: match drupal.get("toolbar_items") {
            Some(Value::Array(t)) => t
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect(),
            _ => Vec::new(),
        },
        conditions: match drupal.get("conditions") {
            Some(Value::Array(c)) => Some(
                c.iter()
                    .map(|(k, v)| {
                        (
                            String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                            v.clone(),
                        )
                    })
                    .collect(),
            ),
            _ => None,
        },
    }
}

/// The declared definitions of `module`, in declaration order.
#[must_use]
pub fn declared(module: &str) -> Vec<Ckeditor5PluginDefinition> {
    rupal_extension::find(module)
        .map(|e| {
            e.ckeditor5_plugins
                .iter()
                .map(|d| parse_one(d.id, module, &d.to_array()))
                .collect()
        })
        .unwrap_or_default()
}

type Cache = Mutex<HashMap<Vec<String>, Arc<Vec<Ckeditor5PluginDefinition>>>>;

/// `getDefinitions()` for the enabled `modules` (module order), cached per
/// module list (`cache.discovery` `ckeditor5_plugins`).
///
/// # Errors
///
/// None today (the result was an error for an unreadable YAML file).
pub fn definitions(modules: &[String]) -> Result<Arc<Vec<Ckeditor5PluginDefinition>>, String> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = modules.to_vec();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(c) = cache.lock()
        && let Some(found) = c.get(&key)
    {
        return Ok(Arc::clone(found));
    }
    let mut out: Vec<Ckeditor5PluginDefinition> = Vec::new();
    for module in modules {
        for def in declared(module) {
            // A later definition with the same ID replaces the earlier one.
            out.retain(|d| d.id != def.id);
            out.push(def);
        }
    }
    out.retain(|d| modules.contains(&d.provider));
    let out = Arc::new(out);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, Arc::clone(&out));
    }
    Ok(out)
}
