//! The theme registry data of the responsive_image module
//! (`ResponsiveImageThemeHooks::theme()`).

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "responsive_image", registration);

/// What the responsive_image module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the responsive_image module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("responsive_image")
            .variables([
                ("uri", Value::Null),
                ("attributes", empty()),
                ("responsive_image_style_id", empty()),
                ("height", Value::Null),
                ("width", Value::Null),
            ])
            .initial_preprocess(
                "Drupal\\responsive_image\\Hook\\ResponsiveImageThemeHooks:preprocessResponsiveImage",
            ),
        ThemeHookDef::new("responsive_image_formatter")
            .variables([
                ("attributes", empty()),
                ("item", Value::Null),
                ("url", Value::Null),
                ("responsive_image_style_id", Value::Null),
            ])
            .initial_preprocess(
                "Drupal\\responsive_image\\Hook\\ResponsiveImageThemeHooks:preprocessResponsiveImageFormatter",
            ),
    ]
}
