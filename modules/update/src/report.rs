//! The available updates report (`update.status`,
//! `UpdateController::updateStatus()`), the theme hooks of
//! `UpdateThemeHooks` and `UpdateHooks::help()`.
//!
//! The report without update data prints `noData()`; "Check manually" (`update.manual_status`,
//! `updateStatusManually()`) runs `fetchDataBatch()` on Rupal's batch pages
//! (`rupal_module_system::batch`).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_logger::LogMeta;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_page::{MainContent, PageError, context::PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};
use rupal_theme::values::attribute_value;

use crate::manager::{UpdateEnv, UpdateManager};
use crate::version::ProjectRelease;
use crate::{
    CURRENT, FETCH_PENDING, NOT_CHECKED, NOT_CURRENT, NOT_FETCHED, NOT_SECURE, NOT_SUPPORTED,
    REVOKED, UNKNOWN, php_truthy, s, text,
};

rupal_theme::register_extension_theme!(module "update", registration);

const LAST_CHECK: &str = "Drupal\\update\\Hook\\UpdateThemeHooks:preprocessUpdateLastCheck";
const REPORT: &str = "Drupal\\update\\Hook\\UpdateThemeHooks:preprocessUpdateReport";
const PROJECT_STATUS: &str = "Drupal\\update\\Hook\\UpdateThemeHooks:preprocessUpdateProjectStatus";
const VERSION: &str = "Drupal\\update\\Hook\\UpdateThemeHooks:preprocessUpdateVersion";
const FETCH_ERROR: &str =
    "Drupal\\update\\Hook\\UpdateThemeHooks:preprocessUpdateFetchErrorMessage";

/// `UpdateThemeHooks::theme()`. `update_report` has two more variables
/// than PHP's, `last_check` (the state `update.last_check` that PHP's
/// preprocess reads; Rupal's preprocess callbacks have no database) and
/// `no_data` (the `noData()` message, whose URLs carry CSRF tokens of the
/// session: the controller makes it).
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("update_last_check")
                .variables([("last", Value::Int(0))])
                .initial_preprocess(LAST_CHECK),
            ThemeHookDef::new("update_report")
                .variables([
                    ("data", Value::Null),
                    ("last_check", Value::Int(0)),
                    ("no_data", s("")),
                ])
                .initial_preprocess(REPORT),
            ThemeHookDef::new("update_project_status")
                .variables([("project", empty())])
                .initial_preprocess(PROJECT_STATUS),
            ThemeHookDef::new("update_version")
                .variables([
                    ("version", Value::Null),
                    ("title", Value::Null),
                    ("attributes", empty()),
                ])
                .initial_preprocess(VERSION),
            ThemeHookDef::new("update_fetch_error_message")
                .variables([("error_message", empty())])
                .initial_preprocess(FETCH_ERROR),
        ],
        preprocess: Vec::new(),
        registry_alter: None,
    }
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn t(template: &str, args: &[(&str, Value)]) -> Value {
    rupal_form::php::t(template, args)
}

fn class(classes: &[&str]) -> Value {
    Value::Array(arr(&[("class", rupal_form::php::list(classes))]))
}

fn status_of(project: &PhpArray) -> i64 {
    match project.get("status") {
        Some(Value::Int(i)) => *i,
        Some(v) => crate::version::php_number(&text(v)),
        None => 0,
    }
}

/// `sort()` of string values (SORT_REGULAR on non-numeric strings).
fn sorted_values(v: Option<&Value>) -> PhpArray {
    let mut values: Vec<Value> = v
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, x)| x.clone()).collect())
        .unwrap_or_default();
    values.sort_by_key(text);
    let mut out = PhpArray::new();
    for x in values {
        out.push(x);
    }
    out
}

fn version_element(release: Option<&Value>, title: Value, classes: Value) -> Value {
    Value::Array(arr(&[
        ("#theme", s("update_version")),
        ("#version", release.cloned().unwrap_or(Value::Null)),
        ("#title", title),
        ("#attributes", classes),
    ]))
}

