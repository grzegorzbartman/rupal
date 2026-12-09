//! `LanguageAddForm` (`language.add`, `/admin/config/regional/language/add`,
//! form `language_admin_add_form`): a predefined language from the standard
//! list or a custom one. The save is `ConfigurableLanguage::save()` with its
//! `postSave()` (the weights of the locked languages, the URL prefix and
//! domain of the new language), the `language` log entry, the two messages
//! and the redirect to the overview. Modules react through
//! [`LanguageAddedRegistration`] (locale: `configurable_language_insert`
//! and the translation update batch of
//! `LocaleFormHooks::formLanguageAdminAddFormAlterSubmit()`).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
    RequestServices,
};
use rupal_page::{MainContent, PageError, context::PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::language::{Language, LanguageList, STANDARD_LANGUAGES};

/// The future of a [`LanguageAddedRegistration`] callback: the URL the
/// response redirects to instead (a batch), if any.
pub type LanguageAddedFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Option<String>, PageError>> + Send + 'a>,
>;

/// What the add form gives a reacting module.
pub struct LanguageAdded<'a> {
    /// The request services.
    pub services: &'a RequestServices,
    /// The new language.
    pub langcode: &'a str,
    /// The host of the request (absolute URLs).
    pub host: &'a str,
    /// The absolute URL of a route in the URL language (the form's URL
    /// generator).
    pub url: Option<&'a rupal_form::builder::UrlFn>,
}

impl std::fmt::Debug for LanguageAdded<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageAdded")
            .field("langcode", &self.langcode)
            .finish_non_exhaustive()
    }
}

/// A module's reaction to a language added through the form (its
/// `configurable_language_insert` hook and its submit handler on
/// `language_admin_add_form`).
#[derive(Debug)]
pub struct LanguageAddedRegistration {
    /// The module (only enabled modules run).
    pub module: &'static str,
    /// The reaction.
    pub callback: for<'a> fn(&'a LanguageAdded<'a>) -> LanguageAddedFuture<'a>,
}

inventory::collect!(LanguageAddedRegistration);

