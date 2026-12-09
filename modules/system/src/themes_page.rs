//! Appearance: `SystemController::themesPage()`
//! (`system.themes_page`, `/admin/appearance`) with `ThemeAdminForm`,
//! `ThemeController::install()`/`setDefaultTheme()` and
//! `ThemeUninstallConfirmForm`, and the theme installer of Rupal's own
//! themes ([`install`], [`uninstall`]; `rupal theme:enable` calls
//! [`install`] too).
//!
//! The themes are Rupal's themes ([`rupal_template::themes()`]; `rupal_base`
//! is a base theme and hidden like Drupal's hidden base themes) and the
//! declared Drupal themes of `rupal-extension`. A Drupal theme renders with
//! the Twig templates of the Drupal docroot: it is listed with its
//! state, but only an installed one gets operations; installing one needs
//! the docroot and is left to `drush`/an imported site.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, core_config_entity_type};
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// A theme of the page.
#[derive(Debug, Clone)]
pub struct ThemeInfo {
    /// Machine name.
    pub name: String,
    /// `info['name']`.
    pub label: String,
    /// `info['description']`.
    pub description: String,
    /// The base theme.
    pub base_theme: Option<String>,
    /// Hidden from the page.
    pub hidden: bool,
    /// One of Rupal's own themes (renders without Drupal files).
    pub rupal: bool,
    /// Installed (`core.extension:theme`).
    pub installed: bool,
}

/// Every known theme, sorted by name (`ThemeExtensionList::sortByName`).
#[must_use]
pub fn all_themes(installed: &[String]) -> Vec<ThemeInfo> {
    let mut out: Vec<ThemeInfo> = rupal_template::themes()
        .iter()
        .map(|t| ThemeInfo {
            name: t.name.into(),
            label: t.label.into(),
            description: t.description.into(),
            base_theme: t.base_theme.map(Into::into),
            hidden: t.name == "rupal_base",
            rupal: true,
            installed: installed.iter().any(|i| i == t.name),
        })
        .collect();
    for ext in rupal_extension::of_kind(rupal_extension::ExtensionKind::Theme) {
        if out.iter().any(|t| t.name == ext.name) {
            continue;
        }
        out.push(ThemeInfo {
            name: ext.name.into(),
            label: ext.info_str("name").unwrap_or(ext.name).into(),
            description: ext.info_str("description").unwrap_or_default().into(),
            base_theme: ext
                .info_str("base theme")
                .filter(|b| !b.is_empty())
                .map(Into::into),
            hidden: ext
                .info_get("hidden")
                .is_some_and(|v| v.as_bool() == Some(true)),
            rupal: false,
            installed: installed.iter().any(|i| i == ext.name),
        });
    }
    out.sort_by_key(|a| a.label.to_lowercase());
    out
}

async fn installed_themes(conn: &rupal_database::Connection) -> Result<Vec<String>, String> {
    let storage = DatabaseStorage::cached(conn);
    match storage
        .read("", "core.extension")
        .await
        .map_err(|e| e.to_string())?
    {
        Some(Value::Array(a)) => Ok(a
            .get("theme")
            .and_then(Value::as_array)
            .map(|t| t.iter().map(|(k, _)| rupal_form::php::key_str(k)).collect())
            .unwrap_or_default()),
        _ => Ok(Vec::new()),
    }
}

