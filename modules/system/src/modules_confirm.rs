//! The confirm steps of the module pages:
//!
//! - `ModulesListForm::buildModuleList()` ([`build_module_list`]): the
//!   modules to install, the dependencies that the user did not select and
//!   the non-stable modules. With dependencies or non-stable modules the
//!   form stores the list in the expirable key/value collection
//!   `module_list` (key: the user ID, 60 seconds, PHP's serialized array)
//!   and redirects to `ModulesListConfirmForm`
//!   (`system.modules_list_confirm`) or `ModulesListNonStableConfirmForm`
//!   (`system.modules_list_non_stable_confirm`).
//! - `ModulesUninstallForm` stores the checked modules in
//!   `modules_uninstall` (6 hours) and redirects to
//!   `ModulesUninstallConfirmForm` (`system.modules_uninstall_confirm`),
//!   which lists the modules and the configuration that the uninstall
//!   updates or deletes (`addDependencyListsToForm()`).
//!
//! The installs and uninstalls are `rupal_installer::module_installer`'s;
//! the running site is swapped afterwards.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::arr;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};
use rupal_routing::Url;

use crate::modules_page::{ModuleInfo, module_list, module_list_with_profile};

/// The collection of `ModulesListForm` (`keyvalue.expirable` `module_list`).
pub const LIST_COLLECTION: &str = "module_list";
/// The collection of `ModulesUninstallForm`.
pub const UNINSTALL_COLLECTION: &str = "modules_uninstall";

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// `DatabaseStorageExpirable::setWithExpire()` with PHP's serialized value.
///
/// # Errors
///
/// A database error.
pub async fn kv_set(
    conn: &rupal_database::Connection,
    collection: &str,
    key: &str,
    value: &Value,
    expire: i64,
    now: i64,
) -> Result<(), rupal_database::Error> {
    let mut q = conn.merge("key_value_expire");
    q.keys([
        ("collection", rupal_database::Value::from(collection)),
        ("name", rupal_database::Value::from(key)),
    ])
    .fields([
        (
            "value",
            rupal_database::Value::Bytes(rupal_php_compat::serialize(value)),
        ),
        ("expire", rupal_database::Value::Int(now + expire)),
    ]);
    conn.execute_merge(&q).await?;
    Ok(())
}

/// `DatabaseStorageExpirable::get()`: the value when it has not expired.
///
/// # Errors
///
/// A database error.
pub async fn kv_get(
    conn: &rupal_database::Connection,
    collection: &str,
    key: &str,
    now: i64,
) -> Result<Option<Value>, rupal_database::Error> {
    let rows = conn
        .fetch_all(
            "SELECT [value] FROM {key_value_expire} WHERE [collection] = :collection AND [name] = :name AND [expire] > :now",
            &rupal_database::args![":collection" => collection, ":name" => key, ":now" => now],
        )
        .await?;
    Ok(rows
        .first()
        .and_then(|r| r.get("value"))
        .and_then(|v| match v {
            rupal_database::Value::Bytes(b) => Some(b.clone()),
            other => other.to_php_string().map(String::into_bytes),
        })
        .and_then(|bytes| rupal_keyvalue::decode_stored_php(&bytes).ok()))
}

/// `delete($key)`.
///
/// # Errors
///
/// A database error.
pub async fn kv_delete(
    conn: &rupal_database::Connection,
    collection: &str,
    key: &str,
) -> Result<(), rupal_database::Error> {
    conn.query(
        "DELETE FROM {key_value_expire} WHERE [collection] = :collection AND [name] = :name",
        &rupal_database::args![":collection" => collection, ":name" => key],
    )
    .await?;
    Ok(())
}

/// `ModulesListForm::buildModuleList()`'s array.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleList {
    /// `install`: name => label, the selected modules first.
    pub install: Vec<(String, String)>,
    /// `dependencies`: module => (dependency => label), the dependencies
    /// that were not selected.
    pub dependencies: Vec<(String, Vec<(String, String)>)>,
    /// `non_stable`: name => label.
    pub non_stable: Vec<(String, String)>,
}

fn pairs(v: &[(String, String)]) -> Value {
    let mut a = PhpArray::new();
    for (k, l) in v {
        a.insert(ArrayKey::php(k.as_bytes()), Value::str(l));
    }
    Value::Array(a)
}