/// `preprocessUpdateProjectStatus()`.
fn preprocess_project_status(v: &mut PhpArray) {
    let original = v
        .get("project")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut project = original.clone();
    let get = |k: &str| original.get(k).cloned();
    v.insert(
        "title",
        get("title").or_else(|| get("name")).unwrap_or(Value::Null),
    );
    v.insert("url", get("link").unwrap_or(Value::Null));
    let install_type = get("install_type").map(|x| text(&x)).unwrap_or_default();
    v.insert("install_type", s(&install_type));
    if install_type == "dev"
        && let Some(stamp) = get("datestamp").filter(php_truthy)
    {
        let ts = crate::version::php_number(&text(&stamp));
        v.insert(
            "datestamp",
            s(
                &rupal_component::datetime::DateTimePlus::create_from_timestamp(
                    ts,
                    Some("UTC"),
                    &Default::default(),
                )
                .ok()
                .and_then(|d| d.format_in("Y-M-d", None))
                .unwrap_or_default(),
            ),
        );
    }
    v.insert(
        "existing_version",
        get("existing_version").unwrap_or(Value::Null),
    );
    let status = status_of(&project);
    let releases = project
        .get("releases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let release = |version: &Option<Value>| {
        version
            .as_ref()
            .and_then(|ver| releases.get(rupal_php_compat::ArrayKey::php(text(ver).as_bytes())))
            .cloned()
    };
    let recommended = get("recommended");
    let latest = get("latest_version");
    let dev = get("dev_version");
    let security: Vec<Value> = project
        .get("security updates")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, x)| x.clone()).collect())
        .unwrap_or_default();
    let same = |a: &Option<Value>, b: &Option<Value>| match (a, b) {
        (Some(a), Some(b)) => text(a) == text(b),
        (None, None) => true,
        _ => false,
    };
    let mut versions = PhpArray::new();
    if recommended.is_some() {
        let existing = get("existing_version");
        if status != CURRENT || !same(&existing, &recommended) {
            let mut security_class: Vec<&str> = Vec::new();
            let first_security_version = security
                .first()
                .and_then(Value::as_array)
                .and_then(|r| r.get("version").cloned());
            if security.len() == 1 && same(&first_security_version, &recommended) {
                security_class.push("project-update__version--recommended");
                security_class.push("project-update__version---strong");
            } else {
                let mut version_class = vec!["project-update__version--recommended"];
                let also = project.get("also").is_some_and(php_truthy);
                if !same(&recommended, &latest)
                    || also
                    || (install_type == "dev"
                        && dev.is_some()
                        && !same(&latest, &dev)
                        && !same(&recommended, &dev))
                    || !security.is_empty()
                {
                    version_class.push("project-update__version--recommended-strong");
                }
                versions.push(version_element(
                    release(&recommended).as_ref(),
                    t("Recommended version:", &[]),
                    class(&version_class),
                ));
            }
            if !security.is_empty() {
                security_class.push("version-security");
                for update in &security {
                    versions.push(version_element(
                        Some(update),
                        t("Security update:", &[]),
                        class(&security_class),
                    ));
                }
            }
        }
        if !same(&recommended, &latest) {
            versions.push(version_element(
                release(&latest).as_ref(),
                t("Latest version:", &[]),
                class(&["version-latest"]),
            ));
        }
        if install_type == "dev" && status != CURRENT && dev.is_some() && !same(&recommended, &dev)
        {
            versions.push(version_element(
                release(&dev).as_ref(),
                t("Development version:", &[]),
                class(&["version-latest"]),
            ));
        }
    }
    if let Some(Value::Array(also)) = project.get("also") {
        for (_, a) in also.iter() {
            versions.push(version_element(
                release(&Some(a.clone())).as_ref(),
                t("Also available:", &[]),
                class(&["version-also-available"]),
            ));
        }
    }
    if !versions.is_empty() {
        v.insert("versions", Value::Array(versions));
    }
    if project.get("disabled").is_some_and(php_truthy) {
        let disabled = sorted_values(project.get("disabled"));
        project.insert("disabled", Value::Array(disabled.clone()));
        v.insert("disabled", Value::Array(disabled));
    }
    let includes = sorted_values(project.get("includes"));
    project.insert("includes", Value::Array(includes.clone()));
    v.insert("includes", Value::Array(includes));
    let mut extras = PhpArray::new();
    if let Some(Value::Array(extra)) = project.get("extra") {
        for (_, e) in extra.iter() {
            let Some(e) = e.as_array() else { continue };
            extras.push(Value::Array(arr(&[
                ("attributes", attribute_value(PhpArray::new())),
                ("label", e.get("label").cloned().unwrap_or(Value::Null)),
                (
                    "data",
                    Value::Array(arr(&[
                        ("#prefix", s("<em>")),
                        ("#markup", e.get("data").cloned().unwrap_or(Value::Null)),
                        ("#suffix", s("</em>")),
                    ])),
                ),
            ])));
        }
    }
    v.insert("extras", Value::Array(extras));
    let label = match status {
        NOT_SECURE => t("Security update required!", &[]),
        REVOKED => t("Revoked!", &[]),
        NOT_SUPPORTED => t("Not supported!", &[]),
        NOT_CURRENT => t("Update available", &[]),
        CURRENT => t("Up to date", &[]),
        _ => Value::Null,
    };
    // Drupal's status icons are files below `/core/` that only Drupal's
    // templates print; Rupal's template shows a CSS icon of the theme.
    #[cfg(feature = "drupal-themes")]
    let icon = Value::Array(drupal_status_icon(status));
    #[cfg(not(feature = "drupal-themes"))]
    let icon = Value::Null;
    v.insert(
        "status",
        Value::Array(arr(&[
            ("label", label),
            ("attributes", attribute_value(PhpArray::new())),
            ("reason", get("reason").unwrap_or(Value::Null)),
            ("icon", icon),
        ])),
    );
    v.insert("project", Value::Array(project));
}

