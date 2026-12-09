//! `/admin/modules` (`system.modules_list`): `ModulesListForm`. The list of the declared modules (`ModuleExtensionList`),
//! one details element per package with the `system_modules_details` theme
//! hook, and the submit that installs the checked modules (and their
//! dependencies) at runtime: `rupal_installer::module_installer::install()`,
//! the `menu_tree` rebuild, and the swap of the running site.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_component::html::escape;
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
use rupal_render::markup::markup_value;
use rupal_theme::preprocess::PreprocessContext;

/// `\Drupal::VERSION`.
const DRUPAL_VERSION: &str = rupal_kernel::version::DRUPAL_CORE_VERSION;

/// One declared module: the info values the page reads.
#[derive(Debug, Clone)]
pub struct ModuleInfo {
    /// The machine name.
    pub name: String,
    /// The folder relative to the Drupal root (`core/modules/node`).
    pub path: PathBuf,
    /// The info file (with `ModuleExtensionList` defaults).
    pub info: PhpArray,
    /// `dependencies` (names).
    pub dependencies: Vec<String>,
}

impl ModuleInfo {
    fn text(&self, key: &str) -> String {
        self.info
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }

    /// `info['name']`.
    #[must_use]
    pub fn label(&self) -> String {
        self.text("name")
    }

    fn truthy(&self, key: &str) -> bool {
        matches!(self.info.get(key), Some(Value::Bool(true)))
    }
}

/// The declared extensions of `kind` that `ExtensionDiscovery` finds
/// outside the profile directories (`core/modules`, `core/themes`,
/// `modules`, `themes`), in the order of the directory walk.
fn discovered(kind: rupal_extension::ExtensionKind) -> Vec<&'static rupal_extension::Extension> {
    let mut found: Vec<&'static rupal_extension::Extension> = rupal_extension::of_kind(kind)
        .filter(|e| !matches!(e.path, rupal_extension::ExtensionPath::Core(p) if p.starts_with("profiles/")))
        .collect();
    found.sort_by_cached_key(|e| {
        let core = matches!(e.path, rupal_extension::ExtensionPath::Core(_));
        let path = e.pathname();
        (
            !core,
            path.split('/').map(str::to_owned).collect::<Vec<_>>(),
        )
    });
    found
}

/// `ModuleExtensionList::getList()` without profiles: the declared modules,
/// with the info defaults (`description`,
/// `package` `Other`, `version` (`VERSION` is `\Drupal::VERSION`),
/// `lifecycle` `stable`).
#[must_use]
pub fn module_list() -> Vec<ModuleInfo> {
    module_list_with_profile("")
}

/// [`module_list`] plus the install profile `profile` (a module of
/// `ModuleExtensionList` that the module list page hides and the uninstall
/// page shows).
#[must_use]
pub fn module_list_with_profile(profile: &str) -> Vec<ModuleInfo> {
    let mut found = discovered(rupal_extension::ExtensionKind::Module);
    if !profile.is_empty()
        && let Some(p) = rupal_extension::find(profile)
        && p.kind == rupal_extension::ExtensionKind::Profile
    {
        found.push(p);
    }
    let mut out: Vec<ModuleInfo> = Vec::new();
    for ext in found {
        let mut info = ext.info_array();
        for (k, v) in [
            ("description", Value::str("")),
            ("package", Value::str("Other")),
            ("version", Value::Null),
            ("lifecycle", Value::str("stable")),
        ] {
            if info.get(k).is_none() {
                info.insert(k, v);
            }
        }
        if info.get("type").and_then(Value::as_str) == Some("profile") {
            // Profiles are not listed on the module list page.
            info.insert("hidden", Value::Bool(true));
        }
        if info.get("version").and_then(Value::as_str) == Some("VERSION") {
            info.insert("version", Value::str(DRUPAL_VERSION));
        }
        out.push(ModuleInfo {
            name: ext.name.to_owned(),
            path: PathBuf::from(ext.drupal_path()),
            info,
            dependencies: ext.dependency_names(),
        });
    }
    out
}

/// The declared themes: `(name, label, dependencies)`.
fn theme_list() -> Vec<(String, String, Vec<String>)> {
    discovered(rupal_extension::ExtensionKind::Theme)
        .into_iter()
        .map(|t| {
            (
                t.name.to_owned(),
                t.label().to_owned(),
                t.dependency_names(),
            )
        })
        .collect()
}