fn read_pairs(v: Option<&Value>) -> Vec<(String, String)> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, v)| (php::key_str(k), php::to_str(v)))
                .collect()
        })
        .unwrap_or_default()
}

impl ModuleList {
    /// The PHP array that the key/value store keeps.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut deps = PhpArray::new();
        for (m, d) in &self.dependencies {
            deps.insert(ArrayKey::php(m.as_bytes()), pairs(d));
        }
        let mut a = PhpArray::new();
        a.insert("install", pairs(&self.install));
        a.insert("dependencies", Value::Array(deps));
        a.insert("non_stable", pairs(&self.non_stable));
        Value::Array(a)
    }

    /// The list from the key/value store (`None`: empty, like PHP's `!$this->modules`).
    #[must_use]
    pub fn from_value(v: &Value) -> Option<Self> {
        let a = v.as_array().filter(|a| !a.is_empty())?;
        Some(Self {
            install: read_pairs(a.get("install")),
            dependencies: a
                .get("dependencies")
                .and_then(Value::as_array)
                .map(|d| {
                    d.iter()
                        .map(|(k, v)| (php::key_str(k), read_pairs(Some(v))))
                        .collect()
                })
                .unwrap_or_default(),
            non_stable: read_pairs(a.get("non_stable")),
        })
    }

    /// The machine names to install.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.install.iter().map(|(n, _)| n.clone()).collect()
    }
}

/// `buildModuleList()` for the `selected` modules (the required modules
/// that are not installed and the checked ones, in the order of the
/// module list): `getModulesToInstall()` (without the check that this
/// binary has the modules: the install reports it), the selected modules
/// first, `classifyByStability()` and `groupDependenciesByParent()`.
///
/// # Errors
///
/// PHP's message of a missing module or dependency.
pub fn build_module_list(
    modules: &[ModuleInfo],
    profile: &str,
    installed: &[String],
    selected: &[String],
) -> Result<ModuleList, String> {
    let extensions = rupal_installer::extension::ExtensionList::declared();
    let resolved = rupal_installer::module_installer::modules_to_install(
        &extensions,
        profile,
        installed,
        selected,
        |_| true,
    )
    .map_err(|e| e.to_string())?;
    let mut ordered: Vec<String> = selected
        .iter()
        .filter(|m| resolved.contains(m))
        .cloned()
        .collect();
    ordered.extend(resolved.iter().filter(|m| !selected.contains(m)).cloned());
    let info = |name: &str| modules.iter().find(|m| m.name == name);
    let label = |name: &str| info(name).map_or_else(|| name.to_owned(), ModuleInfo::label);
    let mut out = ModuleList::default();
    for name in &ordered {
        out.install.push((name.clone(), label(name)));
        let lifecycle = info(name)
            .and_then(|m| m.info.get("lifecycle"))
            .and_then(Value::as_str)
            .unwrap_or("stable");
        if lifecycle != "stable" {
            out.non_stable.push((name.clone(), label(name)));
        }
    }
    let added: Vec<&String> = ordered.iter().filter(|m| !selected.contains(m)).collect();
    let graph = extensions.module_graph(profile);
    for name in &ordered {
        let deps: Vec<(String, String)> = graph
            .requires(name)
            .iter()
            .filter(|d| added.contains(d))
            .map(|d| (d.clone(), label(d)))
            .collect();
        if !deps.is_empty() {
            out.dependencies.push((name.clone(), deps));
        }
    }
    Ok(out)
}

