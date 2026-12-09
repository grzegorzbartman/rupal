//! The admin overview pages: `SystemController::systemAdminMenuBlockPage()`
//! (`system.admin`, `system.admin_structure`, ...), `SystemController::
//! overview()` (`system.admin_config`), `SystemManager::getAdminBlock()`,
//! and the preprocess callbacks of `admin_page`, `admin_block` and
//! `admin_block_content` (`SystemAdminThemePreprocess` and default_admin).

use std::borrow::Cow;

use rupal_menu::MenuTreeParameters;
use rupal_menu::tree::{check_access, generate_index_and_sort, link_title, link_url};
use rupal_page::context::{MenuContext, add_class, menu_error};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController, MainContent};
use rupal_page::hooks::{PreprocessRegistration, RegisterPreprocess};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_theme::values::{attribute_array, url_from_value, url_value};

fn menu(ctx: &PageContext) -> Result<&MenuContext, PageError> {
    ctx.menu
        .as_deref()
        .ok_or_else(|| PageError::NotImplemented("admin pages: no menu context".into()))
}

/// `SystemManager::getAdminBlock()`: the accessible children of a link,
/// keyed by the sort index: `title`, `options`, `description`, `url`.
///
/// # Errors
///
/// [`PageError::NotImplemented`] for route access checks Rupal does not have.
pub fn admin_block(menu: &MenuContext, link_id: &str) -> Result<PhpArray, PageError> {
    let params = MenuTreeParameters::default()
        .root(link_id)
        .exclude_root()
        .top_level_only()
        .only_enabled_links();
    let mut tree = menu.storage.load_tree("", &params);
    check_access(&mut tree, menu.access.as_ref(), &menu.link).map_err(menu_error)?;
    let tree = generate_index_and_sort(tree, &menu.link);
    let mut content = PhpArray::new();
    for (key, element) in tree {
        if element.access != Some(true) {
            continue;
        }
        let link = &element.link;
        let mut item = PhpArray::new();
        item.insert("title", link.title_value(&menu.link));
        item.insert("options", Value::Array(link.options.clone()));
        item.insert("description", link.description.to_markup_value());
        item.insert("url", url_value(&link_url(link, &menu.link, true)));
        content.insert(key.as_str(), Value::Array(item));
    }
    // ksort(): the keys are already sorted.
    Ok(content)
}

trait TitleValue {
    fn title_value(&self, ctx: &rupal_menu::tree::LinkContext) -> Value;
}

impl TitleValue for rupal_menu::MenuLinkDefinition {
    /// `$link->getTitle()` as a template value.
    fn title_value(&self, ctx: &rupal_menu::tree::LinkContext) -> Value {
        match self.title {
            rupal_menu::Title::Translatable { .. } => {
                rupal_render::markup::markup_value(&link_title(self, ctx))
            }
            rupal_menu::Title::Plain(_) => Value::str(&link_title(self, ctx)),
        }
    }
}

fn no_items() -> MainContent {
    MainContent {
        parameters: Vec::new(),
        element: Element::markup("You do not have any administrative items."),
        title: None,
    }
}

/// `SystemController::systemAdminMenuBlockPage()` →
/// `SystemManager::getBlockContents()`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\SystemController.systemAdminMenuBlockPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\SystemController::systemAdminMenuBlockPage"),
})]
#[derive(Debug)]
pub struct SystemAdminMenuBlockPage;

impl CreatePlugin<Controller> for SystemAdminMenuBlockPage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for SystemAdminMenuBlockPage {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        let menu = menu(ctx)?;
        // MenuActiveTrail::getActiveLink('admin').
        let links =
            menu.storage
                .load_by_route(&ctx.request.route, &menu.raw_parameters, Some("admin"));
        let Some(link) = links.first() else {
            return Ok(no_items());
        };
        let content = admin_block(menu, &link.link.id)?;
        if content.is_empty() {
            return Ok(no_items());
        }
        let mut a = PhpArray::new();
        a.insert("#theme", Value::str("admin_block_content"));
        a.insert("#content", Value::Array(content));
        Ok(MainContent {
            parameters: Vec::new(),
            element: Element::from_php(&a)?,
            title: None,
        })
    }
}

