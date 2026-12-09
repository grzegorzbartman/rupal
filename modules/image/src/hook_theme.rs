// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the image module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "image", registration);

/// What the image module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the image module.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("image_style")
            .variables([
                ("style_name", Value::Null),
                ("uri", Value::Null),
                ("width", Value::Null),
                ("height", Value::Null),
                ("alt", Value::str("")),
                ("title", Value::Null),
                ("attributes", empty()),
            ])
            .initial_preprocess("Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageStyle"),
        ThemeHookDef::new("image_style_preview")
            .variables([("style", Value::Null)])
            .initial_preprocess("Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageStylePreview"),
        ThemeHookDef::new("image_anchor")
            .render_element("element")
            .initial_preprocess("Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageAnchor"),
        ThemeHookDef::new("image_resize_summary")
            .variables([("data", Value::Null), ("effect", empty())]),
        ThemeHookDef::new("image_scale_summary")
            .variables([("data", Value::Null), ("effect", empty())]),
        ThemeHookDef::new("image_crop_summary")
            .variables([("data", Value::Null), ("effect", empty())]),
        ThemeHookDef::new("image_scale_and_crop_summary")
            .variables([("data", Value::Null), ("effect", empty())]),
        ThemeHookDef::new("image_rotate_summary")
            .variables([("data", Value::Null), ("effect", empty())]),
        ThemeHookDef::new("image_widget")
            .render_element("element")
            .initial_preprocess("Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageWidget"),
        ThemeHookDef::new("image_formatter")
            .variables([
                ("item", Value::Null),
                ("attributes", Value::Null),
                ("url", Value::Null),
                ("image_style", Value::Null),
            ])
            .initial_preprocess("Drupal\\image\\Hook\\ImageThemeHooks:preprocessImageFormatter"),
    ]
}
