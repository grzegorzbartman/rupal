//! `ContentLanguageSettingsForm` (`language.content_settings_page`,
//! `/admin/config/regional/content-language`): the "Custom language settings" checkboxes of the content entity types
//! with a `langcode` key, and per entity type a table of its bundles with
//! the bundle's `language_configuration` (default language, "Show language
//! selector on create and edit pages"). The submit saves the
//! `language.content_settings.<type>.<bundle>` config entity of every bundle
//! (`ContentLanguageSettings::loadByEntityTypeBundle()`), with
//! `language_alterable` off for the unchecked entity types.
//!
//! content_translation adds its translation settings through the typed
//! alter [`FormLanguageContentSettingsFormAlter`]; the facts it needs (field
//! definitions of every bundle, the stored field configs, moderated bundles)
//! are loaded here, before the build ([`ContentLanguageSettingsForm`] is the
//! form object of the alter and of its async `#validate`/`#submit`
//! handlers).
//!
//! The per entity type table is the theme hook
//! `language_content_settings_table` with Rupal's template
//! (`language-content-settings-table.html.jinja`); its preprocess
//! ([`preprocess_table`]) builds the rows of PHP's two preprocesses
//! (`LanguageThemeHooks` and `ContentTranslationThemeHooks`): bundle rows,
//! field rows and column rows.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Connection;
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

rupal_form::declare_form_alter! {
    /// `hook_form_language_content_settings_form_alter()`. The form object is
    /// [`ContentLanguageSettingsForm`] (`args.form_object::<ContentLanguageSettingsForm>()`).
    pub struct FormLanguageContentSettingsFormAlter: "form_language_content_settings_form_alter";
}

/// The name of the table preprocess (`initial preprocess` of the theme hook).
pub const PREPROCESS_TABLE: &str =
    "Drupal\\language\\Hook\\LanguageThemeHooks:preprocessLanguageContentSettingsTable";

/// One field of a bundle (`getFieldDefinitions()`), with the stored config
/// that `getConfig($bundle)` loads (`field.field.*` or
/// `core.base_field_override.*`; `None`: a base field without override).
#[derive(Debug, Clone)]
pub struct FieldFacts {
    /// The definition (base field, override or configurable field).
    pub def: FieldDefinition,
    /// The stored config entity of the field on the bundle.
    pub config: Option<PhpArray>,
}

/// One bundle of an entity type (`getBundleInfo()`).
#[derive(Debug, Clone)]
pub struct BundleFacts {
    /// The bundle ID.
    pub id: String,
    /// The bundle label.
    pub label: String,
    /// The stored `language.content_settings.<type>.<bundle>` data.
    pub settings: Option<PhpArray>,
    /// The field definitions of the bundle, in PHP order.
    pub fields: Vec<FieldFacts>,
    /// A content moderation workflow moderates the bundle
    /// (`ModerationInformation::shouldModerateEntitiesOfBundle()`).
    pub moderated: bool,
}

/// One content entity type with a `langcode` key and bundles.
#[derive(Debug, Clone)]
pub struct EntityTypeFacts {
    /// The entity type ID.
    pub id: String,
    /// `getLabel()`.
    pub label: String,
    /// `getBundleLabel()`.
    pub bundle_label: String,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// The entity type has a `canonical` link template (content
    /// translation's overview link template is derived from it).
    pub canonical: bool,
    /// The bundle entity type (`None`: the bundle is the entity type).
    pub bundle_entity_type: Option<String>,
    /// The module that provides the entity type.
    pub provider: String,
    /// The bundles in `getBundleInfo()` order.
    pub bundles: Vec<BundleFacts>,
}

impl EntityTypeFacts {
    /// `ContentEntityType::getBundleConfigDependency($bundle)`.
    #[must_use]
    pub fn bundle_config_dependency(&self, bundle: &str) -> (&'static str, String) {
        match bundle_config_prefix(&self.id) {
            Some((prefix, _)) if self.bundle_entity_type.is_some() => {
                ("config", format!("{prefix}{bundle}"))
            }
            _ => ("module", self.provider.clone()),
        }
    }

    /// The bundle with this ID.
    #[must_use]
    pub fn bundle(&self, id: &str) -> Option<&BundleFacts> {
        self.bundles.iter().find(|b| b.id == id)
    }
}

