//! Rupal port of the Drupal core module `system` (first part, for the HTML
//! error pages, `docs/guides/page.md`).
//!
//! - [`controller`]: `Http4xxController` (`system.401`, `system.403`,
//!   `system.404`, `system.4xx`).
//! - [`blocks`]: block plugins `system_main_block`, `system_messages_block`,
//!   `system_powered_by_block`, `system_breadcrumb_block`,
//!   `system_branding_block` and `system_menu_block` (build and render array;
//!   no deriver: the block page variant makes the base plugin).
//! - [`page_attachments()`]: implements `hook_page_attachments()`
//!   (`BareHtmlPageRenderer::systemPageAttachments()`).

rupal_hook::module!("system");

pub mod admin;
pub mod admin_index;
pub mod autocomplete;
pub mod batch;
pub mod blocks;
pub mod config_diff;
pub mod config_export;
pub mod config_forms;
pub mod config_import;
pub mod config_sync;
pub mod controller;
pub mod core_help;
pub mod countries;
pub mod cron;
pub mod csrf_token;
pub mod date_formats;
pub mod datetime_help;
pub mod entity_uninstall;
pub mod help;
pub mod hook_theme;
pub mod modules_confirm;
pub mod modules_page;
pub mod path_admin;
pub mod performance;
pub mod settings_forms;
pub mod site_forms;
pub mod status;
pub mod system_info;
pub mod theme_settings;
pub mod themes_page;
pub mod timezone;
mod timezone_abbr;
pub mod tokens;
pub mod uninstall_page;
pub mod updates;

use rupal_page::hooks::{PageAttachments, PageAttachmentsArgs};
use rupal_php_compat::{PhpArray, Value};

fn meta(attrs: &[(&str, &str)], weight: Option<i64>, html_tag: bool) -> Value {
    let mut data = PhpArray::new();
    if html_tag {
        data.insert("#type", Value::str("html_tag"));
    }
    data.insert("#tag", Value::str("meta"));
    let mut a = PhpArray::new();
    for (k, v) in attrs {
        a.insert(*k, Value::str(v));
    }
    data.insert("#attributes", Value::Array(a));
    if let Some(w) = weight {
        data.insert("#weight", Value::Int(w));
    }
    Value::Array(data)
}

/// The default favicon of a Drupal theme: its `favicon.ico` below the
/// Drupal docroot when it exists, else `core/misc/favicon.ico` (the legacy
/// Drupal-theme path).
#[cfg(feature = "drupal-themes")]
fn default_favicon(ctx: &rupal_page::PageContext) -> String {
    let docroot = &ctx.site_root;
    let theme_icon = format!("{}/favicon.ico", ctx.theme_path.trim_matches('/'));
    if !ctx.theme_path.is_empty() && docroot.join(&theme_icon).is_file() {
        format!("/{theme_icon}")
    } else {
        "/core/misc/favicon.ico".to_owned()
    }
}

/// No Drupal favicon: a Rupal theme links its own.
#[cfg(not(feature = "drupal-themes"))]
fn default_favicon(_ctx: &rupal_page::PageContext) -> String {
    String::new()
}

/// `system_page_attachments()` → `BareHtmlPageRenderer::systemPageAttachments()`.
#[rupal_hook::hook(PageAttachments)]
pub fn page_attachments(args: &mut PageAttachmentsArgs<'_>) {
    let ctx = args.ctx;
    args.library("system/base");
    if ctx.request.route_is_admin {
        args.library("system/admin");
    }
    for library in &ctx.theme_libraries {
        args.library(library);
    }
    let mut favicon = ctx
        .theme_setting(&["features", "favicon"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    // ThemeSettingsProvider::getSetting(): the default favicon is the
    // theme's favicon.ico when it exists, else core/misc/favicon.ico; else
    // `favicon.path` (umami: `core/profiles/demo_umami/themes/umami/
    // favicon.ico`); else no favicon.
    let use_default = ctx
        .theme_setting(&["favicon", "use_default"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let path = ctx
        .theme_setting(&["favicon", "path"])
        .map(rupal_page::context::php_text)
        .unwrap_or_default();
    let mut url = String::new();
    if favicon {
        if use_default {
            url = default_favicon(ctx);
            // A Rupal theme's own favicon is in its stylesheet tags.
            favicon = !url.is_empty();
        } else if !path.is_empty() {
            url = if path.contains("://") {
                path.clone()
            } else {
                format!("/{}", path.trim_start_matches('/'))
            };
        } else {
            favicon = false;
        }
    }
    if favicon {
        let mimetype = ctx
            .theme_setting(&["favicon", "mimetype"])
            .map(rupal_page::context::php_text)
            .unwrap_or_default();
        let mut link = PhpArray::new();
        link.insert("rel", Value::str("icon"));
        link.insert("href", Value::str(&url));
        link.insert("type", Value::str(&mimetype));
        let mut item = PhpArray::new();
        item.push(Value::Array(link));
        args.push("html_head_link", Value::Array(item));
    }
    let major = ctx.drupal_version.split('.').next().unwrap_or_default();
    let generator = format!("Drupal {major} (https://www.drupal.org)");
    let items: [(&str, Value); 5] = [
        (
            "system_meta_content_type",
            meta(&[("charset", "utf-8")], Some(-1000), false),
        ),
        (
            "system_meta_generator",
            meta(
                &[("name", "Generator"), ("content", &generator)],
                None,
                true,
            ),
        ),
        (
            "MobileOptimized",
            meta(
                &[("name", "MobileOptimized"), ("content", "width")],
                None,
                false,
            ),
        ),
        (
            "HandheldFriendly",
            meta(
                &[("name", "HandheldFriendly"), ("content", "true")],
                None,
                false,
            ),
        ),
        (
            "viewport",
            meta(
                &[
                    ("name", "viewport"),
                    ("content", "width=device-width, initial-scale=1.0"),
                ],
                None,
                false,
            ),
        ),
    ];
    for (key, value) in items {
        let mut item = PhpArray::new();
        item.push(value);
        item.push(Value::str(key));
        args.push("html_head", Value::Array(item));
    }
    args.cache_contexts.push("user.roles:authenticated".into());
    if ctx.account.is_authenticated() {
        args.library(rupal_template::library_map::core::DRUPAL_ACTIVE_LINK);
    }
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("system", include_str!("../default_config/system.yml"));

/// `SystemConfigSubscriber::onConfigSave()` (the default or admin theme) and
/// `MenuLinksetRoutes::onConfigSave()` (`linkset_endpoint`).
fn system_config_needs_router_rebuild(
    name: &str,
    old: Option<&rupal_php_compat::Value>,
    new: Option<&rupal_php_compat::Value>,
) -> bool {
    match name {
        "system.theme" => {
            rupal_page::hooks::RouterRebuildConfig::is_changed("admin", old, new)
                || rupal_page::hooks::RouterRebuildConfig::is_changed("default", old, new)
        }
        "system.feature_flags" => {
            rupal_page::hooks::RouterRebuildConfig::is_changed("linkset_endpoint", old, new)
        }
        _ => false,
    }
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "system",
        prefixes: &["system.theme", "system.feature_flags"],
        needs: system_config_needs_router_rebuild,
    }
}