/// The status icon of `preprocessUpdateProjectStatus()` (Drupal's
/// `core/misc/icons`, the legacy Drupal-theme path).
#[cfg(feature = "drupal-themes")]
fn drupal_status_icon(status: i64) -> PhpArray {
    let (uri, alt) = match status {
        CURRENT => ("core/misc/icons/73b355/check.svg", t("Ok", &[])),
        NOT_SECURE | REVOKED | NOT_SUPPORTED => {
            ("core/misc/icons/e32700/error.svg", t("Error", &[]))
        }
        _ => ("core/misc/icons/e29700/warning.svg", t("Warning", &[])),
    };
    arr(&[
        ("#theme", s("image")),
        ("#width", Value::Int(18)),
        ("#height", Value::Int(18)),
        ("#uri", s(uri)),
        ("#alt", alt.clone()),
        ("#title", alt),
    ])
}

/// `preprocessUpdateReport()`.
fn preprocess_report(v: &mut PhpArray) {
    let data = v
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let last = v.get("last_check").cloned().unwrap_or(Value::Int(0));
    let library = arr(&[(
        "library",
        rupal_form::php::list(&["update/drupal.update.admin"]),
    )]);
    v.insert(
        "last_checked",
        Value::Array(arr(&[
            ("#theme", s("update_last_check")),
            ("#last", last),
            ("#attached", Value::Array(library)),
        ])),
    );
    let mut rows: PhpArray = PhpArray::new();
    for (_, project) in data.iter() {
        let Some(project) = project.as_array() else {
            continue;
        };
        let kind = project.get("project_type").map(text).unwrap_or_default();
        let table = match rows.entry(kind.as_str()) {
            Value::Array(t) => t,
            slot => {
                *slot = Value::Array(arr(&[
                    ("#type", s("table")),
                    ("#attributes", class(&["update"])),
                ]));
                match slot {
                    Value::Array(t) => t,
                    _ => continue,
                }
            }
        };
        let title = project
            .get("title")
            .filter(|x| php_truthy(x))
            .or_else(|| project.get("name"));
        let row_key = title.map(text).unwrap_or_default().to_lowercase();
        let row_class = match status_of(project) {
            CURRENT => "color-success",
            UNKNOWN | FETCH_PENDING | NOT_FETCHED | NOT_SECURE | REVOKED | NOT_SUPPORTED => {
                "color-error"
            }
            NOT_CHECKED | NOT_CURRENT => "color-warning",
            _ => "color-warning",
        };
        table.insert(
            row_key.as_str(),
            Value::Array(arr(&[
                (
                    "status",
                    Value::Array(arr(&[
                        ("#theme", s("update_project_status")),
                        ("#project", Value::Array(project.clone())),
                    ])),
                ),
                ("#attributes", class(&[row_class])),
            ])),
        );
    }
    let mut types = PhpArray::new();
    for (name, label) in [
        ("core", "Drupal core"),
        ("module", "Modules"),
        ("theme", "Themes"),
        ("module-uninstalled", "Uninstalled modules"),
        ("theme-uninstalled", "Uninstalled themes"),
    ] {
        let Some(Value::Array(table)) = rows.get(name) else {
            continue;
        };
        let mut entries: Vec<(String, Value)> = table
            .iter()
            .map(|(k, x)| (crate::calculator::key_string(k), x.clone()))
            .collect();
        // ksort(): string keys in byte order.
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut sorted = PhpArray::new();
        for (k, x) in entries {
            sorted.insert(k.as_str(), x);
        }
        // The `table` element outside a form: Rupal's page renderer has no
        // element info for it, so its defaults and `preRenderTable()` are
        // applied here.
        for (k, d) in [
            ("#header", Value::Array(PhpArray::new())),
            ("#rows", Value::Array(PhpArray::new())),
            ("#empty", s("")),
            ("#sticky", Value::Bool(false)),
            ("#responsive", Value::Bool(true)),
            ("#theme", s("table")),
        ] {
            if !sorted.contains_key(k) {
                sorted.insert(k, d);
            }
        }
        sorted.remove("#type");
        let sorted = rupal_form::admin_elements::pre_render_table(sorted);
        // A site on Rupal's themes lists Rupal, not Drupal core, as its
        // core project.
        let label = if name == "core" && !table.contains_key("drupal core") {
            "Core"
        } else {
            label
        };
        types.push(Value::Array(arr(&[
            ("label", t(label, &[])),
            ("table", Value::Array(sorted)),
        ])));
    }
    v.insert("project_types", Value::Array(types));
    // For no project update data, the noData() message.
    if data.is_empty() {
        let message = v.get("no_data").cloned().unwrap_or_else(|| s(""));
        v.insert("no_updates_message", message);
    }
}