/// The config prefix and label key of the bundle entity type of an entity
/// type.
#[must_use]
pub fn bundle_config_prefix(entity_type: &str) -> Option<(&'static str, &'static str)> {
    match entity_type {
        "node" => Some(("node.type.", "name")),
        "taxonomy_term" => Some(("taxonomy.vocabulary.", "name")),
        "block_content" => Some(("block_content.type.", "label")),
        "media" => Some(("media.type.", "label")),
        "comment" => Some(("comment.type.", "label")),
        "contact_message" => Some(("contact.form.", "label")),
        "shortcut" => Some(("shortcut.set.", "label")),
        _ => None,
    }
}

/// `EntityType::getBundleLabel()`: the bundle entity type's label, else
/// "@label bundle".
fn bundle_label(entity_type: &str, label: &str) -> String {
    match entity_type {
        "node" => "Content type".into(),
        "taxonomy_term" => "Vocabulary".into(),
        "block_content" => "Block type".into(),
        "media" => "Media type".into(),
        "comment" => "Comment type".into(),
        "contact_message" => "Contact form".into(),
        "shortcut" => "Shortcut set".into(),
        _ => php::to_str(&t(
            "@type_label bundle",
            &[("@type_label", Value::str(label))],
        )),
    }
}

/// The entity types of core whose class has a `canonical` link template.
fn has_canonical(entity_type: &str) -> bool {
    matches!(
        entity_type,
        "node"
            | "block_content"
            | "media"
            | "taxonomy_term"
            | "menu_link_content"
            | "user"
            | "comment"
            | "contact_message"
            | "shortcut"
            | "workspace"
    )
}

/// `ContentLanguageSettings::isDefaultConfiguration()` of stored data.
#[must_use]
pub fn is_default_configuration(settings: Option<&PhpArray>) -> bool {
    settings.is_none_or(|s| {
        !php::truthy(s, "language_alterable")
            && s.get("default_langcode")
                .map_or_else(|| "site_default".into(), php::to_str)
                == "site_default"
    })
}

/// `ContentLanguageSettingsForm`.
#[derive(Debug, Clone)]
pub struct ContentLanguageSettingsForm {
    /// The database.
    pub conn: Arc<Connection>,
    /// The site's default langcode (the langcode of new config entities).
    pub langcode: String,
    /// The name of the default language.
    pub default_language: String,
    /// `getLanguages(STATE_ALL)`: (langcode, name, locked), sorted.
    pub languages: Vec<(String, String, bool)>,
    /// The URL of the languages list page.
    pub languages_url: String,
    /// The entity types of the form, sorted by label (`asort($labels)`).
    pub entity_types: Arc<Vec<EntityTypeFacts>>,
    /// The enabled modules.
    pub modules: Vec<String>,
    /// The user has `administer content translation`.
    pub administer_content_translation: bool,
}

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// `#states` `visible` when the checkbox `name` is checked.
#[must_use]
pub fn visible_when_checked(name: &str) -> Value {
    let mut cond = PhpArray::new();
    cond.insert(
        format!(":input[name=\"{name}\"]").as_str(),
        el(&[("checked", Value::Bool(true))]),
    );
    el(&[("visible", Value::Array(cond))])
}

impl ContentLanguageSettingsForm {
    /// The entity type with this ID.
    #[must_use]
    pub fn entity_type(&self, id: &str) -> Option<&EntityTypeFacts> {
        self.entity_types.iter().find(|t| t.id == id)
    }

    /// The module is enabled.
    #[must_use]
    pub fn module_exists(&self, name: &str) -> bool {
        self.modules.iter().any(|m| m == name)
    }

