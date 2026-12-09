//! `View::onDependencyRemoval()` for a deleted image style or responsive
//! image style: every handler whose
//! `EntityField::onDependencyRemoval()` answers `TRUE` (its formatter
//! settings name a removed style: `ImageFormatter`/`ResponsiveImageFormatter`
//! `calculateDependencies()`) is removed from the display that defines it,
//! the view is disabled, its dependencies are recalculated and `preSave()`
//! sorts the displays and recalculates `cache_metadata`
//! (`View::addCacheMetadata()`).
//!
//! The dependency recalculation is the part of `View::calculateDependencies()`
//! that the removal changes: the removed config names leave
//! `dependencies.config`, and the module of a removed handler's formatter
//! leaves `dependencies.module` when no other handler uses a formatter of
//! that module. A view whose dependency on a removed name has another
//! source (no handler names it) is not fixed here: `None`, the caller
//! answers 501.

use rupal_page::config_entity::{DependencyRemoval, RemovalContext};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// The handler kinds of `Views::getHandlerTypes()` (their plural keys).
const HANDLER_KINDS: &[&str] = &[
    "fields",
    "arguments",
    "sorts",
    "filters",
    "relationships",
    "header",
    "footer",
    "empty",
];

/// The module that provides a field formatter (`FormatterInterface`
/// provider) for the formatters whose settings name a style.
fn formatter_provider(formatter: &str) -> Option<&'static str> {
    match formatter {
        "image" | "image_url" => Some("image"),
        "responsive_image" => Some("responsive_image"),
        "media_thumbnail" => Some("media"),
        _ => None,
    }
}