/// `ThemeInstaller::install()` of a Rupal theme with
/// `block_theme_initialize()`: the theme and its base themes join
/// `core.extension`, each gets the block placements it declares (blocks of
/// modules that are not enabled or of menus that do not exist are left
/// out); `default`/`admin` set `system.theme`; the caches are flushed.
/// Returns the names of the saved blocks.
///
/// # Errors
///
/// Not a Rupal theme, a config or database error.
pub async fn install(
    conn: &rupal_database::Connection,
    theme: &str,
    default: bool,
    admin: bool,
) -> Result<Vec<String>, String> {
    if !rupal_template::is_rupal_theme(theme) {
        let known: Vec<&str> = rupal_template::themes().iter().map(|t| t.name).collect();
        return Err(format!(
            "{theme} is not a Rupal theme (Rupal themes: {})",
            known.join(", ")
        ));
    }
    let e = |e: rupal_config::ConfigError| e.to_string();
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage);
    let core = factory.get("core.extension").await.map_err(e)?;
    let names = |key: &str| -> Vec<String> {
        core.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(k, _)| rupal_form::php::key_str(k)).collect())
            .unwrap_or_default()
    };
    let modules = names("module");
    let installed = names("theme");
    // Base themes first.
    let chain: Vec<&str> = rupal_template::chain(theme)
        .iter()
        .rev()
        .map(|t| t.name)
        .collect();
    let block_type = core_config_entity_type("block").ok_or("no block entity type")?;
    let blocks = ConfigEntityStorage::new(block_type.clone(), &factory);
    let mut written = Vec::new();
    for name in &chain {
        // An installed theme gets only the blocks of its Navigation sidebar
        // regions that it does not have yet: themes that gained the sidebar
        // after the site was installed.
        let sidebar_only = installed.iter().any(|t| t == name);
        let navigation_regions = rupal_template::theme(name)
            .map(|t| t.navigation_regions)
            .unwrap_or_default();
        if sidebar_only && navigation_regions.is_empty() {
            continue;
        }
        for (config_name, data) in
            rupal_template::block_configs(name, &mut rupal_component::uuid::generate)
        {
            if sidebar_only
                && !data
                    .get("region")
                    .and_then(Value::as_str)
                    .is_some_and(|r| navigation_regions.contains(&r))
            {
                continue;
            }
            let provider = data
                .get("settings")
                .and_then(Value::as_array)
                .and_then(|s| s.get("provider"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if provider != "core" && !modules.contains(&provider) {
                continue;
            }
            // The block's menu must exist (`system.menu.content` comes with
            // navigation, which `minimal` does not have).
            let mut config_missing = false;
            for dep in rupal_installer::config::dependencies(&data, "config") {
                if !storage.exists("", &dep).await.map_err(e)? {
                    config_missing = true;
                }
            }
            if config_missing || storage.exists("", &config_name).await.map_err(e)? {
                continue;
            }
            let mut entity = ConfigEntity::from_values(&block_type, data);
            blocks.save(&mut entity).await.map_err(e)?;
            written.push(config_name);
        }
    }
    let mut core = factory.get_editable("core.extension").await.map_err(e)?;
    let mut themes = core
        .get("theme")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for name in &chain {
        if !themes.contains_key(ArrayKey::php(name.as_bytes())) {
            themes.insert(ArrayKey::php(name.as_bytes()), Value::Int(0));
        }
    }
    core.set("theme", Value::Array(themes)).map_err(e)?;
    core.save().await.map_err(e)?;
    if default || admin {
        let mut system_theme = factory.get_editable("system.theme").await.map_err(e)?;
        if default {
            system_theme.set("default", Value::str(theme)).map_err(e)?;
        }
        if admin {
            system_theme.set("admin", Value::str(theme)).map_err(e)?;
        }
        system_theme.save().await.map_err(e)?;
    }
    rupal_update::flush::drupal_flush_all_caches(conn)
        .await
        .map_err(|e| e.to_string())?;
    Ok(written)
}

/// `ThemeInstaller::uninstall()`: the config that depends on the theme
/// (its blocks) and `<theme>.settings` are deleted, the theme leaves
/// `core.extension`, the caches are flushed.
///
/// # Errors
///
/// A config or database error.
pub async fn uninstall(conn: &rupal_database::Connection, theme: &str) -> Result<(), String> {
    let e = |e: rupal_config::ConfigError| e.to_string();
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage);
    let mut manager = rupal_config::entity::ConfigDependencyManager::from_factory(&factory)
        .await
        .map_err(e)?;
    let mut names = manager.get_dependent_entities("theme", theme);
    names.push(format!("{theme}.settings"));
    for name in names {
        let mut c = factory.get_editable(&name).await.map_err(e)?;
        if !c.is_new() {
            c.delete().await.map_err(e)?;
        }
    }
    let mut core = factory.get_editable("core.extension").await.map_err(e)?;
    let mut themes = core
        .get("theme")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    themes.remove(ArrayKey::php(theme.as_bytes()));
    core.set("theme", Value::Array(themes)).map_err(e)?;
    core.save().await.map_err(e)?;
    rupal_update::flush::drupal_flush_all_caches(conn)
        .await
        .map_err(|e| e.to_string())
        .map(|_| ())
}