/// The runtime requirements with an error that Rupal computes
/// (`SystemManager::checkRequirements()`):
/// the requirement keys of `system` with `RequirementSeverity::Error`.
/// The requirements of the PHP runtime (PHP version and extensions, memory,
/// APCu, the database server version and JSON support), the file
/// permissions of the site directory and `settings.php`, `entity_update`,
/// `update_free_access`/`rebuild_access` and the other modules' runtime
/// requirements are not computed.
///
/// The checks of `settings.php` values (`trusted_host_patterns`, the config
/// sync directory, the file system and `.htaccess` directories) run only
/// when the settings reader knows the values: a control structure or an
/// `include` it skipped (DDEV's `settings.ddev.php`), or a skipped statement
/// that names the setting, can set them for PHP.
///
/// # Errors
///
/// Database errors of the update status.
pub async fn requirement_errors(
    ctx: &PageContext,
    request: &rupal_page::ControllerRequest,
) -> Result<Vec<&'static str>, PageError> {
    let settings = &request.services.settings;
    let mut errors = Vec::new();
    let known = |keys: &[&str]| settings_known(settings, keys);
    let resolve = |p: &std::path::Path| resolve_site_path(ctx, p);
    // `trusted_host_patterns`.
    if known(&["trusted_host_patterns"]) && settings.trusted_host_patterns.is_empty() {
        errors.push("trusted_host_patterns");
    }
    // `config sync directory`: not set, or not a directory.
    match settings
        .config_sync_directory
        .as_deref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        Some(p) if resolve(p).is_dir() => {}
        _ if !known(&["config_sync_directory"]) => {}
        _ => errors.push("config sync directory"),
    }
    // `file system`: the public, private and temporary directories exist
    // and are writable (Rupal checks the permission bits, PHP
    // `is_writable()` for its process user).
    let public = settings
        .file_public_path
        .clone()
        .unwrap_or_else(|| "sites/default/files".into());
    let mut directories = vec![resolve(&public)];
    if let Some(private) = settings
        .file_private_path
        .as_deref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        directories.push(resolve(private));
    }
    directories.push(resolve(std::path::Path::new(
        &rupal_file::stream_wrapper::temp_directory(settings),
    )));
    let paths_known = known(&[
        "file_public_path",
        "file_private_path",
        "file_temp_path",
        "file_assets_path",
    ]);
    if paths_known
        && directories.iter().any(|d| {
            std::fs::metadata(d).map_or(true, |m| !m.is_dir() || m.permissions().readonly())
        })
    {
        errors.push("file system");
    }
    // The `.htaccess` files (`auto_create_htaccess`, default TRUE):
    // `HtaccessWriter::ensure()` writes the missing ones first, so a
    // directory fails when its file lacks the security marker and the
    // directory cannot take a new one.
    let mut protected = directories.clone();
    if let Some(assets) = settings
        .file_assets_path
        .as_deref()
        .filter(|a| *a != public.as_path())
    {
        protected.push(resolve(assets));
    }
    if paths_known && protected.iter().any(|d| !htaccess_protected(d)) {
        errors.push(".htaccess");
    }
    // `cron`: the last run (`system.cron_last`, else `install_time`) is
    // older than `system.cron:threshold.requirements_error`.
    let conn = &request.services.conn;
    let state = rupal_keyvalue::State::new(std::sync::Arc::new(
        rupal_keyvalue::DatabaseStorage::new(std::sync::Arc::clone(conn), "state"),
    ));
    let numeric = |v: Option<serde_json::Value>| match v? {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as i64),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    };
    let state_err = |e: rupal_keyvalue::Error| PageError::Setup(e.to_string());
    let cron_last = match numeric(state.get("system.cron_last").await.map_err(state_err)?) {
        Some(t) => t,
        None => numeric(state.get("install_time").await.map_err(state_err)?).unwrap_or(0),
    };
    let threshold = rupal_config::DatabaseStorage::cached(conn)
        .read("", "system.cron")
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
        .and_then(|c| {
            c.get("threshold")
                .and_then(|t| t.get("requirements_error"))
                .and_then(Value::as_int)
        })
        .unwrap_or(1_209_600);
    if request.services.time.request_time() - cron_last > threshold {
        errors.push("cron");
    }
    // `update`: pending database updates (`update_get_update_list()`, post
    // updates).
    if updates_pending(ctx, request).await? {
        errors.push("update");
    }
    Ok(errors)
}