/// The classes whose `hook_help()` an installed module removes
/// (`#[RemoveHook('help', class: X::class, ...)]`, declared).
fn removed_help_classes(modules: &[ModuleInfo], installed: &[String]) -> Vec<String> {
    modules
        .iter()
        .filter(|m| installed.contains(&m.name))
        .filter_map(|m| rupal_extension::find(&m.name))
        .flat_map(|e| e.removed_hooks.iter())
        .filter(|r| r.hook == "help")
        .map(|r| r.class.to_owned())
        .collect()
}

/// `ModuleHandler::hasImplementations('help', $module)`: a
/// `<module>_help()` function or a `#[Hook('help')]` method of the module
/// (declared), unless another installed module removes it.
fn has_help(module: &ModuleInfo, removed: &[String]) -> bool {
    match rupal_extension::find(&module.name).and_then(|e| e.help) {
        Some(rupal_extension::HelpHook::Function) => true,
        Some(rupal_extension::HelpHook::Class(class)) => !removed.iter().any(|r| r == class),
        None => false,
    }
}

/// True if the module declares a static permission.
fn provides_permissions(module: &ModuleInfo) -> bool {
    rupal_extension::find(&module.name)
        .is_some_and(rupal_extension::Extension::provides_permissions)
}

/// What the form needs from the site.
#[derive(Debug, Clone)]
pub struct ModulesListForm {
    modules: Vec<ModuleInfo>,
    installed: Vec<String>,
    installed_themes: Vec<String>,
    /// `(name, label, dependencies)` of the docroot's themes.
    themes: Vec<(String, String, Vec<String>)>,
    /// Hook classes whose `hook_help()` is removed.
    removed_help: Vec<String>,
    distribution: String,
    /// `core.extension:profile`.
    profile: String,
    /// The request time (the expiry of the confirm step's list).
    request_time: i64,
    /// The `watchdog` rows of the installs.
    log: rupal_page::config_entity::LogContext,
    can_administer_permissions: bool,
    /// `configure` routes the user may open: route => allowed.
    configure_access: BTreeMap<String, bool>,
    conn: Option<Arc<rupal_database::Connection>>,
    /// Set by the submit when modules were installed.
    changed: Arc<std::sync::atomic::AtomicBool>,
}

fn row_text(s: &str) -> Value {
    let mut a = PhpArray::new();
    a.insert("#markup", Value::str(s));
    Value::Array(a)
}

fn link(title: Value, route: &str, params: PhpArray, classes: &[&str]) -> Value {
    let mut a = PhpArray::new();
    a.insert("#type", Value::str("link"));
    a.insert("#title", title);
    a.insert(
        "#url",
        rupal_theme::values::url_value(&rupal_routing::Url::from_route(
            route,
            params,
            PhpArray::new(),
        )),
    );
    let mut attrs = PhpArray::new();
    attrs.insert("class", php::list(classes));
    let mut options = PhpArray::new();
    options.insert("attributes", Value::Array(attrs));
    a.insert("#options", Value::Array(options));
    Value::Array(a)
}

impl ModulesListForm {
    fn graph(&self) -> rupal_installer::extension::ModuleGraph {
        let vertices: Vec<(String, Vec<String>)> = self
            .modules
            .iter()
            .map(|m| (m.name.clone(), m.dependencies.clone()))
            .collect();
        rupal_installer::extension::ModuleGraph::search_and_sort(&vertices)
    }

    fn status(&self, module: &str) -> bool {
        self.installed.iter().any(|m| m == module)
    }

