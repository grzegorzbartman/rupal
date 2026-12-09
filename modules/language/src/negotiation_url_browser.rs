//! The settings forms of the URL and browser language negotiation methods
//! on `ConfigFormBase`:
//! `NegotiationUrlForm` (`language.negotiation_url`: path prefix or domain
//! of each language, `language.negotiation:url`) and
//! `NegotiationBrowserForm` (`language.negotiation_browser`: the browser
//! language code mappings, `language.mappings`).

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

use crate::language::{Language, LanguageList, STANDARD_LANGUAGES};

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn states_visible(part: &str) -> Value {
    el(&[(
        "visible",
        el(&[(
            ":input[name=\"language_negotiation_url_part\"]",
            el(&[("value", Value::str(part))]),
        )]),
    )])
}

/// `$config->get($path)` of a config object (a dotted path).
async fn config_value(env: &ConfigFormEnv, name: &str, path: &[&str]) -> rupal_form::Result<Value> {
    let mut value = Value::Array(env.raw(name).await?);
    for key in path {
        value = match value.as_array().and_then(|a| a.get(*key)) {
            Some(v) => v.clone(),
            None => return Ok(Value::Null),
        };
    }
    Ok(value)
}

/// `$form_state->getValue([$group, $langcode])` as a string.
fn group_value(state: &FormState, group: &str, langcode: &str) -> String {
    state
        .get_value(group)
        .and_then(Value::as_array)
        .and_then(|a| a.get(langcode))
        .map(php::to_str)
        .unwrap_or_default()
}

/// `array_count_values()` of a group's values.
fn count_of(state: &FormState, group: &str, value: &str) -> usize {
    state
        .get_value(group)
        .and_then(Value::as_array)
        .map_or(0, |a| {
            a.iter().filter(|(_, v)| php::to_str(v) == value).count()
        })
}

/// `NegotiationUrlForm`.
#[derive(Debug, Clone)]
pub struct NegotiationUrlForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `getLanguages()`: the configurable languages.
    pub languages: Vec<Language>,
    /// The default language.
    pub default_langcode: String,
    /// `$base_url`.
    pub base_url: String,
}

