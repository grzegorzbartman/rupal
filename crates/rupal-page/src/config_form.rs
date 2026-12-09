//! `ConfigFormBase`: the shared part of the simple
//! configuration forms (`system.logging_settings`, `system.site_information_settings`,
//! ...). A form calls these helpers from its [`FormInterface`] methods:
//!
//! - [`build`] in `build_form()` (`parent::buildForm()`: the "Save
//!   configuration" button, `#theme` `system_config_form`);
//! - [`load_default_values`] in `after_alter()`
//!   (`::loadDefaultValuesFromConfig`, a `#process` callback of the form
//!   root in PHP, so it also fills the elements that form alters add, like
//!   dblog's `dblog_row_limit`), with the config cache tags of
//!   `::storeConfigKeyToFormElementMap`;
//! - [`validate`] in `validate_form()` (the form values copied into each
//!   target config object, validated with the config schema constraints);
//! - [`submit`] in `submit_form()` (the values copied and saved through the
//!   schema cast, then "The configuration options have been saved.").
//!
//! Targets are strings (`'config.name:property.path'`) or `ConfigTarget`
//! objects with one property path ([`config_target`]: the
//! `fromConfig`/`toConfig` callables are registered by name,
//! [`ConfigTargetCallback`]). `::checkConfigOverrides` (the
//! "These values are overridden." status message) knows the `$config`
//! overrides of `settings.php` ([`ConfigFormEnv::overrides`]); module
//! overrides (config translations) are not checked.

use std::sync::{Arc, Mutex, OnceLock};

use rupal_config::schema::{SchemaRegistry, SiteServices, TypedConfig};
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormError, FormState};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::{PageContext, PageError};

/// The services of a config form: the database and the site's config
/// schema (`config.typed`) with the validation services.
#[derive(Clone)]
pub struct ConfigFormEnv {
    /// The site database (`config.storage`).
    pub conn: Arc<Connection>,
    /// The schema of the installed extensions.
    pub schema: Arc<SchemaRegistry>,
    /// The runtime data of the config constraints.
    pub validation: Arc<SiteServices>,
    /// `$config` of `settings.php` (`checkConfigOverrides()`).
    pub overrides: PhpArray,
}

impl std::fmt::Debug for ConfigFormEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConfigFormEnv")
    }
}

type Registries = Mutex<Vec<(String, Arc<SchemaRegistry>)>>;

fn registries() -> &'static Registries {
    static R: OnceLock<Registries> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Vec::new()))
}

fn key_names(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|(k, _)| php::key_str(k)).collect())
        .unwrap_or_default()
}