/// `ModulesEnabledTrait::modulesEnabledConfirmationMessage()`.
#[must_use]
pub fn enabled_message(
    install: &[(String, String)],
    can_administer_permissions: bool,
    permissions_url: Option<String>,
) -> Value {
    let names: Vec<&str> = install.iter().map(|(_, l)| l.as_str()).collect();
    let machine: Vec<&str> = install.iter().map(|(n, _)| n.as_str()).collect();
    let joined = names.join(", ");
    let count = i64::try_from(install.len()).unwrap_or(0);
    // The permissions page of the modules: `administer permissions` and a
    // module that provides permissions (`UserPermissionsModuleSpecificForm::access()`).
    let link = permissions_url.filter(|_| {
        can_administer_permissions
            && machine
                .iter()
                .any(|m| rupal_page::admin_list::provides_permissions(m))
    });
    let args_base = vec![
        ("%name", Value::str(&joined)),
        ("%names", Value::str(&joined)),
        ("@count", Value::Int(count)),
    ];
    match link {
        Some(url) => {
            let mut args = args_base;
            args.push((":link", Value::str(&url)));
            if count == 1 {
                t(
                    "Module %name has been installed. Configure <a href=\":link\">related permissions</a>.",
                    &args,
                )
            } else {
                t(
                    "@count modules have been installed: %names. Configure <a href=\":link\">related permissions</a>.",
                    &args,
                )
            }
        }
        None => {
            if count == 1 {
                t("Module %name has been installed.", &args_base)
            } else {
                t("@count modules have been installed: %names.", &args_base)
            }
        }
    }
}

/// `ModuleInstaller::install()`/`uninstall()`'s rows: "%module module
/// installed." (or "uninstalled.") on the `system` channel for each
/// module, in the order of the operation.
pub async fn log_modules(
    log: &rupal_page::config_entity::LogContext,
    conn: &Arc<rupal_database::Connection>,
    modules: &[String],
    installed: bool,
) {
    let message = if installed {
        "%module module installed."
    } else {
        "%module module uninstalled."
    };
    for m in modules {
        log.log(
            conn,
            rupal_logger::RfcLogLevel::Info,
            "system",
            message,
            &[("%module", m.clone())],
            "",
        )
        .await;
    }
}

/// The URL of `user.admin_permissions.module` for the installed modules.
#[must_use]
pub fn permissions_url(ctx: &FormContext, install: &[(String, String)]) -> Option<String> {
    let names: Vec<&str> = install.iter().map(|(n, _)| n.as_str()).collect();
    let url = Url::from_route(
        "user.admin_permissions.module",
        arr(&[("modules", Value::str(&names.join(",")))]),
        PhpArray::new(),
    );
    ctx.url.as_ref().and_then(|f| f(&url))
}

/// Which confirm form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListConfirmKind {
    /// `ModulesListConfirmForm`.
    Dependencies,
    /// `ModulesListNonStableConfirmForm`.
    NonStable,
}

/// `ModulesListConfirmForm` and `ModulesListNonStableConfirmForm`.
#[derive(Debug, Clone)]
pub struct ModulesListConfirmForm {
    kind: ListConfirmKind,
    list: ModuleList,
    /// `lifecycle` and `origin` (`core` or not) of the non-stable modules.
    lifecycles: Vec<(String, String, bool, String)>,
    conn: Arc<rupal_database::Connection>,
    uid: u64,
    can_administer_permissions: bool,
    log: rupal_page::config_entity::LogContext,
    changed: Arc<std::sync::atomic::AtomicBool>,
}

impl ModulesListConfirmForm {
    /// `buildNonStableInfo()`: experimental names, deprecated links, and
    /// whether a deprecated module is in core / contrib.
    fn non_stable_info(&self) -> (Vec<String>, Vec<Value>, bool, bool) {
        let mut experimental = Vec::new();
        let mut deprecated = Vec::new();
        let (mut core, mut contrib) = (false, false);
        for (name, label) in &self.list.non_stable {
            let Some((_, lifecycle, is_core, link)) =
                self.lifecycles.iter().find(|(n, _, _, _)| n == name)
            else {
                continue;
            };
            if lifecycle == "experimental" {
                experimental.push(label.clone());
                continue;
            }
            core = core || *is_core;
            contrib = contrib || !*is_core;
            let text = php::to_str(&t(
                "The @name module is deprecated. (more information)",
                &[("@name", Value::str(label))],
            ));
            let aria = php::to_str(&t(
                "about the status of the @name module",
                &[("@name", Value::str(label))],
            ));
            deprecated.push(rupal_render::markup::markup_value(&format!(
                "<a href=\"{}\" aria-label=\" {}\">{}</a>",
                rupal_component::html::escape(link),
                rupal_component::html::escape(&aria),
                rupal_component::html::escape(&text)
            )));
        }
        (experimental, deprecated, core, contrib)
    }

