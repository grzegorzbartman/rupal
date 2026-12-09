//! `Ckeditor5Hooks::editorPresave()`: the List plugin's `styles` property
//! and the Source Editing tags without `<ol type>`/`<ul type>`, applied to
//! the data of `editor.editor.*` before it is saved (the text format form,
//! recipes).

use rupal_php_compat::{PhpArray, Value};

use crate::html_restrictions::HtmlRestrictions;

fn get_path<'a>(a: &'a PhpArray, path: &[&str]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let v = a.get(*first)?;
    if rest.is_empty() {
        Some(v)
    } else {
        get_path(v.as_array()?, rest)
    }
}

fn set_path(a: &mut PhpArray, path: &[&str], value: Value) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        a.insert(*first, value);
        return;
    }
    let mut child = match a.get(*first) {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    set_path(&mut child, rest, value);
    a.insert(*first, Value::Array(child));
}

/// `Ckeditor5Hooks::editorPresave()` on the data of `editor.editor.*`;
/// `format` is the data of its text format (`None`: no format, treated as
/// unrestricted).
#[must_use]
pub fn editor_pre_save(data: &PhpArray, format: Option<&PhpArray>) -> PhpArray {
    if data.get("editor").and_then(Value::as_str) != Some("ckeditor5") {
        return data.clone();
    }
    let mut out = data.clone();
    let plugins = ["settings", "plugins"];
    let has = |name: &str| {
        get_path(data, &plugins)
            .and_then(Value::as_array)
            .is_some_and(|p| p.contains_key(name))
    };
    let styles_path = [
        "settings",
        "plugins",
        "ckeditor5_list",
        "properties",
        "styles",
    ];
    let tags_path = [
        "settings",
        "plugins",
        "ckeditor5_sourceEditing",
        "allowed_tags",
    ];
    let has_styles = get_path(data, &styles_path).is_some();
    if has("ckeditor5_list") && has("ckeditor5_sourceEditing") {
        let tags: Vec<String> = get_path(data, &tags_path)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let source = HtmlRestrictions::from_string(&tags.join(" "));
        let ol_type = HtmlRestrictions::from_string("<ol type>");
        let ul_type = HtmlRestrictions::from_string("<ul type>");
        if !has_styles {
            let unrestricted = format.is_none_or(|f| {
                crate::validation::format_restrictions(
                    &rupal_module_filter::TextFormat::from_config(f),
                )
                .is_unrestricted()
            });
            let styles = ol_type.diff(&source).allows_nothing()
                || ul_type.diff(&source).allows_nothing()
                || unrestricted;
            set_path(&mut out, &styles_path, Value::Bool(styles));
        }
        let mut list = PhpArray::new();
        for t in source
            .diff(&ol_type)
            .diff(&ul_type)
            .to_ckeditor5_elements_array()
        {
            list.push(Value::str(&t));
        }
        set_path(&mut out, &tags_path, Value::Array(list));
    } else if has("ckeditor5_list") && !has_styles {
        set_path(&mut out, &styles_path, Value::Bool(false));
    }
    out
}
