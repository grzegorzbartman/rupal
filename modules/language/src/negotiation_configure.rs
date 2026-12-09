//! `NegotiationConfigureForm` (`language.negotiation`,
//! `/admin/config/regional/language/detection`): the detection methods of
//! each configurable language type with their enabled checkboxes and
//! weights (a tabledrag table per type), the "Customize" checkbox of an
//! unlocked type; the submit saves `language.types` like PHP's
//! (`negotiation.<type>.method_weights`, `LanguageNegotiator::updateConfiguration()`
//! and `saveConfiguration()`), deletes the language switcher blocks of the
//! types that stop being configurable and redirects to the form.
//!
//! The page is Rupal's own markup (no `language_negotiation_configure_form`
//! template): a group per language type with its heading, description,
//! checkbox and table.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_form::{self, ConfigFormEnv};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

use crate::negotiation::{
    METHOD_BROWSER, METHOD_CONTENT_ENTITY, METHOD_INTERFACE, METHOD_SELECTED, METHOD_SESSION,
    METHOD_URL, METHOD_URL_FALLBACK, METHOD_USER, METHOD_USER_ADMIN,
};

const TYPE_INTERFACE: &str = "language_interface";
const TYPE_CONTENT: &str = "language_content";
const TYPE_URL: &str = "language_url";

/// A `#[LanguageNegotiation]` plugin definition.
#[derive(Debug, Clone, Copy)]
pub struct MethodDef {
    /// The plugin ID.
    pub id: &'static str,
    /// `name`.
    pub name: &'static str,
    /// `description`.
    pub description: &'static str,
    /// `weight`.
    pub weight: i64,
    /// `types` (`None`: every configurable type).
    pub types: Option<&'static [&'static str]>,
    /// `config_route_name`.
    pub config_route: Option<&'static str>,
    /// The module that provides the plugin.
    pub provider: &'static str,
}

/// The negotiation methods of core (language and user modules).
pub const METHODS: &[MethodDef] = &[
    MethodDef {
        id: METHOD_BROWSER,
        name: "Browser",
        description: "Language from the browser's language settings.",
        weight: -2,
        types: None,
        config_route: Some("language.negotiation_browser"),
        provider: "language",
    },
    MethodDef {
        id: METHOD_CONTENT_ENTITY,
        name: "Content language",
        description: "Determines the content language from the request parameter named 'language_content_entity'.",
        weight: -9,
        types: Some(&[TYPE_CONTENT]),
        config_route: None,
        provider: "language",
    },
    MethodDef {
        id: METHOD_SELECTED,
        name: "Selected language",
        description: "Language based on a selected language.",
        weight: 12,
        types: None,
        config_route: Some("language.negotiation_selected"),
        provider: "language",
    },
    MethodDef {
        id: METHOD_SESSION,
        name: "Session",
        description: "Language from a request/session parameter.",
        weight: -6,
        types: None,
        config_route: Some("language.negotiation_session"),
        provider: "language",
    },
    MethodDef {
        id: METHOD_INTERFACE,
        name: "Interface",
        description: "Use the detected interface language.",
        weight: 9,
        types: Some(&[TYPE_CONTENT]),
        config_route: None,
        provider: "language",
    },
    MethodDef {
        id: METHOD_URL,
        name: "URL",
        description: "Language from the URL (Path prefix or domain).",
        weight: -8,
        types: Some(&[TYPE_INTERFACE, TYPE_CONTENT, TYPE_URL]),
        config_route: Some("language.negotiation_url"),
        provider: "language",
    },
    MethodDef {
        id: METHOD_URL_FALLBACK,
        name: "URL fallback",
        description: "Use an already detected language for URLs if none is found.",
        weight: 8,
        types: Some(&[TYPE_URL]),
        config_route: None,
        provider: "language",
    },
    MethodDef {
        id: METHOD_USER,
        name: "User",
        description: "Follow the user's language preference.",
        weight: -4,
        types: None,
        config_route: None,
        provider: "user",
    },
    MethodDef {
        id: METHOD_USER_ADMIN,
        name: "Account administration pages",
        description: "Account administration pages language setting.",
        weight: -10,
        types: Some(&[TYPE_INTERFACE]),
        config_route: None,
        provider: "user",
    },
];