/// Registers the preprocess callbacks.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    let link_ctx = Arc::clone(&ctx);
    args.preprocess.register(LAST_CHECK, move |v, _| {
        let last = v
            .get("last")
            .map_or(0, |x| crate::version::php_number(&text(x)));
        // formatTimeDiffSince(): against the request's REQUEST_TIME (the
        // wall clock, not the parity clock).
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let time = rupal_token::date::format_diff_in("UTC", last, now, 2).unwrap_or_default();
        v.insert("time", s(&time));
        let mut query = PhpArray::new();
        query.insert("destination", s(&link_ctx.request.destination));
        let url = rupal_routing::Url::from_route(
            "update.manual_status",
            PhpArray::new(),
            arr(&[("query", Value::Array(query))]),
        );
        v.insert(
            "link",
            Value::Array(arr(&[
                ("#type", s("link")),
                ("#title", t("Check manually", &[])),
                ("#url", rupal_theme::values::url_value(&url)),
            ])),
        );
    });
    args.preprocess
        .register(REPORT, |v, _| preprocess_report(v));
    args.preprocess
        .register(PROJECT_STATUS, |v, _| preprocess_project_status(v));
    args.preprocess.register(VERSION, |v, _| {
        let Some(release) = v
            .get("version")
            .and_then(Value::as_array)
            .and_then(ProjectRelease::from_array)
        else {
            return;
        };
        let Some(message) = release.core_compatibility_message().map(str::to_owned) else {
            return;
        };
        let compatible = release.is_core_compatible().unwrap_or(false);
        v.insert(
            "core_compatibility_details",
            Value::Array(arr(&[
                ("#type", s("details")),
                (
                    "#title",
                    if compatible {
                        t("Compatible", &[])
                    } else {
                        t("Not compatible", &[])
                    },
                ),
                ("#open", Value::Bool(!compatible)),
                ("message", Value::Array(arr(&[("#markup", s(&message))]))),
                (
                    "#attributes",
                    class(&[if compatible {
                        "compatible"
                    } else {
                        "not-compatible"
                    }]),
                ),
            ])),
        );
    });
    args.preprocess.register(FETCH_ERROR, move |v, _| {
        let mut items = PhpArray::new();
        items.insert(
            "documentation_link",
            t(
                "See <a href=\"@url\">PHP OpenSSL requirements</a> in the Drupal.org handbook for possible reasons this could happen and what you can do to resolve them.",
                &[("@url", s("https://www.drupal.org/node/3170647"))],
            ),
        );
        if ctx.module_exists("dblog") && ctx.account.has_permission("access site reports") {
            let url = ctx
                .request
                .language
                .path_in_language("/admin/reports/dblog", &ctx.request.language.url);
            items.insert(
                "dblog",
                t(
                    "Check <a href=\"@url\">your local system logs</a> for additional error messages.",
                    &[("@url", s(&format!("{url}?type%5B0%5D=update")))],
                ),
            );
        } else {
            items.insert(
                "logs",
                t("Check your local system logs for additional error messages.", &[]),
            );
        }
        v.insert(
            "error_message",
            Value::Array(arr(&[
                (
                    "message",
                    Value::Array(arr(&[("#markup", t("Failed to fetch available update data:", &[]))])),
                ),
                (
                    "items",
                    Value::Array(arr(&[
                        ("#theme", s("item_list")),
                        ("#items", Value::Array(items)),
                    ])),
                ),
            ])),
        );
    });
}

