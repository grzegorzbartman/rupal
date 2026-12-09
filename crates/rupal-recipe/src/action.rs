//! `ConfigActionManager::applyAction()` and the core config action plugins:
//! `simpleConfigUpdate`, `entity_create` (`create`, `createIfNotExists`),
//! `setProperties`, `permissions_per_bundle`
//! (`grantPermissionsForEach<BundleType>`), the `#[ActionMethod]` entity
//! methods (`entity_method` derivatives, pluralized forms) and block's
//! `placeBlockInDefaultTheme`/`placeBlockInAdminTheme`; the plugins of
//! [`crate::plugins`] (`cloneAs`, `createForEach*`, `addToAllBundles`,
//! `addItemToToolbar`, `addNodeTypes`, `overrideMenuLinks`,
//! `addNavigationBlock`). After each action the config is
//! validated when its schema is `FullyValidatable` ([`crate::validate`]).
//!
//! Not ported (an error names them): layout_builder's `addComponent` and the
//! `setComponent(s)` of displays of other entity types than node.

use rupal_config::entity::{ConfigEntity, ConfigEntityType};
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::entity::{self, Installed, Site, entity_type_of, entity_types};
use crate::recipe::is_list;
use crate::{RecipeError, Result};

/// `Exists` of an entity action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exists {
    ErrorIfExists,
    ReturnEarlyIfExists,
}

impl Exists {
    /// `returnEarly()`.
    fn return_early(self, name: &str, exists: bool) -> Result<bool> {
        match (self, exists) {
            (Self::ReturnEarlyIfExists, true) => Ok(true),
            (Self::ErrorIfExists, true) => {
                Err(RecipeError::Action(format!("Entity {name} exists")))
            }
            _ => Ok(false),
        }
    }
}

/// One `#[ActionMethod]`: the PHP method, the action name, the pluralized
/// action name, the parameter names and the number of required ones.
#[derive(Debug, Clone, Copy)]
struct Method {
    method: &'static str,
    name: &'static str,
    plural: Option<&'static str>,
    params: &'static [&'static str],
    required: usize,
}

const fn m(
    method: &'static str,
    name: &'static str,
    plural: Option<&'static str>,
    params: &'static [&'static str],
    required: usize,
) -> Method {
    Method {
        method,
        name,
        plural,
        params,
        required,
    }
}

/// `ConfigEntityBase`'s action methods.
const BASE_METHODS: [Method; 5] = [
    m(
        "set",
        "set",
        Some("setMultiple"),
        &["property_name", "value"],
        2,
    ),
    m("enable", "enable", None, &[], 0),
    m("disable", "disable", None, &[], 0),
    m("setStatus", "setStatus", None, &["status"], 1),
    m(
        "setThirdPartySetting",
        "setThirdPartySetting",
        Some("setThirdPartySettings"),
        &["module", "key", "value"],
        3,
    ),
];