/// `getDefinedLanguageTypesInfo()` after the alters of language and
/// content_translation: (type, name, description, locked, fixed).
#[derive(Debug, Clone)]
pub struct TypeInfo {
    /// The language type.
    pub id: &'static str,
    /// `name`.
    pub name: &'static str,
    /// `description`.
    pub description: &'static str,
    /// `locked`.
    pub locked: bool,
    /// `fixed` (empty: none).
    pub fixed: &'static [&'static str],
}

/// The defined language types of the site.
#[must_use]
pub fn types_info(content_translation: bool) -> Vec<TypeInfo> {
    vec![
        TypeInfo {
            id: TYPE_INTERFACE,
            name: "Interface text",
            description: "Order of language detection methods for interface text. If a translation of interface text is available in the detected language, it will be displayed.",
            locked: true,
            fixed: &[],
        },
        TypeInfo {
            id: TYPE_CONTENT,
            name: "Content",
            description: "Order of language detection methods for content. If a version of content is available in the detected language, it will be displayed.",
            // ContentTranslationHooks::languageTypesInfoAlter().
            locked: !content_translation,
            fixed: if content_translation {
                &[]
            } else {
                &[METHOD_INTERFACE]
            },
        },
        TypeInfo {
            id: TYPE_URL,
            name: "",
            description: "",
            locked: true,
            fixed: &[METHOD_URL, METHOD_URL_FALLBACK],
        },
    ]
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

fn path(parts: &[&str]) -> Value {
    php::list(parts)
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
        .unwrap_or_default()
}

/// `(method, weight)` pairs of a stored map, in order.
fn weights(v: Option<&Value>) -> Vec<(String, i64)> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        php::to_str(v).trim().parse().unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `NegotiationConfigureForm`.
#[derive(Debug, Clone)]
pub struct NegotiationConfigureForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// The enabled modules.
    pub modules: Vec<String>,
    /// The default theme (`disableLanguageSwitcher()`).
    pub default_theme: String,
}

impl NegotiationConfigureForm {
    fn methods(&self) -> Vec<&'static MethodDef> {
        METHODS
            .iter()
            .filter(|m| self.modules.iter().any(|x| x == m.provider))
            .collect()
    }

    fn types_info(&self) -> Vec<TypeInfo> {
        types_info(self.modules.iter().any(|m| m == "content_translation"))
    }

    /// `$form['#language_types']`.
    fn form_types(&self, configurable: &[String]) -> Vec<TypeInfo> {
        self.types_info()
            .into_iter()
            .filter(|i| !i.locked || configurable.iter().any(|c| c == i.id))
            .collect()
    }
}