/// The right-to-left languages of `LanguageManager::getStandardLanguageList()`.
const RTL: &[&str] = &["ar", "fa", "he", "prs", "ps", "ug", "ur"];

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn el(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

/// `#states` of the custom language part: `$state` while the select shows
/// "Custom language...".
fn custom_state(state: &str) -> Value {
    let mut condition = PhpArray::new();
    condition.insert(
        "select#edit-predefined-langcode",
        el(&[("value", Value::str("custom"))]),
    );
    el(&[(state, Value::Array(condition))])
}

/// `LanguageInterface::VALID_LANGCODE_REGEX`: `[a-zA-Z\-]+`.
fn valid_langcode(code: &str) -> bool {
    !code.is_empty() && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
}

/// `LanguageAddForm`.
#[derive(Clone)]
pub struct LanguageAddForm {
    /// The languages of the site (configurable and locked).
    languages: LanguageList,
    /// The request services (`None`: build only).
    services: Option<RequestServices>,
    /// The enabled modules.
    modules: Vec<String>,
    /// The account of the `watchdog` row.
    uid: u64,
    /// The host of the request.
    host: String,
    /// The request URI of the `watchdog` row.
    request_uri: String,
    /// The client IP of the `watchdog` row.
    ip: String,
    /// `Url::fromRoute('block.admin_display')->toString()`.
    block_admin_url: String,
}

impl std::fmt::Debug for LanguageAddForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageAddForm").finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for LanguageAddForm {
    fn form_id(&self) -> String {
        "language_admin_add_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("configurable_language_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert("#title", t("Add language", &[]));
        let configurable: Vec<Language> = self.languages.configurable().cloned().collect();
        let mut options = PhpArray::new();
        for (code, name) in
            crate::negotiation_url_browser::standard_languages_without_configured(&configurable)
        {
            options.insert(code.as_str(), Value::str(&name));
        }
        options.insert("custom", t("Custom language...", &[]));
        let first = options
            .iter()
            .next()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .unwrap_or_default();
        let default = state
            .get_value("predefined_langcode")
            .map(php::to_str)
            .unwrap_or(first);
        form.insert(
            "predefined_langcode",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Language name", &[])),
                ("#default_value", Value::str(&default)),
                ("#options", Value::Array(options)),
            ]),
        );
        let mut limit = PhpArray::new();
        limit.push(php::list(&["predefined_langcode"]));
        limit.push(php::list(&["predefined_submit"]));
        form.insert(
            "predefined_submit",
            el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Add language", &[])),
                ("#name", Value::str("add_language")),
                ("#limit_validation_errors", Value::Array(limit)),
                ("#states", custom_state("invisible")),
                ("#validate", php::list(&["::validatePredefined"])),
                ("#submit", php::list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
            ]),
        );
        let mut custom = arr(&[
            ("#type", Value::str("container")),
            ("#states", custom_state("visible")),
        ]);
        // LanguageFormBase::commonForm() for a new language.
        custom.insert(
            "langcode",
            el(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Language code", &[])),
                ("#maxlength", Value::Int(12)),
                ("#required", Value::Bool(true)),
                ("#default_value", Value::str("")),
                ("#disabled", Value::Bool(false)),
                (
                    "#description",
                    t(
                        "Use language codes as <a href=\":w3ctags\">defined by the W3C</a> for interoperability. <em>Examples: \"en\", \"en-gb\" and \"zh-hant\".</em>",
                        &[(
                            ":w3ctags",
                            Value::str("https://www.w3.org/International/articles/language-tags/"),
                        )],
                    ),
                ),
                ("#states", custom_state("required")),
            ]),
        );
        custom.insert(
            "label",
            el(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Language name", &[])),
                ("#maxlength", Value::Int(64)),
                ("#default_value", Value::Null),
                ("#required", Value::Bool(true)),
                ("#states", custom_state("required")),
            ]),
        );
        let mut directions = PhpArray::new();
        directions.insert("ltr", t("Left to right", &[]));
        directions.insert("rtl", t("Right to left", &[]));
        custom.insert(
            "direction",
            el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Direction", &[])),
                ("#required", Value::Bool(true)),
                (
                    "#description",
                    t("Direction that text in this language is presented.", &[]),
                ),
                ("#default_value", Value::str("ltr")),
                ("#options", Value::Array(directions)),
            ]),
        );
        custom.insert(
            "submit",
            el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Add custom language", &[])),
                ("#name", Value::str("add_custom_language")),
                ("#validate", php::list(&["::validateCustom"])),
                ("#submit", php::list(&["::submitForm", "::save"])),
            ]),
        );
        form.insert("custom_language", Value::Array(custom));
        Ok(form)
    }

    /// The buttons have their own `#submit` handlers.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    /// The `#validate` and `#submit` handlers of the two buttons.
    async fn call_method(
        &self,
        method: &str,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validatePredefined" => self.validate(state, false),
            "validateCustom" => self.validate(state, true),
            // EntityForm::submitForm(): the entity is built in save().
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl LanguageAddForm {
    /// `validatePredefined()` / `validateCustom()`.
    fn validate(&self, state: &mut FormState, custom_button: bool) -> rupal_form::Result<()> {
        let value =
            |state: &FormState, k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let predefined = value(state, "predefined_langcode");
        let exists = |code: &str| {
            self.languages.get(code).map(|l| {
                t(
                    "The language %language (%langcode) already exists.",
                    &[
                        ("%language", Value::str(&l.name)),
                        ("%langcode", Value::str(code)),
                    ],
                )
            })
        };
        if custom_button {
            if predefined == "custom" {
                let langcode = value(state, "langcode");
                // LanguageFormBase::validateCommon().
                if !valid_langcode(&langcode) {
                    state.set_error_by_name(
                        "langcode",
                        t(
                            "%field must be a valid language tag as <a href=\":url\">defined by the W3C</a>.",
                            &[
                                ("%field", t("Language code", &[])),
                                (
                                    ":url",
                                    Value::str(
                                        "https://www.w3.org/International/articles/language-tags/",
                                    ),
                                ),
                            ],
                        ),
                    )?;
                }
                let label = value(state, "label");
                if label != rupal_component::html::escape(&label) {
                    state.set_error_by_name(
                        "label",
                        t(
                            "%field cannot contain any markup.",
                            &[("%field", t("Language name", &[]))],
                        ),
                    )?;
                }
                if let Some(message) = exists(&langcode) {
                    state.set_error_by_name("langcode", message)?;
                }
            } else {
                state.set_error_by_name(
                    "predefined_langcode",
                    t(
                        "Use the <em>Add language</em> button to save a predefined language.",
                        &[],
                    ),
                )?;
            }
        } else if predefined == "custom" {
            state.set_error_by_name(
                "predefined_langcode",
                t(
                    "Fill in the language details and save the language with <em>Add custom language</em>.",
                    &[],
                ),
            )?;
        } else if let Some(message) = exists(&predefined) {
            state.set_error_by_name("predefined_langcode", message)?;
        }
        Ok(())
    }

    /// `LanguageAddForm::save()` and the submit handlers of other modules.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let Some(services) = &self.services else {
            return Err(rupal_form::FormError::NotImplemented(
                "language_admin_add_form submit without the request".into(),
            ));
        };
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        // copyFormValuesToEntity().
        let predefined = value("predefined_langcode");
        let (langcode, label, direction) = if predefined == "custom" {
            (value("langcode"), value("label"), value("direction"))
        } else {
            let name = STANDARD_LANGUAGES
                .iter()
                .find(|(c, _)| *c == predefined)
                .map(|(_, n)| php::to_str(&t(n, &[])))
                .unwrap_or_default();
            let direction = if RTL.contains(&predefined.as_str()) {
                "rtl"
            } else {
                "ltr"
            };
            (predefined.clone(), name, direction.to_owned())
        };
        let weight = self.languages.configurable().last().map_or(0, |l| l.weight) + 1;
        let err = |e: rupal_config::ConfigError| rupal_form::FormError::Logic(e.to_string());
        let t_language = rupal_config::entity::core_config_entity_type("configurable_language")
            .ok_or_else(|| rupal_form::FormError::Logic("no configurable_language type".into()))?;
        let storage = rupal_config::DatabaseStorage::cached(&services.conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let entities = rupal_config::entity::ConfigEntityStorage::new(t_language, &factory);
        let mut values = PhpArray::new();
        values.insert("id", Value::str(&langcode));
        values.insert("label", Value::str(&label));
        values.insert("direction", Value::str(&direction));
        values.insert("weight", Value::Int(weight));
        values.insert("locked", Value::Bool(false));
        let mut entity = rupal_config::entity::ConfigEntity::create(
            entities.entity_type(),
            values,
            self.languages.default_id(),
        );
        entities.save(&mut entity).await.map_err(err)?;
        // ConfigurableLanguage::postSave().
        update_locked_language_weights(&storage, &factory).await?;
        let objects = language_objects(&storage).await?;
        let list = LanguageList::from_config(&objects);
        let mut negotiation = factory
            .get_editable("language.negotiation")
            .await
            .map_err(err)?;
        // updateUrlPrefixes(): a prefix for each language without one.
        let mut prefixes = negotiation
            .get("url.prefixes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for l in list.configurable() {
            if rupal_render::markup::php_empty(prefixes.get(l.id.as_str()).unwrap_or(&Value::Null))
            {
                let prefix = if l.id == list.default_id() {
                    String::new()
                } else {
                    l.id.clone()
                };
                prefixes.insert(l.id.as_str(), Value::str(&prefix));
            }
        }
        negotiation
            .set("url.prefixes", Value::Array(prefixes))
            .map_err(err)?;
        negotiation.save().await.map_err(err)?;
        // The new language in the list of language domains.
        let mut negotiation = factory
            .get_editable("language.negotiation")
            .await
            .map_err(err)?;
        let mut domains = negotiation
            .get("url.domains")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        domains.insert(langcode.as_str(), Value::str(""));
        negotiation
            .set("url.domains", Value::Array(domains))
            .map_err(err)?;
        negotiation.save().await.map_err(err)?;
        // LanguageAddForm::save(): the log entry and the messages.
        let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
        let vars: Vec<(String, rupal_logger::LogValue)> = vec![
            (
                "%language".into(),
                rupal_logger::LogValue::Str(label.clone()),
            ),
            (
                "%langcode".into(),
                rupal_logger::LogValue::Str(langcode.clone()),
            ),
        ];
        let meta = rupal_logger::LogMeta {
            channel: "language".into(),
            link: String::new(),
            uid: i64::try_from(self.uid).unwrap_or(0),
            request_uri: format!("http://{}{}", self.host, self.request_uri),
            referer: String::new(),
            ip: self.ip.clone(),
            timestamp: services.time.request_time(),
        };
        let _ = log
            .log(
                rupal_logger::RfcLogLevel::Notice,
                "The %language (%langcode) language has been created.",
                &vars,
                &meta,
            )
            .await;
        ctx.messenger.add_message(
            t(
                "The language %language has been created and can now be used.",
                &[
                    ("%language", Value::str(&label)),
                    ("%langcode", Value::str(&langcode)),
                ],
            ),
            "status",
        );
        if self.modules.iter().any(|m| m == "block") {
            ctx.messenger.add_message(
                t(
                    "Use one of the language switcher blocks to allow site visitors to switch between languages. You can enable these blocks on the <a href=\":block-admin\">block administration page</a>.",
                    &[(":block-admin", Value::str(&self.block_admin_url))],
                ),
                "status",
            );
        }
        state.set_redirect("entity.configurable_language.collection", PhpArray::new());
        let added = LanguageAdded {
            services,
            langcode: &langcode,
            host: &self.host,
            url: ctx.url.as_ref(),
        };
        for r in inventory::iter::<LanguageAddedRegistration> {
            if !self.modules.iter().any(|m| m == r.module) {
                continue;
            }
            if let Some(location) = (r.callback)(&added)
                .await
                .map_err(|e| rupal_form::FormError::Logic(e.to_string()))?
            {
                state.response = Some(rupal_form::FormResponse {
                    status: 302,
                    content: String::new(),
                    location: Some(location),
                    ..Default::default()
                });
            }
        }
        Ok(())
    }
}