/// The rendered `update_fetch_error_message` (the
/// `preprocessUpdateFetchErrorMessage()` items in an `item_list`).
fn fetch_error_message(ctx: &PageContext) -> String {
    let doc = rupal_form::php::to_str(&t(
        "See <a href=\"@url\">PHP OpenSSL requirements</a> in the Drupal.org handbook for possible reasons this could happen and what you can do to resolve them.",
        &[("@url", s("https://www.drupal.org/node/3170647"))],
    ));
    let logs = if ctx.module_exists("dblog") && ctx.account.has_permission("access site reports") {
        let url = ctx
            .request
            .language
            .path_in_language("/admin/reports/dblog", &ctx.request.language.url);
        t(
            "Check <a href=\"@url\">your local system logs</a> for additional error messages.",
            &[("@url", s(&format!("{url}?type%5B0%5D=update")))],
        )
    } else {
        t(
            "Check your local system logs for additional error messages.",
            &[],
        )
    };
    format!(
        "{}<div class=\"item-list\"><ul><li>{doc}</li><li>{}</li></ul></div>\n",
        rupal_form::php::to_str(&t("Failed to fetch available update data:", &[])),
        rupal_form::php::to_str(&logs),
    )
}

/// The update services of a page request.
#[must_use]
pub fn page_env(ctx: &PageContext, request: &ControllerRequest) -> UpdateEnv {
    let host = rupal_page::form::http_host(ctx);
    let referer = request
        .headers
        .iter()
        .find(|(k, _)| k == "referer")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let services = &request.services;
    UpdateEnv {
        conn: Arc::clone(&services.conn),
        time: Arc::clone(&services.time),
        http: services.settings.http_client_config.clone(),
        modules: ctx.modules.clone(),
        themes: ctx.installed_themes.clone(),
        base_url: format!("http://{host}"),
        route: ctx.request.route.clone(),
        log: ctx.module_exists("dblog").then(|| LogMeta {
            channel: "update".into(),
            link: String::new(),
            uid: i64::try_from(ctx.account.uid).unwrap_or(0),
            request_uri: format!("http://{host}{}", request.request_uri),
            referer,
            ip: request.client_ip.clone(),
            timestamp: 0,
        }),
        release_feed: services.settings.rupal_release_feed_url.clone(),
    }
}