#[async_trait]
impl FormInterface for NegotiationConfigureForm {
    fn form_id(&self) -> String {
        "language_negotiation_configure_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let types = self.env.raw("language.types").await?;
        let configurable = string_list(types.get("configurable"));
        let form_types = self.form_types(&configurable);
        let type_ids: Vec<&str> = form_types.iter().map(|i| i.id).collect();
        let negotiation = types.get("negotiation").and_then(Value::as_array);
        let methods = self.methods();
        for info in &form_types {
            let type_id = info.id;
            let stored = negotiation
                .and_then(|n| n.get(type_id))
                .and_then(Value::as_array);
            let enabled: Vec<String> = stored
                .and_then(|s| s.get("enabled"))
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                        .collect()
                })
                .unwrap_or_default();
            let mut method_weights = weights(stored.and_then(|s| s.get("method_weights")));
            for m in &methods {
                if !method_weights.iter().any(|(id, _)| id == m.id) {
                    method_weights.push((m.id.to_owned(), m.weight));
                }
            }
            // asort(): stable by weight.
            method_weights.sort_by_key(|(_, w)| *w);
            let rows: Vec<(&MethodDef, i64)> = method_weights
                .iter()
                .filter_map(|(id, w)| methods.iter().find(|m| m.id == id).map(|m| (*m, *w)))
                .filter(|(m, _)| m.types.unwrap_or(&type_ids).contains(&type_id))
                .collect();
            let show_operations = rows.iter().any(|(m, _)| m.config_route.is_some());
            let mut header = PhpArray::new();
            for h in ["Detection method", "Description", "Enabled", "Weight"] {
                header.push(t(h, &[]));
            }
            if show_operations {
                header.push(t("Operations", &[]));
            }
            let mut drag = PhpArray::new();
            drag.push(el(&[
                ("action", Value::str("order")),
                ("relationship", Value::str("sibling")),
                (
                    "group",
                    Value::str(&format!("language-method-weight-{type_id}")),
                ),
            ]));
            let mut table = arr(&[
                ("#type", Value::str("table")),
                ("#header", Value::Array(header)),
                (
                    "#attributes",
                    el(&[(
                        "id",
                        Value::str(&format!("language-negotiation-methods-{type_id}")),
                    )]),
                ),
                ("#tabledrag", Value::Array(drag)),
            ]);
            for (m, weight) in &rows {
                let lower = m.name.to_lowercase();
                let mut enabled_el = arr(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        t(
                            "Enable @title language detection method",
                            &[("@title", Value::str(&lower))],
                        ),
                    ),
                    ("#title_display", Value::str("invisible")),
                    (
                        "#default_value",
                        Value::Bool(enabled.iter().any(|e| e == m.id)),
                    ),
                    ("#parents", path(&[type_id, "enabled", m.id])),
                ]);
                if m.id == METHOD_SELECTED {
                    enabled_el.insert("#default_value", Value::Bool(true));
                    enabled_el.insert("#attributes", el(&[("disabled", Value::str("disabled"))]));
                }
                let mut row = arr(&[
                    ("#attributes", el(&[("class", php::list(&["draggable"]))])),
                    ("#weight", Value::Int(*weight)),
                    (
                        "title",
                        el(&[
                            ("#prefix", Value::str("<strong>")),
                            ("#plain_text", t(m.name, &[])),
                            ("#suffix", Value::str("</strong>")),
                        ]),
                    ),
                    ("description", el(&[("#markup", t(m.description, &[]))])),
                    ("enabled", Value::Array(enabled_el)),
                    (
                        "weight",
                        el(&[
                            ("#type", Value::str("weight")),
                            (
                                "#title",
                                t(
                                    "Weight for @title language detection method",
                                    &[("@title", Value::str(&lower))],
                                ),
                            ),
                            ("#title_display", Value::str("invisible")),
                            ("#default_value", Value::Int(*weight)),
                            (
                                "#attributes",
                                el(&[(
                                    "class",
                                    php::list(&[&format!("language-method-weight-{type_id}")]),
                                )]),
                            ),
                            ("#delta", Value::Int(20)),
                            ("#parents", path(&[type_id, "weight", m.id])),
                        ]),
                    ),
                ]);
                if show_operations {
                    let mut links = PhpArray::new();
                    if let Some(route) = m.config_route {
                        links.insert(
                            "configure",
                            el(&[
                                ("title", t("Configure", &[])),
                                (
                                    "url",
                                    rupal_theme::values::url_value(&Url::from_route(
                                        route,
                                        PhpArray::new(),
                                        PhpArray::new(),
                                    )),
                                ),
                            ]),
                        );
                    }
                    row.insert(
                        "operation",
                        el(&[
                            ("#type", Value::str("operations")),
                            ("#links", Value::Array(links)),
                        ]),
                    );
                }
                table.insert(m.id, Value::Array(row));
            }
            let mut group = arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    el(&[(
                        "class",
                        php::list(&[
                            "js-form-item",
                            "form-item",
                            "table-language-group",
                            &format!("table-{type_id}-wrapper"),
                        ]),
                    )]),
                ),
                (
                    "title",
                    el(&[
                        ("#prefix", Value::str("<h2>")),
                        (
                            "#markup",
                            t("@type language detection", &[("@type", t(info.name, &[]))]),
                        ),
                        ("#suffix", Value::str("</h2>")),
                    ]),
                ),
                (
                    "description",
                    el(&[
                        ("#prefix", Value::str("<div class=\"description\">")),
                        ("#markup", t(info.description, &[])),
                        ("#suffix", Value::str("</div>")),
                    ]),
                ),
            ]);
            if !info.locked {
                group.insert(
                    "configurable",
                    el(&[
                        ("#type", Value::str("checkbox")),
                        (
                            "#title",
                            t(
                                "Customize %language_name language detection to differ from Interface text language detection settings",
                                &[("%language_name", t(info.name, &[]))],
                            ),
                        ),
                        (
                            "#default_value",
                            Value::Bool(configurable.iter().any(|c| c == type_id)),
                        ),
                        (
                            "#attributes",
                            el(&[("class", php::list(&["language-customization-checkbox"]))]),
                        ),
                        ("#parents", path(&[type_id, "configurable"])),
                    ]),
                );
            }
            group.insert("table", Value::Array(table));
            form.insert(type_id, Value::Array(group));
        }
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            el(&[
                ("#type", Value::str("submit")),
                ("#button_type", Value::str("primary")),
                ("#value", t("Save settings", &[])),
            ]),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let types = self.env.raw("language.types").await?;
        let stored = string_list(types.get("configurable"));
        let form_types = self.form_types(&stored);
        let methods = self.methods();
        let mut customized: Vec<(&'static str, bool)> = Vec::new();
        let mut method_weights_type: Vec<(&'static str, Vec<(String, Value)>)> = Vec::new();
        for info in &form_types {
            let type_id = info.id;
            let mut custom = stored.iter().any(|s| s == type_id);
            let values = state
                .get_value(type_id)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let enabled = values.get("enabled").and_then(Value::as_array);
            let is_enabled = |id: &str| {
                id == METHOD_SELECTED
                    || enabled
                        .and_then(|e| e.get(id))
                        .is_some_and(|v| !rupal_render::markup::php_empty(v))
            };
            let weight_input = values
                .get("weight")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(v) = values.get("configurable") {
                custom = !rupal_render::markup::php_empty(v);
            }
            customized.push((type_id, custom));
            let mut method_weights = Vec::new();
            for (k, w) in weight_input.iter() {
                let id = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                if is_enabled(&id) {
                    method_weights.push((id, w.clone()));
                }
            }
            method_weights_type.push((type_id, method_weights));
            config_form::set_and_save(
                &self.env,
                "language.types",
                &[(
                    &format!("negotiation.{type_id}.method_weights"),
                    Value::Array(weight_input),
                )],
            )
            .await?;
        }
        // LanguageNegotiator::updateConfiguration().
        let configurable_now: Vec<&str> = customized
            .iter()
            .filter(|(_, c)| *c)
            .map(|(t, _)| *t)
            .collect();
        let mut type_flags: Vec<(&str, bool)> = Vec::new();
        for info in self.types_info() {
            let mut configurable = configurable_now.contains(&info.id);
            if !info.locked {
                if !configurable && info.fixed.is_empty() {
                    self.save_configuration(
                        info.id,
                        vec![(METHOD_INTERFACE.to_owned(), Value::Int(0))],
                        &methods,
                    )
                    .await?;
                }
            } else if !info.fixed.is_empty() {
                let fixed = info
                    .fixed
                    .iter()
                    .enumerate()
                    .filter(|(_, id)| methods.iter().any(|m| m.id == **id))
                    .map(|(i, id)| ((*id).to_owned(), Value::Int(i64::try_from(i).unwrap_or(0))))
                    .collect();
                self.save_configuration(info.id, fixed, &methods).await?;
            } else {
                configurable = true;
            }
            type_flags.push((info.id, configurable));
        }
        let configurable_list: Vec<&str> = type_flags
            .iter()
            .filter(|(_, c)| *c)
            .map(|(t, _)| *t)
            .collect();
        let all: Vec<&str> = type_flags.iter().map(|(t, _)| *t).collect();
        config_form::set_and_save(
            &self.env,
            "language.types",
            &[
                ("configurable", php::list(&configurable_list)),
                ("all", php::list(&all)),
            ],
        )
        .await?;
        for (type_id, weights) in method_weights_type {
            self.save_configuration(type_id, weights, &methods).await?;
        }
        // disableLanguageSwitcher(): the switcher blocks of the types that
        // are not customized, in the default theme.
        let non_configurable: Vec<&str> = customized
            .iter()
            .filter(|(_, c)| !*c)
            .map(|(t, _)| *t)
            .collect();
        if !non_configurable.is_empty() && self.modules.iter().any(|m| m == "block") {
            let blocks = rupal_page::admin_list::config_entities(&self.env.conn, "block.block.")
                .await
                .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
            for (id, block) in blocks {
                let theme = block.get("theme").map(php::to_str).unwrap_or_default();
                let plugin = block.get("plugin").map(php::to_str).unwrap_or_default();
                if theme == self.default_theme
                    && non_configurable
                        .iter()
                        .any(|t| plugin == format!("language_block:{t}"))
                {
                    rupal_page::config_entity::delete(&self.env.conn, "block", &id)
                        .await
                        .map_err(rupal_form::FormError::Database)?;
                }
            }
        }
        state.set_redirect("language.negotiation", PhpArray::new());
        ctx.messenger
            .add_message(t("Language detection configuration saved.", &[]), "status");
        Ok(())
    }
}

