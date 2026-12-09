// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the user module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "user", registration);

/// What the user module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec!["preprocess_block".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the user module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("user")
            .render_element("elements")
            .initial_preprocess("Drupal\\user\\Hook\\UserThemeHooks:preprocessUser"),
        ThemeHookDef::new("username")
            .variables([
                ("account", Value::Null),
                ("attributes", empty()),
                ("link_options", empty()),
            ])
            .initial_preprocess("Drupal\\user\\Hook\\UserThemeHooks:preprocessUsername"),
    ]
}