#[async_trait]
impl FormInterface for NegotiationUrlForm {
    fn form_id(&self) -> String {
        "language_negotiation_configure_url_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let url = config_value(&self.env, "language.negotiation", &["url"]).await?;
        let url = url.as_array().cloned().unwrap_or_default();
        let mut options = PhpArray::new();
        options.insert("path_prefix", t("Path prefix", &[]));
        options.insert("domain", t("Domain", &[]));
        form.insert(
            "language_negotiation_url_part",
            el(&[
                ("#title", t("Part of the URL that determines language", &[])),
                ("#type", Value::str("radios")),
                ("#options", Value::Array(options)),
                (
                    "#default_value",
                    url.get("source").cloned().unwrap_or(Value::Null),
                ),
            ]),
        );
        let mut prefix = arr(&[
            ("#type", Value::str("details")),
            ("#tree", Value::Bool(true)),
            ("#title", t("Path prefix configuration", &[])),
            ("#open", Value::Bool(true)),
            (
                "#description",
                t(
                    "Language codes or other custom text to use as a path prefix for URL language detection. For the selected fallback language, this value may be left blank. <strong>Modifying this value may break existing URLs. Use with caution in a production environment.</strong> Example: Specifying \"deutsch\" as the path prefix code for German results in URLs like \"example.com/deutsch/contact\".",
                    &[],
                ),
            ),
            ("#states", states_visible("path_prefix")),
        ]);
        let mut domain = arr(&[
            ("#type", Value::str("details")),
            ("#tree", Value::Bool(true)),
            ("#title", t("Domain configuration", &[])),
            ("#open", Value::Bool(true)),
            (
                "#description",
                t(
                    "The domain names to use for these languages. <strong>Modifying this value may break existing URLs. Use with caution in a production environment.</strong> Example: Specifying \"de.example.com\" as language domain for German will result in a URL like \"http://de.example.com/contact\".",
                    &[],
                ),
            ),
            ("#states", states_visible("domain")),
        ]);
        let prefixes = url
            .get("prefixes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let domains = url
            .get("domains")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for language in &self.languages {
            let args = [
                ("%language", Value::str(&language.name)),
                ("%langcode", Value::str(&language.id)),
            ];
            let title = if language.id == self.default_langcode {
                t(
                    "%language (%langcode) path prefix (Default language)",
                    &args,
                )
            } else {
                t("%language (%langcode) path prefix", &args)
            };
            prefix.insert(
                language.id.as_str(),
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", title),
                    ("#maxlength", Value::Int(64)),
                    (
                        "#default_value",
                        prefixes
                            .get(language.id.as_str())
                            .cloned()
                            .unwrap_or_else(|| Value::str("")),
                    ),
                    ("#field_prefix", Value::str(&format!("{}/", self.base_url))),
                ]),
            );
            domain.insert(
                language.id.as_str(),
                el(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("%language (%langcode) domain", &args)),
                    ("#maxlength", Value::Int(128)),
                    (
                        "#default_value",
                        domains
                            .get(language.id.as_str())
                            .cloned()
                            .unwrap_or_else(|| Value::str("")),
                    ),
                ]),
            );
        }
        form.insert("prefix", Value::Array(prefix));
        form.insert("domain", Value::Array(domain));
        state.set_redirect("language.negotiation", PhpArray::new());
        config_form::build(&mut form);
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let part = state
            .get_value("language_negotiation_url_part")
            .map(php::to_str)
            .unwrap_or_default();
        let mut selected = php::to_str(
            &config_value(&self.env, "language.negotiation", &["selected_langcode"]).await?,
        );
        if selected == "site_default" {
            selected.clone_from(&self.default_langcode);
        }
        for language in &self.languages {
            let langcode = language.id.as_str();
            let value = group_value(state, "prefix", langcode);
            let name = format!("prefix][{langcode}");
            if value.is_empty() {
                if selected != langcode && part == "path_prefix" {
                    let url = rupal_routing::Url::from_route(
                        "language.negotiation_selected",
                        PhpArray::new(),
                        PhpArray::new(),
                    );
                    let href = ctx.url.as_ref().and_then(|f| f(&url)).unwrap_or_default();
                    state.set_error_by_name(
                        &name,
                        t(
                            "The prefix may only be left blank for the <a href=\":url\">selected detection fallback language.</a>",
                            &[(":url", Value::str(&href))],
                        ),
                    )?;
                }
            } else if value.contains('/') {
                state.set_error_by_name(&name, t("The prefix may not contain a slash.", &[]))?;
            } else if count_of(state, "prefix", &value) > 1 {
                state.set_error_by_name(
                    &name,
                    t(
                        "The prefix for %language, %value, is not unique.",
                        &[
                            ("%language", Value::str(&language.name)),
                            ("%value", Value::str(&value)),
                        ],
                    ),
                )?;
            }
        }
        for language in &self.languages {
            let langcode = language.id.as_str();
            let value = group_value(state, "domain", langcode);
            let name = format!("domain][{langcode}");
            if value.is_empty() {
                if part == "domain" {
                    state.set_error_by_name(
                        &name,
                        t(
                            "The domain may not be left blank for %language.",
                            &[("%language", Value::str(&language.name))],
                        ),
                    )?;
                }
            } else if count_of(state, "domain", &value) > 1 {
                state.set_error_by_name(
                    &name,
                    t(
                        "The domain for %language, %value, is not unique.",
                        &[
                            ("%language", Value::str(&language.name)),
                            ("%value", Value::str(&value)),
                        ],
                    ),
                )?;
            }
        }
        // Domain names contain no protocol, port or trailing slash.
        for language in &self.languages {
            let langcode = language.id.as_str();
            let value = group_value(state, "domain", langcode);
            if !value.is_empty() && value != "0" && url_host(&value).as_deref() != Some(&value) {
                state.set_error_by_name(
                    &format!("domain][{langcode}"),
                    t(
                        "The domain for %language may only contain the domain name, not a trailing slash, protocol and/or port.",
                        &[("%language", Value::str(&language.name))],
                    ),
                )?;
            }
        }
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let get = |k: &str| state.get_value(k).cloned().unwrap_or(Value::Null);
        config_form::set_and_save(
            &self.env,
            "language.negotiation",
            &[
                ("url.source", get("language_negotiation_url_part")),
                ("url.prefixes", get("prefix")),
                ("url.domains", get("domain")),
            ],
        )
        .await?;
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// `parse_url('http://' . str_replace(['http://', 'https://'], '', $value),
/// PHP_URL_HOST)`: the host of a domain value (`None` when there is none).
fn url_host(value: &str) -> Option<String> {
    let rest = value.replace("http://", "").replace("https://", "");
    // The authority ends at the first `/`, `?` or `#`.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = match host_port.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host_port,
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// `getStandardLanguageListWithoutConfigured()`: the standard languages not
/// yet added, English names translated, in `natcasesort()` order.
#[must_use]
pub fn standard_languages_without_configured(languages: &[Language]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = STANDARD_LANGUAGES
        .iter()
        .filter(|(code, _)| !languages.iter().any(|l| l.id == *code))
        .map(|(code, name)| ((*code).to_owned(), php::to_str(&t(name, &[]))))
        .collect();
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

/// `NegotiationBrowserForm`.
#[derive(Debug, Clone)]
pub struct NegotiationBrowserForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `getLanguages()`: the configurable languages.
    pub languages: Vec<Language>,
}

impl NegotiationBrowserForm {
    /// The options of the site language selects: the existing languages
    /// and the languages not yet added, in two groups.
    fn language_options(&self) -> PhpArray {
        let mut existing = PhpArray::new();
        for l in &self.languages {
            existing.insert(l.id.as_str(), Value::str(&l.name));
        }
        let mut standard = PhpArray::new();
        for (code, name) in standard_languages_without_configured(&self.languages) {
            standard.insert(code.as_str(), Value::str(&name));
        }
        if existing.is_empty() {
            return standard;
        }
        let mut options = PhpArray::new();
        options.insert(
            php::to_str(&t("Existing languages", &[])).as_str(),
            Value::Array(existing),
        );
        options.insert(
            php::to_str(&t("Languages not yet added", &[])).as_str(),
            Value::Array(standard),
        );
        options
    }
}

#[async_trait]
impl FormInterface for NegotiationBrowserForm {
    fn form_id(&self) -> String {
        "language_negotiation_configure_browser_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let options = Value::Array(self.language_options());
        let mut header = PhpArray::new();
        header.push(t("Browser language code", &[]));
        header.push(t("Site language", &[]));
        header.push(t("Operations", &[]));
        let mut mappings = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#attributes",
                el(&[("id", Value::str("language-negotiation-browser"))]),
            ),
            ("#empty", t("No browser language mappings available.", &[])),
        ]);
        // `language_get_browser_drupal_langcode_mappings()`: none while the
        // config is new.
        let map = config_value(&self.env, "language.mappings", &["map"]).await?;
        for (browser, drupal) in map.as_array().cloned().unwrap_or_default().iter() {
            let browser = String::from_utf8_lossy(&browser.to_php_string()).into_owned();
            let mut links = PhpArray::new();
            let mut params = PhpArray::new();
            params.insert("browser_langcode", Value::str(&browser));
            links.insert(
                "delete",
                el(&[
                    ("title", t("Delete", &[])),
                    (
                        "url",
                        rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                            "language.negotiation_browser_delete",
                            params,
                            PhpArray::new(),
                        )),
                    ),
                ]),
            );
            mappings.insert(
                browser.as_str(),
                el(&[
                    (
                        "browser_langcode",
                        el(&[
                            ("#title", t("Browser language code", &[])),
                            ("#title_display", Value::str("invisible")),
                            ("#type", Value::str("textfield")),
                            ("#default_value", Value::str(&browser)),
                            ("#size", Value::Int(20)),
                            ("#required", Value::Bool(true)),
                        ]),
                    ),
                    (
                        "drupal_langcode",
                        el(&[
                            ("#title", t("Site language", &[])),
                            ("#title_display", Value::str("invisible")),
                            ("#type", Value::str("select")),
                            ("#options", options.clone()),
                            ("#default_value", drupal.clone()),
                            ("#required", Value::Bool(true)),
                        ]),
                    ),
                    (
                        "operations",
                        el(&[
                            ("#type", Value::str("operations")),
                            ("#links", Value::Array(links)),
                        ]),
                    ),
                ]),
            );
        }
        form.insert("mappings", Value::Array(mappings));
        form.insert(
            "new_mapping",
            el(&[
                ("#type", Value::str("details")),
                ("#title", t("Add a new mapping", &[])),
                ("#tree", Value::Bool(true)),
                (
                    "browser_langcode",
                    el(&[
                        ("#type", Value::str("textfield")),
                        ("#title", t("Browser language code", &[])),
                        (
                            "#description",
                            t(
                                "Use language codes as <a href=\":w3ctags\">defined by the W3C</a> for interoperability. <em>Examples: \"en\", \"en-gb\" and \"zh-hant\".</em>",
                                &[(
                                    ":w3ctags",
                                    Value::str(
                                        "https://www.w3.org/International/articles/language-tags/",
                                    ),
                                )],
                            ),
                        ),
                        ("#size", Value::Int(20)),
                    ]),
                ),
                (
                    "drupal_langcode",
                    el(&[
                        ("#type", Value::str("select")),
                        ("#title", t("Site language", &[])),
                        ("#options", options),
                    ]),
                ),
            ]),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut unique = PhpArray::new();
        let mut last_key = String::new();
        let field = |data: &Value, k: &str| {
            data.as_array()
                .and_then(|a| a.get(k))
                .map(php::to_str)
                .unwrap_or_default()
        };
        let invalid = |code: &str| code.chars().any(|c| !(c.is_ascii_lowercase() || c == '-'));
        if let Some(Value::Array(mappings)) = state.get_value("mappings").cloned() {
            for (key, data) in mappings.iter() {
                last_key = String::from_utf8_lossy(&key.to_php_string()).into_owned();
                let browser = field(data, "browser_langcode");
                if unique.get(browser.as_str()).is_some() {
                    state.set_error_by_name(
                        "mappings][new_mapping][browser_langcode",
                        t("Browser language codes must be unique.", &[]),
                    )?;
                } else if invalid(&browser) {
                    state.set_error_by_name(
                        "mappings][new_mapping][browser_langcode",
                        t(
                            "Browser language codes can only contain lowercase letters and a hyphen(-).",
                            &[],
                        ),
                    )?;
                }
                unique.insert(
                    browser.as_str(),
                    Value::str(&field(data, "drupal_langcode")),
                );
            }
        }
        if let Some(data) = state.get_value("new_mapping").cloned() {
            let browser = field(&data, "browser_langcode");
            if !browser.is_empty() && browser != "0" {
                let name = format!("mappings][{last_key}][browser_langcode");
                if unique.get(browser.as_str()).is_some() {
                    state.set_error_by_name(
                        &name,
                        t("Browser language codes must be unique.", &[]),
                    )?;
                } else if invalid(&browser) {
                    state.set_error_by_name(
                        &name,
                        t(
                            "Browser language codes can only contain lowercase letters and a hyphen(-).",
                            &[],
                        ),
                    )?;
                }
                unique.insert(
                    browser.as_str(),
                    Value::str(&field(&data, "drupal_langcode")),
                );
            }
        }
        state.set("mappings", Value::Array(unique));
        Ok(())
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if let Some(Value::Array(mappings)) = state.get("mappings").cloned()
            && !mappings.is_empty()
        {
            // `$config->setData(['map' => $mappings])`: the whole data, no
            // `_core` key left.
            let mut data = PhpArray::new();
            data.insert("map", Value::Array(mappings));
            config_form::save(&self.env, "language.mappings", data).await?;
        }
        config_form::submit(&self.env, form, state, ctx).await
    }
}