impl ConfigFormEnv {
    /// The services of the site of a page request: `core.extension` and the
    /// config names of the active storage.
    ///
    /// # Errors
    ///
    /// Database errors and schema files that cannot be read.
    pub async fn new(page: &PageContext, conn: Arc<Connection>) -> Result<Self, PageError> {
        let setup = |e: &dyn std::fmt::Display| PageError::Setup(format!("config form: {e}"));
        let storage = DatabaseStorage::cached(&conn);
        let extension = storage
            .read("", "core.extension")
            .await
            .map_err(|e| setup(&e))?
            .unwrap_or(Value::Array(PhpArray::new()));
        let extension = extension.as_array().cloned().unwrap_or_default();
        let modules = if page.modules.is_empty() {
            key_names(extension.get("module"))
        } else {
            page.modules.clone()
        };
        let themes = key_names(extension.get("theme"));
        let profile = extension
            .get("profile")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let site_root = Some(page.site_root.clone());
        let key = format!(
            "{}|{}|{}",
            profile.as_deref().unwrap_or_default(),
            modules.join(","),
            themes.join(",")
        );
        let cached = registries().lock().ok().and_then(|l| {
            l.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, r)| Arc::clone(r))
        });
        let schema = match cached {
            Some(r) => r,
            None => {
                let r = Arc::new(
                    SchemaRegistry::installed(profile.as_deref(), &modules, &themes)
                        .map_err(|e| setup(&e))?,
                );
                if let Ok(mut list) = registries().lock() {
                    list.push((key, Arc::clone(&r)));
                }
                r
            }
        };
        let config_names = storage.list_all("", "").await.map_err(|e| setup(&e))?;
        Ok(Self {
            conn,
            schema,
            validation: Arc::new(SiteServices {
                config_names,
                modules,
                themes,
                profile,
                site_root,
                config_objects: Default::default(),
            }),
            overrides: PhpArray::new(),
        })
    }

    /// The services of a controller request, with the `$config` overrides
    /// of its `settings.php`.
    ///
    /// # Errors
    ///
    /// As [`ConfigFormEnv::new`].
    pub async fn for_request(
        page: &PageContext,
        request: &crate::controller::ControllerRequest,
    ) -> Result<Self, PageError> {
        Ok(Self::new(page, Arc::clone(&request.services.conn))
            .await?
            .with_overrides(request.services.settings.config_overrides.clone()))
    }

    /// The `$config` overrides of `settings.php`
    /// ([`rupal_kernel::Settings::config_overrides`]).
    #[must_use]
    pub fn with_overrides(mut self, overrides: PhpArray) -> Self {
        self.overrides = overrides;
        self
    }

    /// `ImmutableConfig::hasOverrides($key)` for the `settings.php`
    /// overrides: the key exists in `$config[$name]` (even with a `NULL`
    /// value, `NestedArray::keyExists()`).
    pub fn has_override(&self, name: &str, key: &str) -> bool {
        override_exists(&self.overrides, name, key)
    }

    /// The raw data of a config object (`getEditable()`: no overrides);
    /// empty when it does not exist.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub async fn raw(&self, name: &str) -> rupal_form::Result<PhpArray> {
        let storage = DatabaseStorage::cached(&self.conn);
        Ok(storage
            .read("", name)
            .await
            .map_err(|e| FormError::Database(format!("config {name}: {e}")))?
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default())
    }
}

/// `NestedArray::keyExists($overrides[$name], explode('.', $key))`.
fn override_exists(overrides: &PhpArray, name: &str, key: &str) -> bool {
    let Some(Value::Array(mut v)) = overrides.get(name).cloned() else {
        return false;
    };
    let mut parts = key.split('.').peekable();
    while let Some(p) = parts.next() {
        match v.get(p) {
            None => return false,
            Some(_) if parts.peek().is_none() => return true,
            Some(Value::Array(a)) => v = a.clone(),
            Some(_) => return false,
        }
    }
    false
}

/// `Url::fromRoute($route)->toString()`: the path of a route without
/// parameters, with the outbound processors of the request's URL language.
///
/// # Errors
///
/// An unknown route.
pub fn route_path(
    page: &PageContext,
    routes: &rupal_routing::RouteProvider,
    route: &str,
) -> Result<String, PageError> {
    let url = rupal_routing::Url::from_route(route, PhpArray::new(), PhpArray::new());
    let context = page
        .request
        .language
        .url_context(crate::form::http_host(page));
    rupal_routing::UrlGenerator::new(routes, context)
        .to_string(&url)
        .map(|g| g.url)
        .map_err(|e| PageError::Setup(format!("url {route}: {e}")))
}

/// `ConfigFormBase::buildForm()`: the submit button and the theme.
pub fn build(form: &mut PhpArray) {
    let actions = php::arr_mut(form, "actions");
    actions.insert("#type", Value::str("actions"));
    let mut submit = PhpArray::new();
    submit.insert("#type", Value::str("submit"));
    submit.insert("#value", t("Save configuration", &[]));
    submit.insert("#button_type", Value::str("primary"));
    actions.insert("submit", Value::Array(submit));
    set(form, "#theme", Value::str("system_config_form"));
}

/// A `#config_target`: `(config name, property path)`, from a string
/// (`'system.date:first_day'`) or a [`config_target`] array.
fn parse_target(v: &Value) -> Option<(String, String)> {
    if let Value::Array(a) = v {
        let name = a.get("config_name")?.as_str()?;
        let path = a.get("property_path")?.as_str()?;
        return Some((name.to_owned(), path.to_owned()));
    }
    let s = v.as_str()?;
    let (name, path) = s.split_once(':')?;
    Some((name.to_owned(), path.to_owned()))
}

