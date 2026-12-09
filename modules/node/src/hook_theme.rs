// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the node module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

rupal_theme::register_extension_theme!(module "node", registration);

/// What the node module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec!["preprocess_html".into(), "preprocess_field__node".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the node module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("node")
            .render_element("elements")
            .initial_preprocess("Drupal\\node\\Hook\\NodeThemeHooks:preprocessNode"),
        ThemeHookDef::new("node_add_list")
            .variables([("content", Value::Null)])
            .initial_preprocess("Drupal\\node\\Hook\\NodeThemeHooks:preprocessNodeAddList"),
        ThemeHookDef::new("node_edit_form").render_element("form"),
        ThemeHookDef::new("field__node__title").base_hook("field"),
        ThemeHookDef::new("field__node__uid").base_hook("field"),
        ThemeHookDef::new("field__node__created").base_hook("field"),
    ]
}