fn operation(title: Value, route: &str, theme: Option<&str>, attr_title: Value) -> Value {
    let mut options = PhpArray::new();
    if let Some(theme) = theme {
        options.insert("query", Value::Array(arr(&[("theme", Value::str(theme))])));
    }
    let url = rupal_routing::Url::from_route(route, PhpArray::new(), options);
    Value::Array(arr(&[
        ("title", title),
        ("url", rupal_theme::values::url_value(&url)),
        ("attributes", Value::Array(arr(&[("title", attr_title)]))),
    ]))
}

/// `SystemController::themesPage()`: the theme groups and the admin theme
/// options.
fn theme_groups(
    ctx: &PageContext,
    themes: &[ThemeInfo],
    default: &str,
    admin: &str,
) -> (PhpArray, PhpArray, PhpArray) {
    let mut installed_group = Vec::new();
    let mut uninstalled = PhpArray::new();
    let mut admin_options = PhpArray::new();
    for theme in themes.iter().filter(|t| !t.hidden) {
        let is_default = theme.name == default;
        let is_admin = theme.name == admin || (is_default && admin.is_empty());
        let label = Value::str(&theme.label);
        let mut ops = PhpArray::new();
        if theme.installed {
            if theme.rupal {
                ops.push(operation(
                    t("Settings", &[]),
                    "system.theme_settings",
                    None,
                    t("Settings for @theme theme", &[("@theme", label.clone())]),
                ));
            }
            if !is_default {
                // A theme is uninstallable unless it is the admin theme or
                // the base theme of an installed theme.
                let base_of_installed = themes
                    .iter()
                    .any(|o| o.installed && o.base_theme.as_deref() == Some(theme.name.as_str()));
                if theme.name != admin && !base_of_installed {
                    ops.push(operation(
                        t("Uninstall", &[]),
                        "system.theme_uninstall",
                        Some(&theme.name),
                        t("Uninstall @theme theme", &[("@theme", label.clone())]),
                    ));
                }
                ops.push(operation(
                    t("Set as default", &[]),
                    "system.theme_set_default",
                    Some(&theme.name),
                    t("Set @theme as default theme", &[("@theme", label.clone())]),
                ));
            }
            admin_options.insert(theme.name.as_str(), label.clone());
        } else if theme.rupal {
            ops.push(operation(
                t("Install", &[]),
                "system.theme_install",
                Some(&theme.name),
                t("Install @theme theme", &[("@theme", label.clone())]),
            ));
            ops.push(operation(
                t("Install and set as default", &[]),
                "system.theme_set_default",
                Some(&theme.name),
                t(
                    "Install @theme as default theme",
                    &[("@theme", label.clone())],
                ),
            ));
        }
        let mut notes = PhpArray::new();
        if is_default {
            notes.push(t("default theme", &[]));
        }
        if is_admin {
            notes.push(t("administration theme", &[]));
        }
        let incompatible = if !theme.rupal && !theme.installed {
            t(
                "A Drupal theme: it renders only with Drupal's Twig templates, which Rupal does not ship.",
                &[],
            )
        } else {
            Value::str("")
        };
        let entry = Value::Array(arr(&[
            ("name", Value::str(&theme.name)),
            ("label", label),
            ("description", t(&theme.description, &[])),
            ("is_default", Value::Bool(is_default)),
            ("is_admin", Value::Bool(is_admin)),
            ("notes", Value::Array(notes)),
            ("operations", Value::Array(ops)),
            ("incompatible", incompatible),
        ]));
        if theme.installed {
            installed_group.push((is_default, theme.label.to_lowercase(), entry));
        } else {
            uninstalled.push(entry);
        }
    }
    // The default theme first, then by name (strcasecmp()).
    installed_group.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut installed = PhpArray::new();
    for (_, _, e) in installed_group {
        installed.push(e);
    }
    let count = |a: &PhpArray| a.len() as f64;
    let mut titles = PhpArray::new();
    titles.insert(
        "installed",
        Value::str(&rupal_string_translation::format_plural(
            count(&installed),
            "Installed theme",
            "Installed themes",
            "",
            None,
        )),
    );
    if !uninstalled.is_empty() {
        titles.insert(
            "uninstalled",
            Value::str(&rupal_string_translation::format_plural(
                count(&uninstalled),
                "Uninstalled theme",
                "Uninstalled themes",
                "",
                None,
            )),
        );
    }
    let _ = ctx;
    let mut groups = PhpArray::new();
    groups.insert("installed", Value::Array(installed));
    groups.insert("uninstalled", Value::Array(uninstalled));
    (groups, titles, admin_options)
}

