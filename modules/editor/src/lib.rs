//! Rupal port of the Drupal core module `editor`, server side (`docs/guides/modules/editor.md`).
//!
//! - [`Editor`]: the editor plugin type (`plugin.manager.editor`,
//!   `#[Editor]` attribute): the definition facts and an [`EditorBehavior`]
//!   (`getJSSettings()`, `getLibraries()`). `modules/ckeditor5` registers
//!   the `ckeditor5` plugin.
//! - [`EditorEntity`]: an `editor.editor.<format>` config entity.
//! - [`element`]: `Element::preRenderTextFormat()` (the `#pre_render` of
//!   `text_format` that `editor_element_info_alter()` adds) with
//!   `EditorManager::getAttachments()`.
//! - [`xss`]: `Element::filterXss()` and `EditorXssFilter\Standard`.
//! - [`rupal_editor`]: the settings of Rupal's rich text editor in Rupal
//!   themes.
//!
//! On a Drupal theme the JavaScript stays PHP's (the `editor/*` libraries of
//! the docroot); a Rupal theme runs Rupal's editor (`rupal_base`'s
//! `js/editor.js` on ProseMirror).

rupal_hook::module!("editor");

pub mod controller;
pub mod element;
pub mod rupal_editor;
pub mod xss;

use std::fmt;

use rupal_page::PageContext;
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "editor";

/// An editor plugin that cannot build its settings: the page fails as not
/// implemented (HTTP 501), never with a wrong editor configuration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct EditorError(pub String);

/// An `editor.editor.<format>` config entity (`Drupal\editor\Entity\Editor`).
#[derive(Debug, Clone)]
pub struct EditorEntity {
    /// `format` (also the entity ID).
    pub format: String,
    /// `editor`: the editor plugin ID.
    pub editor: String,
    /// `settings`.
    pub settings: PhpArray,
    /// `image_upload`.
    pub image_upload: PhpArray,
}

impl EditorEntity {
    /// The entity from its config object (`None` without `format`).
    #[must_use]
    pub fn from_config(data: &PhpArray) -> Option<Self> {
        let text = |k: &str| {
            data.get(k)
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default()
        };
        let format = text("format");
        if format.is_empty() {
            return None;
        }
        let array = |k: &str| match data.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        Some(Self {
            format,
            editor: text("editor"),
            settings: array("settings"),
            image_upload: array("image_upload"),
        })
    }

    /// `Editor::load($format_id)` from the page's config objects.
    #[must_use]
    pub fn load(ctx: &PageContext, format_id: &str) -> Option<Self> {
        ctx.config
            .get(&format!("editor.editor.{format_id}"))
            .and_then(Self::from_config)
    }

    /// `getImageUploadSettings()['status'] === TRUE` (a boolean in config).
    #[must_use]
    pub fn image_upload_status(&self) -> bool {
        matches!(self.image_upload.get("status"), Some(Value::Bool(true)))
    }

    /// `getFilterFormat()`: the text format of the editor.
    #[must_use]
    pub fn filter_format(&self, ctx: &PageContext) -> Option<rupal_module_filter::TextFormat> {
        ctx.config
            .get(&format!("filter.format.{}", self.format))
            .map(rupal_module_filter::TextFormat::from_config)
    }
}

/// What an editor plugin reads while it builds its settings: the page
/// facts, and the CSRF-protected URLs it generated (their tokens are
/// placeholders that the page fills in, see [`element`]).
pub struct EditorEnv<'a> {
    /// The page facts (config, modules, language).
    pub ctx: &'a PageContext,
    /// `(placeholder, path)` of each CSRF token placeholder in the
    /// settings (`RouteProcessorCsrf`).
    pub csrf: std::cell::RefCell<Vec<(String, String)>>,
}

impl fmt::Debug for EditorEnv<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EditorEnv").finish_non_exhaustive()
    }
}