/// `UpdateController::updateStatus()` (`update.status`).
#[plugin(Controller, id = "Drupal\\update\\Controller\\UpdateController.updateStatus", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\update\\Controller\\UpdateController::updateStatus"),
})]
#[derive(Debug)]
pub struct UpdateStatusController;

impl CreatePlugin<Controller> for UpdateStatusController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UpdateStatusController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the update report needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut manager = UpdateManager::new(page_env(ctx, request)).await?;
            let mut build = arr(&[("#theme", s("update_report"))]);
            let available = manager.get_available(true).await?;
            if available.is_empty() {
                let message = no_data(ctx, request).await?;
                build.insert("#no_data", rupal_render::markup::markup_value(&message));
                let last = manager
                    .state()
                    .get("update.last_check")
                    .await
                    .map_err(|e| PageError::Setup(e.to_string()))?
                    .unwrap_or(Value::Int(0));
                build.insert("#last_check", last);
                return Ok(ControllerResponse::Page(Box::new(MainContent {
                    element: Element::from_php(&build)?,
                    title: None,
                    parameters: Vec::new(),
                })));
            }
            let data = manager.calculate_project_data(&available).await?;
            let failed = data
                .iter()
                .any(|(_, p)| p.as_array().is_some_and(|p| status_of(p) == NOT_FETCHED));
            if failed {
                // renderInIsolation() of `update_fetch_error_message`: its
                // template prints the markup and the `item_list` (built
                // here as the two templates print it).
                let message = fetch_error_message(ctx);
                rupal_page::form::form_context(ctx, request)
                    .messenger
                    .add_message(rupal_render::markup::markup_value(&message), "error");
            }
            build.insert("#data", Value::Array(data));
            let last = manager
                .state()
                .get("update.last_check")
                .await
                .map_err(|e| PageError::Setup(e.to_string()))?
                .unwrap_or(Value::Int(0));
            build.insert("#last_check", last);
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}

/// `UpdateMessageTrait::noData()`: the message with the "Run cron" and
/// "check manually" links (`Url::toString()`: each with the current
/// destination and the session's CSRF token, no placeholder).
async fn no_data(ctx: &PageContext, request: &ControllerRequest) -> Result<String, PageError> {
    let services = &request.services;
    let generator = rupal_routing::UrlGenerator::new(
        &services.routes,
        ctx.request
            .language
            .url_context(rupal_page::form::http_host(ctx)),
    );
    let mut links = Vec::new();
    for route in ["system.run_cron", "update.manual_status"] {
        let mut query = PhpArray::new();
        query.insert("destination", s(&ctx.request.destination));
        let url = rupal_routing::Url::from_route(
            route,
            PhpArray::new(),
            arr(&[("query", Value::Array(query))]),
        );
        let generated = generator
            .to_string(&url)
            .map_err(|e| PageError::Setup(format!("{route}: {e}")))?;
        let mut href = generated.url;
        for (placeholder, path) in generated.csrf_placeholders {
            let token = services
                .csrf
                .get(services.session.as_ref(), &path)
                .await
                .map_err(|e| PageError::Setup(e.to_string()))?;
            href = href.replace(&placeholder, &token);
        }
        links.push(s(&href));
    }
    let check = links.pop().unwrap_or_else(|| s(""));
    let cron = links.pop().unwrap_or_else(|| s(""));
    Ok(rupal_form::php::to_str(&t(
        "No update information available. <a href=\":run_cron\">Run cron</a> or <a href=\":check_manually\">check manually</a>.",
        &[(":run_cron", cron), (":check_manually", check)],
    )))
}

