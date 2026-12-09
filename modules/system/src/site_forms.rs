//! The site settings forms of system:
//!
//! - `SiteInformationForm` (`system.site_information_settings`, form ID
//!   `system_site_information_settings`): the paths are checked with the
//!   page's path validator and the route access of the current user
//!   (`PathValidator::isValid()`);
//! - `RegionalForm` (`system.regional_settings`, `system_regional_settings`):
//!   two `ConfigTarget` objects (`country.default` with a `toConfig`,
//!   `timezone.default` with `::loadDefaultTimeZone`), the country list of
//!   `CountryManager::getList()` and the zones of
//!   `TimeZoneFormHelper::getOptionsListByRegion()`;
//! - `DevelopmentSettingsForm` (`system.development_settings`,
//!   `development_settings_form`, a `FormBase`): the key value collection
//!   `development_settings` in PHP format (PHP reads it when it builds the
//!   container) and `DrupalKernel::invalidateContainer()` (the
//!   `cache_container` bin is emptied).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_menu::tree::RouteAccessChecker;
use rupal_page::config_form::{
    self, ConfigFormEnv, ConfigTargetCallback, ConfigTargetFn, ToConfig, config_target,
};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::path_validator::PagePathValidator;
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::{PathValidator, UrlTarget};
use rupal_update::bookkeeping::PhpKeyValue;

use crate::config_forms::{config_form_controller, el, env, form_error};

/// `PathValidator::isValid()`: the routed URL of the path and, for a route
/// other than `<front>`/`<none>`, the route access of the current user (the
/// access aware router). Parameters are not converted (a missing entity
/// still validates).
pub struct PathCheck {
    validator: PagePathValidator,
    /// `None` with `link to any page` (PHP's access unaware router).
    access: Option<Arc<dyn RouteAccessChecker>>,
}

impl std::fmt::Debug for PathCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PathCheck")
    }
}

impl PathCheck {
    /// The validator of a page request.
    pub fn new(ctx: &PageContext, request: &ControllerRequest) -> Self {
        Self {
            validator: PagePathValidator::new(ctx, &request.services.routes),
            access: if ctx.account.has_permission("link to any page") {
                None
            } else {
                ctx.menu.as_ref().map(|m| Arc::clone(&m.access))
            },
        }
    }

    /// `isValid($path)`.
    pub fn is_valid(&self, path: &str) -> bool {
        let Some(url) = self.validator.url_if_valid_without_access_check(path) else {
            return false;
        };
        match (&url.target, &self.access) {
            (UrlTarget::Route { name, parameters }, Some(access))
                if name != "<front>" && name != "<none>" =>
            {
                access.check_named_route(name, parameters).unwrap_or(true)
            }
            _ => true,
        }
    }
}

/// `SiteInformationForm`.
#[derive(Debug)]
pub struct SiteInformationForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `RequestContext::getCompleteBaseUrl()`.
    pub base_url: String,
    /// `path.validator`.
    pub paths: PathCheck,
}

fn textfield(title: &str, target: &str) -> PhpArray {
    el(&[
        ("#type", Value::str("textfield")),
        ("#title", t(title, &[])),
        ("#config_target", Value::str(target)),
    ])
}

fn details(title: &str) -> PhpArray {
    el(&[
        ("#type", Value::str("details")),
        ("#title", t(title, &[])),
        ("#open", Value::Bool(true)),
    ])
}

/// `$value[0] !== '/'` of a non-empty value.
fn lacks_slash(v: &str) -> bool {
    !v.is_empty() && v != "0" && !v.starts_with('/')
}

