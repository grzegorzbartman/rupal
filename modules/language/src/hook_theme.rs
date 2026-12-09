//! The theme registry data of the language module: `hook_theme()` and the
//! preprocess hooks it implements (`LanguageThemeHooks`).

use rupal_page::hooks::{PreprocessRegistration, RegisterPreprocess};
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

rupal_theme::register_extension_theme!(module "language", registration);

/// What the language module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: vec!["preprocess_block".into()],
        registry_alter: None,
    }
}

/// `LanguageThemeHooks::theme()`.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("language_negotiation_configure_form")
            .render_element("form")
            .initial_preprocess(
                "Drupal\\language\\Hook\\LanguageThemeHooks:preprocessLanguageNegotiationConfigureForm",
            ),
        ThemeHookDef::new("language_content_settings_table")
            .render_element("element")
            .initial_preprocess(
                "Drupal\\language\\Hook\\LanguageThemeHooks:preprocessLanguageContentSettingsTable",
            ),
    ]
}

/// `LanguageThemeHooks::preprocessBlock()`: language blocks are navigation.
fn preprocess_block(v: &mut PhpArray) {
    let provider = match v.get("configuration") {
        Some(Value::Array(c)) => c.get("provider").map(rupal_page::context::php_text),
        _ => None,
    };
    if provider.as_deref() == Some("language") {
        // `attributes` is an array or, after an earlier preprocess
        // (contextual), an `Attribute` object: keep its kind.
        match v.get("attributes") {
            Some(Value::Array(a)) => {
                let mut attrs = a.clone();
                attrs.insert("role", Value::str("navigation"));
                v.insert("attributes", Value::Array(attrs));
            }
            other => {
                let mut attrs = other
                    .and_then(rupal_theme::values::attribute_array)
                    .unwrap_or_default();
                attrs.insert("role", Value::str("navigation"));
                v.insert("attributes", rupal_theme::values::attribute_value(attrs));
            }
        }
    }
}

/// Registers `language_preprocess_block`.
#[rupal_hook::hook(RegisterPreprocess)]
pub fn register_preprocess(args: &mut PreprocessRegistration<'_>) {
    args.registry
        .register("language_preprocess_block", |v, _| preprocess_block(v));
    args.registry
        .register(crate::content_settings::PREPROCESS_TABLE, |v, _| {
            crate::content_settings::preprocess_table(v);
        });
}