/// What a `toConfig` callable returns: a value, or `ToConfig::NoOp` /
/// `ToConfig::DeleteKey`.
#[derive(Debug, Clone, PartialEq)]
pub enum ToConfig {
    /// `$config->set($path, $value)`.
    Value(Value),
    /// `ToConfig::NoOp`: the config key is left as it is.
    NoOp,
    /// `ToConfig::DeleteKey`: `$config->clear($path)`.
    DeleteKey,
}

/// A `fromConfig` or `toConfig` callable of a `ConfigTarget` object,
/// registered by name (`inventory::submit!`): a form array cannot hold a
/// closure, so [`config_target`] stores the names.
#[derive(Debug)]
pub struct ConfigTargetCallback {
    /// The name in the `#config_target` array (PHP's callable name, e.g.
    /// `Drupal\system\Form\RegionalForm::loadDefaultTimeZone`).
    pub name: &'static str,
    /// The callable.
    pub callback: ConfigTargetFn,
}

/// The two kinds of `ConfigTarget` callables (one property path).
#[derive(Debug, Clone, Copy)]
pub enum ConfigTargetFn {
    /// `fromConfig`: the config value -> the element's `#default_value`.
    FromConfig(fn(&Value) -> Value),
    /// `toConfig`: the submitted value -> the config value.
    ToConfig(fn(&Value) -> ToConfig),
}

inventory::collect!(ConfigTargetCallback);

fn callback(name: &str) -> Option<ConfigTargetFn> {
    inventory::iter::<ConfigTargetCallback>
        .into_iter()
        .find(|c| c.name == name)
        .map(|c| c.callback)
}

/// `new ConfigTarget($config_name, $property_path, $fromConfig, $toConfig)`
/// as a `#config_target` value: the callables are the names of
/// [`ConfigTargetCallback`] registrations.
pub fn config_target(
    config_name: &str,
    property_path: &str,
    from_config: Option<&str>,
    to_config: Option<&str>,
) -> Value {
    let mut a = PhpArray::new();
    a.insert("config_name", Value::str(config_name));
    a.insert("property_path", Value::str(property_path));
    if let Some(f) = from_config {
        a.insert("from_config", Value::str(f));
    }
    if let Some(f) = to_config {
        a.insert("to_config", Value::str(f));
    }
    Value::Array(a)
}

/// The callable name of a `#config_target` array.
fn target_callable(v: Option<&Value>, key: &str) -> Option<String> {
    match v? {
        Value::Array(a) => a.get(key).and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

/// `ConfigTarget::getValue()`: `fromConfig` applied to the stored value.
fn from_config(target: Option<&Value>, value: Value) -> Value {
    match target_callable(target, "from_config").and_then(|n| callback(&n)) {
        Some(ConfigTargetFn::FromConfig(f)) => f(&value),
        _ => value,
    }
}

/// `ConfigTarget::setValue()`: `toConfig` applied to the submitted value.
fn to_config(name: Option<&str>, value: Value) -> ToConfig {
    match name.and_then(callback) {
        Some(ConfigTargetFn::ToConfig(f)) => f(&value),
        _ => ToConfig::Value(value),
    }
}

/// `$config->get($key)` on raw data.
fn get_path<'a>(data: &'a PhpArray, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let mut v = data.get(parts.next()?)?;
    for p in parts {
        v = v.as_array()?.get(p)?;
    }
    Some(v)
}

/// `$config->set($key, $value)` on raw data.
fn set_path(data: &mut PhpArray, path: &str, value: Value) {
    match path.split_once('.') {
        None => {
            data.insert(path, value);
        }
        Some((head, rest)) => {
            let child = php::arr_mut(data, head);
            set_path(child, rest, value);
        }
    }
}

/// `$config->clear($key)` on raw data.
fn clear_path(data: &mut PhpArray, path: &str) {
    match path.split_once('.') {
        None => {
            data.remove(path);
        }
        Some((head, rest)) => {
            if let Some(Value::Array(child)) = data.get_mut(head) {
                clear_path(child, rest);
            }
        }
    }
}

fn collect_targets(element: &PhpArray, out: &mut Vec<String>) {
    if let Some((name, _)) = element.get("#config_target").and_then(parse_target)
        && !out.contains(&name)
    {
        out.push(name);
    }
    for k in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get(k) {
            collect_targets(child, out);
        }
    }
}

