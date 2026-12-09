// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the block module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

rupal_theme::register_extension_theme!(module "block", registration);

/// What the block module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the block module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("block")
            .render_element("elements")
            .initial_preprocess("Drupal\\block\\Hook\\BlockHooks:preprocessBlock"),
    ]
}