    fn question(&self) -> Value {
        if self.kind == ListConfirmKind::Dependencies {
            return t("Some required modules must be installed", &[]);
        }
        let (experimental, deprecated, _, _) = self.non_stable_info();
        match (experimental.is_empty(), deprecated.is_empty()) {
            (false, false) => t(
                "Are you sure you wish to install experimental and deprecated modules?",
                &[],
            ),
            (false, true) if experimental.len() == 1 => t(
                "Are you sure you wish to install an experimental module?",
                &[],
            ),
            (false, true) => t(
                "Are you sure you wish to install experimental modules?",
                &[],
            ),
            (true, false) if deprecated.len() == 1 => {
                t("Are you sure you wish to install a deprecated module?", &[])
            }
            (true, false) => t("Are you sure you wish to install deprecated modules?", &[]),
            (true, true) => Value::Null,
        }
    }

    /// `buildMessageList()` (and the warnings of the non-stable form).
    fn message_list(&self, ctx: &FormContext) -> PhpArray {
        let mut items = PhpArray::new();
        for (module, deps) in &self.list.dependencies {
            let mut sorted = deps.clone();
            // asort($dependencies): by label.
            sorted.sort_by(|a, b| a.1.cmp(&b.1));
            let label = self
                .list
                .install
                .iter()
                .find(|(n, _)| n == module)
                .map_or_else(|| module.clone(), |(_, l)| l.clone());
            let text = if sorted.len() == 1 {
                t(
                    "You must install the following module to install @module:",
                    &[("@module", Value::str(&label))],
                )
            } else {
                t(
                    "You must install the following modules to install @module:",
                    &[("@module", Value::str(&label))],
                )
            };
            let mut dep_items = PhpArray::new();
            for (name, l) in &sorted {
                dep_items.insert(ArrayKey::php(name.as_bytes()), Value::str(l));
            }
            let mut item = PhpArray::new();
            item.push(Value::Array(arr(&[("#markup", text)])));
            item.push(Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#list_type", Value::str("ul")),
                ("#items", Value::Array(dep_items)),
            ])));
            items.push(Value::Array(item));
        }
        if self.kind == ListConfirmKind::NonStable {
            let (experimental, deprecated, core, contrib) = self.non_stable_info();
            if !experimental.is_empty() {
                ctx.messenger.add_message(
                    t(
                        "<a href=\":url\">Experimental modules</a> are provided for testing purposes only. Use at your own risk.",
                        &[(":url", Value::str("https://www.drupal.org/core/experimental"))],
                    ),
                    "warning",
                );
                let args = [("@modules", Value::str(&experimental.join(", ")))];
                items.push(if experimental.len() == 1 {
                    t("The following module is experimental: @modules.", &args)
                } else {
                    t("The following modules are experimental: @modules.", &args)
                });
            }
            if !deprecated.is_empty() {
                let url = Value::str(
                    "https://www.drupal.org/about/core/policies/core-change-policies/deprecated-modules-and-themes",
                );
                let message = if contrib && core {
                    t(
                        "<a href=\":url\">Deprecated modules</a> are modules that may be removed from the next major release of Drupal core and the relevant contributed module. Use at your own risk.",
                        &[(":url", url)],
                    )
                } else if contrib {
                    t(
                        "<a href=\":url\">Deprecated modules</a> are modules that may be removed from the next major release of this project. Use at your own risk.",
                        &[(":url", url)],
                    )
                } else {
                    t(
                        "<a href=\":url\">Deprecated modules</a> are modules that may be removed from the next major release of Drupal core. Use at your own risk.",
                        &[(":url", url)],
                    )
                };
                ctx.messenger.add_message(message, "warning");
                for d in deprecated {
                    items.push(d);
                }
            }
        }
        items
    }
}