/// A path of `settings.php` (files, config sync): absolute, or relative to
/// the site's root folder.
#[must_use]
pub fn resolve_site_path(ctx: &PageContext, p: &std::path::Path) -> std::path::PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        ctx.site_root.join(p)
    }
}

/// Pending database updates (`update_get_update_list()`, post updates):
/// the work of `rupal updatedb`.
///
/// # Errors
///
/// Database errors of the update status.
pub async fn updates_pending(
    _ctx: &PageContext,
    request: &rupal_page::ControllerRequest,
) -> Result<bool, PageError> {
    let site = rupal_update::updatedb::Site {
        conn: std::sync::Arc::clone(&request.services.conn),
        settings: (*request.services.settings).clone(),
    };
    let registry =
        rupal_update::Registry::collect().map_err(|e| PageError::Setup(e.to_string()))?;
    let status = rupal_update::updatedb::status(&site, &registry)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    Ok(!status.rows.is_empty())
}

/// The `settings.php` values `keys` are what the settings reader read: no
/// skipped control structure or `include`/`require` (it can set anything,
/// DDEV's `settings.ddev.php`), and no skipped statement that names a key.
fn settings_known(settings: &rupal_kernel::Settings, keys: &[&str]) -> bool {
    !settings.skipped_php.iter().any(|s| {
        let text = s.text.trim_start();
        s.reason == "control structure"
            || ["include", "require"].iter().any(|w| text.starts_with(w))
            || keys.iter().any(|k| s.text.contains(k))
    })
}

/// `.htaccess` of a protected directory: the security marker is there, or
/// the directory is writable (`HtaccessWriter::ensure()` writes the file).
fn htaccess_protected(directory: &std::path::Path) -> bool {
    std::fs::read_to_string(directory.join(".htaccess"))
        .is_ok_and(|c| c.contains("Drupal_Security_Do_Not_Remove_See_SA_2013_003"))
        || std::fs::metadata(directory).is_ok_and(|m| m.is_dir() && !m.permissions().readonly())
}

/// `SystemController::overview($link_id)` (`system.admin_config`), with
/// the status report check: an error message for users with `administer
/// site configuration` when [`requirement_errors`] finds one.
#[plugin(Controller, id = "Drupal\\system\\Controller\\SystemController.overview", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\SystemController::overview"),
})]
#[derive(Debug)]
pub struct Overview;