    /// `ModulesListForm::buildRow()`.
    fn build_row(
        &self,
        module: &ModuleInfo,
        graph: &rupal_installer::extension::ModuleGraph,
    ) -> PhpArray {
        // getList() without the obsolete modules (array_filter()).
        let by_name: BTreeMap<&str, &ModuleInfo> = self
            .modules
            .iter()
            .filter(|m| m.text("lifecycle") != "obsolete")
            .map(|m| (m.name.as_str(), m))
            .collect();
        let status = self.status(&module.name);
        let label = module.label();
        let mut row = PhpArray::new();
        let mut required: PhpArray = PhpArray::new();
        let mut requires = PhpArray::new();
        let mut required_by = PhpArray::new();
        let mut name = escape(&label);
        let lifecycle = module.text("lifecycle");
        let lifecycle_link = module.text("lifecycle_link");
        if lifecycle != "stable" && !lifecycle_link.is_empty() {
            let mut cap = lifecycle.clone();
            if let Some(first) = cap.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            name.push_str(&format!(
                " <a href=\"{}\" class=\"module-link--non-stable\" aria-label=\"View information on the {cap} status of the module {}\">({cap})</a>",
                escape(&lifecycle_link),
                escape(&label)
            ));
        }
        row.insert("name", row_text(&name));
        row.insert("description", row_text(&module.text("description")));
        if let Some(v) = module.info.get("version").and_then(Value::as_str) {
            row.insert("version", row_text(v));
        } else {
            row.insert("version", row_text(""));
        }
        let mut links = PhpArray::new();
        if self.status("help") && status && has_help(module, &self.removed_help) {
            let mut p = PhpArray::new();
            p.insert("name", Value::str(&module.name));
            links.insert(
                "help",
                link(
                    t(
                        "Help <span class=\"visually-hidden\">for @module</span>",
                        &[("@module", Value::str(&label))],
                    ),
                    "help.page",
                    p,
                    &["module-link", "module-link-help"],
                ),
            );
        }
        if status && self.can_administer_permissions && provides_permissions(module) {
            let mut p = PhpArray::new();
            p.insert("modules", Value::str(&module.name));
            links.insert(
                "permissions",
                link(
                    t(
                        "Permissions <span class=\"visually-hidden\">for @module</span>",
                        &[("@module", Value::str(&label))],
                    ),
                    "user.admin_permissions.module",
                    p,
                    &["module-link", "module-link-permissions"],
                ),
            );
        }
        let configure = module.text("configure");
        if status
            && !configure.is_empty()
            && self.configure_access.get(&configure).copied() == Some(true)
        {
            let params = module
                .info
                .get("configure_parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            links.insert(
                "configure",
                link(
                    t(
                        "Configure <span class=\"visually-hidden\">@module</span>",
                        &[("@module", Value::str(&label))],
                    ),
                    &configure,
                    params,
                    &["module-link", "module-link-configure"],
                ),
            );
        }
        if !links.is_empty() {
            row.insert("links", Value::Array(links));
        }
        let mut enable = PhpArray::new();
        enable.insert("#type", Value::str("checkbox"));
        enable.insert("#title", t("Install", &[]));
        enable.insert("#default_value", Value::Bool(status));
        let mut disabled = status;
        if module.truthy("required") {
            disabled = true;
            let explanation = module.text("explanation");
            let text = if explanation.is_empty() {
                self.distribution.clone()
            } else {
                format!("{} ({explanation})", self.distribution)
            };
            required_by.push(Value::str(&text));
        }
        for dependency in graph.requires(&module.name) {
            match by_name.get(dependency.as_str()) {
                None => {
                    requires.insert(
                        ArrayKey::php(dependency.as_bytes()),
                        t(
                            "@module (<span class=\"admin-missing\">missing</span>)",
                            &[("@module", Value::str(dependency))],
                        ),
                    );
                    disabled = true;
                }
                Some(d) => {
                    let n = d.label();
                    let v = if self.status(dependency) {
                        t("@module", &[("@module", Value::str(&n))])
                    } else {
                        t(
                            "@module (<span class=\"admin-disabled\">disabled</span>)",
                            &[("@module", Value::str(&n))],
                        )
                    };
                    requires.insert(ArrayKey::php(dependency.as_bytes()), v);
                }
            }
        }
        for dependent in graph.required_by(&module.name) {
            let Some(d) = by_name.get(dependent.as_str()) else {
                continue;
            };
            if d.truthy("hidden") {
                continue;
            }
            let n = d.label();
            let v = if self.status(dependent) && status {
                disabled = true;
                t("@module", &[("@module", Value::str(&n))])
            } else {
                t(
                    "@module (<span class=\"admin-disabled\">disabled</span>)",
                    &[("@module", Value::str(&n))],
                )
            };
            required_by.insert(ArrayKey::php(dependent.as_bytes()), v);
        }
        enable.insert("#disabled", Value::Bool(disabled));
        row.insert("enable", Value::Array(enable));
        let _ = &mut required;
        row.insert("#required", Value::Array(required));
        row.insert("#requires", Value::Array(requires));
        row.insert("#required_by", Value::Array(required_by));
        row
    }
}

