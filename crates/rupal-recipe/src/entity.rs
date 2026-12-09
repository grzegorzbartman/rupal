//! Config entity loads and saves of the config actions: the installed config
//! entity types (`ConfigManager::getEntityTypeIdByName()`), `preSave()` and
//! `calculateDependencies()` of the types the actions change, and the
//! `config.entity.key_store.*` entries of a new entity.
//!
//! Dependencies are recalculated for roles (permissions), blocks (block
//! and condition plugin providers, theme), displays, field configs (field
//! type provider, storage, bundle) and content moderation workflows
//! (bundles). Editors run `Editor::preSave()`. Other types keep their stored
//! dependencies plus the third party setting providers
//! (`DependencyCalculation::Keep`): their type-specific calculations (views)
//! are not ported.

use rupal_config::entity::{
    ConfigEntity, ConfigEntityStorage, ConfigEntityType, core_config_entity_types,
};
use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_installer::config::{display_pre_save, key_text};
use rupal_installer::extension::ExtensionList;
use rupal_installer::keyvalue::KeyValueWriter;
use rupal_php_compat::{PhpArray, Value};

use crate::permissions::{UNPORTED_CALLBACKS, permissions};
use crate::{RecipeError, Result};

/// The installed extensions, read from `core.extension` at each step.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    /// Modules in `core.extension` order.
    pub modules: Vec<String>,
    /// Themes.
    pub themes: Vec<String>,
    /// The install profile.
    pub profile: String,
    /// `system.site:default_langcode`.
    pub langcode: String,
}

/// The site the actions work on.
pub struct Site<'c> {
    /// The database.
    pub conn: &'c Connection,
    /// The declared extensions.
    pub extensions: ExtensionList,
    /// The menu link rebuild (`plugin.manager.menu.link->rebuild()`) of the
    /// `overrideMenuLinks` action: the caller has the HTTP site that does it.
    pub rebuild_menu: Option<crate::runner::AfterInstall>,
}

impl std::fmt::Debug for Site<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Site")
            .field("rebuild_menu", &self.rebuild_menu.is_some())
            .finish_non_exhaustive()
    }
}

impl<'c> Site<'c> {
    /// A site on `conn`.
    ///
    /// # Errors
    ///
    /// None today (kept for the callers).
    pub fn new(conn: &'c Connection) -> Result<Self> {
        Ok(Self {
            conn,
            extensions: ExtensionList::declared(),
            rebuild_menu: None,
        })
    }

    /// `core.extension` and the default langcode now.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn installed(&self) -> Result<Installed> {
        let storage = DatabaseStorage::without_caches(self.conn);
        let ext = match storage.read("", "core.extension").await? {
            Some(Value::Array(a)) => a,
            _ => return Err(RecipeError::Data("no config core.extension".into())),
        };
        let names = |k: &str| -> Vec<String> {
            ext.get(k)
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|(k, _)| key_text(k)).collect())
                .unwrap_or_default()
        };
        let langcode = match storage.read("", "system.site").await? {
            Some(Value::Array(s)) => s
                .get("default_langcode")
                .and_then(Value::as_str)
                .unwrap_or("en")
                .to_owned(),
            _ => "en".to_owned(),
        };
        Ok(Installed {
            modules: names("module"),
            themes: names("theme"),
            profile: ext
                .get("profile")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            langcode,
        })
    }

    /// The config schema of the installed extensions.
    ///
    /// # Errors
    ///
    /// A schema file that does not parse.
    pub fn registry(&self, inst: &Installed) -> Result<SchemaRegistry> {
        let profile = (!inst.profile.is_empty()).then_some(inst.profile.as_str());
        SchemaRegistry::installed(profile, &inst.modules, &inst.themes)
            .map_err(|e| RecipeError::Data(format!("config schema: {e}")))
    }
}

/// The config entity types of the installed modules.
#[must_use]
pub fn entity_types(inst: &Installed) -> Vec<ConfigEntityType> {
    core_config_entity_types()
        .into_iter()
        .filter(|t| t.provider() == "core" || inst.modules.iter().any(|m| m == t.provider()))
        .collect()
}