#[async_trait]
impl FormInterface for ModulesListConfirmForm {
    fn form_id(&self) -> String {
        match self.kind {
            ListConfirmKind::Dependencies => "system_modules_confirm_form".into(),
            ListConfirmKind::NonStable => "system_modules_non_stable_confirm_form".into(),
        }
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let items = self.message_list(ctx);
        set(
            &mut form,
            "message",
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ])),
        );
        let cancel = Url::from_route("system.modules_list", PhpArray::new(), PhpArray::new());
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            self.question(),
            t("Continue", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t("Would you like to continue with the above?", &[]),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        kv_delete(&self.conn, LIST_COLLECTION, &self.uid.to_string())
            .await
            .map_err(form_err)?;
        if !self.list.install.is_empty() {
            let opts = rupal_installer::module_installer::ModuleOptions::new();
            match rupal_installer::module_installer::install(&self.conn, &opts, &self.list.names())
                .await
            {
                Ok(report) => {
                    log_modules(&self.log, &self.conn, &report.modules, true).await;
                    self.changed
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    ctx.messenger.add_message(
                        enabled_message(
                            &self.list.install,
                            self.can_administer_permissions,
                            permissions_url(ctx, &self.list.install),
                        ),
                        "status",
                    );
                }
                Err(e) => {
                    ctx.messenger
                        .add_message(Value::str(&e.to_string()), "error");
                    return Ok(());
                }
            }
        }
        state.set_redirect("system.modules_list", PhpArray::new());
        Ok(())
    }
}

/// The absolute URL of a route (a redirect of a controller).
fn absolute(ctx: &PageContext, request: &ControllerRequest, route: &str) -> String {
    let fctx = rupal_page::form::form_context(ctx, request);
    let mut url = Url::from_route(route, PhpArray::new(), PhpArray::new());
    url.options.insert("absolute", Value::Bool(true));
    fctx.url
        .as_ref()
        .and_then(|f| f(&url))
        .unwrap_or_else(|| format!("http://{}/", rupal_page::form::http_host(ctx)))
}

/// Runs a form page and swaps the site when modules changed.
async fn run_and_reload(
    form: &dyn FormInterface,
    changed: &std::sync::atomic::AtomicBool,
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    // The form's `#title` (the question) is the page title.
    let response =
        rupal_page::form::run_form(form, rupal_page::form::form_context(ctx, request)).await?;
    if changed.load(std::sync::atomic::Ordering::SeqCst)
        && let Some(reload) = &request.services.site_reload
    {
        reload().await;
    }
    Ok(response)
}

async fn installed_modules(
    conn: &rupal_database::Connection,
) -> Result<(Vec<String>, Vec<String>, String), PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let ext = storage
        .read("", "core.extension")
        .await
        .map_err(setup)?
        .unwrap_or(Value::Null);
    let names = |key: &str| -> Vec<String> {
        ext.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(k, _)| php::key_str(k)).collect())
            .unwrap_or_default()
    };
    let profile = ext
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok((names("module"), names("theme"), profile))
}

async fn list_confirm_page(
    kind: ListConfirmKind,
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let uid = ctx.account.uid;
    let now = request.services.time.request_time();
    let stored = kv_get(&conn, LIST_COLLECTION, &uid.to_string(), now)
        .await
        .map_err(setup)?;
    // Redirect to the modules list page if the key value store is empty.
    let Some(list) = stored.as_ref().and_then(ModuleList::from_value) else {
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: absolute(ctx, request, "system.modules_list"),
        });
    };
    let lifecycles = module_list()
        .into_iter()
        .filter(|m| list.non_stable.iter().any(|(n, _)| *n == m.name))
        .map(|m| {
            let lifecycle = m
                .info
                .get("lifecycle")
                .and_then(Value::as_str)
                .unwrap_or("stable")
                .to_owned();
            let link = m
                .info
                .get("lifecycle_link")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let core = rupal_extension::find(&m.name)
                .is_some_and(|e| matches!(e.path, rupal_extension::ExtensionPath::Core(_)));
            (m.name, lifecycle, core, link)
        })
        .collect();
    let form = ModulesListConfirmForm {
        kind,
        list,
        lifecycles,
        conn,
        uid,
        can_administer_permissions: ctx.account.has_permission("administer permissions"),
        log: rupal_page::config_entity::LogContext::of(ctx, request),
        changed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    run_and_reload(&form, &form.changed, ctx, request).await
}