async fn env(ctx: &PageContext, request: &ControllerRequest) -> Result<ConfigFormEnv, PageError> {
    Ok(ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
        .await?
        .with_overrides(request.services.settings.config_overrides.clone()))
}

fn languages(ctx: &PageContext) -> (Vec<Language>, String) {
    let list = LanguageList::from_config(&ctx.config.objects);
    (
        list.configurable().cloned().collect(),
        list.default_language().id,
    )
}

/// The controller of `language.negotiation_url` (`_form`).
#[plugin(Controller, id = "Drupal\\language\\Form\\NegotiationUrlForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\language\\Form\\NegotiationUrlForm"),
})]
#[derive(Debug)]
pub struct NegotiationUrlController;

impl CreatePlugin<Controller> for NegotiationUrlController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for NegotiationUrlController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "NegotiationUrlForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let (languages, default_langcode) = languages(ctx);
            let form = NegotiationUrlForm {
                env: env(ctx, request).await?,
                languages,
                default_langcode,
                base_url: format!("http://{}", rupal_page::form::http_host(ctx)),
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// The controller of `language.negotiation_browser` (`_form`).
#[plugin(Controller, id = "Drupal\\language\\Form\\NegotiationBrowserForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\language\\Form\\NegotiationBrowserForm"),
})]
#[derive(Debug)]
pub struct NegotiationBrowserController;

impl CreatePlugin<Controller> for NegotiationBrowserController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for NegotiationBrowserController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "NegotiationBrowserForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = NegotiationBrowserForm {
                env: env(ctx, request).await?,
                languages: languages(ctx).0,
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::url_host;

    #[test]
    fn url_host_is_parse_url_of_the_value_with_one_protocol() {
        assert_eq!(
            url_host("de.example.com").as_deref(),
            Some("de.example.com")
        );
        assert_eq!(
            url_host("https://de.example.com").as_deref(),
            Some("de.example.com")
        );
        assert_eq!(
            url_host("de.example.com:8080").as_deref(),
            Some("de.example.com")
        );
        assert_eq!(
            url_host("de.example.com/").as_deref(),
            Some("de.example.com")
        );
        assert_eq!(url_host("").as_deref(), None);
    }
}