/// `ConfigManager::getEntityTypeIdByName()`: the longest matching prefix.
#[must_use]
pub fn entity_type_of(types: &[ConfigEntityType], name: &str) -> Option<ConfigEntityType> {
    types
        .iter()
        .filter_map(|t| t.config_prefix().ok().map(|p| (t, p)))
        .filter(|(_, p)| name.starts_with(&format!("{p}.")))
        .max_by_key(|(_, p)| p.len())
        .map(|(t, _)| t.clone())
}

/// The entity ID of a config name (`substr($name, strlen($prefix) + 1)`).
#[must_use]
pub fn id_of(t: &ConfigEntityType, name: &str) -> String {
    let prefix = t.config_prefix().unwrap_or_default();
    name.get(prefix.len() + 1..).unwrap_or_default().to_owned()
}

/// `ConfigManager::loadConfigEntityByName()`.
///
/// # Errors
///
/// A config error.
pub async fn load(
    factory: &ConfigFactory<'_>,
    t: &ConfigEntityType,
    name: &str,
) -> Result<Option<ConfigEntity>> {
    let storage = ConfigEntityStorage::new(t.clone(), factory);
    Ok(storage.load_override_free(&id_of(t, name)).await?)
}

/// `$entity->save()` outside of a config sync: `preSave()` of the type,
/// `calculateDependencies()`, the storage write and, for a new entity, its
/// key store entries.
///
/// # Errors
///
/// A config or database error; a role with permissions of a module whose
/// permission callback is not ported.
pub async fn save(
    site: &Site<'_>,
    inst: &Installed,
    factory: &ConfigFactory<'_>,
    t: &ConfigEntityType,
    entity: &mut ConfigEntity,
) -> Result<()> {
    let is_new = entity.is_new();
    match t.id() {
        "user_role" => role_pre_save(site, inst, factory, t, entity).await?,
        "block" => block_dependencies(t, entity),
        "field_config" => field_config_pre_save(factory, t, entity).await?,
        "workflow" => workflow_dependencies(factory, t, entity).await?,
        "editor" => {
            let format = format!(
                "filter.format.{}",
                entity.get("format").map(text).unwrap_or_default()
            );
            let format = match factory.storage().read("", &format).await? {
                Some(Value::Array(a)) => Some(a),
                _ => None,
            };
            let data = crate::presave::editor_pre_save(entity.values(), format.as_ref());
            for (k, v) in data.iter() {
                entity.set(&key_text(k), v.clone());
            }
        }
        "entity_view_display" | "entity_form_display" => {
            let name = format!(
                "{}.{}",
                t.config_prefix()?,
                entity.id(t).unwrap_or_default()
            );
            let data = display_pre_save(&name, entity.values());
            for key in ["content", "hidden", "dependencies"] {
                if let Some(v) = data.get(key) {
                    entity.set(key, v.clone());
                }
            }
        }
        _ => {}
    }
    // The stored settings before the save, for content_translation's
    // `languageContentSettingsInsert()`/`Update()`.
    let content_settings = if t.id() == "language_content_settings" {
        let name = format!(
            "{}.{}",
            t.config_prefix()?,
            entity.id(t).unwrap_or_default()
        );
        let original = match factory.storage().read("", &name).await? {
            Some(Value::Array(a)) => Some(a),
            _ => None,
        };
        Some((name, original))
    } else {
        None
    };
    let storage = ConfigEntityStorage::new(t.clone(), factory);
    storage.save(entity).await?;
    if let Some((name, original)) = content_settings {
        rupal_field::content_translation::settings_saved(
            site.conn,
            &name,
            original.as_ref(),
            entity.values(),
        )
        .await
        .map_err(|e| rupal_installer::InstallError::Data(format!("{name}: {e}")))?;
    }
    if is_new {
        update_key_store(site.conn, t, entity).await?;
        if t.id() == "field_config" {
            // FieldDefinitionListener::onFieldDefinitionCreate().
            let get = |k: &str| entity.get(k).map(text).unwrap_or_default();
            rupal_installer::add_bundle_field(
                &KeyValueWriter::new(site.conn),
                &get("entity_type"),
                &get("bundle"),
                &get("field_name"),
                &get("field_type"),
            )
            .await?;
        }
    }
    Ok(())
}

fn text(v: &Value) -> String {
    crate::action::text(v)
}