/// The private property that marks an element whose target has a
/// `settings.php` override (read by [`check_config_overrides`]).
const OVERRIDDEN: &str = "#rupal_config_overridden";

/// The `#after_build` callback name of `::checkConfigOverrides`.
pub const CHECK_CONFIG_OVERRIDES: &str = "Drupal\\Core\\Form\\ConfigFormBase::checkConfigOverrides";

fn mark_overrides(element: &mut PhpArray, env: &ConfigFormEnv) -> bool {
    let mut any = false;
    if let Some((name, path)) = element.get("#config_target").and_then(parse_target)
        && env.has_override(&name, &path)
    {
        element.insert(OVERRIDDEN, Value::Bool(true));
        any = true;
    }
    for k in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get_mut(k) {
            any |= mark_overrides(child, env);
        }
    }
    any
}

fn overridden(element: &PhpArray, out: &mut Vec<(String, Value, String)>) {
    if element.contains_key(OVERRIDDEN)
        && let Some((name, _)) = element.get("#config_target").and_then(parse_target)
    {
        out.push((
            name,
            element.get("#title").cloned().unwrap_or(Value::Null),
            php::str_of(element, "#id"),
        ));
    }
    for k in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get(k) {
            overridden(child, out);
        }
    }
}

fn weight_of(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Int(n)) => *n as f64,
        Some(Value::Float(f)) => *f,
        Some(Value::String(s)) => String::from_utf8_lossy(s).trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `ConfigFormBase::checkConfigOverrides()` (an `#after_build` callback of
/// the form root): the status message with a link to each element whose
/// config key is overridden, above the other children.
///
/// # Errors
///
/// None; the signature is the one of `#after_build` callbacks.
pub fn check_config_overrides(
    mut form: PhpArray,
    _state: &mut FormState,
    _build: &mut rupal_form::builder::BuildContext,
) -> rupal_form::Result<PhpArray> {
    add_override_message(&mut form);
    Ok(form)
}

fn add_override_message(form: &mut PhpArray) {
    let mut found = Vec::new();
    overridden(form, &mut found);
    // The map is keyed by config name (first seen order), then by key.
    let mut names: Vec<String> = Vec::new();
    for (name, _, _) in &found {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let mut links = PhpArray::new();
    for name in &names {
        for (_, title, id) in found.iter().filter(|(n, _, _)| n == name) {
            let mut attributes = PhpArray::new();
            attributes.insert(
                "title",
                t("'@title' form element", &[("@title", title.clone())]),
            );
            let mut options = PhpArray::new();
            options.insert("fragment", Value::str(id));
            let url = rupal_routing::Url::from_route("<none>", PhpArray::new(), options);
            let mut link = PhpArray::new();
            link.insert("attributes", Value::Array(attributes));
            link.insert("url", rupal_theme::values::url_value(&url));
            link.insert("title", title.clone());
            links.push(Value::Array(link));
        }
    }
    if links.is_empty() {
        return;
    }
    let mut heading = PhpArray::new();
    heading.insert(
        "text",
        t(
            "These values are overridden. Changes on this form will be saved, but overrides will take precedence. See <a href=\"https://www.drupal.org/docs/drupal-apis/configuration-api/configuration-override-system\">configuration overrides documentation</a> for more information.",
            &[],
        ),
    );
    heading.insert("level", Value::str("div"));
    let mut output = PhpArray::new();
    output.insert("#theme", Value::str("links__config_overrides"));
    output.insert("#heading", Value::Array(heading));
    output.insert("#links", Value::Array(links));
    let mut status = PhpArray::new();
    status.push(Value::Array(output));
    let mut list = PhpArray::new();
    list.insert("status", Value::Array(status));
    let mut headings = PhpArray::new();
    headings.insert("status", t("Status message", &[]));
    let mut message = PhpArray::new();
    message.insert("#theme", Value::str("status_messages"));
    message.insert("#message_list", Value::Array(list));
    message.insert("#status_headings", Value::Array(headings));
    // array_reduce() with an `int` carry: the smallest child weight (at
    // most 0), minus one.
    let min = php::children(form, false)
        .into_iter()
        .filter_map(|k| form.get(k).and_then(Value::as_array))
        .map(|c| weight_of(c.get("#weight")))
        .fold(0.0_f64, f64::min);
    let mut wrapper = PhpArray::new();
    wrapper.insert("message", Value::Array(message));
    wrapper.insert("#weight", Value::Int(min.trunc() as i64 - 1));
    form.insert("config_override_status_messages", Value::Array(wrapper));
}

fn register(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.process(CHECK_CONFIG_OVERRIDES, check_config_overrides);
}

inventory::submit! {
    crate::form::FormCallbacksRegistration {
        module: "system",
        register,
    }
}

fn fill_defaults(element: &mut PhpArray, data: &[(String, PhpArray)]) {
    if !element.contains_key("#default_value")
        && let Some((name, path)) = element.get("#config_target").and_then(parse_target)
    {
        let value = data
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, d)| get_path(d, &path))
            .cloned()
            .unwrap_or(Value::Null);
        let value = from_config(element.get("#config_target"), value);
        element.insert("#default_value", value);
    }
    for k in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get_mut(k) {
            fill_defaults(child, data);
        }
    }
}