macro_rules! form_controller {
    ($(#[$m:meta])* $name:ident, $id:literal, |$ctx:ident, $request:ident| $body:expr) => {
        $(#[$m])*
        #[rupal_plugin::plugin(Controller, id = $id, definition = ControllerDefinition {
            callable: Cow::Borrowed($id),
        })]
        #[derive(Debug)]
        pub struct $name;

        impl CreatePlugin<Controller> for $name {
            fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }

        impl HtmlController for $name {
            fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
                Err(PageError::NotImplemented(concat!($id, " needs the request").into()))
            }

            fn handle<'a>(
                &'a self,
                $ctx: &'a PageContext,
                $request: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move { $body.await })
            }
        }
    };
}

form_controller!(
    /// `system.modules_list_confirm`.
    ModulesListConfirmController,
    "Drupal\\system\\Form\\ModulesListConfirmForm",
    |ctx, request| list_confirm_page(ListConfirmKind::Dependencies, ctx, request)
);

form_controller!(
    /// `system.modules_list_non_stable_confirm`.
    ModulesListNonStableConfirmController,
    "Drupal\\system\\Form\\ModulesListNonStableConfirmForm",
    |ctx, request| list_confirm_page(ListConfirmKind::NonStable, ctx, request)
);

/// One item list of `addDependencyListsToForm()`: the config entity type ID,
/// its label and the labels of the entities.
pub type DependencyGroup = (String, String, Vec<String>);

/// `ModulesUninstallConfirmForm`.
#[derive(Debug, Clone)]
pub struct ModulesUninstallConfirmForm {
    /// The machine names.
    modules: Vec<String>,
    /// Their labels.
    labels: Vec<String>,
    /// The install profile's label when it is uninstalled.
    profile: Option<String>,
    updates: Vec<DependencyGroup>,
    deletes: Vec<DependencyGroup>,
    conn: Arc<rupal_database::Connection>,
    uid: u64,
    log: rupal_page::config_entity::LogContext,
    changed: Arc<std::sync::atomic::AtomicBool>,
}

fn dependency_details(
    key: &str,
    title: &str,
    description: &str,
    groups: &[DependencyGroup],
) -> (String, Value) {
    let mut details = arr(&[
        ("#type", Value::str("details")),
        ("#title", t(title, &[])),
        ("#description", t(description, &[])),
        ("#open", Value::Bool(true)),
        ("#access", Value::Bool(true)),
    ]);
    for (id, label, items) in groups {
        let mut l = PhpArray::new();
        for i in items {
            l.push(Value::str(i));
        }
        details.insert(
            id.as_str(),
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#title", Value::str(label)),
                ("#items", Value::Array(l)),
            ])),
        );
    }
    (key.to_owned(), Value::Array(details))
}

#[async_trait]
impl FormInterface for ModulesUninstallConfirmForm {
    fn form_id(&self) -> String {
        "system_modules_uninstall_confirm_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(
            &mut form,
            "text",
            Value::Array(arr(&[(
                "#markup",
                Value::str(&format!(
                    "<p>{}</p>",
                    php::to_str(&t(
                        "The following modules will be completely uninstalled from your site, and <em>all data from these modules will be lost</em>!",
                        &[]
                    ))
                )),
            )])),
        );
        let mut items = PhpArray::new();
        for (m, l) in self.modules.iter().zip(&self.labels) {
            let _ = m;
            items.push(Value::str(l));
        }
        set(
            &mut form,
            "modules",
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ])),
        );
        if let Some(profile) = &self.profile {
            set(
                &mut form,
                "profile",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!(
                        "<p>{}</p>",
                        php::to_str(&t(
                            "Once uninstalled, the %install_profile profile cannot be reinstalled.",
                            &[("%install_profile", Value::str(profile))]
                        ))
                    )),
                )])),
            );
        }
        // ConfigDependencyDeleteFormTrait::addDependencyListsToForm().
        if !self.updates.is_empty() {
            let (k, v) = dependency_details(
                "entity_updates",
                "Configuration updates",
                "The listed configuration will be updated.",
                &self.updates,
            );
            set(&mut form, &k, v);
        }
        if !self.deletes.is_empty() {
            let (k, v) = dependency_details(
                "entity_deletes",
                "Configuration deletions",
                "The listed configuration will be deleted.",
                &self.deletes,
            );
            set(&mut form, &k, v);
        }
        let cancel = Url::from_route("system.modules_uninstall", PhpArray::new(), PhpArray::new());
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t("Confirm uninstall", &[]),
            t("Uninstall", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Would you like to continue with uninstalling the above?",
                    &[],
                ),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        kv_delete(&self.conn, UNINSTALL_COLLECTION, &self.uid.to_string())
            .await
            .map_err(form_err)?;
        let opts = rupal_installer::module_installer::ModuleOptions::new();
        match rupal_installer::module_installer::uninstall(&self.conn, &opts, &self.modules).await {
            Ok(report) => {
                log_modules(&self.log, &self.conn, &report.modules, false).await;
                self.changed
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                ctx.messenger.add_message(
                    t("The selected modules have been uninstalled.", &[]),
                    "status",
                );
            }
            Err(e) => ctx
                .messenger
                .add_message(Value::str(&e.to_string()), "error"),
        }
        state.set_redirect("system.modules_uninstall", PhpArray::new());
        Ok(())
    }
}

