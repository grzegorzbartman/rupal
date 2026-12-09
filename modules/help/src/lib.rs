//! Rupal port of the Drupal core module `help` (`docs/guides/modules/help.md`).
//!
//! - [`block`]: `HelpBlock` (`help_block`): the `hook_help()` texts of the
//!   route ([`rupal_page::help::Help`]).
//! - [`controller`]: `HelpController::helpMain()` (`/admin/help`: the help
//!   sections `help_topics` and `hook_help`) and `helpPage()`
//!   (`/admin/help/{name}`).
//! - [`topics`]: Rupal's own help topics (Rust declarations) and the order of the topic list.
//! - [`legacy`]: the help of a site on a Drupal theme: Drupal's topics read
//!   from the docroot (`HelpTopicDiscovery`) and PHP's help texts.
//! - [`hooks`](crate::hooks): `HelpHooks::help()`.

rupal_hook::module!("help");

pub mod block;
pub mod controller;
pub mod hooks;
#[cfg(feature = "drupal-themes")]
pub mod legacy;
pub mod topics;

use rupal_page::PageContext;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "help";

/// The core modules of Drupal 12.0.0-rc1 that implement `hook_help()`
/// (`#[Hook('help')]` in `core/modules/*/src/Hook`), sorted. The module
/// overview list and the module help pages use it for the enabled modules,
/// also for modules without a Rupal crate (their help page answers 501).
/// The test `hook_help_modules_match_core` checks it against the docroot.
pub const HOOK_HELP_MODULES: &[&str] = &[
    "announcements_feed",
    "automated_cron",
    "basic_auth",
    "big_pipe",
    "block",
    "block_content",
    "breakpoint",
    "ckeditor5",
    "comment",
    "config",
    "config_translation",
    "content_moderation",
    "content_translation",
    "contextual",
    "datetime",
    "datetime_range",
    "dblog",
    "dynamic_page_cache",
    "editor",
    "field",
    "field_ui",
    "file",
    "filter",
    "help",
    "image",
    "inline_form_errors",
    "jsonapi",
    "language",
    "layout_builder",
    "layout_discovery",
    "link",
    "locale",
    "mailer",
    "media",
    "media_library",
    "menu_link_content",
    "menu_ui",
    "migrate",
    "mysql",
    "mysqli",
    "navigation",
    "node",
    "options",
    "package_manager",
    "page_cache",
    "path",
    "pgsql",
    "phpass",
    "responsive_image",
    "rest",
    "serialization",
    "sqlite",
    "syslog",
    "system",
    "taxonomy",
    "text",
    "update",
    "user",
    "views",
    "views_ui",
    "workflows",
    "workspaces",
    "workspaces_ui",
];

/// True when `module` is enabled and has a `hook_help()` implementation in
/// PHP: `ModuleHandler::hasImplementations('help', $module)`.
/// `NavigationHooks::help()` removes layout_builder's implementation
/// (`#[RemoveHook('help', class: LayoutBuilderHooks::class)]`).
#[must_use]
pub fn implements_help(ctx: &PageContext, module: &str) -> bool {
    let enabled = |m: &str| ctx.modules.iter().any(|x| x == m);
    if module == "layout_builder" && enabled("navigation") {
        return false;
    }
    HOOK_HELP_MODULES.binary_search(&module).is_ok() && enabled(module)
}

/// `ModuleExtensionList::getName()`: the `name` of the module's declared
/// info (the machine name when the module is not declared).
#[must_use]
pub fn module_name(_ctx: &PageContext, module: &str) -> String {
    rupal_extension::find(module)
        .and_then(|m| m.info_str("name"))
        .map_or_else(|| module.to_owned(), str::to_owned)
}

// Update registrations of the module.
mod updates;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn hook_help_modules_are_sorted() {
        let mut sorted = HOOK_HELP_MODULES.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, HOOK_HELP_MODULES);
    }

    /// The list equals the `#[Hook('help')]` implementations of the
    /// Drupal source's core modules (the oracle tier; skipped without it).
    #[test]
    fn hook_help_modules_match_core() {
        let Some(root) = rupal_test_support::drupal_root() else {
            return;
        };
        let modules = std::path::Path::new(&root).join("core/modules");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&modules).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let hook_dir = entry.path().join("src/Hook");
            let Ok(files) = std::fs::read_dir(&hook_dir) else {
                continue;
            };
            let implements = files.filter_map(Result::ok).any(|f| {
                std::fs::read_to_string(f.path()).is_ok_and(|s| s.contains("#[Hook('help')]"))
            });
            if implements {
                found.push(name);
            }
        }
        found.sort();
        assert_eq!(found, HOOK_HELP_MODULES);
    }
}
