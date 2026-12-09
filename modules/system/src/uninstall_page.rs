//! `/admin/modules/uninstall` (`system.modules_uninstall`):
//! `ModulesUninstallForm`. The installed modules that are not
//! required, with the reasons of the uninstall validators
//! (`rupal_installer::module_installer::validate_uninstall()`) and the
//! installed modules that need them. The submit keeps the checked modules
//! for `ModulesUninstallConfirmForm` (`crate::modules_confirm`, which uninstalls them and swaps the running
//! site.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::form::form_page;
use rupal_page::hooks::PreprocessRegistration;
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};
use rupal_theme::preprocess::PreprocessContext;

use crate::modules_page::{ModuleInfo, module_list_with_profile};

/// What the form needs from the site.
#[derive(Debug, Clone)]
pub struct ModulesUninstallForm {
    modules: Vec<ModuleInfo>,
    installed: Vec<String>,
    /// Validator reasons by module.
    reasons: Vec<(String, Vec<String>)>,
    conn: Arc<rupal_database::Connection>,
    /// The request time (the expiry of the confirm step's list).
    request_time: i64,
}

impl ModulesUninstallForm {
    fn graph(&self) -> rupal_installer::extension::ModuleGraph {
        let vertices: Vec<(String, Vec<String>)> = self
            .modules
            .iter()
            .map(|m| (m.name.clone(), m.dependencies.clone()))
            .collect();
        rupal_installer::extension::ModuleGraph::search_and_sort(&vertices)
    }

    fn info(&self, name: &str) -> Option<&ModuleInfo> {
        self.modules.iter().find(|m| m.name == name)
    }
}

fn markup(s: &str) -> Value {
    let mut a = PhpArray::new();
    a.insert("#markup", Value::str(s));
    Value::Array(a)
}

/// The modules that the form lists: installed and not required, deprecated
/// and obsolete ones first, then by name (`strcasecmp()`).
fn uninstallable(modules: &[ModuleInfo], installed: &[String]) -> Vec<ModuleInfo> {
    let mut list: Vec<ModuleInfo> = modules
        .iter()
        .filter(|m| installed.contains(&m.name))
        .filter(|m| !matches!(m.info.get("required"), Some(Value::Bool(true))))
        .cloned()
        .collect();
    let unstable = |m: &ModuleInfo| {
        matches!(
            m.info.get("lifecycle").and_then(Value::as_str),
            Some("deprecated" | "obsolete")
        )
    };
    list.sort_by(|a, b| {
        let la = if unstable(a) { -1 } else { 1 };
        let lb = if unstable(b) { -1 } else { 1 };
        la.cmp(&lb).then_with(|| {
            a.label()
                .to_ascii_lowercase()
                .cmp(&b.label().to_ascii_lowercase())
        })
    });
    list
}

