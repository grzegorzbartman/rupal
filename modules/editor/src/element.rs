//! `Drupal\editor\Element::preRenderTextFormat()` and
//! `EditorManager::getAttachments()`.

use rupal_form::php::{arr, arr_mut, get, key_str, push, str_of};
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::{Element, RenderError};

use crate::{EditorEntity, EditorEnv, EditorError};

/// The attachment key of the CSRF token placeholders in `drupalSettings`
/// (placeholder => path): the page replaces each placeholder in the
/// settings with the session's token (`rupal_page`).
/// PHP renders the token at once (`renderInIsolation()` in
/// `DynamicPluginConfigWithCsrfTokenUrlTrait`).
pub const CSRF_SETTINGS: &str = rupal_page::CSRF_SETTINGS_ATTACHMENT;

fn not_implemented(e: &EditorError) -> RenderError {
    RenderError::Callback {
        name: rupal_form::entity_elements::EDITOR_PRE_RENDER.into(),
        message: format!("{}{}", rupal_page::error::NOT_IMPLEMENTED_MARK, e.0),
    }
}

/// `EditorManager::getAttachments($format_ids)`: the libraries of each
/// editor plugin and `drupalSettings.editor.formats.<format>`, plus the
/// CSRF placeholders of the settings.
///
/// # Errors
///
/// [`EditorError`] of an editor plugin.
pub fn attachments(ctx: &PageContext, format_ids: &[String]) -> Result<PhpArray, EditorError> {
    let env = EditorEnv::new(ctx);
    let mut libraries = PhpArray::new();
    let mut formats = PhpArray::new();
    for format_id in format_ids {
        let Some(editor) = EditorEntity::load(ctx, format_id) else {
            continue;
        };
        let (definition, plugin) = crate::editor_plugin(ctx, &editor.editor)?;
        for library in plugin.libraries(&editor, &env)? {
            libraries.push(Value::str(&library));
        }
        let mut format = PhpArray::new();
        format.insert("format", Value::str(format_id));
        format.insert("editor", Value::str(&editor.editor));
        format.insert(
            "editorSettings",
            Value::Array(plugin.js_settings(&editor, &env)?),
        );
        format.insert(
            "editorSupportsContentFiltering",
            Value::Bool(definition.supports_content_filtering),
        );
        format.insert("isXssSafe", Value::Bool(definition.is_xss_safe));
        formats.insert(format_id.as_str(), Value::Array(format));
    }
    // hook_editor_js_settings_alter(): no implementation in the ported
    // modules.
    let mut out = PhpArray::new();
    if libraries.is_empty() && formats.is_empty() {
        return Ok(out);
    }
    out.insert("library", Value::Array(libraries));
    let mut editor = PhpArray::new();
    editor.insert("formats", Value::Array(formats));
    let mut settings = PhpArray::new();
    settings.insert("editor", Value::Array(editor));
    out.insert("drupalSettings", Value::Array(settings));
    let csrf = env.csrf.into_inner();
    if !csrf.is_empty() {
        let mut map = PhpArray::new();
        for (placeholder, path) in csrf {
            map.insert(placeholder.as_str(), Value::str(&path));
        }
        out.insert(CSRF_SETTINGS, Value::Array(map));
    }
    Ok(out)
}

/// CSRF token placeholders of a settings value: (placeholder, path).
type CsrfPlaceholders = Vec<(String, String)>;

/// The `data-r-editor` attribute of a textarea in a Rupal theme: the
/// settings of each format in `with_editor` whose editor plugin has a Rupal
/// editor (`None`: no such format).
fn rupal_attribute(
    ctx: &PageContext,
    with_editor: &[String],
    labels: &PhpArray,
) -> Result<Option<(String, CsrfPlaceholders)>, RenderError> {
    let env = EditorEnv::new(ctx);
    let mut formats = PhpArray::new();
    for id in with_editor {
        let Some(editor) = EditorEntity::load(ctx, id) else {
            continue;
        };
        let (_, plugin) =
            crate::editor_plugin(ctx, &editor.editor).map_err(|e| not_implemented(&e))?;
        let Some(settings) = plugin
            .rupal_settings(&editor)
            .map_err(|e| not_implemented(&e))?
        else {
            continue;
        };
        let Some(format) = editor.filter_format(ctx) else {
            continue;
        };
        let label = labels
            .get(id.as_str())
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_else(|| id.clone());
        let mut out = crate::rupal_editor::format_settings(id, &label, &settings, &format);
        // The upload URL of the `image` command, with the session's CSRF
        // token (a placeholder that the page replaces).
        let has_image = out
            .get("toolbar")
            .and_then(Value::as_array)
            .is_some_and(|t| t.iter().any(|(_, v)| v.as_str() == Some("image")));
        if let (true, Some((path, accept))) = (has_image, &settings.image_upload) {
            let mut upload = PhpArray::new();
            upload.insert("url", Value::str(&env.csrf_url(path)));
            upload.insert("accept", Value::str(accept));
            out.insert("imageUpload", Value::Array(upload));
        }
        formats.insert(id.as_str(), Value::Array(out));
    }
    if formats.is_empty() {
        return Ok(None);
    }
    let (theme, path) = crate::rupal_editor::BUNDLE;
    let src = rupal_template::asset_url(theme, path).unwrap_or_default();
    Ok(Some((
        crate::rupal_editor::attribute(&src, formats),
        env.csrf.into_inner(),
    )))
}