/// The config names a handler's formatter settings depend on.
fn handler_style_dependencies(handler: &PhpArray) -> Vec<String> {
    let mut out = Vec::new();
    let Some(settings) = handler.get("settings").and_then(Value::as_array) else {
        return out;
    };
    for (key, prefix) in [
        ("image_style", "image.style."),
        ("preview_image_style", "image.style."),
        ("responsive_image_style", "responsive_image.styles."),
    ] {
        if let Some(s) = settings.get(key).and_then(Value::as_str)
            && !s.is_empty()
        {
            out.push(format!("{prefix}{s}"));
        }
    }
    out
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn list_value(items: &[String]) -> Value {
    let mut out = PhpArray::new();
    for i in items {
        out.push(Value::str(i));
    }
    Value::Array(out)
}

/// `View::onDependencyRemoval()` + `calculateDependencies()` + `preSave()`.
#[must_use]
pub fn view_on_dependency_removal(
    data: &PhpArray,
    removed: &[String],
    ctx: &RemovalContext,
) -> Option<PhpArray> {
    let mut data = data.clone();
    let mut removed_formatters: Vec<String> = Vec::new();
    let mut remaining_formatters: Vec<String> = Vec::new();
    let Some(Value::Array(mut displays)) = data.get("display").cloned() else {
        return None;
    };
    let ids: Vec<ArrayKey> = displays.iter().map(|(k, _)| k.clone()).collect();
    for id in ids {
        let Some(Value::Array(mut display)) = displays.get(id.clone()).cloned() else {
            continue;
        };
        let Some(Value::Array(mut options)) = display.get("display_options").cloned() else {
            continue;
        };
        for kind in HANDLER_KINDS {
            let Some(Value::Array(mut handlers)) = options.get(*kind).cloned() else {
                continue;
            };
            let keys: Vec<ArrayKey> = handlers.iter().map(|(k, _)| k.clone()).collect();
            for key in keys {
                let Some(handler) = handlers.get(key.clone()).and_then(Value::as_array) else {
                    continue;
                };
                let formatter = handler
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let depends = handler_style_dependencies(handler)
                    .iter()
                    .any(|d| removed.contains(d));
                if depends {
                    handlers.remove(key);
                    removed_formatters.push(formatter);
                } else {
                    remaining_formatters.push(formatter);
                }
            }
            options.insert(*kind, Value::Array(handlers));
        }
        display.insert("display_options", Value::Array(options));
        displays.insert(id, Value::Array(display));
    }
    if removed_formatters.is_empty() {
        return None;
    }
    data.insert("display", Value::Array(displays));
    // calculateDependencies(): the parts the removal changes.
    let mut deps = match data.get("dependencies") {
        Some(Value::Array(d)) => d.clone(),
        _ => PhpArray::new(),
    };
    let config: Vec<String> = str_list(deps.get("config"))
        .into_iter()
        .filter(|c| !removed.contains(c))
        .collect();
    if config.is_empty() {
        deps.remove("config");
    } else {
        deps.insert("config", list_value(&config));
    }
    let mut modules = str_list(deps.get("module"));
    for formatter in &removed_formatters {
        let Some(provider) = formatter_provider(formatter) else {
            continue;
        };
        let used = remaining_formatters
            .iter()
            .any(|f| formatter_provider(f) == Some(provider));
        if !used {
            modules.retain(|m| m != provider);
        }
    }
    if modules.is_empty() {
        deps.remove("module");
    } else {
        deps.insert("module", list_value(&modules));
    }
    data.insert("dependencies", Value::Array(deps));
    // `$this->disable()`.
    data.insert("status", Value::Bool(false));
    // preSave(): the displays sorted (default first), the cache metadata.
    if let Some(Value::Array(d)) = data.get("display") {
        let sorted = crate::save::sort_displays(d);
        data.insert("display", Value::Array(sorted));
    }
    crate::cache_metadata::add_cache_metadata(&mut data, ctx.multilingual);
    if rupal_page::config_entity::still_depends(&data, removed) {
        return None;
    }
    Some(data)
}

inventory::submit! {
    DependencyRemoval {
        config_prefix: "views.view.",
        entity_type: "view",
        type_label: "View",
        on_dependency_removal: view_on_dependency_removal,
        tags: &["config:view_list", "views_data"],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::arr;

    fn view() -> PhpArray {
        let field = |style: &str| {
            let mut settings = PhpArray::new();
            settings.insert("image_style", Value::str(style));
            Value::Array(arr(&[
                ("type", Value::str("image")),
                ("settings", Value::Array(settings)),
            ]))
        };
        let mut fields = PhpArray::new();
        fields.insert("thumbnail__target_id", field("thumbnail"));
        fields.insert("name", Value::Array(arr(&[("type", Value::str("string"))])));
        let options = arr(&[("fields", Value::Array(fields))]);
        let mut displays = PhpArray::new();
        displays.insert(
            "default",
            Value::Array(arr(&[("display_options", Value::Array(options))])),
        );
        let deps = arr(&[
            ("config", list_value(&["image.style.thumbnail".to_owned()])),
            (
                "module",
                list_value(&["image".to_owned(), "media".to_owned(), "user".to_owned()]),
            ),
        ]);
        arr(&[
            ("status", Value::Bool(true)),
            ("dependencies", Value::Array(deps)),
            ("display", Value::Array(displays)),
        ])
    }

    #[test]
    fn the_field_of_the_style_is_removed_and_the_view_disabled() {
        let out = view_on_dependency_removal(
            &view(),
            &["image.style.thumbnail".to_owned()],
            &RemovalContext::default(),
        )
        .unwrap();
        assert_eq!(out.get("status"), Some(&Value::Bool(false)));
        let fields = out
            .get("display")
            .and_then(|d| d.get("default"))
            .and_then(|d| d.get("display_options"))
            .and_then(|d| d.get("fields"))
            .and_then(Value::as_array)
            .unwrap();
        let keys: Vec<String> = fields
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        assert_eq!(keys, ["name"]);
        let deps = out.get("dependencies").unwrap();
        assert!(deps.get("config").is_none());
        assert_eq!(str_list(deps.get("module")), ["media", "user"]);
    }

    #[test]
    fn a_view_without_such_a_handler_is_not_fixed() {
        assert!(
            view_on_dependency_removal(
                &view(),
                &["image.style.medium".to_owned()],
                &RemovalContext::default(),
            )
            .is_none()
        );
    }
}
