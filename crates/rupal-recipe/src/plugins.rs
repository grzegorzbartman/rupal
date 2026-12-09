//! The config action plugins of core and its modules that revision 1
//! ports, and the `#[ActionMethod]` methods that need more than a property
//! write:
//!
//! - `EntityClone` (`cloneAs`), `CreateForEachBundle` (`createForEach`,
//!   `createForEachIfNotExists`, with its `%bundle`/`%label` replacement);
//! - field's `AddToAllBundles`, ckeditor5's `AddItemToToolbar`
//!   (`addItemToToolbar`, `addItemsToToolbar`), content_moderation's
//!   `AddModeration` (`addNodeTypes`, `addTaxonomyVocabularies`);
//! - `OverrideMenuLinks` and navigation's `AddNavigationBlock` (simple
//!   config);
//! - `EntityDisplayBase::setComponent()` (node displays),
//!   `ImageStyle::addImageEffect()`, `FilterFormat::setFilterConfig()` and
//!   `FieldConfigBase::setDefaultValue()` with a scalar.
//!
//! Each plugin keeps PHP's messages. The proof is the `rupal_actions` step of
//! `tests/fixtures/recipe_parity.sh` (PHP goldens).

use rupal_config::entity::{ConfigEntity, ConfigEntityType, strnatcasecmp};
use rupal_field::crud::{DisplayContext, EntityDisplay};
use rupal_installer::config::key_text;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::action::{Ctx, Exists, apply_action, text, to_int, truthy};
use crate::recipe::is_list;
use crate::{RecipeError, Result};

/// The bundle config prefix of a content entity type
/// (`getBundleConfigDependency()`, bundle info of bundle entity types).
pub(crate) fn bundle_prefix(entity_type: &str) -> Option<&'static str> {
    Some(match entity_type {
        "node" => "node.type.",
        "taxonomy_term" => "taxonomy.vocabulary.",
        "block_content" => "block_content.type.",
        "media" => "media.type.",
        "comment" => "comment.type.",
        "contact_message" => "contact.form.",
        "shortcut" => "shortcut.set.",
        _ => return None,
    })
}

fn action_err(message: String) -> RecipeError {
    RecipeError::Action(message)
}

/// `CreateForEachBundle::replacePlaceholders()`: `%bundle` and `%label` in
/// strings, `%bundle` in string keys. A string key is unset and set again
/// (it moves to the end); the replaced value of an integer key is dropped
/// (PHP only assigns it back for string keys).
fn replace_placeholders(data: &Value, bundle: &str, label: &str) -> Value {
    match data {
        Value::String(s) => Value::str(
            &String::from_utf8_lossy(s)
                .replace("%bundle", bundle)
                .replace("%label", label),
        ),
        Value::Array(a) => {
            let mut out = a.clone();
            for (k, v) in a.iter() {
                if matches!(k, ArrayKey::Str(_)) {
                    let value = replace_placeholders(v, bundle, label);
                    let new_key = key_text(k).replace("%bundle", bundle);
                    out.remove(k.clone());
                    out.insert(ArrayKey::php(new_key.as_bytes()), value);
                }
            }
            Value::Array(out)
        }
        other => other.clone(),
    }
}

/// PHP `array_splice($items, $offset, $length, $item)`.
fn splice(items: &mut Vec<Value>, offset: i64, remove: bool, item: Value) {
    let len = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let start = if offset < 0 {
        (len + offset).max(0)
    } else {
        offset.min(len)
    };
    let start = usize::try_from(start).unwrap_or(0);
    if remove && start < items.len() {
        items.remove(start);
    }
    items.insert(start, item);
}

/// `ImageEffectBase::defaultConfiguration()` of the core effects.
fn image_effect_defaults(id: &str) -> PhpArray {
    let mut d = PhpArray::new();
    match id {
        "image_resize" | "image_scale" | "image_crop" | "image_scale_and_crop" => {
            d.insert("width", Value::Null);
            d.insert("height", Value::Null);
            match id {
                "image_scale" => {
                    d.insert("upscale", Value::Bool(false));
                }
                "image_crop" | "image_scale_and_crop" => {
                    d.insert("anchor", Value::str("center-center"));
                }
                _ => {}
            }
        }
        "image_rotate" => {
            d.insert("degrees", Value::Int(0));
            d.insert("bgcolor", Value::Null);
            d.insert("random", Value::Bool(false));
        }
        "image_convert" | "image_convert_avif" => {
            d.insert("extension", Value::Null);
        }
        _ => {}
    }
    d
}