#[async_trait]
impl FormInterface for ModulesUninstallForm {
    fn form_id(&self) -> String {
        "system_modules_uninstall".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut filters = PhpArray::new();
        filters.insert("#type", Value::str("container"));
        let mut fa = PhpArray::new();
        fa.insert("class", php::list(&["table-filter", "js-show"]));
        filters.insert("#attributes", Value::Array(fa));
        let mut text = PhpArray::new();
        text.insert("#type", Value::str("search"));
        text.insert("#title", t("Filter modules", &[]));
        text.insert("#title_display", Value::str("invisible"));
        text.insert("#size", Value::Int(30));
        text.insert("#placeholder", t("Filter by name or description", &[]));
        text.insert(
            "#description",
            t("Enter a part of the module name or description", &[]),
        );
        let mut ta = PhpArray::new();
        ta.insert("class", php::list(&["table-filter-text"]));
        ta.insert("data-table", Value::str("#system-modules-uninstall"));
        ta.insert("autocomplete", Value::str("off"));
        text.insert("#attributes", Value::Array(ta));
        filters.insert("text", Value::Array(text));
        set(&mut form, "filters", Value::Array(filters));
        let list = uninstallable(&self.modules, &self.installed);
        let mut modules = PhpArray::new();
        if list.is_empty() {
            set(&mut form, "modules", Value::Array(modules));
            return Ok(form);
        }
        let graph = self.graph();
        let mut uninstall = PhpArray::new();
        uninstall.insert("#tree", Value::Bool(true));
        for module in &list {
            let label = module.label();
            let name = if label.is_empty() {
                module.name.clone()
            } else {
                label
            };
            let mut row = PhpArray::new();
            row.insert("#module_name", Value::str(&name));
            let mut display = rupal_component::html::escape(&name);
            let lifecycle = module
                .info
                .get("lifecycle")
                .and_then(Value::as_str)
                .unwrap_or("stable");
            let link = module
                .info
                .get("lifecycle_link")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if lifecycle != "stable" && !link.is_empty() {
                let mut cap = lifecycle.to_owned();
                if let Some(first) = cap.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                display.push_str(&format!(
                    " <a href=\"{}\" class=\"module-link--non-stable\" aria-label=\"View information on the {cap} status of the module {}\">({cap})</a>",
                    rupal_component::html::escape(link),
                    rupal_component::html::escape(&module.label())
                ));
            }
            row.insert("name", markup(&display));
            row.insert(
                "description",
                markup(
                    module
                        .info
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
            );
            let mut checkbox = PhpArray::new();
            checkbox.insert("#type", Value::str("checkbox"));
            checkbox.insert(
                "#title",
                t(
                    "Uninstall @module module",
                    &[("@module", Value::str(&name))],
                ),
            );
            checkbox.insert("#title_display", Value::str("invisible"));
            if let Some((_, reasons)) = self.reasons.iter().find(|(m, _)| *m == module.name) {
                let mut r = PhpArray::new();
                for reason in reasons {
                    r.push(rupal_render::markup::markup_value(reason));
                }
                row.insert("#validation_reasons", Value::Array(r));
                checkbox.insert("#disabled", Value::Bool(true));
            }
            let mut required_by = PhpArray::new();
            for dependent in graph.required_by(&module.name) {
                if !self.installed.contains(dependent) {
                    continue;
                }
                let dep_name = self
                    .info(dependent)
                    .map_or(dependent.clone(), ModuleInfo::label);
                let text = if *dependent != dep_name.to_lowercase().replace(' ', "_") {
                    format!("{dep_name} ({dependent})")
                } else {
                    dep_name
                };
                required_by.push(Value::str(&text));
                checkbox.insert("#disabled", Value::Bool(true));
            }
            if !required_by.is_empty() {
                row.insert("#required_by", Value::Array(required_by));
            }
            modules.insert(ArrayKey::php(module.name.as_bytes()), Value::Array(row));
            uninstall.insert(
                ArrayKey::php(module.name.as_bytes()),
                Value::Array(checkbox),
            );
        }
        set(&mut form, "modules", Value::Array(modules));
        set(&mut form, "uninstall", Value::Array(uninstall));
        let mut attached = php::arr(&form, "#attached");
        let mut libs = attached
            .get("library")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        libs.push(Value::str("system/drupal.system.modules"));
        attached.insert("library", Value::Array(libs));
        set(&mut form, "#attached", Value::Array(attached));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", t("Uninstall", &[]));
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert("submit", Value::Array(submit));
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if checked(state).is_empty() {
            state.set_error_by_name("", t("No modules selected.", &[]))?;
            state.set_redirect("system.modules_uninstall", PhpArray::new());
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // Save all the values in an expirable key value store (6 hours) and
        // redirect to the confirm form.
        let mut list = PhpArray::new();
        for m in checked(state) {
            list.push(Value::str(&m));
        }
        crate::modules_confirm::kv_set(
            &self.conn,
            crate::modules_confirm::UNINSTALL_COLLECTION,
            &ctx.uid.to_string(),
            &Value::Array(list),
            6 * 60 * 60,
            self.request_time,
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        state.set_redirect("system.modules_uninstall_confirm", PhpArray::new());
        Ok(())
    }
}

/// The checked modules (`array_keys(array_filter($form_state->getValue('uninstall')))`).
fn checked(state: &FormState) -> Vec<String> {
    match state.get_value("uninstall") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|(_, v)| !rupal_render::markup::php_empty(v))
            .map(|(k, _)| php::key_str(k))
            .collect(),
        _ => Vec::new(),
    }
}

/// `SystemAdminThemePreprocess::preprocessSystemModulesUninstall()`.
fn preprocess_system_modules_uninstall(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let Some(Value::Array(form)) = v.get("form").cloned() else {
        return;
    };
    let modules = php::arr(&form, "modules");
    let uninstall = php::arr(&form, "uninstall");
    let mut list = PhpArray::new();
    for key in php::children(&modules, true) {
        let Some(Value::Array(mut module)) = modules.get(key.clone()).cloned() else {
            continue;
        };
        let checkbox = uninstall.get(key.clone()).cloned().unwrap_or(Value::Null);
        module.insert(
            "module_name",
            module.get("#module_name").cloned().unwrap_or(Value::Null),
        );
        let id = checkbox
            .get("#id")
            .map(rupal_page::context::php_text)
            .unwrap_or_default();
        module.insert("checkbox", checkbox);
        module.insert("checkbox_id", Value::str(&id));
        let mut count = 0;
        let reasons = php::arr(&module, "#validation_reasons");
        if !reasons.is_empty() {
            count = reasons.len();
            module.insert("validation_reasons", Value::Array(reasons));
        }
        let required_by = php::arr(&module, "#required_by");
        if !required_by.is_empty() {
            module.insert("required_by", Value::Array(required_by));
            count += 1;
        }
        module.insert(
            "reasons_count",
            Value::Int(i64::try_from(count).unwrap_or(0)),
        );
        let attributes = php::arr(&module, "#attributes");
        module.insert(
            "attributes",
            rupal_theme::values::attribute_value(attributes),
        );
        list.push(Value::Array(module));
    }
    v.insert("modules", Value::Array(list));
}

/// Registers the preprocess callback of `system_modules_uninstall`.
pub fn register(args: &mut PreprocessRegistration<'_>) {
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemModulesUninstall",
        preprocess_system_modules_uninstall,
    );
}

