//! The display operations of the edit page that change the display list:
//! "Add <type>" with the plugin's
//! `newDisplay()` ([`new_display`]: `Feed::newDisplay()` picks the row plugin
//! of the base table), "Duplicate as <type>" ([`duplicate_display_as`]:
//! `View::duplicateDisplayAsType()` with `filterByDefinedOptions()` of the
//! new plugin, [`defined_options`]) and the display renames and removals of
//! `ViewEditForm::submitForm()` with the displays attached to them
//! ([`apply_display_changes`]).
//!
//! Golden: `tests/display_ops_golden.rs` from `tests/fixtures/display_ops.php`.

use rupal_form::php::str_of;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::arr;
use crate::edit::add_display;

/// The display plugins whose new display Rupal adds: `newDisplay()` of
/// `DisplayPluginBase` (nothing) and of `Feed`. `entity_reference` is a
/// deferred plugin and answers 501.
pub const NEW_DISPLAY_PLUGINS: &[&str] = &["attachment", "block", "embed", "feed", "page"];

/// The options `DisplayPluginBase::defineOptions()` defines for every
/// display plugin (`true`: no `contains`), in definition order.
const BASE_OPTIONS: &[&str] = &[
    "defaults",
    "title",
    "enabled",
    "display_comment",
    "css_class",
    "display_description",
    "use_ajax",
    "hide_attachment_summary",
    "show_admin_links",
    "use_more",
    "use_more_always",
    "use_more_text",
    "link_display",
    "link_url",
    "group_by",
    "rendering_language",
    "access",
    "cache",
    "query",
    "exposed_form",
    "pager",
    "style",
    "row",
    "exposed_block",
    "header",
    "footer",
    "empty",
    "relationships",
    "fields",
    "sorts",
    "arguments",
    "filter_groups",
    "filters",
    "display_extenders",
];

/// `$display->defineOptions()` of a display plugin as a definition tree:
/// option → `true`, or the `contains` tree of the option. The same on every
/// base table (the dump of `tests/fixtures/display_ops.php`).
#[must_use]
pub fn defined_options(plugin: &str) -> PhpArray {
    let contains = |keys: &[&str]| {
        let mut c = PhpArray::new();
        for k in keys {
            c.insert(*k, Value::Bool(true));
        }
        Value::Array(c)
    };
    let mut out = PhpArray::new();
    for option in BASE_OPTIONS {
        let v = match *option {
            "access" | "cache" | "query" | "exposed_form" | "pager" | "style" | "row" => {
                contains(&["type", "options"])
            }
            "filter_groups" => contains(&["operator", "groups"]),
            _ => Value::Bool(true),
        };
        out.insert(*option, v);
    }
    let menu = [
        "type",
        "title",
        "description",
        "weight",
        "enabled",
        "menu_name",
        "parent",
        "context",
        "expanded",
    ];
    let extra: Vec<(&str, Value)> = match plugin {
        "attachment" => [
            "displays",
            "attachment_position",
            "inherit_arguments",
            "inherit_exposed_filters",
            "inherit_pager",
            "render_pager",
        ]
        .iter()
        .map(|k| (*k, Value::Bool(true)))
        .collect(),
        "block" => vec![
            ("block_description", Value::Bool(true)),
            ("block_category", Value::Bool(true)),
            ("block_hide_empty", Value::Bool(true)),
            ("allow", contains(&["items_per_page"])),
        ],
        "feed" => vec![
            ("path", Value::Bool(true)),
            ("route_name", Value::Bool(true)),
            ("displays", Value::Bool(true)),
            ("sitename_title", Value::Bool(true)),
        ],
        "page" => vec![
            ("path", Value::Bool(true)),
            ("route_name", Value::Bool(true)),
            ("menu", contains(&menu)),
            (
                "tab_options",
                contains(&["type", "title", "description", "weight"]),
            ),
        ],
        _ => Vec::new(),
    };
    for (k, v) in extra {
        out.insert(k, v);
    }
    out
}

/// `PluginBase::doFilterByDefinedOptions()`: drops the stored options the
/// plugin does not define (recursing into `contains`).
pub fn filter_by_defined_options(storage: &mut PhpArray, definition: &PhpArray) {
    let keys: Vec<ArrayKey> = storage.iter().map(|(k, _)| k.clone()).collect();
    for k in keys {
        match definition.get(k.clone()) {
            None => {
                storage.remove(k);
            }
            Some(Value::Array(contains)) => {
                if let Some(Value::Array(child)) = storage.get_mut(k) {
                    filter_by_defined_options(child, contains);
                }
            }
            Some(_) => {}
        }
    }
}

