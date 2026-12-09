//! Rupal port of the Drupal core module `ckeditor5`, server side (`docs/guides/modules/ckeditor5.md`).
//!
//! - [`definitions`]: the CKEditor 5 plugin definitions of the
//!   `*.ckeditor5.yml` files of the enabled modules.
//! - [`manager`]: the manager functions `getEnabledDefinitions()`,
//!   `getCKEditor5PluginConfig()`, `getEnabledLibraries()` and the dynamic
//!   config of the plugin classes that core's `standard` profile uses.
//! - [`html_restrictions`]: the concrete part of `HTMLRestrictions`.
//! - [`Ckeditor5`]: the `ckeditor5` editor plugin
//!   (`Plugin\Editor\CKEditor5::getJSSettings()`, `getLibraries()`).
//! - [`rupal_editor`]: the configuration as Rupal's rich text editor in
//!   Rupal themes.
//!
//! The JavaScript and CSS stay PHP's (`ckeditor5/*` and `core/ckeditor5`
//! libraries of the docroot). The asset hooks (`ckeditor5_library_info_alter()`,
//! `ckeditor5_js_alter()`) are in `rupal_page::asset_hooks`.

rupal_hook::module!("ckeditor5");

pub mod definitions;
pub mod format_form;
pub mod html_restrictions;
pub mod image_upload;
pub mod manager;
pub mod media;
pub mod presave;
pub mod rupal_editor;
pub mod validation;

use rupal_module_editor::{
    Editor, EditorBehavior, EditorDefinition, EditorEntity, EditorEnv, EditorError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "ckeditor5";

/// `Drupal\ckeditor5\Plugin\Editor\CKEditor5` (`#[Editor(id: 'ckeditor5',
/// ...)]`).
#[rupal_plugin::plugin(Editor, id = "ckeditor5", definition = EditorDefinition {
    label: "CKEditor 5",
    supports_content_filtering: true,
    supports_inline_editing: true,
    is_xss_safe: false,
    supported_element_types: &["textarea"],
})]
#[derive(Debug, Clone, Copy, Default)]
pub struct Ckeditor5;

impl CreatePlugin<Editor> for Ckeditor5 {
    fn create(_args: CreateArgs<'_, Editor>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl EditorBehavior for Ckeditor5 {
    fn js_settings(
        &self,
        editor: &EditorEntity,
        env: &EditorEnv<'_>,
    ) -> Result<PhpArray, EditorError> {
        let items = manager::toolbar_items(editor);
        let mut toolbar = PhpArray::new();
        let mut list = PhpArray::new();
        for item in &items {
            list.push(Value::str(item));
        }
        toolbar.insert("items", Value::Array(list));
        toolbar.insert(
            "shouldNotGroupWhenFull",
            Value::Bool(items.iter().any(|i| i == "-")),
        );
        let mut settings = PhpArray::new();
        settings.insert("toolbar", Value::Array(toolbar));
        let plugin_config = manager::ckeditor5_plugin_config(editor, env)?;
        for (k, v) in plugin_config.iter() {
            if !settings.contains_key(k.clone()) {
                settings.insert(k.clone(), v.clone());
            }
        }
        // `$settings['config']['licenseKey'] ??= 'GPL'`.
        let mut config = match settings.get("config") {
            Some(Value::Array(c)) => c.clone(),
            _ => PhpArray::new(),
        };
        if config
            .get("licenseKey")
            .is_none_or(|v| matches!(v, Value::Null))
        {
            config.insert("licenseKey", Value::str("GPL"));
        }
        settings.insert("config", Value::Array(config));
        // The CKEditor 5 interface language: the translation files of
        // CKEditor 5 in the Drupal docroot (the legacy Drupal-theme path; Rupal's editor has its own strings).
        #[cfg(feature = "drupal-themes")]
        if env.ctx.module_exists("locale") {
            let mut language = match settings.get("language") {
                Some(Value::Array(l)) => l.clone(),
                _ => PhpArray::new(),
            };
            language.insert("ui", Value::str(&ui_language(env)));
            settings.insert("language", Value::Array(language));
        }
        Ok(settings)
    }

    fn libraries(
        &self,
        editor: &EditorEntity,
        env: &EditorEnv<'_>,
    ) -> Result<Vec<String>, EditorError> {
        #[cfg(feature = "drupal-themes")]
        let mut libraries = manager::enabled_libraries(editor, env)?;
        #[cfg(not(feature = "drupal-themes"))]
        let libraries = manager::enabled_libraries(editor, env)?;
        #[cfg(feature = "drupal-themes")]
        if env.ctx.module_exists("locale") {
            libraries.push(format!("core/ckeditor5.translations.{}", ui_language(env)));
        }
        Ok(libraries)
    }

    fn rupal_settings(
        &self,
        editor: &EditorEntity,
    ) -> Result<Option<rupal_module_editor::rupal_editor::RupalEditorSettings>, EditorError> {
        rupal_editor::settings(editor).map(Some)
    }
}

/// `LanguageMapper::getMapping()` of the interface language.
#[cfg(feature = "drupal-themes")]
fn ui_language(env: &EditorEnv<'_>) -> String {
    let map = if env.ctx.module_exists("language") {
        env.ctx
            .config
            .value("language.mappings", &["map"])
            .and_then(Value::as_array)
    } else {
        None
    };
    rupal_page::asset_hooks::ckeditor5_language_mapping(
        &env.ctx.site_root,
        map,
        &env.ctx.request.language.interface,
    )
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;