    /// `ContentLanguageSettings::loadByEntityTypeBundle()`: the stored data
    /// (read now: earlier saves of the same submit count) or the values of
    /// a new entity; `true` when new.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_settings(
        &self,
        entity_type: &str,
        bundle: &str,
    ) -> rupal_form::Result<(PhpArray, bool)> {
        let name = format!("language.content_settings.{entity_type}.{bundle}");
        let stored = rupal_field::crud::read_config(&self.conn, &name)
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        Ok(match stored {
            Some(data) => (data, false),
            None => (
                arr(&[
                    ("id", Value::str(&format!("{entity_type}.{bundle}"))),
                    ("target_entity_type_id", Value::str(entity_type)),
                    ("target_bundle", Value::str(bundle)),
                    ("default_langcode", Value::str("site_default")),
                    ("language_alterable", Value::Bool(false)),
                ]),
                true,
            ),
        })
    }

    /// `ContentLanguageSettings::save()`: `calculateDependencies()` (the
    /// bundle's config or the entity type's module, and the modules of the
    /// third party settings), then the config entity save.
    ///
    /// # Errors
    ///
    /// A config or database error.
    pub async fn save_settings(
        &self,
        entity_type: &str,
        bundle: &str,
        mut values: PhpArray,
        is_new: bool,
    ) -> rupal_form::Result<()> {
        let mut deps = PhpArray::new();
        if let Some(t) = self.entity_type(entity_type) {
            let (kind, name) = t.bundle_config_dependency(bundle);
            if !(kind == "module" && name == "core") {
                deps.insert(kind, php::list(&[name.as_str()]));
            }
        }
        let third = php::arr(&values, "third_party_settings");
        let mut modules: Vec<String> = third.iter().map(|(k, _)| php::key_str(k)).collect();
        if !modules.is_empty() {
            let mut existing: Vec<String> = deps
                .get("module")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
                .unwrap_or_default();
            existing.append(&mut modules);
            existing.sort();
            existing.dedup();
            deps.insert("module", php::list(&existing));
        }
        values.insert("dependencies", Value::Array(deps));
        let langcode = if is_new {
            self.langcode.clone()
        } else {
            values
                .get("langcode")
                .map_or_else(|| self.langcode.clone(), php::to_str)
        };
        rupal_page::config_entity::save(
            &self.conn,
            "language_content_settings",
            values,
            &langcode,
            is_new,
        )
        .await
        .map_err(rupal_form::FormError::Database)?;
        Ok(())
    }

    /// `LanguageConfiguration::processLanguageConfiguration()`: the default
    /// language select and the language selector checkbox.
    fn language_configuration(&self, settings: Option<&PhpArray>) -> PhpArray {
        let mut options = PhpArray::new();
        options.insert(
            "site_default",
            t(
                "Site's default language (@language)",
                &[("@language", Value::str(&self.default_language))],
            ),
        );
        options.insert(
            "current_interface",
            t("Interface text language selected for page", &[]),
        );
        options.insert("authors_default", t("Author's preferred language", &[]));
        for (id, name, locked) in &self.languages {
            options.insert(
                id.as_str(),
                if *locked {
                    t("- @name -", &[("@name", Value::str(name))])
                } else {
                    Value::str(name)
                },
            );
        }
        let default = settings
            .and_then(|s| s.get("default_langcode"))
            .map_or_else(|| "site_default".to_owned(), php::to_str);
        arr(&[
            ("#type", Value::str("container")),
            ("#tree", Value::Bool(true)),
            (
                "langcode",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Default language", &[])),
                    ("#options", Value::Array(options)),
                    (
                        "#description",
                        t(
                            "Explanation of the language options is found on the <a href=\":languages_list_page\">languages list page</a>.",
                            &[(":languages_list_page", Value::str(&self.languages_url))],
                        ),
                    ),
                    ("#default_value", Value::str(&default)),
                ]),
            ),
            (
                "language_alterable",
                el(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        t("Show language selector on create and edit pages", &[]),
                    ),
                    (
                        "#default_value",
                        Value::Bool(settings.is_some_and(|s| php::truthy(s, "language_alterable"))),
                    ),
                ]),
            ),
        ])
    }

    /// `getTitle()`.
    #[must_use]
    pub fn title(&self) -> Value {
        if self.module_exists("content_translation") {
            t("Content language and translation", &[])
        } else {
            t("Content language", &[])
        }
    }
}