/// `ImageStyle::addImageEffect($configuration)`: a new UUID, the effect
/// appended to the collection; its configuration as the plugin's
/// `getConfiguration()` stores it (`data` + `defaultConfiguration()`).
pub(crate) fn add_image_effect(e: &mut ConfigEntity, configuration: PhpArray) {
    let uuid = rupal_component::uuid::generate();
    let id = configuration.get("id").map(text).unwrap_or_default();
    let data = match configuration.get("data") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut merged = data;
    for (k, v) in image_effect_defaults(&id).iter() {
        if !merged.contains_key(k.clone()) {
            merged.insert(k.clone(), v.clone());
        }
    }
    let mut effect = PhpArray::new();
    effect.insert("uuid", Value::str(&uuid));
    effect.insert("id", Value::str(&id));
    effect.insert(
        "weight",
        configuration
            .get("weight")
            .cloned()
            .unwrap_or(Value::str("")),
    );
    effect.insert("data", Value::Array(merged));
    let mut effects = match e.get("effects") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    effects.insert(ArrayKey::php(uuid.as_bytes()), Value::Array(effect));
    e.set("effects", Value::Array(effects));
}

/// A core filter plugin definition: provider, weight, settings
/// (`#[Filter]` attributes; `status` defaults to FALSE).
fn filter_definition(id: &str) -> Option<(&'static str, i64, PhpArray)> {
    let mut settings = PhpArray::new();
    let (provider, weight) = match id {
        "filter_url" => {
            settings.insert("filter_url_length", Value::Int(72));
            ("filter", 0)
        }
        "filter_html" => {
            settings.insert("allowed_html", Value::str("<a href hreflang> <blockquote cite> <cite> <code> <dd> <dl> <dt> <em> <h2 id='jump-*'> <h3 id> <h4 id> <h5 id> <h6 id> <li> <ol start type='1 A I'> <strong> <ul type>"));
            settings.insert("filter_html_help", Value::Bool(true));
            settings.insert("filter_html_nofollow", Value::Bool(false));
            ("filter", -10)
        }
        "filter_html_escape" | "filter_null" => ("filter", -10),
        "filter_html_image_secure" => ("filter", 9),
        "filter_htmlcorrector" => ("filter", 10),
        "filter_image_lazy_load" => ("filter", 15),
        "filter_autop" | "filter_caption" | "filter_align" | "entity_links" => ("filter", 0),
        "editor_file_reference" => ("editor", 0),
        "media_embed" => {
            settings.insert("default_view_mode", Value::str("default"));
            settings.insert("allowed_view_modes", Value::Array(PhpArray::new()));
            settings.insert("allowed_media_types", Value::Array(PhpArray::new()));
            ("media", 100)
        }
        _ => return None,
    };
    Some((provider, weight, settings))
}