/// The class's own action methods (subclass first, like
/// `ReflectionClass::getMethods()`), then the base ones.
fn methods(entity_type: &str) -> Vec<Method> {
    let own: Vec<Method> = match entity_type {
        "field_config" | "base_field_override" => vec![
            m("setLabel", "setLabel", None, &["label"], 1),
            m(
                "setDescription",
                "setDescription",
                None,
                &["description"],
                1,
            ),
            m(
                "setTranslatable",
                "setTranslatable",
                None,
                &["translatable"],
                1,
            ),
            m("setSettings", "setSettings", None, &["settings"], 1),
            m("setRequired", "setRequired", None, &["required"], 1),
            m("setDefaultValue", "setDefaultValue", None, &["value"], 1),
        ],
        "entity_view_display" | "entity_form_display" => vec![
            m(
                "setComponent",
                "setComponent",
                Some("setComponents"),
                &["name", "options"],
                1,
            ),
            m(
                "removeComponent",
                "hideComponent",
                Some("hideComponents"),
                &["name"],
                1,
            ),
        ],
        "node_type" => vec![
            m(
                "setNewRevision",
                "setNewRevision",
                None,
                &["new_revision"],
                1,
            ),
            m(
                "setDisplaySubmitted",
                "setDisplaySubmitted",
                None,
                &["display_submitted"],
                1,
            ),
            m(
                "setPreviewMode",
                "setPreviewMode",
                None,
                &["preview_mode"],
                1,
            ),
        ],
        "user_role" => vec![m(
            "grantPermission",
            "grantPermission",
            Some("grantPermissions"),
            &["permission"],
            1,
        )],
        "media_type" => vec![
            m(
                "setDescription",
                "setDescription",
                None,
                &["description"],
                1,
            ),
            m("setFieldMap", "setFieldMap", None, &["map"], 1),
        ],
        "image_style" => vec![m(
            "addImageEffect",
            "addImageEffect",
            Some("addImageEffects"),
            &["configuration"],
            1,
        )],
        "block" => vec![
            m("setRegion", "setRegion", None, &["region"], 1),
            m("setWeight", "setWeight", None, &["weight"], 1),
        ],
        "configurable_language" => vec![
            m("setName", "setName", None, &["name"], 1),
            m("setWeight", "setWeight", None, &["weight"], 1),
        ],
        "filter_format" => vec![m(
            "setFilterConfig",
            "setFilterConfig",
            Some("setFilterConfigs"),
            &["instance_id", "configuration"],
            2,
        )],
        _ => Vec::new(),
    };
    own.into_iter().chain(BASE_METHODS).collect()
}

/// The bundle entity types with bundle permissions
/// (`PermissionsPerBundleDeriver`): (content entity type, its module, the
/// bundle config prefix, the camelized bundle entity type).
const BUNDLE_PERMISSIONS: [(&str, &str, &str, &str); 3] = [
    ("media", "media", "media.type.", "MediaType"),
    ("node", "node", "node.type.", "NodeType"),
    (
        "taxonomy_term",
        "taxonomy",
        "taxonomy.vocabulary.",
        "TaxonomyVocabulary",
    ),
];

/// The bundle entity types of `CreateForEachBundleDeriver`.
const BUNDLE_ENTITY_TYPES: [&str; 6] = [
    "block_content_type",
    "comment_type",
    "contact_form",
    "media_type",
    "node_type",
    "taxonomy_vocabulary",
];

/// `getShorthandActionIdsForEntityType()`: the action IDs in PHP's order.
fn shorthand_ids(entity_type: &str, inst: &Installed) -> Vec<String> {
    let mut out: Vec<String> = vec![
        "cloneAs".into(),
        "createIfNotExists".into(),
        "create".into(),
        "setProperties".into(),
    ];
    if BUNDLE_ENTITY_TYPES.contains(&entity_type) {
        out.push("createForEach".into());
        out.push("createForEachIfNotExists".into());
    }
    if entity_type == "user_role" {
        for (_, module, _, camel) in BUNDLE_PERMISSIONS {
            if inst.modules.iter().any(|x| x == module) {
                out.push(format!("grantPermissionsForEach{camel}"));
            }
        }
    }
    for method in methods(entity_type) {
        out.push(method.name.into());
        if let Some(p) = method.plural {
            out.push(p.into());
        }
    }
    match entity_type {
        "block" => {
            out.push("placeBlockInDefaultTheme".into());
            out.push("placeBlockInAdminTheme".into());
        }
        "field_storage_config" => out.push("addToAllBundles".into()),
        "editor" => {
            out.push("addItemToToolbar".into());
            out.push("addItemsToToolbar".into());
        }
        "workflow" => {
            out.push("addNodeTypes".into());
            out.push("addTaxonomyVocabularies".into());
        }
        _ => {}
    }
    out
}

