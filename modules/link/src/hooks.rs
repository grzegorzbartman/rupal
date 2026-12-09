//! `LinkHooks` and `LinkThemeHooks`.
//!
//! These functions are not registered with `#[hook]` (the help text is
//! registered in [`crate::help`]).

use crate::url::LinkEnvironment;

/// The library that `hook_field_type_category_info_alter()` adds to the
/// fallback (`general`) field type category.
pub const FIELD_TYPE_CATEGORY_LIBRARY: (&str, &str) = ("general", "link/drupal.link-icon");

fn help_page(name: &str, env: &dyn LinkEnvironment) -> String {
    env.generate("help.page", &vec![("name".to_owned(), name.to_owned())])
        .unwrap_or_default()
}

/// `LinkHooks::help()` (`hook_help`) with the URLs of `env`.
/// `field_ui_enabled` is `moduleExists('field_ui')`. The registered hook is
/// [`crate::help::help`].
pub fn help(route_name: &str, field_ui_enabled: bool, env: &dyn LinkEnvironment) -> Option<String> {
    if route_name != "help.page.link" {
        return None;
    }
    let url = |path: &str| help_page(path.trim_start_matches("/admin/help/"), env);
    Some(crate::help::page(&url, field_ui_enabled))
}