/// The `language.entity.*` objects.
async fn language_objects(
    storage: &rupal_config::DatabaseStorage<'_>,
) -> rupal_form::Result<BTreeMap<String, PhpArray>> {
    let err = |e: rupal_config::ConfigError| rupal_form::FormError::Logic(e.to_string());
    let mut objects = BTreeMap::new();
    for name in storage
        .list_all("", "language.entity.")
        .await
        .map_err(err)?
    {
        if let Some(Value::Array(a)) = storage.read("", &name).await.map_err(err)? {
            objects.insert(name, a);
        }
    }
    Ok(objects)
}

/// `ConfigurableLanguageManager::updateLockedLanguageWeights()`: the locked
/// languages after the highest configurable weight, in order, when the
/// first of them is not after it.
///
/// # Errors
///
/// A config error.
pub async fn update_locked_language_weights(
    storage: &rupal_config::DatabaseStorage<'_>,
    factory: &rupal_config::ConfigFactory<'_>,
) -> rupal_form::Result<()> {
    let err = |e: rupal_config::ConfigError| rupal_form::FormError::Logic(e.to_string());
    let list = LanguageList::from_config(&language_objects(storage).await?);
    let mut max = list.configurable().last().map_or(0, |l| l.weight);
    let locked: Vec<&Language> = list.all().iter().filter(|l| l.locked).collect();
    let needs_update = locked.first().is_some_and(|l| l.weight <= max);
    for locked in locked.into_iter().filter(|_| needs_update) {
        max += 1;
        let mut config = factory
            .get_editable(&format!("language.entity.{}", locked.id))
            .await
            .map_err(err)?;
        config.set("weight", Value::Int(max)).map_err(err)?;
        config.save().await.map_err(err)?;
    }
    Ok(())
}

/// The add form controller (`entity_form.configurable_language.add`).
#[plugin(Controller, id = "entity_form.configurable_language.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.configurable_language.add"),
})]
#[derive(Debug)]
pub struct LanguageAddController;

impl CreatePlugin<Controller> for LanguageAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for LanguageAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the language add form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = LanguageAddForm {
                languages: LanguageList::from_config(&ctx.config.objects),
                services: Some(request.services.clone()),
                modules: ctx.modules.clone(),
                uid: ctx.account.uid,
                host: rupal_page::form::http_host(ctx).to_owned(),
                request_uri: request.request_uri.clone(),
                ip: request.client_ip.clone(),
                block_admin_url: ctx.url_path("/admin/structure/block"),
            };
            crate::admin::run_form(&form, ctx, request).await
        })
    }
}