impl<'a> EditorEnv<'a> {
    /// An environment for one page.
    #[must_use]
    pub fn new(ctx: &'a PageContext) -> Self {
        Self {
            ctx,
            csrf: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// `\Drupal::csrfToken()->get($value)`: a placeholder that the page
    /// replaces with the session's token for `value` (like the tokens of
    /// [`Self::csrf_url`]).
    #[must_use]
    pub fn csrf_token(&self, value: &str) -> String {
        let placeholder = rupal_component::crypt::hash_base64(value.as_bytes());
        self.csrf
            .borrow_mut()
            .push((placeholder.clone(), value.to_owned()));
        placeholder
    }

    /// `Url::fromRoute(..)->toString()` of a route with `_csrf_token`
    /// whose path is `path` (without the leading slash, parameters
    /// replaced): the path with the language prefix and
    /// `?token=<placeholder>` (`RouteProcessorCsrf::processOutbound()`
    /// with bubbleable metadata). The placeholder is
    /// `Crypt::hashBase64($path)`, as rupal-routing makes it.
    #[must_use]
    pub fn csrf_url(&self, path: &str) -> String {
        let placeholder = rupal_component::crypt::hash_base64(path.as_bytes());
        self.csrf
            .borrow_mut()
            .push((placeholder.clone(), path.to_owned()));
        format!(
            "/{}{path}?token={placeholder}",
            self.ctx.request.language.path_prefix
        )
    }
}

/// The behavior of an editor plugin (`EditorPluginInterface`).
pub trait EditorBehavior: Send + Sync + fmt::Debug {
    /// `getJSSettings($editor)`.
    ///
    /// # Errors
    ///
    /// [`EditorError`] for a configuration Rupal cannot build.
    fn js_settings(
        &self,
        editor: &EditorEntity,
        env: &EditorEnv<'_>,
    ) -> Result<PhpArray, EditorError>;

    /// `getLibraries($editor)`.
    ///
    /// # Errors
    ///
    /// [`EditorError`] for a configuration Rupal cannot build.
    fn libraries(
        &self,
        editor: &EditorEntity,
        env: &EditorEnv<'_>,
    ) -> Result<Vec<String>, EditorError>;

    /// Rupal's rich text editor for this editor's configuration in a Rupal
    /// theme: the toolbar as Rupal editor commands.
    /// `None` (the default): no editor in Rupal themes, the textarea stays
    /// plain.
    ///
    /// # Errors
    ///
    /// [`EditorError`] for a configuration Rupal cannot read.
    fn rupal_settings(
        &self,
        _editor: &EditorEntity,
    ) -> Result<Option<rupal_editor::RupalEditorSettings>, EditorError> {
        Ok(None)
    }
}

/// The definition of an editor plugin (the `#[Editor]` attribute).
#[derive(Debug, Clone, Copy)]
pub struct EditorDefinition {
    /// `label`.
    pub label: &'static str,
    /// `supports_content_filtering`.
    pub supports_content_filtering: bool,
    /// `supports_inline_editing`.
    pub supports_inline_editing: bool,
    /// `is_xss_safe`.
    pub is_xss_safe: bool,
    /// `supported_element_types`.
    pub supported_element_types: &'static [&'static str],
}

rupal_plugin::declare_plugin_type! {
    /// Text editors (`plugin.manager.editor`, attribute `#[Editor]`).
    pub struct Editor: "editor" {
        definition = EditorDefinition;
        instance = dyn EditorBehavior;
        configuration = ();
    }
}

/// The compiled-in editor plugin `id` of an enabled module:
/// `getDefinition()` and `createInstance()`.
///
/// # Errors
///
/// [`EditorError`] when no enabled module provides the plugin
/// (`PluginNotFoundException`).
pub fn editor_plugin(
    ctx: &PageContext,
    id: &str,
) -> Result<(EditorDefinition, Box<dyn EditorBehavior>), EditorError> {
    let registration = rupal_plugin::compiled_in::<Editor>()
        .find(|r| r.id == id && ctx.module_exists(r.module.as_str()))
        .ok_or_else(|| EditorError(format!("editor plugin {id}")))?;
    let plugin_id = rupal_plugin::PluginId::from_static(registration.id);
    let services = rupal_service::ServiceContainer::new(rupal_service::ServiceRegistry::default());
    let instance = (registration.create)(rupal_plugin::CreateArgs {
        plugin_id: &plugin_id,
        definition: &registration.definition,
        configuration: (),
        services: &services,
    })
    .map_err(|e| EditorError(e.to_string()))?;
    Ok((registration.definition, instance))
}

/// Registers `element.editor:preRenderTextFormat` (the module is enabled:
/// `editor_element_info_alter()` adds it to `text_format`).
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx = std::sync::Arc::clone(args.ctx);
    args.callbacks.pre_render(
        rupal_form::entity_elements::EDITOR_PRE_RENDER,
        move |el, _| element::pre_render_text_format(el, &ctx),
    );
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;
