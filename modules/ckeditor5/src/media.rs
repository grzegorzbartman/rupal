//! The dynamic config of the media plugin classes
//! (`Plugin\CKEditor5Plugin\Media`, `MediaLibrary`): the preview and
//! metadata URLs, the view mode element styles and toolbar dropdown, the
//! media library URL with its `MediaLibraryState` hash.

use rupal_module_editor::{EditorEntity, EditorEnv, EditorError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

fn text(v: &Value) -> String {
    rupal_typed_data::php::to_string(v).unwrap_or_default()
}

fn list(items: &[String]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

fn get_array(a: &PhpArray, key: &str) -> PhpArray {
    match a.get(key) {
        Some(Value::Array(v)) => v.clone(),
        _ => PhpArray::new(),
    }
}

/// The settings of the `media_embed` filter of the editor's format.
fn media_embed_settings(
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<PhpArray, EditorError> {
    let format = editor
        .filter_format(env.ctx)
        .ok_or_else(|| EditorError(format!("text format {}", editor.format)))?;
    Ok(format
        .filters
        .iter()
        .find(|f| f.id == "media_embed")
        .map(|f| f.settings.clone())
        .unwrap_or_default())
}

/// The media type IDs (`MediaType::loadMultiple()`, by config name).
fn media_type_ids(env: &EditorEnv<'_>) -> Vec<String> {
    env.ctx
        .config
        .with_prefix("media.type.")
        .map(|(name, _)| name["media.type.".len()..].to_owned())
        .collect()
}

/// `EntityDisplayRepository::getViewModeOptions('media')`: `default`
/// first, then the media view modes by config name.
fn view_mode_options(env: &EditorEnv<'_>) -> Vec<(String, String)> {
    let mut out = vec![(
        "default".to_owned(),
        rupal_string_translation::translate("Default", "").into_owned(),
    )];
    let prefix = "core.entity_view_mode.media.";
    for (name, data) in env.ctx.config.with_prefix(prefix) {
        out.push((
            name[prefix.len()..].to_owned(),
            data.get("label").map(text).unwrap_or_default(),
        ));
    }
    out
}

/// `getViewModeOptionsByBundle('media', $bundle)`: the view modes with an
/// enabled display.
fn view_modes_by_bundle(
    env: &EditorEnv<'_>,
    options: &[(String, String)],
    bundle: &str,
) -> Vec<String> {
    options
        .iter()
        .filter(|(mode, _)| {
            env.ctx
                .config
                .get(&format!("core.entity_view_display.media.{bundle}.{mode}"))
                .is_some_and(|d| d.get("status").is_some_and(rupal_typed_data::php::to_bool))
        })
        .map(|(mode, _)| mode.clone())
        .collect()
}

/// `Media::getDynamicPluginConfig()`.
///
/// # Errors
///
/// [`EditorError`] when the editor has no text format.
pub fn media_config(
    mut out: PhpArray,
    configuration: &PhpArray,
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<PhpArray, EditorError> {
    let mut drupal_media = get_array(&out, "drupalMedia");
    drupal_media.insert(
        "previewURL",
        Value::str(&format!(
            "/{}media/{}/preview",
            env.ctx.request.language.path_prefix, editor.format
        )),
    );
    let (element_styles, toolbar) = configure_view_modes(editor, env)?;
    let mut styles = get_array(&out, "drupalElementStyles");
    styles.insert("viewMode", Value::Array(element_styles));
    out.insert("drupalElementStyles", Value::Array(styles));
    if configuration
        .get("allow_view_mode_override")
        .is_some_and(rupal_typed_data::php::to_bool)
    {
        let mut items = get_array(&drupal_media, "toolbar");
        items.push(Value::Array(toolbar));
        drupal_media.insert("toolbar", Value::Array(items));
    }
    // Format IDs are machine names: no encoding needed.
    drupal_media.insert(
        "metadataUrl",
        Value::str(&env.csrf_url(&format!(
            "ckeditor5/{}/media-entity-metadata",
            editor.format
        ))),
    );
    drupal_media.insert(
        "previewCsrfToken",
        Value::str(&env.csrf_token("X-Drupal-MediaPreview-CSRF-Token")),
    );
    out.insert("drupalMedia", Value::Array(drupal_media));
    Ok(out)
}

/// `Media::configureViewModes()`: the `viewMode` element styles and the
/// toolbar dropdown.
fn configure_view_modes(
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<(PhpArray, PhpArray), EditorError> {
    let settings = media_embed_settings(editor, env)?;
    let bundles = media_type_ids(env);
    let all_view_modes = view_mode_options(env);
    let mut allowed: Vec<String> = get_array(&settings, "allowed_view_modes")
        .iter()
        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
        .collect();
    let default_view_mode = settings
        .get("default_view_mode")
        .map(text)
        .unwrap_or_default();
    if !allowed.contains(&default_view_mode) {
        allowed.push(default_view_mode.clone());
    }
    // `$allowed_view_modes < 2` compares an array with an integer: never
    // true.
    let mut bundles_per_view_mode: Vec<(String, Vec<String>)> = Vec::new();
    for bundle in &bundles {
        for mode in view_modes_by_bundle(env, &all_view_modes, bundle) {
            match bundles_per_view_mode.iter_mut().find(|(m, _)| *m == mode) {
                Some((_, b)) => b.push(bundle.clone()),
                None => bundles_per_view_mode.push((mode, vec![bundle.clone()])),
            }
        }
    }
    bundles_per_view_mode.retain(|(mode, _)| allowed.contains(mode));
    let mut element_styles = PhpArray::new();
    for (mode, title) in &all_view_modes {
        let Some((_, specific)) = bundles_per_view_mode.iter().find(|(m, _)| m == mode) else {
            continue;
        };
        let mut style = PhpArray::new();
        let types = if *mode == default_view_mode {
            style.insert("isDefault", Value::Bool(true));
            &bundles
        } else {
            specific
        };
        style.insert("name", Value::str(mode));
        style.insert("title", Value::str(title));
        style.insert("attributeName", Value::str("data-view-mode"));
        style.insert("attributeValue", Value::str(mode));
        style.insert("modelElements", list(&["drupalMedia".to_owned()]));
        let mut attributes = PhpArray::new();
        attributes.insert("drupalMediaType", list(types));
        style.insert("modelAttributes", Value::Array(attributes));
        element_styles.push(Value::Array(style));
    }
    let items: Vec<String> = allowed
        .iter()
        .map(|m| format!("drupalElementStyle:viewMode:{m}"))
        .collect();
    let mut toolbar = PhpArray::new();
    if !allowed.is_empty() {
        toolbar.insert("name", Value::str("drupalMedia:viewMode"));
        toolbar.insert("display", Value::str("listDropdown"));
        toolbar.insert(
            "defaultItem",
            Value::str(&format!("drupalElementStyle:viewMode:{default_view_mode}")),
        );
        toolbar.insert("defaultText", Value::str("View mode"));
        toolbar.insert("items", list(&items));
    }
    Ok((element_styles, toolbar))
}

/// `Media::getElementsSubset()`: without `<drupal-media data-view-mode>`
/// unless the view mode override is allowed.
#[must_use]
pub fn media_elements_subset(elements: &[String], configuration: &PhpArray) -> Vec<String> {
    let allow = configuration
        .get("allow_view_mode_override")
        .is_some_and(rupal_typed_data::php::to_bool);
    elements
        .iter()
        .filter(|e| allow || *e != "<drupal-media data-view-mode>")
        .cloned()
        .collect()
}

/// `MediaLibrary::getDynamicPluginConfig()`: the dialog title and the
/// `media_library.ui` URL of a `MediaLibraryState` for the editor opener.
///
/// # Errors
///
/// [`EditorError`] when the editor has no text format or the state is
/// invalid.
pub fn media_library_config(
    mut out: PhpArray,
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<PhpArray, EditorError> {
    let mut drupal_media = get_array(&out, "drupalMedia");
    let mut dialog = get_array(&drupal_media, "dialogSettings");
    dialog.insert(
        "title",
        Value::str(&rupal_string_translation::translate(
            "Add or select media",
            "",
        )),
    );
    drupal_media.insert("dialogSettings", Value::Array(dialog));
    let settings = media_embed_settings(editor, env)?;
    // `getQuery()->execute()`: id => id.
    let mut types: Vec<(ArrayKey, String)> = media_type_ids(env)
        .into_iter()
        .map(|id| (ArrayKey::php(id.as_bytes()), id))
        .collect();
    let allowed = get_array(&settings, "allowed_media_types");
    if !allowed.is_empty() {
        types.retain(|(k, _)| allowed.contains_key(k.clone()));
    }
    let mut ids = PhpArray::new();
    if types.iter().any(|(_, id)| id == "image") {
        // array_unshift() renumbers integer keys; array_unique() keeps the
        // first `image`.
        ids.push(Value::str("image"));
    }
    for (k, id) in &types {
        if id == "image" {
            continue;
        }
        match k {
            ArrayKey::Int(_) => {
                ids.push(Value::str(id));
            }
            ArrayKey::Str(_) => {
                ids.insert(k.clone(), Value::str(id));
            }
        }
    }
    let selected = ids.iter().next().map(|(_, v)| text(v)).unwrap_or_default();
    let mut opener = PhpArray::new();
    opener.insert("filter_format_id", Value::str(&editor.format));
    let key = format!("{}{}", env.ctx.config.private_key, env.ctx.config.hash_salt);
    let state = rupal_module_media_library::state::MediaLibraryState::create(
        "media_library.opener.editor",
        ids,
        &selected,
        Value::Int(1),
        opener,
        &key,
    )
    .map_err(|e| EditorError(e.0))?;
    drupal_media.insert(
        "libraryURL",
        Value::str(&format!(
            "/{}media-library?{}",
            env.ctx.request.language.path_prefix,
            rupal_component::url_helper::build_query(&state.params)
        )),
    );
    out.insert("drupalMedia", Value::Array(drupal_media));
    Ok(out)
}