/// `::loadDefaultValuesFromConfig` and the cache tags of
/// `::storeConfigKeyToFormElementMap` (the config objects of the targets
/// and `getEditableConfigNames()`).
///
/// # Errors
///
/// Database errors.
pub async fn load_default_values(
    env: &ConfigFormEnv,
    form: &mut PhpArray,
    editable_config_names: &[&str],
) -> rupal_form::Result<()> {
    let mut names = Vec::new();
    collect_targets(form, &mut names);
    let mut data = Vec::new();
    for name in &names {
        data.push((name.clone(), env.raw(name).await?));
    }
    fill_defaults(form, &data);
    if mark_overrides(form, env) {
        php::push(form, "#after_build", Value::str(CHECK_CONFIG_OVERRIDES));
    }
    let mut tags: Vec<String> = Vec::new();
    for name in names
        .iter()
        .map(String::as_str)
        .chain(editable_config_names.iter().copied())
    {
        let tag = format!("config:{name}");
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if !tags.is_empty() {
        let cache = php::arr_mut(form, "#cache");
        let tag_list = php::arr_mut(cache, "tags");
        for tag in tags {
            if !tag_list
                .iter()
                .any(|(_, v)| v.as_str() == Some(tag.as_str()))
            {
                tag_list.push(Value::str(&tag));
            }
        }
    }
    Ok(())
}

/// One element with a `#config_target`: the config name, the property
/// path and the `#parents` of the element.
#[derive(Debug, Clone)]
struct Target {
    name: String,
    path: String,
    parents: Vec<ArrayKey>,
    to_config: Option<String>,
}

fn targets(element: &PhpArray, out: &mut Vec<Target>) {
    if let Some((name, path)) = element.get("#config_target").and_then(parse_target) {
        out.push(Target {
            name,
            path,
            parents: php::parents(element),
            to_config: target_callable(element.get("#config_target"), "to_config"),
        });
    }
    for k in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get(k) {
            targets(child, out);
        }
    }
}

fn config_names(list: &[Target]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in list {
        if !names.contains(&t.name) {
            names.push(t.name.clone());
        }
    }
    names
}

/// `copyFormValuesToConfig()`: the raw data of `name` with the submitted
/// values of its targets.
async fn copy_values(
    env: &ConfigFormEnv,
    name: &str,
    list: &[Target],
    state: &FormState,
) -> rupal_form::Result<PhpArray> {
    let mut data = env.raw(name).await?;
    for t in list.iter().filter(|t| t.name == name) {
        let value = state
            .get_value_at(&t.parents)
            .cloned()
            .unwrap_or(Value::Null);
        match to_config(t.to_config.as_deref(), value) {
            ToConfig::Value(v) => set_path(&mut data, &t.path, v),
            ToConfig::NoOp => {}
            ToConfig::DeleteKey => clear_path(&mut data, &t.path),
        }
    }
    Ok(data)
}