/// `NestedArray::mergeDeep()` of two arrays.
fn merge_deep(base: &PhpArray, over: &PhpArray) -> PhpArray {
    let mut out = base.clone();
    for (k, v) in over.iter() {
        match (k, out.get(k.clone()), v) {
            (ArrayKey::Int(_), _, _) => {
                out.push(v.clone());
            }
            (_, Some(Value::Array(a)), Value::Array(b)) => {
                let merged = merge_deep(a, b);
                out.insert(k.clone(), Value::Array(merged));
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// `FilterFormat::setFilterConfig($instance_id, $configuration)` and the
/// `preSave()` that follows: the filter's configuration is the plugin's
/// `getConfiguration()` (definition merged with the given configuration),
/// removed when it equals `defaultConfiguration()`; the filters are sorted
/// by key.
pub(crate) fn set_filter_config(e: &mut ConfigEntity, instance_id: &str, configuration: &PhpArray) {
    let mut filters = match e.get("filters") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let key = ArrayKey::php(instance_id.as_bytes());
    match filter_definition(instance_id) {
        Some((provider, weight, settings)) => {
            let mut definition = PhpArray::new();
            definition.insert("status", Value::Bool(false));
            definition.insert("weight", Value::Int(weight));
            definition.insert("settings", Value::Array(settings.clone()));
            let merged = merge_deep(&definition, configuration);
            let status = merged.get("status").is_some_and(truthy);
            let w = merged.get("weight").map_or(weight, to_int);
            let s = match merged.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let mut config = PhpArray::new();
            config.insert("id", Value::str(instance_id));
            config.insert("provider", Value::str(provider));
            config.insert("status", Value::Bool(status));
            config.insert("weight", Value::Int(w));
            config.insert("settings", Value::Array(s.clone()));
            if !status && w == weight && s == settings {
                filters.remove(key);
            } else {
                filters.insert(key, Value::Array(config));
            }
        }
        // A filter Rupal does not know: the configuration as given, with
        // its id (`$config['id'] ??= $filter`).
        None => {
            let mut config = configuration.clone();
            if !config.contains_key("id") {
                config.insert("id", Value::str(instance_id));
            }
            filters.insert(key, Value::Array(config));
        }
    }
    let mut items: Vec<(ArrayKey, Value)> = filters.iter().cloned().collect();
    items.sort_by_key(|(k, _)| k.to_php_string());
    e.set("filters", Value::Array(items.into_iter().collect()));
}

impl Ctx<'_, '_, '_> {
    /// `EntityClone::apply()`.
    pub(crate) async fn clone_as(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
    ) -> Result<()> {
        let value = match data {
            Value::Array(a) => a.clone(),
            other => {
                let mut a = PhpArray::new();
                a.insert("id", other.clone());
                a
            }
        };
        let fail_if_exists = value.get("fail_if_exists").is_some_and(truthy);
        let original = match t {
            Some(t) => self.load(name, t).await?.map(|e| (t, e)),
            None => None,
        };
        let Some((t, original)) = original else {
            return Err(action_err(format!(
                "Cannot clone '{name}' because it does not exist."
            )));
        };
        let original_id = original.id(t).unwrap_or_default();
        let original_parts: Vec<&str> = original_id.split('.').collect();
        let clone_id: Vec<String> = value
            .get("id")
            .map(text)
            .unwrap_or_default()
            .split('.')
            .enumerate()
            .map(|(i, part)| {
                if part == "%" {
                    original_parts
                        .get(i)
                        .copied()
                        .unwrap_or_default()
                        .to_owned()
                } else {
                    part.to_owned()
                }
            })
            .collect();
        let clone_id = clone_id.join(".");
        // createDuplicate(): a new UUID; set() of the ID (a display also
        // takes its entity type, bundle and mode from it).
        let mut clone = ConfigEntity::from_values(t, original.values().clone());
        clone.set("uuid", Value::str(&rupal_component::uuid::generate()));
        if matches!(t.id(), "entity_view_display" | "entity_form_display") {
            let parts: Vec<&str> = clone_id.split('.').collect();
            let [entity_type, bundle, mode] = parts[..] else {
                return Err(action_err(format!(
                    "'{clone_id}' is not a valid entity display ID."
                )));
            };
            clone.set("targetEntityType", Value::str(entity_type));
            clone.set("bundle", Value::str(bundle));
            clone.set("mode", Value::str(mode));
        }
        clone.set(t.key("id").unwrap_or("id"), Value::str(&clone_id));
        let values = clone.to_array(t)?;
        let clone_name = format!("{}.{clone_id}", t.config_prefix()?);
        let action = if fail_if_exists {
            "entity_create:create"
        } else {
            "entity_create:createIfNotExists"
        };
        Box::pin(apply_action(
            self.site,
            action,
            &clone_name,
            &Value::Array(values),
        ))
        .await
    }

    /// `CreateForEachBundle::apply()`.
    pub(crate) async fn create_for_each(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
        exists: Exists,
    ) -> Result<()> {
        let t = self.require_type(name, t)?;
        let Some(bundle) = self.load(name, t).await? else {
            return Err(action_err(format!("Entity {name} does not exist")));
        };
        if !matches!(data, Value::Array(_)) {
            return Err(action_err(format!(
                "The value provided to create entities for each {name} must be an array"
            )));
        }
        let id = bundle.id(t).unwrap_or_default();
        let label = t
            .key("label")
            .and_then(|k| bundle.get(k))
            .map(text)
            .unwrap_or_default();
        let action = match exists {
            Exists::ErrorIfExists => "entity_create:create",
            Exists::ReturnEarlyIfExists => "entity_create:createIfNotExists",
        };
        if let Value::Array(values) = replace_placeholders(data, &id, &label) {
            for (k, v) in values.iter() {
                Box::pin(apply_action(self.site, action, &key_text(k), v)).await?;
            }
        }
        Ok(())
    }

    /// The bundles of a content entity type (`getBundleInfo()` keys).
    async fn bundles(&self, entity_type: &str) -> Result<Vec<String>> {
        Ok(match bundle_prefix(entity_type) {
            Some(prefix) => self
                .factory
                .storage()
                .list_all("", prefix)
                .await?
                .into_iter()
                .map(|n| n[prefix.len()..].to_owned())
                .collect(),
            None => vec![entity_type.to_owned()],
        })
    }

    /// `AddToAllBundles::apply()`.
    pub(crate) async fn add_to_all_bundles(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        data: &Value,
    ) -> Result<()> {
        let Value::Array(value) = data else {
            return Err(action_err(format!(
                "The addToAllBundles config action on {name} needs an array"
            )));
        };
        let t = self.require_type(name, t)?;
        let Some(storage) = self.load(name, t).await? else {
            return Err(action_err(format!("Entity {name} does not exist")));
        };
        let entity_type = storage.get("entity_type").map(text).unwrap_or_default();
        let field_name = storage.get("field_name").map(text).unwrap_or_default();
        let field_type = crate::entity::entity_types(self.inst)
            .into_iter()
            .find(|x| x.id() == "field_config")
            .ok_or_else(|| action_err("The field_config entity type is missing".into()))?;
        let existing: Vec<String> = self
            .factory
            .storage()
            .list_all("", &format!("field.field.{entity_type}."))
            .await?
            .into_iter()
            .filter(|n| n.rsplit('.').next() == Some(field_name.as_str()))
            .map(|n| n["field.field.".len()..].to_owned())
            .collect();
        for bundle in self.bundles(&entity_type).await? {
            let id = format!("{entity_type}.{bundle}.{field_name}");
            if existing.contains(&id) {
                if value.get("fail_if_exists").is_some_and(truthy) {
                    return Err(action_err(format!("Field {id} already exists.")));
                }
                continue;
            }
            let label = match value.get("label") {
                None | Some(Value::Null) => {
                    return Err(action_err(format!(
                        "The `label` property must be set for {id}."
                    )));
                }
                Some(l) => l.clone(),
            };
            let mut values = PhpArray::new();
            values.insert("id", Value::str(&id));
            values.insert("label", label);
            values.insert("bundle", Value::str(&bundle));
            values.insert(
                "description",
                match value.get("description") {
                    None | Some(Value::Null) => Value::str(""),
                    Some(d) => d.clone(),
                },
            );
            values.insert("field_name", Value::str(&field_name));
            values.insert("entity_type", Value::str(&entity_type));
            let mut field = ConfigEntity::create(&field_type, values, &self.inst.langcode);
            crate::entity::save(self.site, self.inst, self.factory, &field_type, &mut field)
                .await?;
        }
        Ok(())
    }

    /// `AddItemToToolbar::apply()` (`editor:addItemToToolbar` and its
    /// pluralized alias `editor:addItemsToToolbar`).
    pub(crate) async fn add_item_to_toolbar(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        action: &str,
        data: &Value,
    ) -> Result<()> {
        let plugin_id = format!("editor:{action}");
        let items: Vec<Value> = match data {
            Value::String(_) => vec![data.clone()],
            Value::Array(a) if !is_list(a) => vec![data.clone()],
            Value::Array(a) if !a.is_empty() => a.iter().map(|(_, v)| v.clone()).collect(),
            _ => {
                return Err(action_err(format!(
                    "The {plugin_id} config action requires one or more toolbar items."
                )));
            }
        };
        let t = self.require_type(name, t)?;
        let Some(mut editor) = self.load(name, t).await? else {
            return Err(action_err(format!("Entity {name} does not exist")));
        };
        if editor.get("editor").map(text).as_deref() != Some("ckeditor5") {
            return Err(action_err(format!(
                "The {plugin_id} config action only works with editors that use CKEditor 5."
            )));
        }
        let definitions = rupal_module_ckeditor5::definitions::definitions(&self.inst.modules)
            .map_err(RecipeError::Data)?;
        let mut changed = false;
        for item in items {
            let item = match item {
                Value::String(s) => {
                    let mut a = PhpArray::new();
                    a.insert("item_name", Value::String(s));
                    a
                }
                Value::Array(a) => a,
                _ => {
                    return Err(action_err(format!(
                        "The {plugin_id} config action requires each toolbar item to be a string or an array of options."
                    )));
                }
            };
            changed = toolbar_single(&mut editor, &item, &plugin_id, &definitions)? || changed;
        }
        if changed {
            crate::entity::save(self.site, self.inst, self.factory, t, &mut editor).await?;
        }
        Ok(())
    }

    /// `AddModeration::apply()`.
    pub(crate) async fn add_moderation(
        &self,
        name: &str,
        t: Option<&ConfigEntityType>,
        action: &str,
        target: &str,
        data: &Value,
    ) -> Result<()> {
        let t = self.require_type(name, t)?;
        let Some(mut workflow) = self.load(name, t).await? else {
            return Err(action_err(format!("Entity {name} does not exist")));
        };
        if workflow.get("type").map(text).as_deref() != Some("content_moderation") {
            return Err(action_err(format!(
                "The workflow:{action} config action only works with Content Moderation workflows."
            )));
        }
        let bundles: Vec<String> = match data {
            Value::String(s) if s.as_slice() == b"*" => self.bundles(target).await?,
            Value::Array(a) => a.iter().map(|(_, v)| text(v)).collect(),
            _ => {
                return Err(action_err(format!(
                    "The workflow:{action} config action needs '*' or a list of bundles."
                )));
            }
        };
        let mut settings = match workflow.get("type_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut entity_types = match settings.get("entity_types") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        for bundle in bundles {
            // addEntityTypeAndBundle(): unless it applies already; natsort()
            // + array_values().
            let mut list: Vec<String> = match entity_types.get(target) {
                Some(Value::Array(a)) => a.iter().map(|(_, v)| text(v)).collect(),
                _ => Vec::new(),
            };
            if list.contains(&bundle) {
                continue;
            }
            list.push(bundle);
            list.sort_by(|a, b| strnatcasecmp(a.as_bytes(), b.as_bytes()));
            let mut values = PhpArray::new();
            for b in list {
                values.push(Value::str(&b));
            }
            entity_types.insert(target, Value::Array(values));
        }
        settings.insert("entity_types", Value::Array(entity_types));
        workflow.set("type_settings", Value::Array(settings));
        crate::entity::save(self.site, self.inst, self.factory, t, &mut workflow).await
    }

    /// `OverrideMenuLinks::apply()`: the menu links are rebuilt first, then
    /// each override is `StaticMenuLinkOverrides::saveOverride()` of the
    /// given values on top of the link's definition (the `menu_tree` row).
    pub(crate) async fn override_menu_links(&self, name: &str, data: &Value) -> Result<()> {
        if name != "core.menu.static_menu_link_overrides" {
            return Err(action_err("This config action can only be used on the core.menu.static_menu_link_overrides config object.".into()));
        }
        if let Some(rebuild) = &self.site.rebuild_menu {
            rebuild().await.map_err(RecipeError::Data)?;
        }
        let Value::Array(value) = data else {
            return Err(action_err(
                "The overrideMenuLinks config action needs an array".into(),
            ));
        };
        for (k, definition) in value.iter() {
            let link_id = key_text(k);
            // encodeId(): strtr('.' => '__', '__' => '___').
            let encoded = link_id
                .replace("__", "\u{0}")
                .replace('.', "__")
                .replace('\u{0}', "___");
            let mut config = self.factory.get_editable(name).await?;
            let mut all = match config.get("definitions") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let key = ArrayKey::php(encoded.as_bytes());
            let Value::Array(given) = definition else {
                // NULL: deleteOverride().
                if all.contains_key(key.clone()) {
                    all.remove(key);
                    config.set("definitions", Value::Array(all))?;
                    config.save().await?;
                }
                continue;
            };
            let Some(row) = menu_link_definition(self.site.conn, &link_id).await? else {
                // PHP logs "The @link_id menu link was not overridden
                // because it does not exist." to the menu channel.
                continue;
            };
            let mut merged = given.clone();
            for (k, v) in row.iter() {
                if !merged.contains_key(k.clone()) {
                    merged.insert(k.clone(), v.clone());
                }
            }
            let get = |k: &str| merged.get(k).cloned().unwrap_or(Value::Null);
            let mut out = PhpArray::new();
            out.insert("menu_name", Value::str(&text(&get("menu_name"))));
            out.insert("parent", Value::str(&text(&get("parent"))));
            out.insert("weight", Value::Int(to_int(&get("weight"))));
            out.insert("expanded", Value::Bool(truthy(&get("expanded"))));
            out.insert("enabled", Value::Bool(truthy(&get("enabled"))));
            if let Some(Value::Array(old)) = all.get(key.clone()) {
                for (k, v) in old.iter() {
                    if !out.contains_key(k.clone()) {
                        out.insert(k.clone(), v.clone());
                    }
                }
            }
            all.insert(key, Value::Array(out));
            config.set("definitions", Value::Array(all))?;
            config.save().await?;
        }
        Ok(())
    }

    /// `AddNavigationBlock::apply()`: a new component in the first section
    /// of `navigation.block_layout` (`Section::insertComponent()`, or
    /// `appendComponent()` past the end), region `content`.
    pub(crate) async fn add_navigation_block(&self, name: &str, data: &Value) -> Result<()> {
        if name != "navigation.block_layout" {
            return Err(action_err(
                "addNavigationBlock can only be executed for the navigation.block_layout config."
                    .into(),
            ));
        }
        let value = match data {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut config = self.factory.get_editable(name).await?;
        let mut sections = match config.get("sections") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let Some(Value::Array(mut section)) = sections.get(0).cloned() else {
            return Err(action_err(
                "Unable to load Navigation Layout storage.".into(),
            ));
        };
        let region = "content";
        let delta = value.get("delta").map_or(0, to_int);
        let uuid = rupal_component::uuid::generate();
        let mut components = match section.get("components") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let weight_of = |c: &Value| match c {
            Value::Array(a) => a.get("weight").map_or(0, to_int),
            _ => 0,
        };
        // getComponentsByRegion(): uasort() by weight (stable).
        let mut in_region: Vec<(ArrayKey, i64)> = components
            .iter()
            .filter(|(_, c)| {
                matches!(c, Value::Array(a) if a.get("region").map(text).as_deref() == Some(region))
            })
            .map(|(k, c)| (k.clone(), weight_of(c)))
            .collect();
        in_region.sort_by_key(|(_, w)| *w);
        let count = i64::try_from(in_region.len()).unwrap_or(i64::MAX);
        let weight = if delta >= count || delta < 0 {
            // appendComponent(): the next highest weight.
            in_region.iter().map(|(_, w)| *w).max().map_or(0, |m| m + 1)
        } else {
            let start = usize::try_from(delta).unwrap_or(0);
            let mut w = in_region[start].1;
            let first = w;
            for (k, _) in &in_region[start..] {
                w += 1;
                if let Some(Value::Array(c)) = components.get_mut(k.clone()) {
                    c.insert("weight", Value::Int(w));
                }
            }
            first
        };
        let mut component = PhpArray::new();
        component.insert("uuid", Value::str(&uuid));
        component.insert("region", Value::str(region));
        component.insert(
            "configuration",
            value
                .get("configuration")
                .cloned()
                .unwrap_or(Value::Array(PhpArray::new())),
        );
        component.insert("weight", Value::Int(weight));
        component.insert(
            "additional",
            value
                .get("additional")
                .cloned()
                .unwrap_or(Value::Array(PhpArray::new())),
        );
        components.insert(ArrayKey::php(uuid.as_bytes()), Value::Array(component));
        section.insert("components", Value::Array(components));
        if !section.contains_key("third_party_settings") {
            section.insert("third_party_settings", Value::Array(PhpArray::new()));
        }
        sections.insert(0, Value::Array(section));
        config.set("sections", Value::Array(sections))?;
        config.save().await?;
        Ok(())
    }

    /// `EntityDisplayBase::setComponent($name, $options)` on a node display
    /// (with `init()`, `preSave()` and `calculateDependencies()` of
    /// `rupal_field::crud::EntityDisplay`).
    pub(crate) async fn set_component(
        &self,
        e: &mut ConfigEntity,
        t: &ConfigEntityType,
        name: &str,
        options: PhpArray,
    ) -> Result<()> {
        let display = self.display(e, t).await?;
        let mut display = display;
        display.set_component(name, options);
        for (k, v) in display.to_config().iter() {
            e.set(&key_text(k), v.clone());
        }
        Ok(())
    }

    /// The `rupal_field::crud::EntityDisplay` of a node display entity.
    pub(crate) async fn display(
        &self,
        e: &ConfigEntity,
        t: &ConfigEntityType,
    ) -> Result<EntityDisplay> {
        let entity_type = e.get("targetEntityType").map(text).unwrap_or_default();
        if entity_type != "node" {
            return Err(RecipeError::NotPorted(format!(
                "The 'setComponent' config action on a {entity_type} display"
            )));
        }
        let context = if t.id() == "entity_form_display" {
            DisplayContext::Form
        } else {
            DisplayContext::View
        };
        let bundle = e.get("bundle").map(text).unwrap_or_default();
        let mode = e.get("mode").map(text).unwrap_or_default();
        let fields = rupal_module_node::node_type::bundle_config_fields(self.site.conn, &bundle)
            .await
            .map_err(|err| RecipeError::Data(err.to_string()))?;
        let mut spec = rupal_module_node::node_type::display_spec(
            context,
            &bundle,
            &mode,
            fields,
            &self.inst.langcode,
        );
        let mode_prefix = match context {
            DisplayContext::Form => "core.entity_form_mode.node.",
            DisplayContext::View => "core.entity_view_mode.node.",
        };
        let mode_config = format!("{mode_prefix}{mode}");
        if mode != "default"
            && self
                .factory
                .storage()
                .read("", &mode_config)
                .await?
                .is_some()
        {
            spec.mode_config = Some(mode_config);
        }
        Ok(EntityDisplay::from_values(spec, Some(e.values().clone())))
    }

    /// `FieldConfigBase::setDefaultValue()`: `normalizeValue()` with the
    /// main property of the field type.
    pub(crate) async fn normalize_default_value(
        &self,
        e: &ConfigEntity,
        value: Value,
    ) -> Result<Value> {
        Ok(match value {
            Value::Null => Value::Array(PhpArray::new()),
            Value::Array(a) => {
                if a.iter()
                    .next()
                    .is_some_and(|(k, _)| matches!(k, ArrayKey::Str(_)))
                {
                    let mut l = PhpArray::new();
                    l.push(Value::Array(a));
                    Value::Array(l)
                } else {
                    Value::Array(a)
                }
            }
            scalar => {
                let field_type = e.get("field_type").map(text).unwrap_or_default();
                let Some(main) =
                    rupal_entity::field_type::field_type(&field_type).and_then(|f| f.main_property)
                else {
                    return Err(action_err(
                        "A main property is required when normalizing scalar field values.".into(),
                    ));
                };
                let mut item = PhpArray::new();
                item.insert(main, scalar);
                let mut l = PhpArray::new();
                l.push(Value::Array(item));
                Value::Array(l)
            }
        })
    }
}

/// `AddItemToToolbar::applySingle()`: whether the toolbar changed.
fn toolbar_single(
    editor: &mut ConfigEntity,
    value: &PhpArray,
    plugin_id: &str,
    definitions: &[rupal_module_ckeditor5::definitions::Ckeditor5PluginDefinition],
) -> Result<bool> {
    let Some(Value::String(item_name)) = value.get("item_name") else {
        return Err(action_err(format!(
            "The {plugin_id} config action requires each toolbar item to define an 'item_name' string."
        )));
    };
    let item_name = String::from_utf8_lossy(item_name).into_owned();
    let replace = value.get("replace").is_some_and(truthy);
    let allow_duplicate = value.get("allow_duplicate").is_some_and(truthy);
    let mut settings = match editor.get("settings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut toolbar = match settings.get("toolbar") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut items: Vec<Value> = match toolbar.get("items") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| v.clone()).collect(),
        _ => Vec::new(),
    };
    if items.iter().any(|i| text(i) == item_name) && !allow_duplicate && item_name != "|" {
        return Ok(false);
    }
    match value.get("position") {
        Some(Value::Int(p)) => splice(&mut items, *p, replace, Value::str(&item_name)),
        _ => items.push(Value::str(&item_name)),
    }
    let mut list = PhpArray::new();
    for i in items {
        list.push(i);
    }
    toolbar.insert("items", Value::Array(list));
    settings.insert("toolbar", Value::Array(toolbar));
    if item_name != "|" {
        let mut plugins = match settings.get("plugins") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        if let Some(def) = definitions
            .iter()
            .find(|d| d.toolbar_items.contains(&item_name))
            && !plugins.contains_key(def.id.as_str())
            && let Some(defaults) =
                rupal_module_ckeditor5::manager::default_configuration(&def.class)
        {
            plugins.insert(def.id.as_str(), Value::Array(defaults));
        }
        settings.insert("plugins", Value::Array(plugins));
    }
    editor.set("settings", Value::Array(settings));
    Ok(true)
}

/// `MenuLinkManager::getDefinition()` of the overridable keys: the
/// `menu_tree` row's `menu_name`, `parent`, `enabled`, `expanded`, `weight`.
async fn menu_link_definition(
    conn: &rupal_database::Connection,
    id: &str,
) -> Result<Option<PhpArray>> {
    let rows = conn
        .fetch_all(
            "SELECT [menu_name], [parent], [enabled], [expanded], [weight] FROM {menu_tree} WHERE [id] = :id",
            &rupal_database::args![":id" => id],
        )
        .await?;
    Ok(rows.into_iter().next().map(|row| {
        let mut out = PhpArray::new();
        for k in ["menu_name", "parent", "enabled", "expanded", "weight"] {
            let v = match row.get(k) {
                Some(rupal_database::Value::Int(i)) => Value::Int(*i),
                Some(rupal_database::Value::Str(s)) => Value::str(s),
                Some(rupal_database::Value::Bytes(b)) => Value::String(b.clone()),
                _ => Value::Null,
            };
            out.insert(k, v);
        }
        out
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_move_string_keys_and_skip_list_items() {
        let mut inner = PhpArray::new();
        inner.push(Value::str("create %bundle content"));
        let mut a = PhpArray::new();
        a.insert("user.role.%bundle_author", Value::str("%label"));
        a.push(Value::str("%bundle"));
        a.insert("list", Value::Array(inner));
        let Value::Array(out) = replace_placeholders(&Value::Array(a), "page", "Basic page") else {
            panic!("array");
        };
        let keys: Vec<String> = out.iter().map(|(k, _)| key_text(k)).collect();
        assert_eq!(keys, ["0", "user.role.page_author", "list"]);
        assert_eq!(out.get(0), Some(&Value::str("%bundle")));
        assert_eq!(
            out.get("user.role.page_author"),
            Some(&Value::str("Basic page"))
        );
        let Some(Value::Array(list)) = out.get("list") else {
            panic!("list");
        };
        assert_eq!(list.get(0), Some(&Value::str("create %bundle content")));
    }

    #[test]
    fn splice_follows_php() {
        let mut items = vec![Value::str("a"), Value::str("b")];
        splice(&mut items, 1, false, Value::str("x"));
        splice(&mut items, 9, false, Value::str("z"));
        splice(&mut items, -1, true, Value::str("y"));
        assert_eq!(
            items.iter().map(text).collect::<Vec<_>>(),
            ["a", "x", "b", "y"]
        );
    }
}