#[async_trait]
impl FormInterface for SiteInformationForm {
    fn form_id(&self) -> String {
        "system_site_information_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut site = details("Site details");
        let mut name = textfield("Site name", "system.site:name");
        name.insert("#required", Value::Bool(true));
        site.insert("site_name", Value::Array(name));
        let mut slogan = textfield("Slogan", "system.site:slogan");
        slogan.insert(
            "#description",
            t("How this is used depends on your site's theme.", &[]),
        );
        slogan.insert("#maxlength", Value::Int(255));
        site.insert("site_slogan", Value::Array(slogan));
        site.insert(
            "site_mail",
            Value::Array(el(&[
                ("#type", Value::str("email")),
                ("#title", t("Email address", &[])),
                ("#config_target", Value::str("system.site:mail")),
                (
                    "#description",
                    t(
                        "The <em>From</em> address in automated emails sent during registration and new password requests, and other notifications. (Use an address ending in your site's domain to help prevent this email being flagged as spam.)",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        form.insert("site_information", Value::Array(site));

        let mut front = details("Front page");
        let mut frontpage = textfield("Default front page", "system.site:page.front");
        frontpage.insert("#required", Value::Bool(true));
        frontpage.insert("#size", Value::Int(40));
        frontpage.insert(
            "#description",
            t("Specify a relative URL to display as the front page.", &[]),
        );
        frontpage.insert("#field_prefix", Value::str(&self.base_url));
        front.insert("site_frontpage", Value::Array(frontpage));
        form.insert("front_page", Value::Array(front));

        let mut errors = details("Error pages");
        let mut e403 = textfield("Default 403 (access denied) page", "system.site:page.403");
        e403.insert("#size", Value::Int(40));
        e403.insert(
            "#description",
            t(
                "This page is displayed when the requested document is denied to the current user. Leave blank to display a generic \"access denied\" page.",
                &[],
            ),
        );
        errors.insert("site_403", Value::Array(e403));
        let mut e404 = textfield("Default 404 (not found) page", "system.site:page.404");
        e404.insert("#size", Value::Int(40));
        e404.insert(
            "#description",
            t(
                "This page is displayed when no other content matches the requested document. Leave blank to display a generic \"page not found\" page.",
                &[],
            ),
        );
        errors.insert("site_404", Value::Array(e404));
        form.insert("error_page", Value::Array(errors));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &[]).await
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value =
            |state: &FormState, k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let slash = |path: &str| {
            t(
                "The path '%path' has to start with a slash.",
                &[("%path", Value::str(path))],
            )
        };
        let invalid = |path: &str| {
            t(
                "Either the path '%path' is invalid or you do not have access to it.",
                &[("%path", Value::str(path))],
            )
        };
        let front = value(state, "site_frontpage");
        if lacks_slash(&front) {
            state.set_error_by_name("site_frontpage", slash(&front))?;
        }
        if !self.paths.is_valid(&front) {
            state.set_error_by_name("site_frontpage", invalid(&front))?;
        }
        for key in ["site_403", "site_404"] {
            let v = value(state, key);
            if lacks_slash(&v) {
                state.set_error_by_name(key, slash(&v))?;
            }
        }
        for key in ["site_403", "site_404"] {
            let v = value(state, key);
            if !state.is_value_empty(key) && !self.paths.is_valid(&v) {
                state.set_error_by_name(key, invalid(&v))?;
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
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// The `toConfig` of `country.default`: `fn(?string $value) => $value ?: NULL`.
const COUNTRY_TO_CONFIG: &str = "Drupal\\system\\Form\\RegionalForm::countryToConfig";
/// `RegionalForm::loadDefaultTimeZone()`.
const LOAD_DEFAULT_TIME_ZONE: &str = "Drupal\\system\\Form\\RegionalForm::loadDefaultTimeZone";

fn php_truthy(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) | Value::Int(0) => false,
        Value::String(s) => !(s.is_empty() || s.as_slice() == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

fn country_to_config(v: &Value) -> ToConfig {
    ToConfig::Value(if php_truthy(v) {
        v.clone()
    } else {
        Value::Null
    })
}

/// `$value ?: date_default_timezone_get()`: PHP's default zone is the one
/// that Drupal set for the request (`system.date:timezone.default` or the
/// user's), `UTC` when none is stored.
fn load_default_time_zone(v: &Value) -> Value {
    if php_truthy(v) {
        v.clone()
    } else {
        Value::str("UTC")
    }
}

inventory::submit! {
    ConfigTargetCallback {
        name: COUNTRY_TO_CONFIG,
        callback: ConfigTargetFn::ToConfig(country_to_config),
    }
}

inventory::submit! {
    ConfigTargetCallback {
        name: LOAD_DEFAULT_TIME_ZONE,
        callback: ConfigTargetFn::FromConfig(load_default_time_zone),
    }
}

/// `CountryManager::getList()`: the standard list sorted by the translated
/// names (`natcasesort()`); no module alters the list in core.
pub fn country_list() -> PhpArray {
    let mut list: Vec<(&str, Value)> = crate::countries::COUNTRIES
        .iter()
        .map(|(code, name)| (*code, t(name, &[])))
        .collect();
    list.sort_by(|a, b| {
        rupal_config::entity::strnatcasecmp(
            php::to_str(&a.1).as_bytes(),
            php::to_str(&b.1).as_bytes(),
        )
    });
    let mut out = PhpArray::new();
    for (code, name) in list {
        out.insert(code, name);
    }
    out
}

/// `RegionalForm`.
#[derive(Debug, Clone)]
pub struct RegionalForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for RegionalForm {
    fn form_id(&self) -> String {
        "system_regional_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut locale = details("Locale");
        let mut class = PhpArray::new();
        class.insert("class", php::list(&["country-detect"]));
        locale.insert(
            "site_default_country",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("Default country", &[])),
                ("#empty_value", Value::str("")),
                (
                    "#config_target",
                    config_target(
                        "system.date",
                        "country.default",
                        None,
                        Some(COUNTRY_TO_CONFIG),
                    ),
                ),
                ("#options", Value::Array(country_list())),
                ("#attributes", Value::Array(class)),
            ])),
        );
        let mut days = PhpArray::new();
        for (i, d) in [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ]
        .iter()
        .enumerate()
        {
            days.insert(i as i64, t(d, &[]));
        }
        locale.insert(
            "date_first_day",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("First day of week", &[])),
                ("#config_target", Value::str("system.date:first_day")),
                ("#options", Value::Array(days)),
            ])),
        );
        form.insert("locale", Value::Array(locale));
        let mut timezone = details("Time zones");
        timezone.insert(
            "date_default_timezone",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("Default time zone", &[])),
                (
                    "#config_target",
                    config_target(
                        "system.date",
                        "timezone.default",
                        Some(LOAD_DEFAULT_TIME_ZONE),
                        None,
                    ),
                ),
                (
                    "#options",
                    Value::Array(rupal_form::timezone::options_list_by_region(false)),
                ),
            ])),
        );
        form.insert("timezone", Value::Array(timezone));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &[]).await
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::submit(&self.env, form, state, ctx).await
    }
}