/// `FieldConfig::__construct()`, `postCreate()`, `preSave()` and
/// `calculateDependencies()`: the required keys, the storage and its type,
/// the label and the `FieldConfigBase` defaults, the settings of the field
/// type, the dependencies (field type provider, storage, bundle config).
async fn field_config_pre_save(
    factory: &ConfigFactory<'_>,
    t: &ConfigEntityType,
    field: &mut ConfigEntity,
) -> Result<()> {
    let get = |k: &str| field.get(k).map(text).unwrap_or_default();
    let (field_name, entity_type, bundle) = (get("field_name"), get("entity_type"), get("bundle"));
    if crate::recipe::php_empty(field.get("field_name")) {
        return Err(RecipeError::Action(
            "Attempt to create a field without a field_name.".into(),
        ));
    }
    if crate::recipe::php_empty(field.get("entity_type")) {
        return Err(RecipeError::Action(format!(
            "Attempt to create a field '{field_name}' without an entity_type."
        )));
    }
    if crate::recipe::php_empty(field.get("bundle")) {
        return Err(RecipeError::Action(format!(
            "Attempt to create a field '{field_name}' without a bundle."
        )));
    }
    let storage_name = format!("field.storage.{entity_type}.{field_name}");
    let Some(Value::Array(storage)) = factory.storage().read("", &storage_name).await? else {
        return Err(RecipeError::Action(format!(
            "Attempt to create a field {field_name} that does not exist on entity type {entity_type}."
        )));
    };
    let field_type = storage.get("type").map(text).unwrap_or_default();
    let defaults: [(&str, Value); 6] = [
        ("label", Value::str(&field_name)),
        ("description", Value::str("")),
        ("required", Value::Bool(false)),
        ("translatable", Value::Bool(true)),
        ("default_value", Value::Array(PhpArray::new())),
        ("default_value_callback", Value::str("")),
    ];
    for (k, v) in defaults {
        let missing = match field.get(k) {
            None | Some(Value::Null) => true,
            Some(x) => k == "label" && crate::recipe::php_empty(Some(x)),
        };
        if missing {
            field.set(k, v);
        }
    }
    field.set("field_type", Value::str(&field_type));
    // array_intersect_key($this->settings, $default_settings) + $default_settings.
    let type_info = rupal_entity::field_type::field_type(&field_type);
    let default_settings = type_info.map(|f| (f.field_settings)()).unwrap_or_default();
    let given = match field.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut settings: PhpArray = given
        .iter()
        .filter(|(k, _)| default_settings.contains_key(k.clone()))
        .cloned()
        .collect();
    for (k, v) in default_settings.iter() {
        if !settings.contains_key(k.clone()) {
            settings.insert(k.clone(), v.clone());
        }
    }
    field.set("settings", Value::Array(settings));
    field.calculate_base_dependencies(t);
    if let Some(info) = type_info {
        field.add_dependency(t, "module", info.provider);
    }
    // EntityReferenceItem::calculateDependencies(): the target bundles.
    let target_type = match storage.get("settings") {
        Some(Value::Array(s)) => s.get("target_type").map(text),
        _ => None,
    };
    if let Some(prefix) = target_type
        .as_deref()
        .and_then(crate::plugins::bundle_prefix)
    {
        let handler = match field.get("settings") {
            Some(Value::Array(s)) => match s.get("handler_settings") {
                Some(Value::Array(h)) => h.get("target_bundles").cloned(),
                _ => None,
            },
            _ => None,
        };
        if let Some(Value::Array(bundles)) = handler {
            for (_, b) in bundles.iter() {
                let name = format!("{prefix}{}", text(b));
                if factory.storage().read("", &name).await?.is_some() {
                    field.add_dependency(t, "config", &name);
                }
            }
        }
    }
    if let Some(prefix) = crate::plugins::bundle_prefix(&entity_type) {
        field.add_dependency(t, "config", &format!("{prefix}{bundle}"));
    }
    field.add_dependency(t, "config", &storage_name);
    Ok(())
}

