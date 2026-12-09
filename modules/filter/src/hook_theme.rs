// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the filter module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "filter", registration);

/// What the filter module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the filter module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("filter_tips")
            .variables([("tips", Value::Null), ("long", Value::Bool(false))]),
        ThemeHookDef::new("text_format_wrapper")
            .variables([
                ("children", Value::Null),
                ("description", Value::Null),
                ("attributes", empty()),
            ])
            .initial_preprocess(
                "Drupal\\filter\\Hook\\FilterThemeHooks:preprocessTextFormatWrapper",
            ),
        ThemeHookDef::new("filter_guidelines")
            .variables([("format", Value::Null)])
            .initial_preprocess(
                "Drupal\\filter\\Hook\\FilterThemeHooks:preprocessFilterGuidelines",
            ),
        ThemeHookDef::new("filter_caption").variables([
            ("node", Value::Null),
            ("tag", Value::Null),
            ("caption", Value::Null),
            ("classes", Value::Null),
        ]),
    ]
}