/// `$view->display[$id]['display_options']`.
fn display_options_mut<'a>(storage: &'a mut PhpArray, id: &str) -> Option<&'a mut PhpArray> {
    crate::display_form::display_options_mut(storage, id)
}

/// `ViewExecutable::newDisplay($plugin)`: `View::addDisplay()`, then the
/// plugin's `newDisplay()`; returns the new display's ID, `None` for a
/// plugin of [`NEW_DISPLAY_PLUGINS`]'s complement.
pub fn new_display(storage: &mut PhpArray, plugin: &str) -> Option<String> {
    if !NEW_DISPLAY_PLUGINS.contains(&plugin) {
        return None;
    }
    let id = add_display(storage, plugin);
    if plugin == "feed" {
        // Feed::newDisplay(): the first row plugin of the feed display type
        // for the base table (`Views::fetchPluginNames()`, by title). A new
        // display has no stored row: the option default (`rss_fields`)
        // gets the type.
        let base = vec![str_of(storage, "base_table")];
        let rows = crate::sections::fetch_plugin_names("row", Some("feed"), &base);
        if let Some((first, _)) = rows.iter().next() {
            let first = rupal_form::php::key_str(first);
            if let Some(options) = display_options_mut(storage, &id) {
                options.insert(
                    "row",
                    Value::Array(arr(&[
                        ("type", Value::str(&first)),
                        ("options", Value::Array(PhpArray::new())),
                    ])),
                );
            }
        }
    }
    Some(id)
}

/// `View::duplicateDisplayAsType($old_display_id, $new_display_type)`: a
/// new display of the type with the old display's values merged over it
/// (`NestedArray::mergeDeep()`, without its title, plugin and `new_id`),
/// then only the options the new plugin defines. `None` when the old
/// display is missing or the type is not in [`NEW_DISPLAY_PLUGINS`].
pub fn duplicate_display_as(storage: &mut PhpArray, old_id: &str, plugin: &str) -> Option<String> {
    let Some(Value::Array(displays)) = storage.get("display") else {
        return None;
    };
    let Some(Value::Array(mut duplicate)) = displays.get(old_id).cloned() else {
        return None;
    };
    let new_id = new_display(storage, plugin)?;
    duplicate.remove("display_title");
    duplicate.remove("display_plugin");
    duplicate.remove("new_id");
    let Some(Value::Array(displays)) = storage.get_mut("display") else {
        return None;
    };
    let new = match displays.get(new_id.as_str()) {
        Some(Value::Array(d)) => d.clone(),
        _ => PhpArray::new(),
    };
    let mut merged = rupal_component::nested_array::merge_deep(&[new, duplicate]);
    merged.insert("id", Value::str(&new_id));
    if let Some(Value::Array(options)) = merged.get_mut("display_options") {
        filter_by_defined_options(options, &defined_options(plugin));
    }
    displays.insert(new_id.as_str(), Value::Array(merged));
    Some(new_id)
}

/// `DisplayPluginBase::getAttachedDisplays()`: the displays whose
/// `displays` option has the key `id` (attachments, feeds).
fn attached_displays(displays: &PhpArray, id: &str) -> Vec<String> {
    displays
        .iter()
        .filter(|(_, d)| {
            d.as_array()
                .and_then(|d| d.get("display_options"))
                .and_then(Value::as_array)
                .and_then(|o| o.get("displays"))
                .and_then(Value::as_array)
                .and_then(|a| a.get(id))
                .is_some_and(|v| !matches!(v, Value::Null))
        })
        .map(|(k, _)| rupal_form::php::key_str(k))
        .collect()
}

fn attached_options_mut<'a>(displays: &'a mut PhpArray, id: &str) -> Option<&'a mut PhpArray> {
    let Some(Value::Array(d)) = displays.get_mut(id) else {
        return None;
    };
    let options = rupal_form::php::arr_mut(d, "display_options");
    Some(rupal_form::php::arr_mut(options, "displays"))
}