/// `ThemeAdminForm`.
#[derive(Debug, Clone)]
pub struct ThemeAdminForm {
    /// The installed themes (name => label).
    pub options: PhpArray,
    /// `system.theme:admin`.
    pub admin: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for ThemeAdminForm {
    fn form_id(&self) -> String {
        "system_themes_admin_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut options = arr(&[("", t("Default theme", &[]))]);
        for (k, v) in self.options.iter() {
            options.insert(k.clone(), v.clone());
        }
        let mut details = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Administration theme", &[])),
            ("#open", Value::Bool(true)),
        ]);
        details.insert(
            "admin_theme",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#options", Value::Array(options)),
                ("#title", t("Administration theme", &[])),
                (
                    "#description",
                    t(
                        "Choose \"Default theme\" to always use the same theme as the rest of the site.",
                        &[],
                    ),
                ),
                ("#default_value", Value::str(&self.admin)),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save configuration", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        details.insert("actions", Value::Array(actions));
        form.insert("admin_theme", Value::Array(details));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // ConfigFormBase::submitForm()'s message, then the value.
        ctx.messenger.add_message(
            t("The configuration options have been saved.", &[]),
            "status",
        );
        let value = text(state.get_value("admin_theme"));
        let storage = DatabaseStorage::cached(&self.conn);
        let factory = ConfigFactory::new(&storage);
        let err = |e: rupal_config::ConfigError| rupal_form::FormError::Database(e.to_string());
        let mut c = factory.get_editable("system.theme").await.map_err(err)?;
        c.set("admin", Value::str(&value)).map_err(err)?;
        c.save().await.map_err(err)?;
        Ok(())
    }
}

async fn system_theme(
    conn: &Arc<rupal_database::Connection>,
) -> Result<(String, String), PageError> {
    let st = admin_list::config_object(conn, "system.theme")
        .await?
        .unwrap_or_default();
    Ok((text(st.get("default")), text(st.get("admin"))))
}

