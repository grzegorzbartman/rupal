// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the link module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

rupal_theme::register_extension_theme!(module "link", registration);

/// What the link module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the link module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("link_formatter_link_separate")
            .variables([
                ("title", Value::Null),
                ("url_title", Value::Null),
                ("url", Value::Null),
            ])
            .initial_preprocess(
                "Drupal\\link\\Hook\\LinkThemeHooks:preprocessLinkFormatterLinkSeparate",
            ),
    ]
}
