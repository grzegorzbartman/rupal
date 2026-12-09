//! `CKEditor5PluginManager` for one editor: enabled definitions, plugin
//! config and libraries, and the dynamic config of the plugin classes.

use rupal_module_editor::{EditorEntity, EditorEnv, EditorError};
use rupal_module_filter::TextFormat;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definitions::{Ckeditor5PluginDefinition, DEFAULT_CLASS, definitions};
use crate::html_restrictions::HtmlRestrictions;

const NS: &str = "Drupal\\ckeditor5\\Plugin\\CKEditor5Plugin\\";

fn text(v: &Value) -> String {
    rupal_typed_data::php::to_string(v).unwrap_or_default()
}

fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// `$editor->getSettings()['toolbar']['items']`.
#[must_use]
pub fn toolbar_items(editor: &EditorEntity) -> Vec<String> {
    match editor.settings.get("toolbar") {
        Some(Value::Array(t)) => match t.get("items") {
            Some(Value::Array(items)) => items.iter().map(|(_, v)| text(v)).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The default configuration of a configurable plugin class
/// (`defaultConfiguration()`), `None` for a plugin that is not
/// configurable (`CKEditor5PluginConfigurableInterface`).
#[must_use]
pub fn default_configuration(class: &str) -> Option<PhpArray> {
    let short = class.strip_prefix(NS)?;
    let mut c = PhpArray::new();
    match short {
        "Heading" => {
            let mut list = PhpArray::new();
            for h in ["heading2", "heading3", "heading4", "heading5", "heading6"] {
                list.push(Value::str(h));
            }
            c.insert("enabled_headings", Value::Array(list));
        }
        "ImageResize" => {
            c.insert("allow_resize", Value::Bool(true));
        }
        "ListPlugin" => {
            let mut p = PhpArray::new();
            p.insert("reversed", Value::Bool(true));
            p.insert("startIndex", Value::Bool(true));
            p.insert("styles", Value::Bool(true));
            c.insert("properties", Value::Array(p));
            c.insert("multiBlock", Value::Bool(true));
        }
        "SourceEditing" => {
            c.insert("allowed_tags", Value::Array(PhpArray::new()));
        }
        "CodeBlock" => {
            let mut list = PhpArray::new();
            for (language, label) in [
                ("plaintext", "Plain text"),
                ("c", "C"),
                ("cs", "C#"),
                ("cpp", "C++"),
                ("css", "CSS"),
                ("diff", "Diff"),
                ("html", "HTML"),
                ("java", "Java"),
                ("javascript", "JavaScript"),
                ("php", "PHP"),
                ("python", "Python"),
                ("ruby", "Ruby"),
                ("typescript", "TypeScript"),
                ("xml", "XML"),
            ] {
                let mut l = PhpArray::new();
                l.insert("language", Value::str(language));
                l.insert("label", Value::str(label));
                list.push(Value::Array(l));
            }
            c.insert("languages", Value::Array(list));
        }
        "Alignment" => {
            let mut list = PhpArray::new();
            for a in ["left", "center", "right", "justify"] {
                list.push(Value::str(a));
            }
            c.insert("enabled_alignments", Value::Array(list));
        }
        "Language" => {
            c.insert("language_list", Value::str("un"));
        }
        "Style" => {
            c.insert("styles", Value::Array(PhpArray::new()));
        }
        "Media" => {
            c.insert("allow_view_mode_override", Value::Bool(false));
        }
        "Image" | "EntityLinkSuggestions" => {}
        _ => return None,
    }
    Some(c)
}

/// The plugin's configuration: `$editor->getSettings()['plugins'][$id]`,
/// plus `defaultConfiguration()` for a configurable plugin
/// (`setConfiguration()`: `$configuration + $this->defaultConfiguration()`).
#[must_use]
pub fn plugin_configuration(def: &Ckeditor5PluginDefinition, editor: &EditorEntity) -> PhpArray {
    let stored = match editor.settings.get("plugins") {
        Some(Value::Array(p)) => match p.get(def.id.as_str()) {
            Some(Value::Array(c)) => c.clone(),
            _ => PhpArray::new(),
        },
        _ => PhpArray::new(),
    };
    match default_configuration(&def.class) {
        Some(defaults) => {
            let mut out = stored;
            for (k, v) in defaults.iter() {
                if !out.contains_key(k.clone()) {
                    out.insert(k.clone(), v.clone());
                }
            }
            out
        }
        None => stored,
    }
}

/// PHP `(string)` of a scalar for `array_intersect()`.
fn php_string(v: &Value) -> String {
    match v {
        Value::Bool(true) => "1".into(),
        Value::Bool(false) | Value::Null => String::new(),
        Value::Array(_) => "Array".into(),
        other => text(other),
    }
}

/// `isPluginDisabled($plugin, $editor)`.
fn is_plugin_disabled(
    def: &Ckeditor5PluginDefinition,
    conditions: &[(String, Value)],
    editor: &EditorEntity,
    format: &TextFormat,
) -> bool {
    let items = toolbar_items(editor);
    for (kind, required) in conditions {
        match kind.as_str() {
            "toolbarItem" => {
                if !items.contains(&text(required)) {
                    return true;
                }
            }
            "imageUploadStatus" => {
                // `($editor->getImageUploadSettings()['status'] ?? FALSE) !== $required`.
                let status = match editor.image_upload.get("status") {
                    None | Some(Value::Null) => Value::Bool(false),
                    Some(v) => v.clone(),
                };
                return status != *required;
            }
            "filter" => {
                let id = text(required);
                if !format.filters.iter().any(|f| f.id == id && f.status) {
                    return true;
                }
            }
            "requiresConfiguration" => {
                let Value::Array(required) = required else {
                    return true;
                };
                let config = plugin_configuration(def, editor);
                let wanted: Vec<String> = required.iter().map(|(_, v)| php_string(v)).collect();
                let mut intersection = PhpArray::new();
                for (k, v) in config.iter() {
                    if wanted.contains(&php_string(v)) {
                        intersection.insert(k.clone(), v.clone());
                    }
                }
                return intersection != *required;
            }
            "plugins" => return false,
            _ => {}
        }
    }
    false
}

fn not_ported(what: &str) -> EditorError {
    EditorError(format!("CKEditor 5 {what}"))
}

/// The elements a plugin provides for an editor (its definition's
/// `elements`, or the subset of `getElementsSubset()`).
///
/// # Errors
///
/// A subset that Rupal does not port.
pub fn provided_elements(
    def: &Ckeditor5PluginDefinition,
    editor: &EditorEntity,
) -> Result<Vec<String>, EditorError> {
    provided_elements_of(def, Some((editor, false)))
}

/// `CKEditor5PluginDefinition::isCreatableElement()`: a plain tag.
#[must_use]
pub fn is_creatable_element(element: &str) -> bool {
    !HtmlRestrictions::from_string(element)
        .plain_tags_subset()
        .allows_nothing()
}

/// The elements of one plugin in `getProvidedElements()`: without an
/// editor the definition's elements (none for source editing); with an
/// editor the subset of a `CKEditor5PluginElementsSubsetInterface` class.
/// A subset outside the definition's elements is empty for a new editor
/// (the editors of the validation constraints and of the form are new) and
/// an error for a stored one (PHP's `LogicException`).
///
/// # Errors
///
/// A subset that Rupal does not port (`Style`), or a subset outside the
/// definition for a stored editor.
pub fn provided_elements_of(
    def: &Ckeditor5PluginDefinition,
    editor: Option<(&EditorEntity, bool)>,
) -> Result<Vec<String>, EditorError> {
    let Some(elements) = &def.elements else {
        return Ok(Vec::new());
    };
    let short = def.class.strip_prefix(NS);
    let subset_class = matches!(
        short,
        Some("SourceEditing" | "Heading" | "ListPlugin" | "Media" | "Style" | "Alignment")
    );
    if !subset_class {
        return Ok(elements.clone());
    }
    let Some((editor, is_new)) = editor else {
        return Ok(if short == Some("SourceEditing") {
            Vec::new()
        } else {
            elements.clone()
        });
    };
    let config = plugin_configuration(def, editor);
    let subset = match short {
        Some("SourceEditing") => {
            let allowed = strings(config.get("allowed_tags"));
            let r = HtmlRestrictions::from_string(&allowed.join(" "));
            let mut subset = r.extract_plain_tags_subset().to_ckeditor5_elements_array();
            for t in allowed {
                if !subset.contains(&t) {
                    subset.push(t);
                }
            }
            return Ok(subset);
        }
        Some("Heading") => {
            let enabled = strings(config.get("enabled_headings"));
            let options = heading_options(def);
            enabled
                .iter()
                .filter_map(|model| {
                    options.iter().rev().find_map(|o| {
                        let m = o.get("model").map(text)?;
                        if m != *model {
                            return None;
                        }
                        let view = o.get("view").map(text)?;
                        let tag = format!("<{view}>");
                        elements.contains(&tag).then_some(tag)
                    })
                })
                .collect()
        }
        Some("ListPlugin") => {
            let props = match config.get("properties") {
                Some(Value::Array(p)) => p.clone(),
                _ => PhpArray::new(),
            };
            let flag = |k: &str| props.get(k).is_some_and(rupal_typed_data::php::to_bool);
            let mut subset: Vec<String> = elements
                .iter()
                .filter(|e| {
                    *e != "<ol reversed start>"
                        && (flag("styles") || (*e != "<ul type>" && *e != "<ol type>"))
                })
                .cloned()
                .collect();
            subset.push(format!(
                "<ol{}{}>",
                if flag("reversed") { " reversed" } else { "" },
                if flag("startIndex") { " start" } else { "" }
            ));
            subset
        }
        Some("Media") => crate::media::media_elements_subset(elements, &config),
        // `array_column($this->configuration['styles'], 'element')`.
        Some("Style") => match config.get("styles") {
            Some(Value::Array(styles)) => styles
                .iter()
                .filter_map(|(_, s)| s.as_array()?.get("element").map(text))
                .collect(),
            _ => Vec::new(),
        },
        Some("Alignment") => {
            let enabled = strings(config.get("enabled_alignments"));
            let mut subset = HtmlRestrictions::from_string(&elements.concat());
            let options = match def.config.get("alignment") {
                Some(Value::Array(a)) => match a.get("options") {
                    Some(Value::Array(o)) => o.clone(),
                    _ => PhpArray::new(),
                },
                _ => PhpArray::new(),
            };
            for (_, option) in options.iter() {
                let Value::Array(option) = option else {
                    continue;
                };
                let name = option.get("name").map(text).unwrap_or_default();
                if !enabled.contains(&name) {
                    let class = option.get("className").map(text).unwrap_or_default();
                    let element = format!("<{}text-container class=\"{class}\">", '$');
                    subset = subset.diff(&HtmlRestrictions::from_string(&element));
                }
            }
            subset.to_ckeditor5_elements_array()
        }
        _ => return Err(not_ported(&format!("elements subset of {}", def.class))),
    };
    // getProvidedElements(): the subset must lie within the definition.
    let subset_restrictions = HtmlRestrictions::from_string(&subset.concat());
    let defined = HtmlRestrictions::from_string(&elements.concat());
    let mut max_supported = defined.clone();
    if !defined.wildcard_subset().allows_nothing() {
        let plain = subset_restrictions.extract_plain_tags_subset();
        max_supported = max_supported.merge(&plain).diff(&plain);
    }
    if !subset_restrictions.diff(&max_supported).allows_nothing() {
        if is_new {
            return Ok(Vec::new());
        }
        return Err(not_ported(&format!(
            "elements subset of {} outside its definition",
            def.id
        )));
    }
    Ok(subset)
}

/// `getProvidedElements($plugin_ids, $editor, $resolve_wildcards,
/// $creatable_elements_only)` as restrictions: the merged elements of the
/// definitions in discovery order (`ids` `None`: all definitions; the
/// editor with whether it is new).
///
/// # Errors
///
/// [`provided_elements_of`].
pub fn get_provided_elements(
    all: &[Ckeditor5PluginDefinition],
    ids: Option<&[String]>,
    editor: Option<(&EditorEntity, bool)>,
    resolve_wildcards: bool,
    creatable_only: bool,
) -> Result<HtmlRestrictions, EditorError> {
    let mut elements = HtmlRestrictions::empty();
    for def in all {
        if ids.is_some_and(|ids| !ids.contains(&def.id)) {
            continue;
        }
        if def.elements.is_none() {
            continue;
        }
        let mut defined = provided_elements_of(def, editor)?;
        if creatable_only {
            defined.retain(|e| is_creatable_element(e));
        }
        for element in defined {
            elements = elements.merge(&HtmlRestrictions::from_string(&element));
        }
    }
    Ok(HtmlRestrictions::new(
        elements.allowed_elements(resolve_wildcards),
    ))
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| text(v)).collect(),
        _ => Vec::new(),
    }
}

fn heading_options(def: &Ckeditor5PluginDefinition) -> Vec<PhpArray> {
    match def.config.get("heading") {
        Some(Value::Array(h)) => match h.get("options") {
            Some(Value::Array(o)) => o
                .iter()
                .filter_map(|(_, v)| v.as_array().cloned())
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// `getEnabledDefinitions($editor)`, ksorted by plugin ID.
///
/// # Errors
///
/// [`EditorError`] for definitions Rupal cannot evaluate (wildcard HTML
/// support, the element subsets of `Style`, `Alignment`, `Media`).
pub fn enabled_definitions(
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<Vec<Ckeditor5PluginDefinition>, EditorError> {
    let ctx = env.ctx;
    let all = definitions(&ctx.modules).map_err(EditorError)?;
    let format = editor
        .filter_format(ctx)
        .ok_or_else(|| EditorError(format!("text format {}", editor.format)))?;
    enabled_definitions_in(&all, editor, &format, false)
}

/// `getEnabledDefinitions($editor)` of an editor paired with `format`
/// (`all`: `getDefinitions()`; `is_new`: the editor is not stored, see
/// [`provided_elements_of`]), ksorted by plugin ID.
///
/// # Errors
///
/// [`EditorError`] for definitions Rupal cannot evaluate.
pub fn enabled_definitions_in(
    all: &[Ckeditor5PluginDefinition],
    editor: &EditorEntity,
    format: &TextFormat,
    is_new: bool,
) -> Result<Vec<Ckeditor5PluginDefinition>, EditorError> {
    let items = toolbar_items(editor);
    let mut defs: Vec<Ckeditor5PluginDefinition> = all.to_vec();
    defs.sort_by(|a, b| a.id.cmp(&b.id));
    let mut with_plugins_condition: Vec<(String, Vec<String>)> = Vec::new();
    defs.retain(|def| {
        if let Some(conditions) = &def.conditions {
            if is_plugin_disabled(def, conditions, editor, format) {
                return false;
            }
            if let Some((_, plugins)) = conditions.iter().find(|(k, _)| k == "plugins") {
                with_plugins_condition.push((def.id.clone(), strings(Some(plugins))));
            }
            true
        } else if !def.toolbar_items.is_empty() {
            def.toolbar_items.iter().any(|t| items.contains(t))
        } else {
            true
        }
    });
    // Arbitrary HTML support only on formats without HTML restrictions.
    if !crate::validation::format_restrictions(format).is_unrestricted() {
        defs.retain(|d| d.id != "ckeditor5_arbitraryHtmlSupport");
    }
    for (id, plugins) in with_plugins_condition {
        if plugins.iter().any(|p| !defs.iter().any(|d| d.id == *p)) {
            defs.retain(|d| d.id != id);
        }
    }
    if defs
        .iter()
        .any(|d| d.id == "ckeditor5_arbitraryHtmlSupport")
    {
        defs.retain(|d| d.id != "ckeditor5_wildcardHtmlSupport");
    } else {
        let ids: Vec<String> = defs.iter().map(|d| d.id.clone()).collect();
        let provided =
            get_provided_elements(all, Some(&ids), Some((editor, is_new)), false, false)?;
        if provided.wildcard_subset().allows_nothing() {
            defs.retain(|d| d.id != "ckeditor5_wildcardHtmlSupport");
        }
    }
    Ok(defs)
}

/// `getDynamicPluginConfig($static_plugin_config, $editor)` of the
/// definition's class.
fn dynamic_plugin_config(
    def: &Ckeditor5PluginDefinition,
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<PhpArray, EditorError> {
    let config = plugin_configuration(def, editor);
    let mut out = def.config.clone();
    match def.class.as_str() {
        DEFAULT_CLASS => {}
        c if c == format!("{NS}ImageResize") => {}
        c if c == format!("{NS}Heading") => {
            let mut enabled = vec!["paragraph".to_owned()];
            enabled.extend(strings(config.get("enabled_headings")));
            let mut options = PhpArray::new();
            for o in heading_options(def) {
                if o.get("model").is_some_and(|m| enabled.contains(&text(m))) {
                    options.push(Value::Array(o));
                }
            }
            let mut heading = PhpArray::new();
            heading.insert("options", Value::Array(options));
            out = PhpArray::new();
            out.insert("heading", Value::Array(heading));
        }
        c if c == format!("{NS}Image") => {
            let mut image = match out.get("image") {
                Some(Value::Array(i)) => i.clone(),
                _ => PhpArray::new(),
            };
            let mut insert = match image.get("insert") {
                Some(Value::Array(i)) => i.clone(),
                _ => PhpArray::new(),
            };
            let mut integrations = match insert.get("integrations") {
                Some(Value::Array(i)) => i.clone(),
                _ => PhpArray::new(),
            };
            if editor.image_upload_status() {
                if !out.contains_key("drupalImageUpload") {
                    // Format IDs are machine names: no encoding needed.
                    let path = format!("ckeditor5/upload-image/{}", editor.format);
                    let mut upload = PhpArray::new();
                    upload.insert("uploadUrl", Value::str(&env.csrf_url(&path)));
                    upload.insert("withCredentials", Value::Bool(true));
                    let mut headers = PhpArray::new();
                    headers.insert("Accept", Value::str("application/json"));
                    headers.push(Value::str("text/javascript"));
                    upload.insert("headers", Value::Array(headers));
                    out.insert("drupalImageUpload", Value::Array(upload));
                }
                integrations.push(Value::str("upload"));
            } else {
                integrations.push(Value::str("url"));
            }
            insert.insert("integrations", Value::Array(integrations));
            image.insert("insert", Value::Array(insert));
            out.insert("image", Value::Array(image));
        }
        c if c == format!("{NS}ListPlugin") => {
            let props = match config.get("properties") {
                Some(Value::Array(p)) => p.clone(),
                _ => PhpArray::new(),
            };
            let mut list = match out.get("list") {
                Some(Value::Array(l)) => l.clone(),
                _ => PhpArray::new(),
            };
            let mut properties = props.clone();
            if props
                .get("styles")
                .is_some_and(rupal_typed_data::php::to_bool)
            {
                let mut styles = PhpArray::new();
                styles.insert("useAttribute", Value::Bool(true));
                properties.insert("styles", Value::Array(styles));
            }
            list.insert("properties", Value::Array(properties));
            list.insert(
                "multiBlock",
                config.get("multiBlock").cloned().unwrap_or(Value::Null),
            );
            out.insert("list", Value::Array(list));
        }
        c if c == format!("{NS}SourceEditing") => {
            let allowed = strings(config.get("allowed_tags"));
            let concrete = HtmlRestrictions::from_string(&allowed.join(" ")).concrete_subset();
            let mut html_support = PhpArray::new();
            html_support.insert(
                "allow",
                Value::Array(concrete.to_general_html_support_config()),
            );
            let mut allow_empty = PhpArray::new();
            for t in concrete.tags() {
                allow_empty.push(Value::str(&t));
            }
            html_support.insert("allowEmpty", Value::Array(allow_empty));
            out = PhpArray::new();
            out.insert("htmlSupport", Value::Array(html_support));
        }
        c if c == format!("{NS}CodeBlock") => {
            let mut code_block = PhpArray::new();
            code_block.insert(
                "languages",
                config.get("languages").cloned().unwrap_or(Value::Null),
            );
            out = PhpArray::new();
            out.insert("codeBlock", Value::Array(code_block));
        }
        c if c == format!("{NS}GlobalAttribute") => {
            let format = editor
                .filter_format(env.ctx)
                .ok_or_else(|| EditorError(format!("text format {}", editor.format)))?;
            let allowed = format
                .filters
                .iter()
                .find(|f| f.id == "filter_html")
                .and_then(|f| f.settings.get("allowed_html"))
                .map(text)
                .unwrap_or_default();
            let tags: Vec<String> = rupal_module_filter::html_filter::parse_allowed_html(&allowed)
                .tags
                .into_iter()
                .map(|(t, _)| t)
                .filter(|t| t != "*")
                .collect();
            let pattern = format!("/^({})$/", tags.join("|"));
            set_first_allow_pattern(&mut out, &pattern);
        }
        c if c == format!("{NS}Media") => {
            out = crate::media::media_config(out, &config, editor, env)?;
        }
        c if c == format!("{NS}MediaLibrary") => {
            out = crate::media::media_library_config(out, editor, env)?;
        }
        other => return Err(not_ported(&format!("plugin class {other}"))),
    }
    Ok(out)
}

/// `$config['htmlSupport']['allow'][0]['name']['regexp']['pattern'] = ..`.
fn set_first_allow_pattern(config: &mut PhpArray, pattern: &str) {
    let mut v = Value::Array(std::mem::take(config));
    let keys = [
        ArrayKey::str("htmlSupport"),
        ArrayKey::str("allow"),
        ArrayKey::Int(0),
        ArrayKey::str("name"),
        ArrayKey::str("regexp"),
        ArrayKey::str("pattern"),
    ];
    let _ = rupal_component::nested_array::set_value(&mut v, &keys, Value::str(pattern), true);
    if let Value::Array(a) = v {
        *config = a;
    }
}

/// `getCKEditor5PluginConfig($editor)`: `plugins` and `config`.
///
/// # Errors
///
/// [`EditorError`] of [`enabled_definitions`] or a plugin class that is
/// not ported.
pub fn ckeditor5_plugin_config(
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<PhpArray, EditorError> {
    let defs = enabled_definitions(editor, env)?;
    let mut configs: Vec<PhpArray> = Vec::new();
    for def in &defs {
        configs.push(dynamic_plugin_config(def, editor, env)?);
    }
    let mut plugins = PhpArray::new();
    for def in &defs {
        for p in &def.plugins {
            plugins.push(Value::str(p));
        }
    }
    let mut out = PhpArray::new();
    out.insert("plugins", Value::Array(plugins));
    out.insert(
        "config",
        Value::Array(rupal_component::nested_array::merge_deep_array(
            &configs, false,
        )),
    );
    Ok(out)
}

/// `getEnabledLibraries($editor)`: the plugins' libraries, unique, with
/// `ckeditor5/internal.drupal.ckeditor5`, sorted.
///
/// # Errors
///
/// [`EditorError`] of [`enabled_definitions`].
pub fn enabled_libraries(
    editor: &EditorEntity,
    env: &EditorEnv<'_>,
) -> Result<Vec<String>, EditorError> {
    let mut list: Vec<String> = Vec::new();
    for def in enabled_definitions(editor, env)? {
        if let Some(l) = def.library
            && !list.contains(&l)
        {
            list.push(l);
        }
    }
    list.insert(0, "ckeditor5/internal.drupal.ckeditor5".to_owned());
    list.sort();
    Ok(list)
}

/// The keys of a PHP array as strings.
#[must_use]
pub fn keys(a: &PhpArray) -> Vec<String> {
    a.iter().map(|(k, _)| key_text(k)).collect()
}