async fn themes_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let installed = installed_themes(conn).await.map_err(PageError::Setup)?;
    let themes = all_themes(&installed);
    let (default, admin) = system_theme(conn).await?;
    let (groups, titles, admin_options) = theme_groups(ctx, &themes, &default, &admin);
    let form = ThemeAdminForm {
        options: admin_options,
        admin,
        conn: Arc::clone(conn),
    };
    let admin_form = match rupal_page::form::get_form(&form, ctx, request).await? {
        Ok(f) => f,
        Err(response) => return Ok(response),
    };
    let mut build = PhpArray::new();
    build.push(Value::Array(arr(&[
        ("#theme", Value::str("system_themes_page")),
        ("#theme_groups", Value::Array(groups)),
        ("#theme_group_titles", Value::Array(titles)),
        ("#cache", Value::Array(arr(&[("max-age", Value::Int(0))]))),
    ])));
    build.push(Value::Array(admin_form));
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `SystemController::themesPage()` (`system.themes_page`).
    ThemesPageController,
    "Drupal\\system\\Controller\\SystemController.themesPage",
    |ctx, request| { themes_page(ctx, request).await }
);

fn redirect_to_themes(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let path =
        rupal_page::config_form::route_path(ctx, &request.services.routes, "system.themes_page")?;
    Ok(ControllerResponse::Redirect {
        status: 302,
        location: format!("http://{}{path}", rupal_page::form::http_host(ctx)),
    })
}

fn add_message(request: &ControllerRequest, message: Value, kind: &str) {
    rupal_form::Messenger::add_message(
        &rupal_form::SessionMessenger(Arc::clone(&request.services.session)),
        message,
        kind,
    );
}

fn theme_label(name: &str) -> String {
    all_themes(&[])
        .into_iter()
        .find(|t| t.name == name)
        .map_or_else(|| name.to_owned(), |t| t.label)
}

async fn after_change(request: &ControllerRequest) {
    if let Some(reload) = &request.services.site_reload {
        reload().await;
    }
}

/// `ThemeController::install()` and `setDefaultTheme()`.
async fn install_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    set_default: bool,
) -> Result<ControllerResponse, PageError> {
    let theme = request
        .query
        .get("theme")
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    let conn = &request.services.conn;
    let installed = installed_themes(conn).await.map_err(PageError::Setup)?;
    let known = all_themes(&installed);
    let Some(info) = known.iter().find(|t| t.name == theme) else {
        add_message(
            request,
            t(
                "The %theme theme was not found.",
                &[("%theme", Value::str(&theme))],
            ),
            "error",
        );
        return redirect_to_themes(ctx, request);
    };
    let label = Value::str(&info.label);
    if !info.installed {
        if !info.rupal {
            return Err(PageError::NotImplemented(format!(
                "installing the Drupal theme {theme} (its Twig templates are not part of Rupal)"
            )));
        }
        install(conn, &theme, false, false)
            .await
            .map_err(PageError::Setup)?;
        if !set_default {
            add_message(
                request,
                t(
                    "The %theme theme has been installed.",
                    &[("%theme", label.clone())],
                ),
                "status",
            );
        }
    }
    if set_default {
        let storage = DatabaseStorage::cached(conn);
        let factory = ConfigFactory::new(&storage);
        let err = |e: rupal_config::ConfigError| PageError::Setup(e.to_string());
        let mut c = factory.get_editable("system.theme").await.map_err(err)?;
        c.set("default", Value::str(&theme)).map_err(err)?;
        let admin = text(c.get("admin"));
        c.save().await.map_err(err)?;
        if !admin.is_empty() && admin != theme {
            add_message(
                request,
                t(
                    "Note that the administration theme is still set to the %admin_theme theme; consequently, the theme on this page remains unchanged. All non-administrative sections of the site, however, will show the selected %selected_theme theme by default.",
                    &[
                        ("%admin_theme", Value::str(&theme_label(&admin))),
                        ("%selected_theme", label),
                    ],
                ),
                "status",
            );
        } else {
            add_message(
                request,
                t("%theme is now the default theme.", &[("%theme", label)]),
                "status",
            );
        }
    }
    after_change(request).await;
    redirect_to_themes(ctx, request)
}

rupal_page::request_controller!(
    /// `ThemeController::install()` (`system.theme_install`).
    ThemeInstallController,
    "Drupal\\system\\Controller\\ThemeController.install",
    |ctx, request| { install_page(ctx, request, false).await }
);