/// `ConfigFormBase::validateForm()`: the violations of the config schema
/// constraints on the element of their property path (or the whole form).
///
/// # Errors
///
/// Database and schema errors.
pub async fn validate(
    env: &ConfigFormEnv,
    form: &PhpArray,
    state: &mut FormState,
) -> rupal_form::Result<()> {
    let mut list = Vec::new();
    targets(form, &mut list);
    for name in config_names(&list) {
        let data = copy_values(env, &name, &list, state).await?;
        let schema_error = |e: &dyn std::fmt::Display| FormError::Logic(format!("{name}: {e}"));
        let has_schema = env
            .schema
            .has_config_schema(&name)
            .map_err(|e| schema_error(&e))?;
        if !has_schema {
            continue;
        }
        let tree = TypedConfig::create_from_name_and_data(&env.schema, &name, &Value::Array(data))
            .map_err(|e| schema_error(&e))?;
        let report = rupal_config::schema::validate(&env.schema, &tree, env.validation.as_ref())
            .map_err(|e| schema_error(&format!("{e:?}")))?;
        // One message per element (FormState::setErrorByName() keeps the
        // first); several on one element are "Entry n: ..." lines.
        let mut per_element: Vec<(String, Vec<(usize, String)>)> = Vec::new();
        for v in report.violations {
            let mut path = v.property_path.clone();
            let mut index = 0;
            let direct = list.iter().any(|t| t.name == name && t.path == path);
            if !direct
                && let Some((head, tail)) = path.rsplit_once('.')
                && let Ok(i) = tail.parse::<usize>()
            {
                index = i;
                path = head.to_owned();
            }
            let element = list
                .iter()
                .find(|t| t.name == name && t.path == path)
                .map(|t| php::implode_parents(&t.parents))
                .unwrap_or_default();
            match per_element.iter_mut().find(|(e, _)| *e == element) {
                Some((_, msgs)) => {
                    msgs.retain(|(i, _)| *i != index);
                    msgs.push((index, v.message));
                }
                None => per_element.push((element, vec![(index, v.message)])),
            }
        }
        for (element, msgs) in per_element {
            let message = if msgs.len() == 1 {
                rupal_render::markup::markup_value(&msgs[0].1)
            } else {
                let lines: Vec<String> = msgs
                    .iter()
                    .map(|(i, m)| {
                        php::format(
                            "Entry @human_index: @validation_error_message",
                            &[
                                ("@human_index", Value::Int(*i as i64 + 1)),
                                (
                                    "@validation_error_message",
                                    rupal_render::markup::markup_value(m),
                                ),
                            ],
                        )
                    })
                    .collect();
                rupal_render::markup::markup_value(&lines.join("\n"))
            };
            state.set_error_by_name(&element, message)?;
        }
    }
    Ok(())
}

/// `ConfigFormBase::submitForm()`: saves every target config object and
/// adds "The configuration options have been saved.".
///
/// # Errors
///
/// Database and schema errors.
pub async fn submit(
    env: &ConfigFormEnv,
    form: &PhpArray,
    state: &FormState,
    ctx: &FormContext,
) -> rupal_form::Result<()> {
    let mut list = Vec::new();
    targets(form, &mut list);
    for name in config_names(&list) {
        let data = copy_values(env, &name, &list, state).await?;
        save(env, &name, data).await?;
    }
    ctx.messenger.add_message(
        t("The configuration options have been saved.", &[]),
        "status",
    );
    Ok(())
}

/// `$config->setData($data)->save()` through the schema cast (with the
/// `config:<name>` cache tag invalidation of an existing object).
///
/// # Errors
///
/// Database and schema errors.
pub async fn save(env: &ConfigFormEnv, name: &str, data: PhpArray) -> rupal_form::Result<()> {
    let storage = DatabaseStorage::cached(&env.conn);
    let factory = ConfigFactory::new(&storage).with_schema(&env.schema);
    let err = |e: &dyn std::fmt::Display| FormError::Database(format!("config {name}: {e}"));
    let mut config = factory.get_editable(name).await.map_err(|e| err(&e))?;
    config.set_data(data);
    config.save().await.map_err(|e| err(&e))
}

