//! `View::save()` and `View::delete()` on the cached config storage.
//!
//! The save casts the data with the config schema of the installed
//! extensions (`Config::save()`: types and the key order of the schema
//! mappings, so `display_options` come out in PHP's order), then
//! invalidates what `ConfigEntityBase::postSave()` and `View::postSave()`
//! invalidate: `config:view_list` and `views_data` (the config object's own
//! `config:views.view.<id>` tag is invalidated by the config save).
//!
//! Not ported: `router.builder->setRebuildNeeded()`. Rupal builds the view
//! routes at boot and PHP rebuilds its router only after `drush cr` (gap).

use std::sync::{Arc, Mutex, OnceLock};

use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, core_config_entity_type};
use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_php_compat::{PhpArray, Value};

/// Errors of a view save.
#[derive(Debug)]
pub enum SaveError {
    /// The schema could not be read.
    Schema(String),
    /// A config or database error.
    Config(String),
}

impl std::error::Error for SaveError {}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema(e) => write!(f, "config schema: {e}"),
            Self::Config(e) => write!(f, "config: {e}"),
        }
    }
}

type Registries = Mutex<Vec<(String, Arc<SchemaRegistry>)>>;

fn registries() -> &'static Registries {
    static R: OnceLock<Registries> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Vec::new()))
}

/// The schema of the installed extensions (`config.storage.schema`), read
/// once per extension list.
///
/// # Errors
///
/// A schema file that cannot be read.
pub fn schema_registry(
    profile: Option<&str>,
    modules: &[String],
    themes: &[String],
) -> Result<Arc<SchemaRegistry>, SaveError> {
    let key = format!(
        "{}|{}|{}",
        profile.unwrap_or_default(),
        modules.join(","),
        themes.join(",")
    );
    if let Ok(list) = registries().lock()
        && let Some((_, r)) = list.iter().find(|(k, _)| *k == key)
    {
        return Ok(Arc::clone(r));
    }
    let registry = Arc::new(
        SchemaRegistry::installed(profile, modules, themes)
            .map_err(|e| SaveError::Schema(e.to_string()))?,
    );
    if let Ok(mut list) = registries().lock() {
        list.push((key, Arc::clone(&registry)));
    }
    Ok(registry)
}