rupal_page::request_controller!(
    /// `ThemeController::setDefaultTheme()` (`system.theme_set_default`).
    ThemeSetDefaultController,
    "Drupal\\system\\Controller\\ThemeController.setDefaultTheme",
    |ctx, request| { install_page(ctx, request, true).await }
);

/// `ThemeUninstallConfirmForm`.
#[derive(Debug, Clone)]
pub struct ThemeUninstallForm {
    /// The theme.
    pub theme: String,
    /// Its label.
    pub label: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// Set when the theme was uninstalled.
    pub done: Arc<std::sync::atomic::AtomicBool>,
}

#[async_trait]
impl FormInterface for ThemeUninstallForm {
    fn form_id(&self) -> String {
        "system_theme_uninstall_confirm_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "text",
            Value::Array(arr(&[(
                "#markup",
                Value::str(&format!(
                    "<p>{}</p>",
                    rupal_form::php::to_str(&t(
                        "The <em>%theme</em> theme will be completely uninstalled from your site, and all data from this theme will be lost!",
                        &[("%theme", Value::str(&self.label))],
                    ))
                )),
            )])),
        );
        form.insert(
            "theme",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&self.theme)),
            ])),
        );
        let cancel =
            rupal_routing::Url::from_route("system.themes_page", PhpArray::new(), PhpArray::new());
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t(
                "Uninstall %theme theme",
                &[("%theme", Value::str(&self.label))],
            ),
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
        uninstall(&self.conn, &self.theme)
            .await
            .map_err(rupal_form::FormError::Database)?;
        self.done.store(true, std::sync::atomic::Ordering::SeqCst);
        ctx.messenger.add_message(
            t(
                "The %theme theme has been uninstalled.",
                &[("%theme", Value::str(&self.label))],
            ),
            "status",
        );
        state.set_redirect("system.themes_page", PhpArray::new());
        Ok(())
    }
}

async fn uninstall_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let theme = request
        .query
        .get("theme")
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    if theme.is_empty() {
        return Err(PageError::AccessDenied);
    }
    let conn = &request.services.conn;
    let installed = installed_themes(conn).await.map_err(PageError::Setup)?;
    let themes = all_themes(&installed);
    let Some(info) = themes.iter().find(|t| t.name == theme && t.installed) else {
        add_message(
            request,
            t(
                "The %theme theme was not found.",
                &[("%theme", Value::str(&theme))],
            ),
            "error",
        );
        return redirect_to_themes(ctx, request);
    };
    let label = Value::str(&info.label);
    let (default, admin) = system_theme(conn).await?;
    let refuse = if theme == default {
        Some(t(
            "%theme is the default theme and cannot be uninstalled.",
            &[("%theme", label.clone())],
        ))
    } else if theme == admin {
        Some(t(
            "%theme is the admin theme and cannot be uninstalled.",
            &[("%theme", label.clone())],
        ))
    } else {
        let dependents: Vec<String> = themes
            .iter()
            .filter(|o| o.installed && o.base_theme.as_deref() == Some(theme.as_str()))
            .map(|o| o.label.clone())
            .collect();
        (!dependents.is_empty()).then(|| {
            t(
                "%theme cannot be uninstalled because the following themes depend on it: %themes",
                &[
                    ("%theme", label.clone()),
                    ("%themes", Value::str(&dependents.join(", "))),
                ],
            )
        })
    };
    if let Some(message) = refuse {
        add_message(request, message, "error");
        return redirect_to_themes(ctx, request);
    }
    let form = ThemeUninstallForm {
        theme: theme.clone(),
        label: info.label.clone(),
        conn: Arc::clone(conn),
        done: Arc::default(),
    };
    let response = admin_list::form(&form, ctx, request).await?;
    if form.done.load(std::sync::atomic::Ordering::SeqCst) {
        after_change(request).await;
    }
    Ok(response)
}