rupal_form::declare_form_alter! {
    /// `hook_form_system_regional_settings_alter()`: alters of
    /// [`RegionalForm`] (user's configurable time zone settings).
    pub struct FormSystemRegionalSettingsAlter: "form_system_regional_settings_alter";
}

/// The key value collection of [`DevelopmentSettingsForm`].
const DEVELOPMENT_SETTINGS: &str = "development_settings";

/// `DevelopmentSettingsForm` (a `FormBase`).
#[derive(Debug, Clone)]
pub struct DevelopmentSettingsForm {
    /// The database (`keyvalue`, PHP format).
    pub conn: Arc<rupal_database::Connection>,
}

fn bool_of(v: Option<Value>) -> bool {
    v.as_ref().is_some_and(php_truthy)
}

#[async_trait]
impl FormInterface for DevelopmentSettingsForm {
    fn form_id(&self) -> String {
        "development_settings_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let kv = PhpKeyValue::new(&self.conn, DEVELOPMENT_SETTINGS);
        let get =
            |name: &'static str| async move { kv.get(name).await.map_err(|e| form_error(&e)) };
        let twig_debug = get("twig_debug").await?.unwrap_or(Value::Bool(false));
        let twig_cache_disable = get("twig_cache_disable")
            .await?
            .unwrap_or(Value::Bool(false));
        let bins = get("disable_rendered_output_cache_bins")
            .await?
            .unwrap_or(Value::Bool(false));
        let debug_on = php_truthy(&twig_debug);
        let cache_on = php_truthy(&twig_cache_disable);
        form.insert(
            "description",
            Value::Array(el(&[(
                "#plain_text",
                t(
                    "These settings should only be enabled on development environments and never on production.",
                    &[],
                ),
            )])),
        );
        let conditions = || {
            let mut checked = PhpArray::new();
            checked.insert("checked", Value::Bool(true));
            let mut c = PhpArray::new();
            c.insert(
                "input[data-drupal-selector=\"edit-twig-development-mode\"]",
                Value::Array(checked),
            );
            c
        };
        form.insert(
            "disable_rendered_output_cache_bins",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Do not cache markup", &[])),
                (
                    "#description",
                    t(
                        "Disables render cache, dynamic page cache, and page cache.",
                        &[],
                    ),
                ),
                ("#default_value", bins),
            ])),
        );
        form.insert(
            "twig_development_mode",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Twig development mode", &[])),
                ("#description", t("Exposes Twig development settings.", &[])),
                ("#default_value", Value::Bool(debug_on || cache_on)),
            ])),
        );
        let mut visible = PhpArray::new();
        visible.insert("visible", Value::Array(conditions()));
        let mut fieldset = el(&[
            ("#type", Value::str("fieldset")),
            ("#title", t("Twig development mode", &[])),
            ("#states", Value::Array(visible)),
        ]);
        let mut debug = el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Twig debug mode", &[])),
            (
                "#description",
                t(
                    "Provides Twig's <code>dump()</code> function for debugging, outputs template suggestions to HTML comments, and automatically recompile Twig templates after changes.",
                    &[],
                ),
            ),
            ("#default_value", twig_debug),
        ]);
        let mut cache = el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Disable Twig cache", &[])),
            (
                "#description",
                t(
                    "Twig templates are not cached and are always compiled when rendered.",
                    &[],
                ),
            ),
            ("#default_value", twig_cache_disable),
        ]);
        if !debug_on && !cache_on {
            for e in [&mut debug, &mut cache] {
                let mut states = PhpArray::new();
                states.insert("checked", Value::Array(conditions()));
                e.insert("#states", Value::Array(states));
            }
        }
        fieldset.insert("twig_debug", Value::Array(debug));
        fieldset.insert("twig_cache_disable", Value::Array(cache));
        form.insert("twig_development", Value::Array(fieldset));
        let actions = php::arr_mut(&mut form, "actions");
        actions.insert("#type", Value::str("actions"));
        actions.insert(
            "submit",
            Value::Array(el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save settings", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let kv = PhpKeyValue::new(&self.conn, DEVELOPMENT_SETTINGS);
        let err = |e: &dyn std::fmt::Display| form_error(e);
        let bins_previous = bool_of(
            kv.get("disable_rendered_output_cache_bins")
                .await
                .map_err(|e| err(&e))?,
        );
        let flag = |k: &str| state.get_value(k).is_some_and(php_truthy);
        let bins = flag("disable_rendered_output_cache_bins");
        if bins {
            kv.set("disable_rendered_output_cache_bins", &Value::Bool(true))
                .await
                .map_err(|e| err(&e))?;
        } else {
            kv.delete("disable_rendered_output_cache_bins")
                .await
                .map_err(|e| err(&e))?;
        }
        let mode = flag("twig_development_mode");
        // getMultiple(): only the keys that exist, in the order asked.
        let mut previous = Vec::new();
        for k in ["twig_debug", "twig_cache_disable"] {
            if let Some(v) = kv.get(k).await.map_err(|e| err(&e))? {
                previous.push((k, v));
            }
        }
        let wanted = [
            ("twig_debug", Value::Bool(flag("twig_debug"))),
            (
                "twig_cache_disable",
                Value::Bool(flag("twig_cache_disable")),
            ),
        ];
        let invalidate = if mode {
            // `$previous !== $wanted`: same keys, order and values (bools).
            let same = previous.len() == wanted.len()
                && previous
                    .iter()
                    .zip(wanted.iter())
                    .all(|((ka, va), (kb, vb))| ka == kb && va == vb);
            for (k, v) in &wanted {
                kv.set(k, v).await.map_err(|e| err(&e))?;
            }
            !same
        } else {
            for (k, _) in &wanted {
                kv.delete(k).await.map_err(|e| err(&e))?;
            }
            true
        };
        if invalidate || bins_previous != bins {
            // DrupalKernel::invalidateContainer(): cache.container->deleteAll().
            // A missing bin is empty (`DatabaseBackend::catchException()`).
            if let Err(e) = self
                .conn
                .query("DELETE FROM {cache_container}", &rupal_database::args![])
                .await
                && self
                    .conn
                    .table_exists("cache_container")
                    .await
                    .map_err(|e| err(&e))?
            {
                return Err(err(&e));
            }
        }
        ctx.messenger
            .add_message(t("The settings have been saved.", &[]), "status");
        Ok(())
    }
}

config_form_controller!(
    SiteInformationController,
    "Drupal\\system\\Form\\SiteInformationForm",
    |ctx, request| SiteInformationForm {
        env: env(ctx, request).await?,
        base_url: format!("http://{}", rupal_page::form::http_host(ctx)),
        paths: PathCheck::new(ctx, request),
    }
);

config_form_controller!(
    RegionalController,
    "Drupal\\system\\Form\\RegionalForm",
    |ctx, request| RegionalForm {
        env: env(ctx, request).await?
    }
);

/// The controller of `DevelopmentSettingsForm` (`_form`).
#[plugin(
    Controller,
    id = "Drupal\\system\\Form\\DevelopmentSettingsForm",
    definition = ControllerDefinition {
        callable: Cow::Borrowed("Drupal\\system\\Form\\DevelopmentSettingsForm")
    }
)]
#[derive(Debug)]
pub struct DevelopmentSettingsController;

impl CreatePlugin<Controller> for DevelopmentSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DevelopmentSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "DevelopmentSettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = DevelopmentSettingsForm {
                conn: Arc::clone(&request.services.conn),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