/// The configuration that the uninstall of `modules` changes, as
/// `module_installer::uninstall()` does it: the roles are updated (their
/// permissions), the other dependent config entities are deleted. Grouped
/// by entity type label, labels sorted like PHP's lists (by entity type,
/// then the config's label).
async fn uninstall_dependency_lists(
    conn: &rupal_database::Connection,
    modules: &[String],
) -> Result<(Vec<DependencyGroup>, Vec<DependencyGroup>), PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage.list_all("", "").await.map_err(setup)?;
    let data = storage.read_multiple("", &names).await.map_err(setup)?;
    let mut manager = rupal_config::entity::ConfigDependencyManager::default();
    manager.set_data(data.iter().map(|(n, v)| (n.clone(), v)));
    let mut dependents: Vec<String> = Vec::new();
    for m in modules {
        for d in manager.get_dependent_entities("module", m) {
            if !dependents.contains(&d) {
                dependents.push(d);
            }
        }
    }
    let types = rupal_config::entity::core_config_entity_types();
    // (entity type, its label, (entity ID, label)) of the updates and the
    // deletions.
    type Collected = Vec<(String, String, Vec<(String, String)>)>;
    let mut updates: Collected = Vec::new();
    let mut deletes: Collected = Vec::new();
    for name in dependents {
        let Some(t_) = types
            .iter()
            .filter_map(|t_| t_.config_prefix().ok().map(|p| (t_, p)))
            .filter(|(_, p)| name.starts_with(&format!("{p}.")))
            .max_by_key(|(_, p)| p.len())
            .map(|(t_, _)| t_)
        else {
            continue;
        };
        let value = data
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Null);
        let id = t_
            .key("id")
            .and_then(|k| value.get(k))
            .map(php::to_str)
            .unwrap_or_default();
        // `$entity->label() ?: $entity->id()`; a block's label is its
        // plugin's (`settings.label`).
        let label = if t_.id() == "block" {
            value
                .get("settings")
                .and_then(|s| s.get("label"))
                .map(php::to_str)
        } else {
            t_.key("label").and_then(|k| value.get(k)).map(php::to_str)
        }
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| id.clone());
        let target = if t_.id() == "user_role" {
            &mut updates
        } else {
            &mut deletes
        };
        match target.iter_mut().find(|(k, _, _)| k == t_.id()) {
            Some((_, _, items)) => items.push((id, label)),
            None => target.push((t_.id().to_owned(), t_.label().to_owned(), vec![(id, label)])),
        }
    }
    // asort($entity_types, SORT_FLAG_CASE) by label; ksort() of the items
    // by entity ID.
    let finish = |mut groups: Collected| -> Vec<DependencyGroup> {
        groups.sort_by_key(|a| a.1.to_lowercase());
        groups
            .into_iter()
            .map(|(k, l, mut items)| {
                items.sort_by_key(|a| a.0.to_lowercase());
                (k, l, items.into_iter().map(|(_, label)| label).collect())
            })
            .collect()
    };
    let (updates, deletes) = (finish(updates), finish(deletes));
    Ok((updates, deletes))
}