rupal_page::request_controller!(
    /// `ThemeUninstallConfirmForm` (`system.theme_uninstall`).
    ThemeUninstallController,
    "Drupal\\system\\Form\\ThemeUninstallConfirmForm",
    |ctx, request| { uninstall_page(ctx, request).await }
);

/// `SystemAdminThemePreprocess::preprocessSystemThemesPage()`: the groups
/// as a list (`state`, `title`, `themes`), each theme with its operation
/// links as a `links` render array. Rupal themes have no screenshot file;
/// the template draws a preview.
pub fn preprocess_system_themes_page(v: &mut PhpArray) {
    let groups = v
        .get("theme_groups")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let titles = v
        .get("theme_group_titles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = PhpArray::new();
    for (state, title) in titles.iter() {
        let Some(Value::Array(themes)) = groups.get(state.clone()) else {
            continue;
        };
        if themes.is_empty() {
            continue;
        }
        let mut list_out = PhpArray::new();
        for (_, theme) in themes.iter() {
            let Value::Array(theme) = theme else { continue };
            let mut current = theme.clone();
            let ops = theme
                .get("operations")
                .cloned()
                .unwrap_or(Value::Array(PhpArray::new()));
            current.insert(
                "operations",
                Value::Array(arr(&[
                    ("#theme", Value::str("links")),
                    ("#links", ops),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["operations", "clearfix"]))])),
                    ),
                ])),
            );
            list_out.push(Value::Array(current));
        }
        out.push(Value::Array(arr(&[
            ("state", Value::str(&rupal_form::php::key_str(state))),
            ("title", title.clone()),
            ("themes", Value::Array(list_out)),
        ])));
    }
    v.insert("theme_groups", Value::Array(out));
    let mut attrs = v
        .get("attributes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    attrs.insert("id", Value::str("system-themes-page"));
    v.insert("attributes", Value::Array(attrs));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rupal_themes_and_declared_themes_are_listed() {
        let themes = all_themes(&["rupal_admin".to_owned(), "rupal_base".to_owned()]);
        let names: Vec<&str> = themes.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"rupal_front"));
        assert!(names.contains(&"stark"));
        let base = themes
            .iter()
            .find(|t| t.name == "rupal_base")
            .expect("rupal_base");
        assert!(base.hidden && base.installed && base.rupal);
        let stark = themes.iter().find(|t| t.name == "stark").expect("stark");
        assert!(!stark.rupal && !stark.installed);
    }

    #[test]
    fn groups_put_the_default_first_and_offer_install_for_rupal_themes_only() {
        let themes = all_themes(&[
            "rupal_base".to_owned(),
            "rupal_admin".to_owned(),
            "rupal_front".to_owned(),
        ]);
        let ctx = PageContext::default();
        let (groups, titles, admin_options) =
            theme_groups(&ctx, &themes, "rupal_front", "rupal_admin");
        let installed = groups
            .get("installed")
            .and_then(Value::as_array)
            .expect("installed");
        let first = installed.get(0).and_then(Value::as_array).expect("first");
        assert_eq!(text(first.get("name")), "rupal_front");
        assert_eq!(admin_options.len(), 2);
        assert_eq!(text(titles.get("installed")), "Installed themes");
        let uninstalled = groups
            .get("uninstalled")
            .and_then(Value::as_array)
            .expect("uninstalled");
        for (_, theme) in uninstalled.iter() {
            let theme = theme.as_array().expect("theme");
            let ops = theme
                .get("operations")
                .and_then(Value::as_array)
                .expect("ops");
            // An uninstalled Rupal theme (`rupal_demo`) can be
            // installed; a Drupal theme cannot.
            let name = text(theme.get("name"));
            assert_eq!(
                ops.is_empty(),
                !rupal_template::is_rupal_theme(&name),
                "install operation of {name}"
            );
        }
    }
}