#[async_trait]
impl FormInterface for ContentLanguageSettingsForm {
    fn form_id(&self) -> String {
        "language_content_settings_form".into()
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut labels = PhpArray::new();
        let mut options = PhpArray::new();
        let mut defaults = Vec::new();
        for t in self.entity_types.iter() {
            labels.insert(t.id.as_str(), Value::str(&t.label));
            options.insert(t.id.as_str(), Value::str(&t.label));
            if t.bundles
                .iter()
                .any(|b| !is_default_configuration(b.settings.as_ref()))
            {
                defaults.push(t.id.clone());
            }
        }
        form.insert("#title", self.title());
        form.insert("#labels", Value::Array(labels));
        form.insert(
            "#attributes",
            el(&[("class", Value::str("language-content-settings-form"))]),
        );
        form.insert(
            "entity_types",
            el(&[
                ("#title", t("Custom language settings", &[])),
                ("#type", Value::str("checkboxes")),
                ("#options", Value::Array(options)),
                ("#default_value", php::list(&defaults)),
            ]),
        );
        let mut settings = arr(&[("#tree", Value::Bool(true))]);
        for t in self.entity_types.iter() {
            let mut details = arr(&[
                ("#title", Value::str(&t.label)),
                ("#type", Value::str("details")),
                ("#entity_type", Value::str(&t.id)),
                ("#theme", Value::str("language_content_settings_table")),
                ("#bundle_label", Value::str(&t.bundle_label)),
                (
                    "#states",
                    visible_when_checked(&format!("entity_types[{}]", t.id)),
                ),
            ]);
            for b in &t.bundles {
                details.insert(
                    b.id.as_str(),
                    el(&[(
                        "settings",
                        el(&[
                            ("#type", Value::str("container")),
                            ("#label", Value::str(&b.label)),
                            (
                                "language",
                                Value::Array(self.language_configuration(b.settings.as_ref())),
                            ),
                        ]),
                    )]),
                );
            }
            settings.insert(t.id.as_str(), Value::Array(details));
        }
        form.insert("settings", Value::Array(settings));
        form.insert(
            "actions",
            el(&[
                ("#type", Value::str("actions")),
                (
                    "submit",
                    el(&[
                        ("#type", Value::str("submit")),
                        ("#value", t("Save configuration", &[])),
                        ("#button_type", Value::str("primary")),
                    ]),
                ),
            ]),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let entity_types = state
            .get_value("entity_types")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let settings = state
            .get_value("settings")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (type_key, entity_settings) in settings.iter() {
            let entity_type = php::key_str(type_key);
            let Some(entity_settings) = entity_settings.as_array() else {
                continue;
            };
            let type_checked = entity_types
                .get(entity_type.as_str())
                .is_some_and(|v| !rupal_render::markup::php_empty(v));
            for (bundle_key, bundle_settings) in entity_settings.iter() {
                let bundle = php::key_str(bundle_key);
                let language = bundle_settings
                    .as_array()
                    .map(|b| php::arr(&php::arr(b, "settings"), "language"))
                    .unwrap_or_default();
                let (mut values, is_new) = self.load_settings(&entity_type, &bundle).await?;
                values.insert(
                    "default_langcode",
                    Value::str(
                        &language
                            .get("langcode")
                            .map(php::to_str)
                            .unwrap_or_default(),
                    ),
                );
                let alterable = type_checked && php::truthy(&language, "language_alterable");
                values.insert("language_alterable", Value::Bool(alterable));
                self.save_settings(&entity_type, &bundle, values, is_new)
                    .await?;
            }
        }
        ctx.messenger
            .add_message(t("Settings successfully updated.", &[]), "status");
        Ok(())
    }
}

/// The site facts of the form.
///
/// # Errors
///
/// A database or config error.
pub async fn form_of(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ContentLanguageSettingsForm, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let mut languages: Vec<(String, String, bool, i64)> = ctx
        .config
        .with_prefix("language.entity.")
        .map(|(_, v)| {
            (
                v.get("id").map(php::to_str).unwrap_or_default(),
                v.get("label").map(php::to_str).unwrap_or_default(),
                php::truthy(v, "locked"),
                v.get("weight").and_then(Value::as_int).unwrap_or(0),
            )
        })
        .collect();
    // LanguageManager::sort(): weight, then name.
    languages.sort_by(|a, b| a.3.cmp(&b.3).then_with(|| a.1.cmp(&b.1)));
    let langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let default_language = languages
        .iter()
        .find(|l| l.0 == langcode)
        .map_or_else(|| "English".to_owned(), |l| l.1.clone());
    let host = rupal_page::form::http_host(ctx);
    let languages_url = rupal_routing::UrlGenerator::new(
        &request.services.routes,
        ctx.request.language.url_context(host),
    )
    .to_string(&rupal_routing::Url::from_route(
        "entity.configurable_language.collection",
        PhpArray::new(),
        PhpArray::new(),
    ))
    .map(|g| g.url)
    .unwrap_or_default();
    let field_set = FieldConfigSet::from_config(
        ctx.config
            .objects
            .iter()
            .filter(|(n, _)| {
                rupal_field::definitions::CONFIG_PREFIXES
                    .iter()
                    .any(|p| n.starts_with(p))
            })
            .map(|(n, d)| (n.as_str(), d)),
    )
    .map_err(|e| PageError::Setup(e.to_string()))?;
    // The bundles of content moderation workflows (`getBundlesForEntityType()`).
    let mut moderated: Vec<(String, String)> = Vec::new();
    if ctx.module_exists("content_moderation") {
        for (_, w) in ctx.config.with_prefix("workflows.workflow.") {
            if w.get("type").map(php::to_str).as_deref() != Some("content_moderation") {
                continue;
            }
            let types = php::arr(&php::arr(w, "type_settings"), "entity_types");
            for (k, bundles) in types.iter() {
                if let Some(list) = bundles.as_array() {
                    for (_, b) in list.iter() {
                        moderated.push((php::key_str(k), php::to_str(b)));
                    }
                }
            }
        }
    }
    let mut entity_types = Vec::new();
    for def in rupal_entity::entity_type::entity_types() {
        if def.key("langcode").is_none() || !ctx.module_exists(def.provider) {
            continue;
        }
        let mut bundles: Vec<(String, String)> = match bundle_config_prefix(def.id) {
            Some((prefix, label_key)) if def.bundle_entity_type.is_some() => ctx
                .config
                .with_prefix(prefix)
                .map(|(name, data)| {
                    (
                        name[prefix.len()..].to_owned(),
                        data.get(label_key).map(php::to_str).unwrap_or_default(),
                    )
                })
                .collect(),
            _ => vec![(def.id.to_owned(), def.label.to_owned())],
        };
        if bundles.is_empty() {
            continue;
        }
        bundles.sort_by(|a, b| a.0.cmp(&b.0));
        let type_moderated = moderated.iter().any(|(t, _)| t == def.id);
        let mut bundle_facts = Vec::new();
        for (id, label) in bundles {
            let mut defs = field_definitions(def.id, &id, &field_set)
                .map_err(|e| PageError::Setup(e.to_string()))?;
            defs.retain(|d| {
                ctx.module_exists(&d.storage.provider) || d.storage.provider == "field"
            });
            if type_moderated {
                // content_moderation's entityBaseFieldInfo(): after the
                // entity class's fields, before the fields of later modules.
                let at = defs
                    .iter()
                    .position(|d| {
                        d.storage.base_field
                            && d.storage.provider != def.provider
                            && d.storage.provider.as_str() > "content_moderation"
                    })
                    .or_else(|| defs.iter().position(|d| !d.storage.base_field))
                    .unwrap_or(defs.len());
                defs.insert(at, moderation_state_definition(def.id));
            }
            let fields = defs
                .into_iter()
                .map(|d| {
                    let name = if d.storage.base_field {
                        format!("core.base_field_override.{}.{id}.{}", def.id, d.name)
                    } else {
                        format!("field.field.{}.{id}.{}", def.id, d.name)
                    };
                    FieldFacts {
                        config: ctx.config.get(&name).cloned(),
                        def: d,
                    }
                })
                .collect();
            bundle_facts.push(BundleFacts {
                settings: ctx
                    .config
                    .get(&format!("language.content_settings.{}.{id}", def.id))
                    .cloned(),
                moderated: moderated.iter().any(|(t, b)| t == def.id && *b == id),
                id,
                label,
                fields,
            });
        }
        entity_types.push(EntityTypeFacts {
            id: def.id.to_owned(),
            label: def.label.to_owned(),
            bundle_label: bundle_label(def.id, def.label),
            translatable: def.translatable,
            canonical: has_canonical(def.id),
            bundle_entity_type: def.bundle_entity_type.map(str::to_owned),
            provider: def.provider.to_owned(),
            bundles: bundle_facts,
        });
    }
    // asort($labels).
    entity_types.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(ContentLanguageSettingsForm {
        conn,
        langcode,
        default_language,
        languages: languages
            .into_iter()
            .map(|(i, n, l, _)| (i, n, l))
            .collect(),
        languages_url,
        entity_types: Arc::new(entity_types),
        modules: ctx.modules.clone(),
        administer_content_translation: ctx.module_exists("content_translation")
            && ctx.account.has_permission("administer content translation"),
    })
}

/// content_moderation's computed `moderation_state` base field.
fn moderation_state_definition(entity_type: &str) -> FieldDefinition {
    let base = rupal_entity::base_field::BaseFieldDefinition::create("string")
        .name("moderation_state")
        .label("Moderation state")
        .description("The moderation state of this piece of content.")
        .provider("content_moderation")
        .computed(true)
        .translatable(true);
    rupal_field::definitions::base_field_definition(entity_type, &base)
}

/// The rows of the bundle table (`LanguageThemeHooks::
/// preprocessLanguageContentSettingsTable()` and content_translation's
/// `preprocessLanguageContentSettingsTable()`): `rows` (each with `kind`
/// `bundle`, `field` or `column`, `translatable` (an element or `N/A`),
/// `label`, `label_for`, `bundle`, `field`, `settings`), `bundle_label`,
/// `translatable` (the column is shown).
pub fn preprocess_table(v: &mut PhpArray) {
    let Some(Value::Array(element)) = v.get("element").cloned() else {
        return;
    };
    let mut rows = PhpArray::new();
    let mut any_translatable = false;
    for key in php::children(&element, false) {
        let Some(Value::Array(bundle)) = element.get(key.clone()).cloned() else {
            continue;
        };
        let settings = php::arr(&bundle, "settings");
        let bundle_label = settings.get("#label").map(php::to_str).unwrap_or_default();
        let translatable = bundle.get("translatable").cloned();
        let fields = php::arr(&bundle, "fields");
        let field_names = php::children(&fields, false);
        if translatable.is_some() || !field_names.is_empty() {
            any_translatable = true;
        }
        let id_of = |e: &Value| e.get("#id").map(php::to_str).unwrap_or_default();
        let mut settings_el = settings.clone();
        settings_el.remove("#label");
        rows.push(el(&[
            ("kind", Value::str("bundle")),
            (
                "translatable",
                translatable.clone().unwrap_or_else(|| t("N/A", &[])),
            ),
            ("has_checkbox", Value::Bool(translatable.is_some())),
            (
                "label_for",
                Value::str(&translatable.as_ref().map(id_of).unwrap_or_default()),
            ),
            ("bundle", Value::str(&bundle_label)),
            ("settings", Value::Array(settings_el)),
        ]));
        let columns = php::arr(&bundle, "columns");
        for name in field_names {
            let Some(mut field) = fields.get(name.clone()).cloned() else {
                continue;
            };
            let field_label = field.get("#label").map(php::to_str).unwrap_or_default();
            let field_id = id_of(&field);
            if let Value::Array(f) = &mut field {
                f.insert("#title_display", Value::str("invisible"));
            }
            rows.push(el(&[
                ("kind", Value::str("field")),
                ("translatable", field),
                ("has_checkbox", Value::Bool(true)),
                ("label_for", Value::str(&field_id)),
                ("bundle", Value::str(&bundle_label)),
                ("field", Value::str(&field_label)),
                ("field_name", Value::str(&php::key_str(&name))),
            ]));
            let Some(Value::Array(column_element)) = columns.get(name.clone()).cloned() else {
                continue;
            };
            for ckey in php::children(&column_element, false) {
                let Some(Value::Array(mut checkbox)) = column_element.get(ckey.clone()).cloned()
                else {
                    continue;
                };
                let column_label = checkbox.get("#title").map(php::to_str).unwrap_or_default();
                checkbox.remove("#title");
                let cid = checkbox.get("#id").map(php::to_str).unwrap_or_default();
                rows.push(el(&[
                    ("kind", Value::str("column")),
                    ("translatable", Value::Array(checkbox)),
                    ("has_checkbox", Value::Bool(true)),
                    ("label_for", Value::str(&cid)),
                    ("bundle", Value::str(&bundle_label)),
                    ("field", Value::str(&field_label)),
                    ("column", Value::str(&column_label)),
                ]));
            }
        }
    }
    v.insert("rows", Value::Array(rows));
    v.insert("translatable", Value::Bool(any_translatable));
    v.insert(
        "bundle_label",
        element
            .get("#bundle_label")
            .cloned()
            .unwrap_or_else(|| Value::str("")),
    );
    v.insert(
        "title",
        element
            .get("#title")
            .cloned()
            .unwrap_or_else(|| Value::str("")),
    );
}

/// The controller of `language.content_settings_page` (`_form`).
#[plugin(Controller, id = "Drupal\\language\\Form\\ContentLanguageSettingsForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\language\\Form\\ContentLanguageSettingsForm"),
})]
#[derive(Debug)]
pub struct ContentLanguageSettingsController;

impl CreatePlugin<Controller> for ContentLanguageSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ContentLanguageSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "language_content_settings_form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = form_of(ctx, request).await?;
            let mut fctx = rupal_page::form::form_context(ctx, request);
            // The form object of content_translation's `#validate` and
            // `#submit` handlers (`$form_state->getFormObject()`).
            fctx.services = Arc::new(form.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