#[async_trait]
impl FormInterface for ModulesListForm {
    fn form_id(&self) -> String {
        "system_modules".into()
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
        ta.insert("data-table", Value::str("#system-modules"));
        ta.insert("autocomplete", Value::str("off"));
        text.insert("#attributes", Value::Array(ta));
        filters.insert("text", Value::Array(text));
        set(&mut form, "filters", Value::Array(filters));

        let graph = self.graph();
        let mut sorted: Vec<&ModuleInfo> = self
            .modules
            .iter()
            .filter(|m| m.text("lifecycle") != "obsolete")
            .collect();
        // uasort(sortByName): strcasecmp() of the names (stable).
        sorted.sort_by(|a, b| {
            a.label()
                .to_ascii_lowercase()
                .cmp(&b.label().to_ascii_lowercase())
        });
        let mut modules = PhpArray::new();
        modules.insert("#tree", Value::Bool(true));
        for module in sorted {
            if module.truthy("hidden") {
                continue;
            }
            let package = module.text("package");
            let mut row = self.build_row(module, &graph);
            row.insert("#parents", php::list(&["modules", module.name.as_str()]));
            let key = ArrayKey::php(package.as_bytes());
            let mut pkg = match modules.get(key.clone()) {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            pkg.insert(ArrayKey::php(module.name.as_bytes()), Value::Array(row));
            modules.insert(key, Value::Array(pkg));
        }
        let packages: Vec<ArrayKey> = php::children(&modules, false);
        let mut entries: Vec<(ArrayKey, Value)> = Vec::new();
        for key in packages {
            let package = php::key_str(&key);
            let Some(Value::Array(mut pkg)) = modules.get(key.clone()).cloned() else {
                continue;
            };
            let defaults: [(&str, Value); 6] = [
                ("#type", Value::str("details")),
                (
                    "#title",
                    markup_value(&rupal_component::xss::filter_admin(
                        &package,
                        &rupal_render::default_filter_protocols(),
                    )),
                ),
                ("#open", Value::Bool(package != "Testing")),
                ("#theme", Value::str("system_modules_details")),
                ("#attributes", {
                    let mut a = PhpArray::new();
                    a.insert("class", php::list(&["package-listing"]));
                    Value::Array(a)
                }),
                (
                    "#weight",
                    if package == "Core" {
                        Value::Int(-10)
                    } else {
                        Value::Null
                    },
                ),
            ];
            for (k, v) in defaults {
                if pkg.get(k).is_none() {
                    pkg.insert(k, v);
                }
            }
            // The theme list of preprocessSystemModulesDetails().
            let mut themes = PhpArray::new();
            for (name, label, deps) in &self.themes {
                let mut t_ = PhpArray::new();
                t_.insert("label", Value::str(label));
                t_.insert("status", Value::Bool(self.installed_themes.contains(name)));
                t_.insert("dependencies", php::list(deps));
                themes.push(Value::Array(t_));
            }
            pkg.insert("#rupal_themes", Value::Array(themes));
            entries.push((key, Value::Array(pkg)));
        }
        // uasort(SortArray::sortByTitleProperty): strnatcasecmp() of #title.
        entries.sort_by(|(_, a), (_, b)| {
            let title = |v: &Value| {
                v.get("#title")
                    .map(rupal_page::context::php_text)
                    .unwrap_or_default()
            };
            rupal_config::entity::strnatcasecmp(title(a).as_bytes(), title(b).as_bytes())
        });
        let mut out = PhpArray::new();
        out.insert("#tree", Value::Bool(true));
        for (k, v) in entries {
            out.insert(k, v);
        }
        set(&mut form, "modules", Value::Array(out));
        let mut attached = php::arr(&form, "#attached");
        let mut libs = attached
            .get("library")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        libs.push(Value::str(
            rupal_template::library_map::core::DRUPAL_TABLERESPONSIVE,
        ));
        libs.push(Value::str("system/drupal.system.modules"));
        // The comma lists of the rows are `item_list` renders in PHP
        // (preprocessSystemModulesDetails()); their library bubbles up.
        libs.push(Value::str(
            rupal_template::library_map::core::DRUPAL_ITEM_LIST,
        ));
        attached.insert("library", Value::Array(libs));
        set(&mut form, "#attached", Value::Array(attached));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", t("Install", &[]));
        submit.insert("#button_type", Value::str("primary"));
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert("submit", Value::Array(submit));
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // buildModuleList(): the required modules that are not installed
        // and the checked ones.
        let mut selected: Vec<String> = Vec::new();
        for m in &self.modules {
            if self.status(&m.name) {
                continue;
            }
            let checked = state
                .get_value_at(&[
                    ArrayKey::str("modules"),
                    ArrayKey::php(m.name.as_bytes()),
                    ArrayKey::str("enable"),
                ])
                .is_some_and(|v| !rupal_render::markup::php_empty(v));
            if m.truthy("required") || checked {
                selected.push(m.name.clone());
            }
        }
        if selected.is_empty() {
            return Ok(());
        }
        let Some(conn) = &self.conn else {
            return Ok(());
        };
        let list = match crate::modules_confirm::build_module_list(
            &self.modules,
            &self.profile,
            &self.installed,
            &selected,
        ) {
            Ok(l) => l,
            Err(e) => {
                ctx.messenger.add_message(Value::str(&e), "error");
                return Ok(());
            }
        };
        // Redirect to a confirmation form if needed.
        if !list.non_stable.is_empty() || !list.dependencies.is_empty() {
            let route = if list.non_stable.is_empty() {
                "system.modules_list_confirm"
            } else {
                "system.modules_list_non_stable_confirm"
            };
            crate::modules_confirm::kv_set(
                conn,
                crate::modules_confirm::LIST_COLLECTION,
                &ctx.uid.to_string(),
                &list.to_value(),
                60,
                self.request_time,
            )
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
            state.set_redirect(route, PhpArray::new());
            return Ok(());
        }
        let opts = rupal_installer::module_installer::ModuleOptions::new();
        match rupal_installer::module_installer::install(conn, &opts, &list.names()).await {
            Ok(report) => {
                crate::modules_confirm::log_modules(&self.log, conn, &report.modules, true).await;
                ctx.messenger.add_message(
                    crate::modules_confirm::enabled_message(
                        &list.install,
                        self.can_administer_permissions,
                        crate::modules_confirm::permissions_url(ctx, &list.install),
                    ),
                    "status",
                );
                self.changed
                    .store(true, std::sync::atomic::Ordering::SeqCst);
            }
            Err(e) => {
                ctx.messenger
                    .add_message(Value::str(&e.to_string()), "error");
            }
        }
        Ok(())
    }
}

/// `SystemAdminThemePreprocess::preprocessSystemModulesDetails()`.
fn preprocess_system_modules_details(v: &mut PhpArray, ctx: &PreprocessContext<'_>) {
    let Some(Value::Array(mut form)) = v.get("form").cloned() else {
        return;
    };
    // Themes that depend on a module of the list.
    if let Some(Value::Array(themes)) = form.get("#rupal_themes").cloned() {
        for (_, t_) in themes.iter() {
            let Some(t_) = t_.as_array() else { continue };
            let label = t_.get("label").and_then(Value::as_str).unwrap_or_default();
            let status = matches!(t_.get("status"), Some(Value::Bool(true)));
            if let Some(Value::Array(deps)) = t_.get("dependencies") {
                for (_, d) in deps.iter() {
                    let Some(d) = d.as_str() else { continue };
                    if let Some(Value::Array(row)) = form.get_mut(d) {
                        let text = if status {
                            t("@theme (theme)", &[("@theme", Value::str(label))])
                        } else {
                            t(
                                "@theme (theme) (<span class=\"admin-disabled\">disabled</span>)",
                                &[("@theme", Value::str(label))],
                            )
                        };
                        php::arr_mut(row, "#required_by").push(text);
                    }
                }
            }
        }
    }
    let mut list = PhpArray::new();
    for key in php::children(&form, true) {
        let Some(Value::Array(mut module)) = form.get(key.clone()).cloned() else {
            continue;
        };
        let name = php::key_str(&key);
        if let Some(Value::Array(enable)) = module.get_mut("enable") {
            enable.remove("#title");
        }
        let requires = php::arr(&module, "#requires");
        let required_by = php::arr(&module, "#required_by");
        let enable = module.get("enable").cloned().unwrap_or(Value::Null);
        module.insert("checkbox", enable.clone());
        module.insert("id", Value::str(&ctx.unique_id(&format!("module-{name}"))));
        let enable_id = enable
            .get("#id")
            .map(rupal_page::context::php_text)
            .unwrap_or_default();
        module.insert("enable_id", Value::str(&enable_id));
        module.insert(
            "machine_name",
            markup_value(&format!(
                "<span dir=\"ltr\" class=\"table-filter-text-source\">{}</span>",
                escape(&name)
            )),
        );
        if !requires.is_empty() {
            module.insert("requires", markup_value(&comma_list(&requires)));
        }
        if !required_by.is_empty() {
            module.insert("required_by", markup_value(&comma_list(&required_by)));
        }
        if let Some(version) = module
            .get("version")
            .and_then(|v| v.get("#markup"))
            .map(rupal_page::context::php_text)
        {
            if version.is_empty() {
                module.remove("version");
            } else {
                module.insert("version", markup_value(&escape(&version)));
            }
        }
        let attributes = php::arr(&module, "#attributes");
        module.insert(
            "attributes",
            rupal_theme::values::attribute_value(attributes),
        );
        list.push(Value::Array(module));
    }
    form.remove("#rupal_themes");
    v.insert("modules", Value::Array(list));
}

/// `item_list` with `list_style: comma-list` in default_admin.
fn comma_list(items: &PhpArray) -> String {
    let mut out = String::from(
        "<div class=\"item-list--comma-list item-list\"><ul class=\"item-list__comma-list\">",
    );
    for (_, item) in items.iter() {
        let text = rupal_page::context::php_text(item);
        if text.is_empty() {
            continue;
        }
        out.push_str("<li>");
        out.push_str(&text);
        out.push_str("</li>");
    }
    out.push_str("</ul></div>");
    out
}

/// Registers the preprocess callback of `system_modules_details`.
pub fn register(args: &mut PreprocessRegistration<'_>) {
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemModulesDetails",
        preprocess_system_modules_details,
    );
}