/// `$this->config($name)->set($key, $value)->save()` for forms that save a
/// value themselves (`MenuLinksetSettingsForm`).
///
/// # Errors
///
/// Database and schema errors.
pub async fn set_and_save(
    env: &ConfigFormEnv,
    name: &str,
    sets: &[(&str, Value)],
) -> rupal_form::Result<()> {
    let mut data = env.raw(name).await?;
    for (k, v) in sets {
        set_path(&mut data, k, v.clone());
    }
    save(env, name, data).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_targets_without_a_default() {
        let mut form = PhpArray::new();
        let mut a = PhpArray::new();
        a.insert("#config_target", Value::str("system.logging:error_level"));
        form.insert("error_level", Value::Array(a));
        let mut b = PhpArray::new();
        b.insert("#config_target", Value::str("x.y:a.b"));
        b.insert("#default_value", Value::Null);
        form.insert("b", Value::Array(b));
        let mut names = Vec::new();
        collect_targets(&form, &mut names);
        assert_eq!(names, ["system.logging", "x.y"]);
        let mut data = PhpArray::new();
        data.insert("error_level", Value::str("hide"));
        fill_defaults(&mut form, &[("system.logging".into(), data)]);
        let el = form.get("error_level").and_then(Value::as_array).unwrap();
        assert_eq!(el.get("#default_value"), Some(&Value::str("hide")));
        let b = form.get("b").and_then(Value::as_array).unwrap();
        assert_eq!(b.get("#default_value"), Some(&Value::Null));
    }

    #[test]
    fn overrides_are_nested_keys_even_when_null() {
        let mut logging = PhpArray::new();
        logging.insert("error_level", Value::Null);
        let mut ui = PhpArray::new();
        ui.insert("show", Value::str("x"));
        logging.insert("ui", Value::Array(ui));
        let mut overrides = PhpArray::new();
        overrides.insert("system.logging", Value::Array(logging));
        assert!(override_exists(&overrides, "system.logging", "error_level"));
        assert!(override_exists(&overrides, "system.logging", "ui.show"));
        assert!(!override_exists(
            &overrides,
            "system.logging",
            "ui.show.more"
        ));
        assert!(!override_exists(&overrides, "system.logging", "other"));
        assert!(!override_exists(&overrides, "system.site", "name"));
    }

    #[test]
    fn override_message_links_marked_elements_above_the_children() {
        let mut form = PhpArray::new();
        let mut a = PhpArray::new();
        a.insert("#config_target", Value::str("system.logging:error_level"));
        a.insert("#title", Value::str("Error messages to display"));
        a.insert("#id", Value::str("edit-error-level"));
        a.insert(OVERRIDDEN, Value::Bool(true));
        a.insert("#weight", Value::Float(0.0));
        form.insert("error_level", Value::Array(a));
        let mut actions = PhpArray::new();
        actions.insert("#weight", Value::Int(100));
        form.insert("actions", Value::Array(actions));
        add_override_message(&mut form);
        let wrapper = form
            .get("config_override_status_messages")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(wrapper.get("#weight"), Some(&Value::Int(-1)));
        let output = wrapper
            .get("message")
            .and_then(Value::as_array)
            .and_then(|m| m.get("#message_list"))
            .and_then(Value::as_array)
            .and_then(|l| l.get("status"))
            .and_then(Value::as_array)
            .and_then(|l| l.get(0))
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(
            output.get("#theme"),
            Some(&Value::str("links__config_overrides"))
        );
        let links = output.get("#links").and_then(Value::as_array).unwrap();
        assert_eq!(links.len(), 1);

        let mut plain = PhpArray::new();
        plain.insert("x", Value::Array(PhpArray::new()));
        add_override_message(&mut plain);
        assert!(!plain.contains_key("config_override_status_messages"));
    }

    #[test]
    fn nested_property_paths() {
        let mut data = PhpArray::new();
        set_path(&mut data, "page.front", Value::str("/node"));
        assert_eq!(get_path(&data, "page.front"), Some(&Value::str("/node")));
        assert_eq!(get_path(&data, "page.403"), None);
    }
}