/// The batch kind of "Check manually".
const MANUAL_BATCH: &str = "update_fetch_data";

/// `UpdateController::updateStatusManually()` (`update.manual_status`):
/// `refreshUpdateData()`, then the batch of `fetchDataBatch()` that returns
/// to the report (`batch_process('admin/reports/updates')`, a 302).
#[plugin(Controller, id = "Drupal\\update\\Controller\\UpdateController.updateStatusManually", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\update\\Controller\\UpdateController::updateStatusManually"),
})]
#[derive(Debug)]
pub struct UpdateStatusManuallyController;

impl CreatePlugin<Controller> for UpdateStatusManuallyController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UpdateStatusManuallyController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the manual update check needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut manager = UpdateManager::new(page_env(ctx, request)).await?;
            manager.refresh_update_data().await?;
            let url = rupal_module_system::batch::start(
                &request.services,
                rupal_module_system::batch::BatchJob {
                    kind: MANUAL_BATCH,
                    title: rupal_form::php::to_str(&t("Checking available update data", &[])),
                    init_message: rupal_form::php::to_str(&t("Initializing.", &[])),
                    data: serde_json::json!({}),
                    redirect: "update.status".to_owned(),
                    redirect_parameters: Vec::new(),
                },
            )
            .await?;
            let location = rupal_routing::UrlGenerator::new(
                &request.services.routes,
                ctx.request
                    .language
                    .url_context(rupal_page::form::http_host(ctx)),
            )
            .to_string(&url)
            .map(|g| g.url)
            .map_err(|e| PageError::Setup(format!("batch: {e}")))?;
            Ok(ControllerResponse::Redirect {
                status: 302,
                location,
            })
        })
    }
}

/// `fetchDataBatch()` until the queue is empty, then
/// `updateFetchDataFinished()`'s messages (the batch succeeded).
fn manual_batch_process<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    _data: &'a serde_json::Value,
) -> rupal_module_system::batch::BatchFuture<'a> {
    Box::pin(async move {
        let mut manager = UpdateManager::new(page_env(ctx, request)).await?;
        let (updated, failures) = manager.fetch_data_batch().await?;
        let messenger = rupal_page::form::form_context(ctx, request).messenger;
        let plural = |count: i64, singular: &str, plural: &str| {
            #[allow(clippy::cast_precision_loss)]
            let form =
                rupal_string_translation::format_plural(count as f64, singular, plural, "", None);
            rupal_form::php::format(&form, &[("@count", Value::Int(count))])
        };
        if updated > 0 {
            messenger.add_message(
                Value::str(&plural(
                    updated,
                    "Checked available update data for @count project.",
                    "Checked available update data for @count projects.",
                )),
                "status",
            );
        }
        if failures > 0 {
            messenger.add_message(
                Value::str(&plural(
                    failures,
                    "Failed to get available update data for @count project.",
                    "Failed to get available update data for @count projects.",
                )),
                "error",
            );
        }
        Ok(())
    })
}

inventory::submit! {
    rupal_module_system::batch::BatchKind {
        kind: MANUAL_BATCH,
        process: manual_batch_process,
        finished: None,
    }
}