impl NegotiationConfigureForm {
    /// `LanguageNegotiator::saveConfiguration()`: the enabled methods of a
    /// type (integer weights, by weight, only methods defined for the type)
    /// as `negotiation.<type>.enabled`.
    async fn save_configuration(
        &self,
        type_id: &str,
        enabled: Vec<(String, Value)>,
        methods: &[&MethodDef],
    ) -> rupal_form::Result<()> {
        let types = self.env.raw("language.types").await?;
        let default_types = string_list(types.get("configurable"));
        let defaults: Vec<&str> = default_types.iter().map(String::as_str).collect();
        let mut list: Vec<(String, i64)> = enabled
            .into_iter()
            .map(|(id, w)| (id, php::to_str(&w).trim().parse::<i64>().unwrap_or(0)))
            .collect();
        list.sort_by_key(|(_, w)| *w);
        let mut out = PhpArray::new();
        for (id, w) in list {
            let Some(m) = methods.iter().find(|m| m.id == id) else {
                continue;
            };
            let allowed = m
                .types
                .map_or(defaults.contains(&type_id), |t| t.contains(&type_id));
            if allowed {
                out.insert(id.as_str(), Value::Int(w));
            }
        }
        config_form::set_and_save(
            &self.env,
            "language.types",
            &[(&format!("negotiation.{type_id}.enabled"), Value::Array(out))],
        )
        .await
    }
}

/// The controller of `language.negotiation` (`_form`).
#[plugin(Controller, id = "Drupal\\language\\Form\\NegotiationConfigureForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\language\\Form\\NegotiationConfigureForm"),
})]
#[derive(Debug)]
pub struct NegotiationConfigureController;

impl CreatePlugin<Controller> for NegotiationConfigureController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for NegotiationConfigureController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "language_negotiation_configure_form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let env = ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
                .await?
                .with_overrides(request.services.settings.config_overrides.clone());
            let default_theme = ctx
                .config
                .string("system.theme", &["default"])
                .unwrap_or_default();
            let form = NegotiationConfigureForm {
                env,
                modules: ctx.modules.clone(),
                default_theme,
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