/// `Workflow::calculateDependencies()` of a `content_moderation` workflow:
/// the provider of the type plugin and the bundle configs of
/// `ContentModeration::calculateDependencies()`.
async fn workflow_dependencies(
    factory: &ConfigFactory<'_>,
    t: &ConfigEntityType,
    workflow: &mut ConfigEntity,
) -> Result<()> {
    if workflow.get("type").map(text).as_deref() != Some("content_moderation") {
        return Ok(());
    }
    let entity_types = match workflow.get("type_settings") {
        Some(Value::Array(s)) => match s.get("entity_types") {
            Some(Value::Array(e)) => e.clone(),
            _ => PhpArray::new(),
        },
        _ => PhpArray::new(),
    };
    workflow.calculate_base_dependencies(t);
    workflow.add_dependency(t, "module", "content_moderation");
    for (k, bundles) in entity_types.iter() {
        let Some(prefix) = crate::plugins::bundle_prefix(&key_text(k)) else {
            continue;
        };
        if let Value::Array(bundles) = bundles {
            for (_, b) in bundles.iter() {
                let name = format!("{prefix}{}", text(b));
                if factory.storage().read("", &name).await?.is_some() {
                    workflow.add_dependency(t, "config", &name);
                }
            }
        }
    }
    Ok(())
}