/// `system.modules_uninstall`: the form page.
#[rupal_plugin::plugin(Controller, id = "Drupal\\system\\Form\\ModulesUninstallForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\system\\Form\\ModulesUninstallForm"),
})]
#[derive(Debug)]
pub struct ModulesUninstallController;

impl CreatePlugin<Controller> for ModulesUninstallController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ModulesUninstallController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "system.modules_uninstall needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = load_form(ctx, request).await?;
            form_page(&form, ctx, request, None).await
        })
    }
}

async fn load_form(
    _ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ModulesUninstallForm, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let storage = rupal_config::DatabaseStorage::cached(&conn);
    let ext = storage
        .read("", "core.extension")
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
        .unwrap_or(Value::Null);
    let names = |key: &str| -> Vec<String> {
        ext.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(k, _)| php::key_str(k)).collect())
            .unwrap_or_default()
    };
    let installed = names("module");
    let themes = names("theme");
    let profile = ext
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let modules = module_list_with_profile(&profile);
    let list: Vec<String> = uninstallable(&modules, &installed)
        .into_iter()
        .map(|m| m.name)
        .collect();
    let extensions = rupal_installer::extension::ExtensionList::declared();
    let reasons = rupal_installer::module_installer::validate_uninstall(
        &conn,
        &extensions,
        &profile,
        &themes,
        &list,
    )
    .await
    .map_err(|e| PageError::Setup(e.to_string()))?;
    Ok(ModulesUninstallForm {
        modules,
        installed,
        reasons,
        conn,
        request_time: request.services.time.request_time(),
    })
}