/// `UpdateHooks::help()`.
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    use rupal_page::help::t;
    let u = |path: &str| Value::str(&args.url(path));
    Ok(match args.route_name {
        "help.page.update" => Some(format!(
            "<h2>{}</h2><p>{}</p><h2>{}</h2><dl><dt>{}</dt><dd>{}</dd></dl>",
            t("About", &[]),
            t(
                "The Update Status module periodically checks for new versions of your site's software (including contributed modules and themes), and alerts administrators to available updates. The Update Status system is also used by some other modules to manage updates and downloads; for example, the Interface Translation module uses the Update Status to download translations from the localization server. Note that whenever the Update Status system is used, anonymous usage statistics are sent to Drupal.org. If desired, you may uninstall the Update Status module from the <a href=\":modules\">Extend page</a>; if you do so, functionality that depends on the Update Status system will not work. For more information, see the <a href=\":update\">online documentation for the Update Status module</a>.",
                &[
                    (
                        ":update",
                        Value::str("https://www.drupal.org/documentation/modules/update")
                    ),
                    (":modules", u("/admin/modules")),
                ],
            ),
            t("Uses", &[]),
            t("Checking for available updates", &[]),
            t(
                "The <a href=\":update-report\">Available updates report</a> displays core, contributed modules, and themes for which there are new releases available for download. On the report page, you can also check manually for updates. You can configure the frequency of update checks, which are performed during cron runs, and whether notifications are sent on the <a href=\":update-settings\">Update Status settings page</a>.",
                &[
                    (":update-report", u("/admin/reports/updates")),
                    (":update-settings", u("/admin/reports/updates/settings")),
                ],
            ),
        )),
        "update.status" => Some(format!(
            "<p>{}</p>",
            t(
                "Here you can find information about available updates for your installed modules and themes. Note that each module or theme is part of a \"project\", which may or may not have the same name, and might include multiple modules or themes within it.",
                &[],
            )
        )),
        "system.modules_list" => Some(format!(
            "<p>{}</p>",
            t(
                "Regularly review <a href=\":updates\">available updates</a> and update as required to maintain a secure and current site. Always run the <a href=\":update-php\">update script</a> each time you update software.",
                &[
                    (":update-php", u("/update.php")),
                    (":updates", u("/admin/reports/updates")),
                ],
            )
        )),
        _ => None,
    })
}

/// `UpdateHooks::pageTop()`: the update status messages on admin pages
/// for users with `view update notifications`. Rupal's `hook_page_top()`
/// is synchronous, so the messages are added in a page preload step
/// (before the page renders, after the main content was built, as PHP
/// adds them while it renders the page top).
///
/// The step then stores `system.theme.files` again when the update module
/// deleted it (see [`UpdateManager::restore_theme_path_names`]).
fn page_top<'a>(
    ctx: &'a PageContext,
    request: &'a Arc<ControllerRequest>,
) -> rupal_page::PreloadFuture<'a> {
    Box::pin(async move {
        if !ctx.module_exists("update") {
            return Ok(None);
        }
        page_top_messages(ctx, request).await?;
        UpdateManager::new(page_env(ctx, request))
            .await?
            .restore_theme_path_names()
            .await?;
        Ok(None)
    })
}

async fn page_top_messages(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<(), PageError> {
    if !ctx.request.route_is_admin || !ctx.account.has_permission("view update notifications") {
        return Ok(());
    }
    let route = ctx.request.route.as_str();
    if matches!(
        route,
        "update.status"
            | "update.settings"
            | "system.status"
            | "system.modules_uninstall"
            | "system.theme_install"
            | "system.theme_uninstall"
            | "system.batch_page.html"
    ) {
        return Ok(());
    }
    let verbose = matches!(route, "system.themes_page" | "system.modules_list");
    let mut manager = UpdateManager::new(page_env(ctx, request)).await?;
    let report_url = ctx
        .account
        .has_permission("administer site configuration")
        .then(|| {
            ctx.request
                .language
                .path_in_language("/admin/reports/updates", &ctx.request.language.url)
        });
    let status = crate::requirements::runtime(&mut manager, report_url.as_deref()).await?;
    let messenger = rupal_page::form::form_context(ctx, request).messenger;
    for (key, req) in &status {
        if !matches!(*key, "update_core" | "update_contrib") || req.description.is_empty() {
            continue;
        }
        let message = rupal_render::markup::markup_value(&req.description.concat());
        use crate::requirements::Severity;
        if verbose {
            match req.severity {
                Severity::Error => messenger.add_message(message, "error"),
                Severity::Warning => messenger.add_message(message, "warning"),
                Severity::Info => {}
            }
        } else if req.reason == Some(NOT_SECURE) {
            messenger.add_message(message, "error");
        }
    }
    Ok(())
}

inventory::submit! {
    rupal_page::PagePreload { name: "update_page_top", run: page_top }
}