/// `ConfigEntityStorage::updateConfigKeyStore()` for a new entity.
async fn update_key_store(conn: &Connection, t: &ConfigEntityType, e: &ConfigEntity) -> Result<()> {
    let kv = KeyValueWriter::new(conn);
    let collection = format!("config.entity.key_store.{}", t.id());
    let name = format!("{}.{}", t.config_prefix()?, e.id(t).unwrap_or_default());
    let mut keys = vec!["uuid".to_owned()];
    for k in t.lookup_keys() {
        if !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    for key in keys {
        let text = match e.get(&key) {
            Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
            Some(Value::Int(i)) => i.to_string(),
            Some(Value::Bool(b)) => {
                if *b {
                    "1".into()
                } else {
                    String::new()
                }
            }
            _ => continue,
        };
        kv.append(&collection, &format!("{key}:{text}"), Value::str(&name))
            .await?;
    }
    Ok(())
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn list(names: &[String]) -> Value {
    let mut a = PhpArray::new();
    for n in names {
        a.push(Value::str(n));
    }
    Value::Array(a)
}

/// `Role::preSave()` + `calculateDependencies()`.
async fn role_pre_save(
    site: &Site<'_>,
    inst: &Installed,
    factory: &ConfigFactory<'_>,
    t: &ConfigEntityType,
    role: &mut ConfigEntity,
) -> Result<()> {
    // calculateDependencies() (ConfigEntityBase::preSave() runs it first).
    role.calculate_base_dependencies(t);
    let defs = permissions(site.conn, &site.extensions, &inst.modules).await?;
    let granted = strings(role.get("permissions"));
    let mut valid = Vec::new();
    for p in granted {
        match defs.get(&p) {
            Some(def) => {
                role.add_dependency(t, "module", &def.provider);
                for (kind, names) in &def.dependencies {
                    for n in names {
                        role.add_dependency(t, kind, n);
                    }
                }
                valid.push(p);
            }
            None => {
                if let Some(m) = UNPORTED_CALLBACKS
                    .iter()
                    .find(|m| inst.modules.iter().any(|x| x == *m))
                {
                    return Err(RecipeError::NotPorted(format!(
                        "The permission callback of the {m} module (permission '{p}')"
                    )));
                }
                // PHP logs "Non-existent permission(s) assigned to role ..."
                // and removes them.
            }
        }
    }
    // `protected $is_admin = FALSE;` of the Role class.
    if matches!(role.get("is_admin"), None | Some(Value::Null)) {
        role.set("is_admin", Value::Bool(false));
    }
    // Role::preSave(): the weight of a new role, sorted permissions.
    if matches!(role.get("weight"), None | Some(Value::Null)) {
        let storage = ConfigEntityStorage::new(t.clone(), factory);
        let mut max: i64 = 0;
        for r in storage.load_multiple_override_free(None).await? {
            let w = r.get("weight").and_then(Value::as_int).unwrap_or(0);
            max = if max > w { max } else { w + 1 };
        }
        role.set("weight", Value::Int(max));
    }
    valid.sort();
    role.set("permissions", list(&valid));
    Ok(())
}

/// The block and condition plugins of Drupal 12.0.0-rc1 core and their
/// providers: `(kind, base plugin ID, provider)` (`#[Block(id: ..)]` and
/// `#[Condition(id: ..)]` of a module's `src/Plugin/<kind>/`, `core` for
/// the plugins of `Drupal\Core\Block` and `Drupal\Core\{Condition,Entity}`).
/// Rupal's declaration: drafted once from the
/// Drupal source, maintained here.
const PLUGIN_PROVIDERS: &[(&str, &str, &str)] = &[
    ("Block", "announce_block", "announcements_feed"),
    ("Block", "block_content", "block_content"),
    ("Block", "broken", "core"),
    ("Block", "page_title_block", "core"),
    ("Block", "help_block", "help"),
    ("Block", "language_block", "language"),
    ("Block", "extra_field_block", "layout_builder"),
    ("Block", "field_block", "layout_builder"),
    ("Block", "inline_block", "layout_builder"),
    ("Block", "navigation_link", "navigation"),
    ("Block", "navigation_menu", "navigation"),
    ("Block", "navigation_user", "navigation"),
    ("Block", "system_branding_block", "system"),
    ("Block", "system_breadcrumb_block", "system"),
    ("Block", "system_clear_cache_block", "system"),
    ("Block", "system_main_block", "system"),
    ("Block", "system_menu_block", "system"),
    ("Block", "system_messages_block", "system"),
    ("Block", "system_powered_by_block", "system"),
    ("Block", "user_login_block", "user"),
    ("Block", "views_block", "views"),
    ("Block", "views_exposed_filter_block", "views"),
    ("Block", "workspace_switcher", "workspaces_ui"),
    ("Condition", "entity_bundle", "core"),
    ("Condition", "language", "language"),
    ("Condition", "current_theme", "system"),
    ("Condition", "request_path", "system"),
    ("Condition", "response_status", "system"),
    ("Condition", "user_role", "user"),
];

/// The provider of a block or condition plugin ID ([`PLUGIN_PROVIDERS`]).
fn plugin_provider(kind: &str, id: &str) -> Option<String> {
    let base = id.split(':').next().unwrap_or(id);
    PLUGIN_PROVIDERS
        .iter()
        .find(|(k, b, _)| *k == kind && *b == base)
        .map(|(_, _, provider)| (*provider).to_owned())
}

/// `Block::calculateDependencies()`: the base dependencies, the providers of
/// the block plugin and of the visibility conditions (with the config
/// dependency of a menu block and the view of a views block), the theme.
fn block_dependencies(t: &ConfigEntityType, block: &mut ConfigEntity) {
    // `Block::$visibility = []`.
    if !matches!(block.get("visibility"), Some(Value::Array(_))) {
        block.set("visibility", Value::Array(PhpArray::new()));
    }
    // `Block::$weight = 0`.
    if matches!(block.get("weight"), None | Some(Value::Null)) {
        block.set("weight", Value::Int(0));
    }
    // Block::preSave(): an enabled block outside the theme's regions moves
    // to the default region (the first one) and is disabled.
    let theme = block.get("theme").map(text).unwrap_or_default();
    let services = rupal_config::schema::SiteServices {
        config_names: Vec::new(),
        modules: Vec::new(),
        themes: Vec::new(),
        profile: None,
        site_root: None,
        config_objects: Default::default(),
    };
    let regions = rupal_config::schema::ValidationServices::theme_regions(&services, &theme)
        .unwrap_or_default();
    let region = block.get("region").map(text);
    if !region.is_some_and(|r| regions.contains(&r)) && block.status() {
        let default = regions.first().cloned().unwrap_or_default();
        block.set("region", Value::str(&default));
        block.set("status", Value::Bool(false));
    }
    block.calculate_base_dependencies(t);
    let plugin = block
        .get("plugin")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if let Some(p) = plugin_provider("Block", &plugin) {
        block.add_dependency(t, "module", &p);
    }
    if let Some((base, derivative)) = plugin.split_once(':') {
        match base {
            "system_menu_block" => {
                block.add_dependency(t, "config", &format!("system.menu.{derivative}"))
            }
            "views_block" => {
                let view = derivative.split('-').next().unwrap_or_default();
                block.add_dependency(t, "config", &format!("views.view.{view}"));
            }
            _ => {}
        }
    }
    let conditions: Vec<String> = match block.get("visibility") {
        Some(Value::Array(v)) => v
            .iter()
            .filter_map(|(_, c)| c.as_array()?.get("id")?.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    for c in conditions {
        if let Some(p) = plugin_provider("Condition", &c) {
            block.add_dependency(t, "module", &p);
        }
    }
    if let Some(theme) = block
        .get("theme")
        .and_then(Value::as_str)
        .map(str::to_owned)
    {
        block.add_dependency(t, "theme", &theme);
    }
}