/// `system.modules_list`: the form page.
#[rupal_plugin::plugin(Controller, id = "Drupal\\system\\Form\\ModulesListForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\system\\Form\\ModulesListForm"),
})]
#[derive(Debug)]
pub struct ModulesListController;

impl CreatePlugin<Controller> for ModulesListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ModulesListController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "system.modules_list needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = load_form(ctx, request).await?;
            let response = form_page(&form, ctx, request, None).await?;
            if form.changed.load(std::sync::atomic::Ordering::SeqCst)
                && let Some(reload) = &request.services.site_reload
            {
                // The next request sees the new routes, hooks and menu links.
                reload().await;
            }
            Ok(response)
        })
    }
}

async fn load_form(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ModulesListForm, PageError> {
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
    let installed_themes = names("theme");
    let mut modules = module_list();
    // Modules that are not part of Rupal's product are hidden on a site on
    // Rupal's themes while they are not installed.
    if rupal_template::is_rupal_theme(&ctx.theme) {
        for m in &mut modules {
            if rupal_extension::NOT_IN_RUPAL.contains(&m.name.as_str())
                && !installed.contains(&m.name)
            {
                m.info.insert("hidden", Value::Bool(true));
            }
        }
    }
    // drupal_install_profile_distribution_name(): "Drupal" without a
    // distribution; a page in a Rupal theme says "Rupal".
    let product = if rupal_template::is_rupal_theme(&ctx.theme) {
        "Rupal"
    } else {
        "Drupal"
    };
    let profile = ext
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let distribution = rupal_extension::find(profile)
        .and_then(|p| p.info_get("distribution"))
        .and_then(|d| d.get("name"))
        .and_then(rupal_extension::Val::as_str)
        .unwrap_or(product)
        .to_owned();
    let mut configure_access = BTreeMap::new();
    if let Some(menu) = &ctx.menu {
        for m in &modules {
            let route = m.text("configure");
            if route.is_empty() || !installed.contains(&m.name) {
                continue;
            }
            let params = m
                .info
                .get("configure_parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let allowed = menu
                .access
                .check_named_route(&route, &params)
                .unwrap_or(false);
            configure_access.insert(route, allowed);
        }
    }
    Ok(ModulesListForm {
        removed_help: removed_help_classes(&modules, &installed),
        themes: theme_list(),
        can_administer_permissions: ctx.account.has_permission("administer permissions"),
        modules,
        installed,
        installed_themes,
        distribution,
        profile: profile.to_owned(),
        request_time: request.services.time.request_time(),
        log: rupal_page::config_entity::LogContext::of(ctx, request),
        configure_access,
        conn: Some(conn),
        changed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    })
}