/// The display changes of `ViewEditForm::submitForm()` on the view's values:
/// the displays marked `deleted` are removed (and from the `displays` option
/// of the displays attached to them), a display with a `new_id` moves to
/// that ID (the displays attached to the old ID follow it). Returns the last
/// renamed display's new ID (the redirect).
pub fn apply_display_changes(values: &mut PhpArray) -> Option<String> {
    let Some(Value::Array(mut displays)) = values.get("display").cloned() else {
        return None;
    };
    let ids: Vec<String> = displays
        .iter()
        .map(|(k, _)| rupal_form::php::key_str(k))
        .collect();
    for id in &ids {
        let deleted = displays
            .get(id.as_str())
            .and_then(Value::as_array)
            .is_some_and(|d| rupal_form::php::truthy(d, "deleted"));
        if !deleted {
            continue;
        }
        for attachment in attached_displays(&displays, id) {
            if let Some(attached) = attached_options_mut(&mut displays, &attachment) {
                attached.remove(id.as_str());
            }
        }
        displays.remove(id.as_str());
    }
    let mut redirect = None;
    let ids: Vec<String> = displays
        .iter()
        .map(|(k, _)| rupal_form::php::key_str(k))
        .collect();
    for id in ids {
        let Some(Value::Array(mut d)) = displays.get(id.as_str()).cloned() else {
            continue;
        };
        let new_id = str_of(&d, "new_id");
        let has_new_id = d.contains_key("new_id");
        d.remove("new_id");
        if !new_id.is_empty() && new_id != id {
            let attachments = attached_displays(&displays, &id);
            d.insert("id", Value::str(&new_id));
            displays.remove(id.as_str());
            displays.insert(new_id.as_str(), Value::Array(d));
            for attachment in attachments {
                let attachment = if attachment == id {
                    new_id.clone()
                } else {
                    attachment
                };
                if let Some(attached) = attached_options_mut(&mut displays, &attachment) {
                    attached.remove(id.as_str());
                    attached.insert(new_id.as_str(), Value::str(&new_id));
                }
            }
            redirect = Some(new_id);
        } else if has_new_id {
            displays.insert(id.as_str(), Value::Array(d));
        }
    }
    values.insert("display", Value::Array(displays));
    redirect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(plugin: &str, id: &str, options: Value) -> Value {
        Value::Array(arr(&[
            ("display_plugin", Value::str(plugin)),
            ("id", Value::str(id)),
            ("display_options", options),
        ]))
    }

    fn displays_option(ids: &[&str]) -> Value {
        let mut a = PhpArray::new();
        for id in ids {
            a.insert(*id, Value::str(id));
        }
        Value::Array(arr(&[("displays", Value::Array(a))]))
    }

    /// `ViewEditForm::submitForm()` (read from PHP; no golden): the
    /// attachment follows the renamed page, a deleted block leaves the
    /// attachment's list.
    #[test]
    fn rename_and_delete_move_the_attachments() {
        let mut displays = PhpArray::new();
        displays.insert("default", display("default", "default", Value::Null));
        let mut page = match display("page", "page_1", Value::Array(PhpArray::new())) {
            Value::Array(a) => a,
            _ => unreachable!(),
        };
        page.insert("new_id", Value::str("page_front"));
        displays.insert("page_1", Value::Array(page));
        let mut block = match display("block", "block_1", Value::Array(PhpArray::new())) {
            Value::Array(a) => a,
            _ => unreachable!(),
        };
        block.insert("deleted", Value::Bool(true));
        displays.insert("block_1", Value::Array(block));
        displays.insert(
            "attachment_1",
            display(
                "attachment",
                "attachment_1",
                displays_option(&["block_1", "page_1"]),
            ),
        );
        let mut values = arr(&[("display", Value::Array(displays))]);
        assert_eq!(
            apply_display_changes(&mut values).as_deref(),
            Some("page_front")
        );
        let displays = values.get("display").and_then(Value::as_array).unwrap();
        let keys: Vec<String> = displays
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        assert_eq!(keys, ["default", "attachment_1", "page_front"]);
        let attached = displays
            .get("attachment_1")
            .and_then(Value::as_array)
            .and_then(|d| d.get("display_options"))
            .and_then(Value::as_array)
            .and_then(|o| o.get("displays"))
            .and_then(Value::as_array)
            .unwrap();
        let attached: Vec<String> = attached
            .iter()
            .map(|(_, v)| rupal_form::php::to_str(v))
            .collect();
        assert_eq!(attached, ["page_front"]);
        let page = displays
            .get("page_front")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(str_of(page, "id"), "page_front");
        assert!(!page.contains_key("new_id"));
    }
}