/// `ConfigActionManager::applyAction($action_id, $configName, $data)`.
///
/// # Errors
///
/// PHP's messages of the manager and the plugins; [`RecipeError::NotPorted`]
/// for a plugin Rupal does not have.
pub async fn apply_action(
    site: &Site<'_>,
    action_id: &str,
    config_name: &str,
    data: &Value,
) -> Result<()> {
    let inst = site.installed().await?;
    let registry = site.registry(&inst)?;
    let storage = DatabaseStorage::new(site.conn);
    let factory = ConfigFactory::new(&storage).with_schema(&registry);
    let mut name = config_name.to_owned();
    if let Some(stripped) = config_name.strip_prefix('?') {
        if config_name.contains('*') {
            return Err(RecipeError::Action(format!(
                "The '{config_name}' configuration name is optional because it starts with a question mark, and therefore cannot contain wildcards."
            )));
        }
        name = stripped.trim_matches('?').to_owned();
        if storage.read("", &name).await?.is_none() {
            return Ok(());
        }
    }
    let types = entity_types(&inst);
    let t = entity_type_of(&types, &name);
    // A full plugin ID resolves to its shorthand (`entity_create:create`).
    let short = action_id.rsplit(':').next().unwrap_or(action_id).to_owned();
    let known: Vec<String> = match &t {
        Some(t) => shorthand_ids(t.id(), &inst),
        None => vec!["simpleConfigUpdate".into()],
    };
    // The plugins without entity types: `hasDefinition($action_id)`.
    let global = short == "simpleConfigUpdate"
        || short == "overrideMenuLinks"
        || (short == "addNavigationBlock" && inst.modules.iter().any(|m| m == "navigation"));
    if !global && !known.contains(&short) {
        return Err(match &t {
            Some(t) => RecipeError::Action(format!(
                "The \"{0}\" entity does not support the \"{action_id}\" config action. Valid config actions for {0} are: {1}",
                t.id(),
                known.join(", ")
            )),
            None => RecipeError::Action(format!("The \"{action_id}\" plugin does not exist.")),
        });
    }
    let names = matching_names(&storage, &types, &name).await?;
    let ctx = Ctx {
        site,
        inst: &inst,
        factory: &factory,
    };
    for n in names {
        ctx.apply(&short, &n, t.as_ref(), data).await?;
        // The validation of `applyAction()`: FullyValidatable config only.
        crate::validate::fully_validate(site, &inst, &registry, &n).await?;
    }
    Ok(())
}

/// `getConfigNamesMatchingExpression()`.
async fn matching_names(
    storage: &DatabaseStorage<'_>,
    types: &[ConfigEntityType],
    expression: &str,
) -> Result<Vec<String>> {
    if !expression.contains(".*") {
        return Ok(vec![expression.to_owned()]);
    }
    let Some(t) = entity_type_of(types, expression) else {
        return Err(RecipeError::Action(format!(
            "No installed config entity type uses the prefix in the expression '{expression}'. Either there is a typo in the expression or this recipe should install an additional module or depend on another recipe."
        )));
    };
    let prefix = t.config_prefix()?;
    let pattern = regex::escape(expression).replace("\\*", "[^.:?*<>\"'/\\\\]+");
    let re = regex::Regex::new(&format!("^{pattern}$")).map_err(|_| {
        RecipeError::Action(format!("The expression '{pattern}' could not be parsed."))
    })?;
    Ok(storage
        .list_all("", &format!("{prefix}."))
        .await?
        .into_iter()
        .filter(|n| re.is_match(n))
        .collect())
}

pub(crate) struct Ctx<'x, 's, 'c> {
    pub(crate) site: &'x Site<'c>,
    pub(crate) inst: &'x Installed,
    pub(crate) factory: &'x ConfigFactory<'s>,
}

/// PHP `(array) $value`.
pub(crate) fn to_list(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    }
}