/// The schema registry of the site of a page request: the profile, modules
/// and themes of `core.extension`.
///
/// # Errors
///
/// A schema file that cannot be read.
pub fn site_schema(ctx: &rupal_page::PageContext) -> Result<Arc<SchemaRegistry>, SaveError> {
    let ext = ctx.config.objects.get("core.extension");
    let keys = |k: &str| -> Vec<String> {
        ext.and_then(|e| e.get(k))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    let modules = if ctx.modules.is_empty() {
        keys("module")
    } else {
        ctx.modules.clone()
    };
    let profile = ext
        .and_then(|e| e.get("profile"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    schema_registry(profile.as_deref(), &modules, &keys("theme"))
}

/// `DisplayPluginBase::initDisplay()` on a stored view: `$display
/// ['display_options'] += ['display_extenders' => []]` writes into the
/// view's display array (by reference), so a view loaded and saved again
/// (enable, disable, duplicate) stores `display_extenders: {}` on every
/// display, the default one included. The wizard's default display never
/// had it (its displays are created by `newDisplay()`).
pub fn init_display_extenders(values: &mut PhpArray) {
    init_display_extenders_of(values, None);
}

/// [`init_display_extenders`] for the displays a form initialized
/// (`DisplayPluginCollection` always initializes `default`, then the
/// form's display), or every display (`None`).
pub fn init_display_extenders_of(values: &mut PhpArray, ids: Option<&[&str]>) {
    let Some(Value::Array(displays)) = values.get_mut("display") else {
        return;
    };
    for (id, display) in displays.iter_mut() {
        if let Some(ids) = ids
            && !ids.contains(&rupal_form::php::key_str(id).as_str())
        {
            continue;
        }
        let Value::Array(display) = display else {
            continue;
        };
        if !matches!(display.get("display_options"), Some(Value::Array(_))) {
            display.insert("display_options", Value::Array(PhpArray::new()));
        }
        if let Some(Value::Array(options)) = display.get_mut("display_options")
            && !options.contains_key("display_extenders")
        {
            options.insert("display_extenders", Value::Array(PhpArray::new()));
        }
    }
}

/// `View::preSave()` display order: `default` first, then the others by key
/// (`ksort()`).
#[must_use]
pub fn sort_displays(displays: &PhpArray) -> PhpArray {
    let mut keys: Vec<String> = displays
        .iter()
        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
        .collect();
    keys.sort();
    let mut out = PhpArray::new();
    if let Some(d) = displays.get("default") {
        out.insert("default", d.clone());
    }
    for k in keys.iter().filter(|k| *k != "default") {
        if let Some(d) = displays.get(k.as_str()) {
            out.insert(k.as_str(), d.clone());
        }
    }
    out
}

/// The module providing a views data table (`$data[$table]['table']
/// ['provider']`: the entity type's provider for entity tables, else the
/// module of its `hook_views_data()`); `views`, field tables and unknown
/// tables give none.
#[must_use]
pub fn table_provider(table: &str) -> Option<&'static str> {
    // Field tables (`node__body`) come from views' field data provider.
    if table.contains("__") {
        return None;
    }
    let prefixes: [(&str, &str); 10] = [
        ("node", "node"),
        ("users", "user"),
        ("user_", "user"),
        ("taxonomy_", "taxonomy"),
        ("comment", "comment"),
        ("file_", "file"),
        ("media", "media"),
        ("block_content", "block_content"),
        ("watchdog", "dblog"),
        ("content_moderation_state", "content_moderation"),
    ];
    prefixes
        .iter()
        .find(|(p, _)| table.starts_with(p))
        .map(|(_, m)| *m)
}

/// The dependencies of a handler beyond its table's provider: the plugin provider of taxonomy's `node_term_data`
/// relationship and its vocabularies (`NodeTermData::calculateDependencies()`),
/// the field storage of a configurable field (`EntityField`) and the
/// provider of its formatter (`user_name`: user).
fn handler_extra_dependencies(
    kind: &str,
    item: &PhpArray,
    modules: &mut Vec<String>,
    configs: &mut Vec<String>,
) {
    let plugin = rupal_form::php::str_of(item, "plugin_id");
    if kind == "relationships" && plugin == "node_term_data" {
        modules.push("taxonomy".into());
        if let Some(Value::Array(vids)) = item.get("vids") {
            for (_, v) in vids.iter() {
                let vid = rupal_form::php::to_str(v);
                if !vid.is_empty() {
                    configs.push(format!("taxonomy.vocabulary.{vid}"));
                }
            }
        }
    }
    if kind == "fields" && plugin == "field" {
        let table = rupal_form::php::str_of(item, "table");
        if let Some(storage) = crate::cache_metadata::field_storage_config(&table) {
            configs.push(storage);
        }
        if rupal_form::php::str_of(item, "type") == "user_name" {
            modules.push("user".into());
        }
    }
}

/// Adds config dependencies (sorted, unique), the way `addDependency()`
/// keeps them; `config` comes before `module` (`ConfigDependencyManager`'s
/// key order of `calculateDependencies()`).
fn add_config_dependencies(values: &mut PhpArray, configs: &[String]) {
    if configs.is_empty() {
        return;
    }
    let deps = rupal_form::php::arr_mut(values, "dependencies");
    let mut list: Vec<String> = match deps.get("config") {
        Some(Value::Array(l)) => l.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        _ => Vec::new(),
    };
    for c in configs {
        if !list.contains(c) {
            list.push(c.clone());
        }
    }
    list.sort();
    let mut out = PhpArray::new();
    for c in list {
        out.push(Value::str(&c));
    }
    let mut ordered = PhpArray::new();
    ordered.insert("config", Value::Array(out));
    for (k, v) in deps.iter() {
        if rupal_form::php::key_str(k) != "config" {
            ordered.insert(k.clone(), v.clone());
        }
    }
    *deps = ordered;
}

/// The module dependencies of `View::calculateDependencies()` that come
/// from the handlers (`HandlerBase::calculateDependencies()`: the provider
/// of each handler's table), added to the view's `dependencies.module`
/// (sorted, like `addDependency()`). the
/// rest of the calculation (plugin providers, field storages, formatter
/// and view mode dependencies) is not ported, so the stored dependencies
/// are kept and only extended.
pub fn add_handler_dependencies(values: &mut PhpArray) {
    let mut modules: Vec<String> = Vec::new();
    let mut configs: Vec<String> = Vec::new();
    if let Some(Value::Array(displays)) = values.get("display") {
        for (_, d) in displays.iter() {
            let Some(options) = d
                .as_array()
                .and_then(|d| d.get("display_options"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for kind in [
                "fields",
                "filters",
                "sorts",
                "arguments",
                "relationships",
                "header",
                "footer",
                "empty",
            ] {
                let Some(Value::Array(items)) = options.get(kind) else {
                    continue;
                };
                for (_, item) in items.iter() {
                    let empty = PhpArray::new();
                    let item = item.as_array().unwrap_or(&empty);
                    let table = rupal_form::php::str_of(item, "table");
                    if let Some(m) = table_provider(&table) {
                        modules.push(m.to_owned());
                    }
                    handler_extra_dependencies(kind, item, &mut modules, &mut configs);
                }
            }
        }
    }
    add_config_dependencies(values, &configs);
    if modules.is_empty() {
        return;
    }
    let deps = rupal_form::php::arr_mut(values, "dependencies");
    let mut list: Vec<String> = match deps.get("module") {
        Some(Value::Array(l)) => l.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        _ => Vec::new(),
    };
    let before = list.len();
    for m in modules {
        if !list.contains(&m) {
            list.push(m);
        }
    }
    if list.len() == before {
        return;
    }
    list.sort();
    let mut out = PhpArray::new();
    for m in list {
        out.push(Value::str(&m));
    }
    deps.insert("module", Value::Array(out));
}

/// Saves a view (new or existing) and invalidates the view caches. Returns
/// the saved (cast) values.
///
/// # Errors
///
/// Config, schema or database errors.
pub async fn save_view(
    conn: &Connection,
    schema: &SchemaRegistry,
    mut values: PhpArray,
    langcode: &str,
    is_new: bool,
) -> Result<PhpArray, SaveError> {
    let err = |e: &dyn std::fmt::Display| SaveError::Config(e.to_string());
    let t = core_config_entity_type("view").ok_or_else(|| err(&"no view entity type"))?;
    if let Some(Value::Array(d)) = values.get("display") {
        let sorted = sort_displays(d);
        values.insert("display", Value::Array(sorted));
    }
    let storage = DatabaseStorage::cached(conn);
    let factory = ConfigFactory::new(&storage).with_schema(schema);
    let entities = ConfigEntityStorage::new(t.clone(), &factory);
    let mut entity = if is_new {
        ConfigEntity::create(&t, values, langcode)
    } else {
        ConfigEntity::from_values(&t, values)
    };
    entities.save(&mut entity).await.map_err(|e| err(&e))?;
    invalidate_view_caches(conn).await?;
    Ok(entity.values().clone())
}

/// `ConfigEntityBase` list tag and `Views::invalidateCache()`.
///
/// # Errors
///
/// A database error.
pub async fn invalidate_view_caches(conn: &Connection) -> Result<(), SaveError> {
    rupal_field::crud::invalidate(conn, &["config:view_list", "views_data"])
        .await
        .map_err(|e| SaveError::Config(e.to_string()))
}

/// `View::delete()`: the config object, the shared tempstore entry
/// (`tempstore.shared.views`) and the view caches.
///
/// # Errors
///
/// Config or database errors.
pub async fn delete_view(conn: &Connection, id: &str) -> Result<(), SaveError> {
    rupal_field::crud::delete_config(conn, &format!("views.view.{id}"))
        .await
        .map_err(|e| SaveError::Config(e.to_string()))?;
    conn.query(
        "DELETE FROM {key_value_expire} WHERE [collection] = :c AND [name] = :n",
        &rupal_database::args![":c" => "tempstore.shared.views", ":n" => id],
    )
    .await
    .map_err(|e| SaveError::Config(e.to_string()))?;
    invalidate_view_caches(conn).await
}