async fn uninstall_confirm_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let conn = Arc::clone(&request.services.conn);
    let uid = ctx.account.uid;
    let now = request.services.time.request_time();
    let stored = kv_get(&conn, UNINSTALL_COLLECTION, &uid.to_string(), now)
        .await
        .map_err(setup)?;
    let modules: Vec<String> = stored
        .as_ref()
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
        .unwrap_or_default();
    if modules.is_empty() {
        let fctx = rupal_page::form::form_context(ctx, request);
        fctx.messenger.add_message(
            t(
                "The selected modules could not be uninstalled, either due to a website problem or due to the uninstall confirmation form timing out.",
                &[],
            ),
            "error",
        );
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: absolute(ctx, request, "system.modules_uninstall"),
        });
    }
    let (_, _, profile) = installed_modules(&conn).await?;
    let list = module_list_with_profile(&profile);
    let label = |m: &str| {
        list.iter()
            .find(|x| x.name == m)
            .map_or_else(|| m.to_owned(), ModuleInfo::label)
    };
    let labels = modules.iter().map(|m| label(m)).collect();
    let profile_label =
        (!profile.is_empty() && modules.contains(&profile)).then(|| label(&profile));
    let (updates, deletes) = uninstall_dependency_lists(&conn, &modules).await?;
    let form = ModulesUninstallConfirmForm {
        modules,
        labels,
        profile: profile_label,
        updates,
        deletes,
        conn,
        uid,
        log: rupal_page::config_entity::LogContext::of(ctx, request),
        changed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    run_and_reload(&form, &form.changed, ctx, request).await
}

form_controller!(
    /// `system.modules_uninstall_confirm`.
    ModulesUninstallConfirmController,
    "Drupal\\system\\Form\\ModulesUninstallConfirmForm",
    |ctx, request| uninstall_confirm_page(ctx, request)
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_list_round_trip() {
        let list = ModuleList {
            install: vec![
                ("content_moderation".into(), "Content Moderation".into()),
                ("workflows".into(), "Workflows".into()),
            ],
            dependencies: vec![(
                "content_moderation".into(),
                vec![("workflows".into(), "Workflows".into())],
            )],
            non_stable: vec![],
        };
        let v = list.to_value();
        assert_eq!(
            String::from_utf8(rupal_php_compat::serialize(&v)).expect("utf8"),
            "a:3:{s:7:\"install\";a:2:{s:18:\"content_moderation\";s:18:\"Content Moderation\";s:9:\"workflows\";s:9:\"Workflows\";}s:12:\"dependencies\";a:1:{s:18:\"content_moderation\";a:1:{s:9:\"workflows\";s:9:\"Workflows\";}}s:10:\"non_stable\";a:0:{}}"
        );
        assert_eq!(ModuleList::from_value(&v), Some(list));
        assert_eq!(ModuleList::from_value(&Value::Array(PhpArray::new())), None);
    }

    #[test]
    fn dependencies_of_a_selection() {
        let modules = module_list();
        let installed: Vec<String> = ["system", "user", "node", "field", "filter", "text"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let list = build_module_list(&modules, "", &installed, &["content_moderation".into()])
            .expect("list");
        assert_eq!(list.install[0].0, "content_moderation");
        assert!(list.install.iter().any(|(n, _)| n == "workflows"));
        assert!(
            list.dependencies
                .iter()
                .any(|(m, d)| m == "content_moderation" && d.iter().any(|(n, _)| n == "workflows"))
        );
        assert!(list.non_stable.is_empty());
        let mailer =
            build_module_list(&modules, "", &installed, &["mailer".into()]).expect("mailer");
        assert!(mailer.non_stable.iter().any(|(n, _)| n == "mailer"));
    }

    #[test]
    fn enabled_messages() {
        let one = vec![("node".to_owned(), "Node".to_owned())];
        assert_eq!(
            php::to_str(&enabled_message(
                &one,
                true,
                Some("/admin/people/permissions/module/node".into())
            )),
            "Module <em class=\"placeholder\">Node</em> has been installed. Configure <a href=\"/admin/people/permissions/module/node\">related permissions</a>."
        );
        let two = vec![
            ("workflows".to_owned(), "Workflows".to_owned()),
            ("ban".to_owned(), "Ban".to_owned()),
        ];
        assert_eq!(
            php::to_str(&enabled_message(&two, false, None)),
            "2 modules have been installed: <em class=\"placeholder\">Workflows, Ban</em>."
        );
    }
}