impl CreatePlugin<Controller> for Overview {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for Overview {
    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a std::sync::Arc<rupal_page::ControllerRequest>,
    ) -> rupal_page::ControllerFuture<'a> {
        Box::pin(async move {
            if ctx.account.has_permission("administer site configuration")
                && !requirement_errors(ctx, request).await?.is_empty()
            {
                let fctx = rupal_page::form::form_context(ctx, request);
                let status = fctx
                    .url
                    .as_ref()
                    .and_then(|u| {
                        u(&rupal_routing::Url::from_route(
                            "system.status",
                            PhpArray::new(),
                            PhpArray::new(),
                        ))
                    })
                    .unwrap_or_else(|| "/admin/reports/status".into());
                fctx.messenger.add_message(
                    rupal_form::php::t(
                        "One or more problems were detected with your Drupal installation. Check the <a href=\":status\">status report</a> for more information.",
                        &[(":status", Value::str(&status))],
                    ),
                    "error",
                );
            }
            self.main_content(ctx)
                .map(|c| rupal_page::ControllerResponse::Page(Box::new(c)))
        })
    }

    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        let menu = menu(ctx)?;
        let link_id = menu
            .routes
            .route_by_name(&ctx.request.route)
            .and_then(|e| {
                e.route
                    .default("link_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .ok_or_else(|| PageError::NotImplemented("overview without link_id".into()))?;
        let params = MenuTreeParameters::default()
            .root(&link_id)
            .exclude_root()
            .top_level_only()
            .only_enabled_links();
        let mut tree = menu.storage.load_tree("", &params);
        check_access(&mut tree, menu.access.as_ref(), &menu.link).map_err(menu_error)?;
        let tree = generate_index_and_sort(tree, &menu.link);
        let mut blocks = PhpArray::new();
        for (key, element) in tree {
            if element.access != Some(true) {
                continue;
            }
            let content = admin_block(menu, &element.link.id)?;
            if content.is_empty() {
                continue;
            }
            let mut c = PhpArray::new();
            c.insert("#theme", Value::str("admin_block_content"));
            c.insert("#content", Value::Array(content));
            let mut block = PhpArray::new();
            block.insert("title", element.link.title_value(&menu.link));
            block.insert("description", element.link.description.to_markup_value());
            block.insert("content", Value::Array(c));
            blocks.insert(key.as_str(), Value::Array(block));
        }
        if blocks.is_empty() {
            return Ok(no_items());
        }
        let mut a = PhpArray::new();
        a.insert("#theme", Value::str("admin_page"));
        a.insert("#blocks", Value::Array(blocks));
        Ok(MainContent {
            parameters: Vec::new(),
            element: Element::from_php(&a)?,
            title: None,
        })
    }
}

/// `SystemAdminThemePreprocess::preprocessAdminBlockContent()`.
fn preprocess_admin_block_content(v: &mut PhpArray) {
    let Some(Value::Array(content)) = v.get_mut("content") else {
        return;
    };
    for (_, item) in content.iter_mut() {
        let Value::Array(item) = item else { continue };
        let title = item.get("title").cloned().unwrap_or(Value::Null);
        let url = item.get("url").cloned().unwrap_or(Value::Null);
        let mut link = PhpArray::new();
        link.insert("#type", Value::str("link"));
        link.insert("#title", title);
        link.insert("#url", url);
        item.insert("link", Value::Array(link));
        let description = item.get("description").cloned().unwrap_or(Value::Null);
        if rupal_render::markup::php_empty(&description) {
            item.insert("description", Value::Bool(false));
        } else {
            let mut d = PhpArray::new();
            d.insert("#markup", description);
            item.insert("description", Value::Array(d));
        }
    }
}

/// default_admin `preprocessAdminBlockContent()`: the link gets the class
/// `admin-item__link`; an empty description is removed.
fn default_admin_preprocess_admin_block_content(v: &mut PhpArray) {
    let Some(Value::Array(content)) = v.get_mut("content") else {
        return;
    };
    for (_, item) in content.iter_mut() {
        let Value::Array(item) = item else { continue };
        let title = item.get("title").cloned().unwrap_or(Value::Null);
        if let Some(mut url) = item.get("url").and_then(url_from_value) {
            add_class(&mut url.options, "admin-item__link");
            let url = url_value(&url);
            item.insert("url", url.clone());
            let mut link = PhpArray::new();
            link.insert("#type", Value::str("link"));
            link.insert("#title", title);
            link.insert("#url", url);
            item.insert("link", Value::Array(link));
        }
        let empty = match item.get("description") {
            Some(Value::Array(d)) => d.get("#markup").is_none_or(rupal_render::markup::php_empty),
            _ => true,
        };
        if empty {
            item.remove("description");
        }
    }
}

/// `SystemAdminThemePreprocess::preprocessAdminPage()`: the compact link
/// and the blocks striped into left and right containers.
fn preprocess_admin_page(v: &mut PhpArray) {
    // SystemCompactLink (`#type system_compact_link`), pre-rendered.
    let mut options = PhpArray::new();
    let mut attrs = PhpArray::new();
    attrs.insert(
        "title",
        rupal_render::markup::markup_value("Compress layout by hiding descriptions."),
    );
    attrs.insert("data-admin-compact-toggle", Value::Bool(true));
    options.insert("attributes", Value::Array(attrs));
    let mut url_options = PhpArray::new();
    url_options.insert("fragment", Value::str("?"));
    let mut link = PhpArray::new();
    link.insert("#type", Value::str("link"));
    link.insert(
        "#title",
        rupal_render::markup::markup_value("Hide descriptions"),
    );
    link.insert(
        "#url",
        url_value(&rupal_routing::Url::from_route(
            "<none>",
            PhpArray::new(),
            url_options,
        )),
    );
    link.insert("#options", Value::Array(options));
    let mut library = PhpArray::new();
    library.push(Value::str("system/drupal.system.admin_compact"));
    let mut attached = PhpArray::new();
    attached.insert("library", Value::Array(library));
    link.insert("#attached", Value::Array(attached));
    let mut class = PhpArray::new();
    class.push(Value::str("compact-link"));
    let mut wrapper_attrs = PhpArray::new();
    wrapper_attrs.insert("class", Value::Array(class));
    let mut wrapper = PhpArray::new();
    wrapper.insert("#attributes", Value::Array(wrapper_attrs));
    let mut wrappers = PhpArray::new();
    wrappers.insert("container", Value::Array(wrapper));
    link.insert("#theme_wrappers", Value::Array(wrappers));
    v.insert("system_compact_link", Value::Array(link));

    let mut containers = PhpArray::new();
    let mut stripe = 0;
    if let Some(Value::Array(blocks)) = v.get("blocks").cloned() {
        for (_, block) in blocks.iter() {
            let Value::Array(block) = block else { continue };
            let has_content = block
                .get("content")
                .and_then(Value::as_array)
                .and_then(|c| c.get("#content"))
                .is_some_and(|c| !rupal_render::markup::php_empty(c));
            if !has_content {
                continue;
            }
            let position = match block.get("position").and_then(Value::as_str) {
                Some(p) if !p.is_empty() => p.to_owned(),
                _ => {
                    stripe += 1;
                    if stripe % 2 == 1 { "left" } else { "right" }.to_owned()
                }
            };
            let mut el = PhpArray::new();
            el.insert("#theme", Value::str("admin_block"));
            el.insert("#block", Value::Array(block.clone()));
            let container = containers.entry(position.as_str());
            if !matches!(container, Value::Array(_)) {
                *container = Value::Array(PhpArray::new());
            }
            if let Value::Array(c) = container {
                let list = c.entry("blocks");
                if !matches!(list, Value::Array(_)) {
                    *list = Value::Array(PhpArray::new());
                }
                if let Value::Array(l) = list {
                    l.push(Value::Array(el));
                }
            }
        }
    }
    v.insert("containers", Value::Array(containers));
}

/// default_admin `preprocessAdminBlock()`: `admin-list--panel` on the content.
fn default_admin_preprocess_admin_block(v: &mut PhpArray) {
    let Some(Value::Array(block)) = v.get_mut("block") else {
        return;
    };
    let Some(Value::Array(content)) = block.get_mut("content") else {
        return;
    };
    if content.is_empty() {
        return;
    }
    let mut attrs = content
        .get("#attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    let classes = attrs.entry("class");
    if !matches!(classes, Value::Array(_)) {
        *classes = Value::Array(PhpArray::new());
    }
    if let Value::Array(c) = classes {
        c.push(Value::str("admin-list--panel"));
    }
    content.insert("#attributes", Value::Array(attrs));
}

/// Registers the preprocess callbacks of the admin overview templates.
#[rupal_hook::hook(RegisterPreprocess)]
pub fn register_preprocess(args: &mut PreprocessRegistration<'_>) {
    crate::modules_page::register(args);
    crate::uninstall_page::register(args);
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemThemesPage",
        |v, _| crate::themes_page::preprocess_system_themes_page(v),
    );
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessAdminBlockContent",
        |v, _| preprocess_admin_block_content(v),
    );
    args.registry.register(
        "Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessAdminPage",
        |v, _| preprocess_admin_page(v),
    );
    if args.ctx.theme == "default_admin" {
        args.registry
            .register("default_admin_preprocess_admin_block_content", |v, _| {
                default_admin_preprocess_admin_block_content(v);
            });
        args.registry
            .register("default_admin_preprocess_admin_block", |v, _| {
                default_admin_preprocess_admin_block(v);
            });
    }
}