pub(crate) fn text(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_php_compat::float_to_string(*f),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// PHP `(bool)`.
pub(crate) fn truthy(v: &Value) -> bool {
    !crate::recipe::php_empty(Some(v))
}

/// PHP `(int)` of a scalar.
pub(crate) fn to_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Bool(b) => i64::from(*b),
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => *f as i64,
        Value::String(s) => {
            let s = String::from_utf8_lossy(s);
            let t = s.trim_start();
            let end = t
                .char_indices()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
                .count();
            t[..end].parse().unwrap_or(0)
        }
        _ => 0,
    }
}

/// `var_export()` of a recipe value, for the permissions message.
fn var_export(v: &Value, indent: usize) -> String {
    match v {
        Value::Null => "NULL".into(),
        Value::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_php_compat::float_to_string(*f),
        Value::String(s) => format!(
            "'{}'",
            String::from_utf8_lossy(s)
                .replace('\\', "\\\\")
                .replace('\'', "\\'")
        ),
        Value::Array(a) => {
            let pad = " ".repeat(indent);
            let mut out = String::from("array (\n");
            for (k, v) in a.iter() {
                let key = match k {
                    ArrayKey::Int(i) => i.to_string(),
                    ArrayKey::Str(_) => format!("'{}'", rupal_installer::config::key_text(k)),
                };
                let inner = var_export(v, indent + 2);
                let sep = if matches!(v, Value::Array(_)) {
                    format!("\n{pad}  ")
                } else {
                    " ".into()
                };
                out.push_str(&format!("{pad}  {key} =>{sep}{inner},\n"));
            }
            out.push_str(&format!("{pad})"));
            out
        }
        _ => String::new(),
    }
}