/// `#attached['placeholders']` of CSRF token placeholders
/// (`RouteProcessorCsrf::renderPlaceholderCsrfToken($path)` lazy builders).
fn csrf_placeholders(placeholders: &[(String, String)]) -> PhpArray {
    let mut out = PhpArray::new();
    for (placeholder, path) in placeholders {
        let mut args = PhpArray::new();
        args.push(Value::str(path));
        let mut lazy = PhpArray::new();
        lazy.push(Value::str(rupal_page::CSRF_TOKEN_PLACEHOLDER));
        lazy.push(Value::Array(args));
        let mut p = PhpArray::new();
        p.insert("#lazy_builder", Value::Array(lazy));
        out.insert(placeholder.as_str(), Value::Array(p));
    }
    out
}

/// `Element::preRenderTextFormat($element)`.
///
/// # Errors
///
/// A not-implemented render error when an editor plugin cannot build its
/// settings (HTTP 501).
pub fn pre_render_text_format(el: Element, ctx: &PageContext) -> Result<Element, RenderError> {
    let mut a = el.to_php();
    // `#editor` FALSE: no client-side editor.
    if get(&a, "#editor").is_some_and(rupal_render::markup::php_empty) {
        return Ok(el);
    }
    let Some(Value::Array(format)) = a.get("format").cloned() else {
        return Ok(el);
    };
    let select = arr(&format, "format");
    let format_ids: Vec<String> = arr(&select, "#options")
        .iter()
        .map(|(k, _)| key_str(k))
        .collect();
    let base_type = str_of(&a, "#base_type");
    let mut with_editor: Vec<String> = Vec::new();
    for id in &format_ids {
        let Some(editor) = EditorEntity::load(ctx, id) else {
            continue;
        };
        let (definition, _) =
            crate::editor_plugin(ctx, &editor.editor).map_err(|e| not_implemented(&e))?;
        if definition
            .supported_element_types
            .contains(&base_type.as_str())
        {
            with_editor.push(id.clone());
        }
    }
    if with_editor.is_empty() {
        return Ok(el);
    }
    let field_id = str_of(&arr(&a, "value"), "#id");
    let select_access = get(&select, "#access").is_none_or(|v| !rupal_render::markup::php_empty(v));
    let mut format = format;
    if select_access {
        let select = arr_mut(&mut format, "format");
        let attrs = arr_mut(select, "#attributes");
        push(attrs, "class", Value::str("editor"));
        attrs.insert("data-editor-for", Value::str(&field_id));
    } else {
        // A hidden element for a single text format.
        let mut hidden = PhpArray::new();
        hidden.insert("#type", Value::str("hidden"));
        hidden.insert("#name", select.get("#name").cloned().unwrap_or(Value::Null));
        hidden.insert(
            "#value",
            Value::str(format_ids.first().map_or("", String::as_str)),
        );
        let mut attrs = PhpArray::new();
        attrs.insert("data-editor-for", Value::str(&field_id));
        hidden.insert("#attributes", Value::Array(attrs));
        format.insert("editor", Value::Array(hidden));
    }
    // The guidelines of formats with an editor are hidden.
    for id in &with_editor {
        let guidelines = arr_mut(&mut format, "guidelines");
        let g = arr_mut(guidelines, id);
        g.insert("#access", Value::Bool(false));
    }
    let current_format = select
        .get("#value")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let labels = arr(&select, "#options");
    a.insert("format", Value::Array(format));
    if rupal_template::is_rupal_theme(&ctx.theme) {
        // A Rupal theme: Rupal's editor reads its settings from the
        // textarea; no CKEditor 5 library and no
        // drupalSettings.
        if let Some((attribute, csrf)) = rupal_attribute(ctx, &with_editor, &labels)? {
            let value = arr_mut(&mut a, "value");
            arr_mut(value, "#attributes")
                .insert(crate::rupal_editor::ATTRIBUTE, Value::str(&attribute));
            if !csrf.is_empty() {
                let mut attached = PhpArray::new();
                attached.insert("placeholders", Value::Array(csrf_placeholders(&csrf)));
                let merged =
                    rupal_render::metadata::merge_attachments(&arr(&a, "#attached"), &attached);
                a.insert("#attached", Value::Array(merged));
            }
        }
    } else {
        push(
            arr_mut(&mut a, "#attached"),
            "library",
            Value::str("editor/drupal.editor"),
        );
        // EditorManager::getAttachments() of all the element's formats.
        let attachments = attachments(ctx, &format_ids).map_err(|e| not_implemented(&e))?;
        let merged = rupal_render::metadata::merge_attachments(&arr(&a, "#attached"), &attachments);
        a.insert("#attached", Value::Array(merged));
    }
    // XSS filtering of the value for the current format's editor.
    if let Some(Value::Array(value)) = a.get_mut("value") {
        let original = value.get("#value").cloned().unwrap_or(Value::Null);
        if !rupal_render::markup::php_empty(&original) {
            let original_text = rupal_typed_data::php::to_string(&original).unwrap_or_default();
            let format = ctx
                .config
                .get(&format!("filter.format.{current_format}"))
                .map(rupal_module_filter::TextFormat::from_config);
            match crate::xss::filter_xss(ctx, &original_text, format.as_ref(), None) {
                Ok(Some(filtered)) => {
                    value.insert("#value", Value::str(&filtered));
                }
                Ok(None) => {}
                Err(e) => return Err(not_implemented(&e)),
            }
            if select_access {
                let attrs = arr_mut(value, "#attributes");
                attrs.insert("data-editor-value-is-changed", Value::str("false"));
                attrs.insert("data-editor-value-original", original);
            }
        }
    }
    Element::from_php(&a)
}