impl Ctx<'_, '_, '_> {
    async fn apply(
        &self,
        action: &str,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
    ) -> Result<()> {
        match action {
            "simpleConfigUpdate" => self.simple_config_update(name, t, data).await,
            "create" | "createIfNotExists" => {
                let exists = if action == "create" {
                    Exists::ErrorIfExists
                } else {
                    Exists::ReturnEarlyIfExists
                };
                self.create(name, t, data, exists).await
            }
            "setProperties" => self.set_properties(name, t, data).await,
            "placeBlockInDefaultTheme" => self.place_block(name, t, data, "default").await,
            "placeBlockInAdminTheme" => self.place_block(name, t, data, "admin").await,
            a if a.starts_with("grantPermissionsForEach") => {
                self.permissions_per_bundle(name, t, a, data).await
            }
            "cloneAs" => self.clone_as(name, t, data).await,
            "createForEach" => {
                self.create_for_each(name, t, data, Exists::ErrorIfExists)
                    .await
            }
            "createForEachIfNotExists" => {
                self.create_for_each(name, t, data, Exists::ReturnEarlyIfExists)
                    .await
            }
            "addToAllBundles" => self.add_to_all_bundles(name, t, data).await,
            "addItemToToolbar" | "addItemsToToolbar" => {
                self.add_item_to_toolbar(name, t, action, data).await
            }
            "addNodeTypes" => self.add_moderation(name, t, action, "node", data).await,
            "addTaxonomyVocabularies" => {
                self.add_moderation(name, t, action, "taxonomy_term", data)
                    .await
            }
            "overrideMenuLinks" => self.override_menu_links(name, data).await,
            "addNavigationBlock" => self.add_navigation_block(name, data).await,
            _ => self.entity_method(name, t, action, data).await,
        }
    }

    pub(crate) fn require_type<'t>(
        &self,
        name: &str,
        t: Option<&'t ConfigEntityType>,
    ) -> Result<&'t ConfigEntityType> {
        t.ok_or_else(|| {
            RecipeError::Action(format!("Cannot determine a config entity type from {name}"))
        })
    }

    async fn simple_config_update(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
    ) -> Result<()> {
        if t.is_some() {
            return Err(RecipeError::Action("Using the simpleConfigUpdate config action on config entities is not supported. Use the setProperties action instead. See https://www.drupal.org/node/3515543".into()));
        }
        let mut config = self.factory.get_editable(name).await?;
        if config.is_new() {
            return Err(RecipeError::Action(format!(
                "Config {name} does not exist so can not be updated"
            )));
        }
        let Value::Array(values) = data else {
            return Err(RecipeError::Action(format!(
                "Config {name} can not be updated because $value is not an array"
            )));
        };
        for (k, v) in values.iter() {
            config.set(&rupal_installer::config::key_text(k), v.clone())?;
        }
        config.save().await?;
        Ok(())
    }

    pub(crate) async fn create(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
        exists: Exists,
    ) -> Result<()> {
        let Value::Array(values) = data else {
            return Err(RecipeError::Action(format!(
                "The value provided to create {name} must be an array"
            )));
        };
        let existing = match t {
            Some(t) => entity::load(self.factory, t, name).await?,
            None => None,
        };
        if exists.return_early(name, existing.is_some())? {
            return Ok(());
        }
        let t = self.require_type(name, t)?;
        let mut values = values.clone();
        let id_key = t.key("id").unwrap_or("id").to_owned();
        if !values.contains_key(id_key.as_str()) {
            values.insert(id_key.as_str(), Value::str(&entity::id_of(t, name)));
        }
        let mut e = ConfigEntity::create(t, values, &self.inst.langcode);
        entity::save(self.site, self.inst, self.factory, t, &mut e).await
    }

    pub(crate) async fn load(
        &self,
        name: &str,
        t: &ConfigEntityType,
    ) -> Result<Option<ConfigEntity>> {
        entity::load(self.factory, t, name).await
    }

    async fn set_properties(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
    ) -> Result<()> {
        let t = self.require_type(name, t)?;
        let Some(mut e) = self.load(name, t).await? else {
            return Err(RecipeError::Action(
                "Call to a member function getEntityType() on null".into(),
            ));
        };
        let Value::Array(values) = data else {
            return Err(RecipeError::Action(format!(
                "The setProperties config action on {name} needs an associative array"
            )));
        };
        let forbidden: Vec<&str> = [t.key("id"), t.key("uuid")].into_iter().flatten().collect();
        for (k, v) in values.iter() {
            let property = rupal_installer::config::key_text(k);
            if forbidden.contains(&property.as_str()) {
                return Err(RecipeError::Action(format!(
                    "Entity key '{property}' cannot be changed by the setProperties config action."
                )));
            }
            let parts: Vec<&str> = property.split('.').collect();
            let current = e.get(parts[0]).cloned();
            let new = if parts.len() > 1 {
                let mut base = match current {
                    None | Some(Value::Null) => PhpArray::new(),
                    Some(Value::Array(a)) => a,
                    Some(_) => {
                        return Err(RecipeError::Action(
                            "The setProperties config action can only set nested values on arrays."
                                .into(),
                        ));
                    }
                };
                set_nested(&mut base, &parts[1..], v.clone());
                Value::Array(base)
            } else {
                v.clone()
            };
            e.set(parts[0], new);
        }
        entity::save(self.site, self.inst, self.factory, t, &mut e).await
    }

    async fn permissions_per_bundle(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        action: &str,
        data: &Value,
    ) -> Result<()> {
        let role = match t {
            Some(t) if t.id() == "user_role" => self.load(name, t).await?.map(|r| (t, r)),
            _ => None,
        };
        let Some((t, mut role)) = role else {
            return Err(RecipeError::Action(format!(
                "Cannot determine role from {name}"
            )));
        };
        let (permissions, except): (Vec<Value>, Vec<String>) = match data {
            Value::String(_) => (vec![data.clone()], Vec::new()),
            Value::Array(a) if is_list(a) => (to_list(data), Vec::new()),
            Value::Array(a) => (
                a.get("permissions").map(to_list).unwrap_or_default(),
                a.get("except")
                    .map(to_list)
                    .unwrap_or_default()
                    .iter()
                    .map(text)
                    .collect(),
            ),
            _ => (Vec::new(), Vec::new()),
        };
        let all_match = permissions.iter().all(
            |p| matches!(p, Value::String(s) if String::from_utf8_lossy(s).contains("%bundle")),
        );
        if permissions.is_empty() || !all_match {
            return Err(RecipeError::Action(format!(
                "The permissions provided {} must be an array of strings that contain '%bundle'.",
                var_export(data, 0)
            )));
        }
        let camel = action.trim_start_matches("grantPermissionsForEach");
        let Some((_, _, prefix, _)) = BUNDLE_PERMISSIONS.iter().find(|(_, _, _, c)| *c == camel)
        else {
            return Err(RecipeError::Action(format!(
                "The \"{action}\" plugin does not exist."
            )));
        };
        let storage = self.factory.storage();
        for bundle_name in storage.list_all("", prefix).await? {
            let bundle = &bundle_name[prefix.len()..];
            if except.iter().any(|x| x == bundle) {
                continue;
            }
            for p in &permissions {
                grant(
                    &mut role,
                    &[Value::str(&text(p).replace("%bundle", bundle))],
                );
            }
        }
        entity::save(self.site, self.inst, self.factory, t, &mut role).await
    }

    async fn place_block(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
        which: &str,
    ) -> Result<()> {
        let Value::Array(values) = data else {
            return Err(RecipeError::Action(format!(
                "The value provided to place {name} must be an array"
            )));
        };
        let mut v = values.clone();
        let theme = match self.factory.get("system.theme").await?.get(which) {
            Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
            _ => String::new(),
        };
        v.insert("theme", Value::str(&theme));
        if let Some(Value::Array(regions)) = v.get("region").cloned() {
            let region = regions
                .get(ArrayKey::php(theme.as_bytes()))
                .cloned()
                .or_else(|| v.get("default_region").cloned().filter(|r| !matches!(r, Value::Null)))
                .ok_or_else(|| RecipeError::Action("Cannot determine which region to place this block into, because no default region was provided.".into()))?;
            v.insert("region", region);
        }
        if let Some(position) = v.get("position").cloned() {
            let region = v.get("region").map(text).unwrap_or_default();
            let mut weights: Vec<i64> = Vec::new();
            for n in self.factory.list_all("block.block.").await? {
                let c = self.factory.get(&n).await?;
                if c.get("theme").map(text).as_deref() == Some(theme.as_str())
                    && c.get("region").map(text).as_deref() == Some(region.as_str())
                {
                    weights.push(c.get("weight").map(to_int).unwrap_or(0));
                }
            }
            if !weights.is_empty() {
                weights.sort_unstable();
                let w = match text(&position).as_str() {
                    "first" => weights[0] - 1,
                    "last" => weights[weights.len() - 1] + 1,
                    other => {
                        return Err(RecipeError::Action(format!(
                            "Unhandled match case '{other}'"
                        )));
                    }
                };
                v.insert("weight", Value::Int(w));
            }
        }
        v.remove("position");
        v.remove("default_region");
        if !v.contains_key("weight") {
            v.insert("weight", Value::Int(0));
        }
        self.create(name, t, &Value::Array(v), Exists::ReturnEarlyIfExists)
            .await
    }

    async fn entity_method(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        action: &str,
        data: &Value,
    ) -> Result<()> {
        let t = self.require_type(name, t)?;
        let all = methods(t.id());
        let (method, pluralized) = match all.iter().find(|m| m.name == action) {
            Some(m) => (*m, false),
            None => match all.iter().find(|m| m.plural == Some(action)) {
                Some(m) => (*m, true),
                None => {
                    return Err(RecipeError::Action(format!(
                        "The \"{action}\" plugin does not exist."
                    )));
                }
            },
        };
        let Some(mut e) = self.load(name, t).await? else {
            return Err(RecipeError::Action(format!("Entity {name} does not exist")));
        };
        let plugin_id = format!("entity_method:{}:{action}", t.config_prefix()?);
        if pluralized {
            let Value::Array(values) = data else {
                return Err(RecipeError::Action(format!(
                    "The pluralized entity method config action '{plugin_id}' requires an array value in order to call {}::{}() multiple times",
                    t.class(),
                    method.method
                )));
            };
            for (_, v) in values.iter() {
                self.apply_single(&mut e, t, &method, &plugin_id, v).await?;
            }
        } else {
            self.apply_single(&mut e, t, &method, &plugin_id, data)
                .await?;
        }
        entity::save(self.site, self.inst, self.factory, t, &mut e).await
    }

    /// `EntityMethod::applySingle()`: the arguments, then the method.
    async fn apply_single(
        &self,
        e: &mut ConfigEntity,
        t: &ConfigEntityType,
        method: &Method,
        plugin_id: &str,
        value: &Value,
    ) -> Result<()> {
        let args: Vec<Option<Value>> = if !matches!(value, Value::Array(_))
            || method.params.len() == 1
        {
            if method.required != 1 && method.params.len() != 1 {
                return Err(RecipeError::Action(format!(
                    "Entity method config action '{plugin_id}' requires an array value. The number of parameters or required parameters for {}::{}() is not 1",
                    t.class(),
                    method.method
                )));
            }
            vec![Some(value.clone())]
        } else {
            let Value::Array(a) = value else {
                return Ok(());
            };
            if is_list(a) {
                a.iter().map(|(_, v)| Some(v.clone())).collect()
            } else {
                method.params.iter().map(|p| a.get(*p).cloned()).collect()
            }
        };
        let arg = |i: usize| args.get(i).cloned().flatten().unwrap_or(Value::Null);
        match method.method {
            "set" => {
                e.set(&text(&arg(0)), arg(1));
            }
            "enable" => {
                e.set("status", Value::Bool(true));
            }
            "disable" => {
                e.set("status", Value::Bool(false));
            }
            "setStatus" => {
                e.set("status", Value::Bool(truthy(&arg(0))));
            }
            "setThirdPartySetting" => {
                let mut tps = match e.get("third_party_settings") {
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                let module = text(&arg(0));
                let mut settings = match tps.get(ArrayKey::php(module.as_bytes())) {
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                settings.insert(ArrayKey::php(text(&arg(1)).as_bytes()), arg(2));
                tps.insert(ArrayKey::php(module.as_bytes()), Value::Array(settings));
                e.set("third_party_settings", Value::Array(tps));
            }
            "setLabel" => {
                e.set("label", arg(0));
            }
            "setDescription" => {
                e.set("description", arg(0));
            }
            "setTranslatable" => {
                e.set("translatable", arg(0));
            }
            "setRequired" => {
                e.set("required", arg(0));
            }
            "setSettings" => {
                let mut settings = match arg(0) {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                if let Some(Value::Array(old)) = e.get("settings") {
                    for (k, v) in old.iter() {
                        if !settings.contains_key(k.clone()) {
                            settings.insert(k.clone(), v.clone());
                        }
                    }
                }
                e.set("settings", Value::Array(settings));
            }
            "setDefaultValue" => {
                let value = self.normalize_default_value(e, arg(0)).await?;
                e.set("default_value", value);
            }
            "setComponent" => {
                let options = match arg(1) {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                self.set_component(e, t, &text(&arg(0)), options).await?;
            }
            "addImageEffect" => {
                let configuration = match arg(0) {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                crate::plugins::add_image_effect(e, configuration);
            }
            "setFilterConfig" => {
                let configuration = match arg(1) {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
                crate::plugins::set_filter_config(e, &text(&arg(0)), &configuration);
            }
            "removeComponent" => {
                let field = text(&arg(0));
                let key = ArrayKey::php(field.as_bytes());
                let mut hidden = match e.get("hidden") {
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                hidden.insert(key.clone(), Value::Bool(true));
                e.set("hidden", Value::Array(hidden));
                if let Some(Value::Array(content)) = e.get("content") {
                    let mut content = content.clone();
                    content.remove(key);
                    e.set("content", Value::Array(content));
                }
            }
            "setNewRevision" => {
                e.set("new_revision", arg(0));
            }
            "setDisplaySubmitted" => {
                e.set("display_submitted", arg(0));
            }
            "setPreviewMode" => {
                e.set("preview_mode", Value::Int(to_int(&arg(0))));
            }
            "grantPermission" => grant(e, &to_list(&arg(0))),
            "setFieldMap" => {
                e.set("field_map", arg(0));
            }
            "setRegion" => {
                e.set("region", arg(0));
            }
            "setWeight" => {
                let w = if t.id() == "block" {
                    Value::Int(to_int(&arg(0)))
                } else {
                    arg(0)
                };
                e.set("weight", w);
            }
            "setName" => {
                e.set("label", arg(0));
            }
            other => {
                return Err(RecipeError::NotPorted(format!(
                    "The '{other}' config action"
                )));
            }
        }
        Ok(())
    }
}

/// `Role::grantPermissions()`.
fn grant(role: &mut ConfigEntity, permissions: &[Value]) {
    if role.get("is_admin").is_some_and(truthy) {
        return;
    }
    let mut current = match role.get("permissions") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let have: Vec<String> = current.iter().map(|(_, v)| text(v)).collect();
    let mut added: Vec<String> = Vec::new();
    for p in permissions {
        let p = text(p);
        if !have.contains(&p) && !added.contains(&p) {
            added.push(p);
        }
    }
    // array_merge() renumbers.
    let mut out = PhpArray::new();
    for (_, v) in current.iter() {
        out.push(v.clone());
    }
    for p in added {
        out.push(Value::str(&p));
    }
    current = out;
    role.set("permissions", Value::Array(current));
}

/// `NestedArray::setValue()`.
fn set_nested(base: &mut PhpArray, parents: &[&str], value: Value) {
    let Some((first, rest)) = parents.split_first() else {
        return;
    };
    let key = ArrayKey::php(first.as_bytes());
    if rest.is_empty() {
        base.insert(key, value);
        return;
    }
    let mut child = match base.get(key.clone()) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    set_nested(&mut child, rest, value);
    base.insert(key, Value::Array(child));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_role_shorthands_follow_php() {
        let inst = Installed {
            modules: vec![
                "media".into(),
                "node".into(),
                "taxonomy".into(),
                "user".into(),
            ],
            ..Installed::default()
        };
        assert_eq!(
            shorthand_ids("user_role", &inst).join(", "),
            "cloneAs, createIfNotExists, create, setProperties, grantPermissionsForEachMediaType, grantPermissionsForEachNodeType, grantPermissionsForEachTaxonomyVocabulary, grantPermission, grantPermissions, set, setMultiple, enable, disable, setStatus, setThirdPartySetting, setThirdPartySettings"
        );
    }

    #[test]
    fn grant_appends_new_permissions() {
        let t = rupal_config::entity::core_config_entity_type("user_role").expect("user_role");
        let mut values = PhpArray::new();
        values.insert("id", Value::str("x"));
        let mut perms = PhpArray::new();
        perms.push(Value::str("b"));
        values.insert("permissions", Value::Array(perms));
        let mut role = ConfigEntity::from_values(&t, values);
        grant(
            &mut role,
            &[Value::str("b"), Value::str("a"), Value::str("a")],
        );
        assert_eq!(
            to_list(role.get("permissions").expect("permissions"))
                .iter()
                .map(text)
                .collect::<Vec<_>>(),
            ["b", "a"]
        );
    }
}
