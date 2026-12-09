//! `View::addCacheMetadata()` on save: the
//! `cache_metadata` (max-age, contexts, tags) of each display from
//! `DisplayPluginBase::calculateCacheMetadata()`, for the plugins whose
//! cacheability Rupal knows. A display with any other plugin keeps the
//! metadata it has (the values PHP calculated when it last saved the view).
//! Golden: `tests/cache_metadata_golden.rs` (every display of the standard
//! profile's views that Rupal calculates equals PHP's).

use rupal_form::php::str_of;
use rupal_php_compat::{PhpArray, Value};

use crate::arr;
use crate::summary::Display;

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// The cache contexts and max-age (`None`: permanent) a handler adds,
/// `None` for a plugin Rupal does not know.
fn handler_contexts(
    kind: &str,
    item: &PhpArray,
    multilingual: bool,
    group_by: bool,
) -> Option<(Vec<&'static str>, Option<i64>)> {
    let exposed = truthy(item.get("exposed"));
    // The aggregation handler of a `group_type`.
    let plugin = crate::handler_options::aggregation_plugin(kind, item, group_by)
        .unwrap_or_else(|| str_of(item, "plugin_id"));
    match (kind, plugin.as_str()) {
        // EntityField: the rendered language of the entity.
        ("field", "field" | "field_language") => Some((vec!["languages:language_content"], None)),
        // BulkForm: max-age 0; the translation renderer's contexts on a
        // multilingual site (not calculated).
        ("field", "node_bulk_form" | "bulk_form") if !multilingual => Some((Vec::new(), Some(0))),
        // FieldPluginBase is not a CacheableDependencyInterface.
        // the field plugins of revision 11 (none of them
        // adds cacheability of its own).
        (
            "field",
            "entity_operations" | "standard" | "custom" | "counter" | "dropbutton" | "entity_link"
            | "entity_link_edit" | "entity_link_delete" | "boolean" | "markup" | "url" | "date"
            | "numeric",
        ) => Some((Vec::new(), None)),
        // FilterPluginBase::getCacheContexts(): `url` when exposed; the node
        // status filter adds `user`.
        ("filter", "boolean" | "language" | "string" | "numeric" | "bundle" | "date") => {
            Some((if exposed { vec!["url"] } else { Vec::new() }, None))
        }
        ("filter", "node_status") => Some((
            if exposed {
                vec!["url", "user"]
            } else {
                vec!["user"]
            },
            None,
        )),
        ("sort", "standard" | "date" | "groupby_numeric") if !exposed => Some((Vec::new(), None)),
        // SortPluginBase::getCacheContexts() of an exposed sort.
        ("sort", "standard" | "date" | "groupby_numeric") => {
            Some((vec!["url.query_args:sort_by"], None))
        }
        // Random::getCacheMaxAge(): 0.
        ("sort", "random") if !exposed => Some((Vec::new(), Some(0))),
        // RelationshipPluginBase is not a CacheableDependencyInterface.
        ("relationship", "standard" | "entity_reverse" | "node_term_data") => {
            Some((Vec::new(), None))
        }
        (
            "header" | "footer" | "empty",
            "title" | "text_custom" | "node_listing_empty" | "result",
        ) => Some((Vec::new(), None)),
        _ => None,
    }
}

/// `calculateCacheMetadata()` of a display of a monolingual site merged
/// with the interface language context (sorted), or `None` when a plugin
/// is not known.
#[must_use]
pub fn calculate(storage: &PhpArray, display_id: &str) -> Option<PhpArray> {
    calculate_for(storage, display_id, false)
}

/// [`calculate()`] for a site that is multilingual or not.
#[must_use]
pub fn calculate_for(storage: &PhpArray, display_id: &str, multilingual: bool) -> Option<PhpArray> {
    let d = Display::new(storage, display_id)?;
    let mut max_age = -1i64;
    let mut contexts: Vec<&str> = vec!["languages:language_interface"];
    match d.plugin_of("access").0.as_str() {
        "none" => {}
        "perm" => contexts.push("user.permissions"),
        _ => return None,
    }
    match d.plugin_of("pager").0.as_str() {
        "full" | "mini" => contexts.push("url.query_args"),
        "some" | "none" => {}
        _ => return None,
    }
    if !matches!(d.plugin_of("cache").0.as_str(), "tag" | "none") {
        return None;
    }
    let (style, style_options) = d.plugin_of("style");
    match style.as_str() {
        "default" | "rss" | "html_list" | "grid" | "grid_responsive" => {}
        // Table::getCacheContexts(): a sortable column.
        "table" => {
            let sortable = style_options
                .get("info")
                .and_then(Value::as_array)
                .is_some_and(|info| {
                    info.iter()
                        .any(|(_, i)| i.as_array().is_some_and(|i| truthy(i.get("sortable"))))
                });
            if sortable {
                contexts.push("url.query_args");
            }
        }
        _ => return None,
    }
    if !matches!(
        d.plugin_of("row").0.as_str(),
        "entity:node" | "node_rss" | "fields"
    ) {
        return None;
    }
    // Sql::getCacheContexts() of the node_access query tag.
    let (_, query) = d.plugin_of("query");
    match str_of(storage, "base_table").as_str() {
        "node_field_data" if !truthy(query.get("disable_sql_rewrite")) => {
            contexts.push("user.node_grants:view");
        }
        "node_field_data" => {}
        _ => return None,
    }
    // ArgumentPluginBase::getCacheContexts(): `url`, then the cacheable
    // default argument plugin (the validators are not cacheable).
    for (_, item) in d.handlers("argument").iter() {
        let item = item.as_array()?;
        contexts.push("url");
        match str_of(item, "default_action").as_str() {
            "default" => match str_of(item, "default_argument_type").as_str() {
                "raw" | "node" | "query_parameter" => contexts.push("url"),
                "fixed" | "user" | "current_user" | "taxonomy_tid" => {}
                _ => return None,
            },
            // The summary action adds no context of its own (the display's
            // style plugin is asked, not the summary style).
            "summary" => {}
            _ => {}
        }
    }
    // The exposed form plugin `basic`: `url.query_args:sort_order` with an
    // exposed sort and `expose_sort_order` (the exposed
    // filters' contexts come with the filters below).
    let (exposed_form, exposed_options) = d.plugin_of("exposed_form");
    if exposed_form != "basic" {
        return None;
    }
    let expose_sort_order = exposed_options
        .get("expose_sort_order")
        .is_none_or(rupal_typed_data::php::to_bool);
    if expose_sort_order
        && d.handlers("sort")
            .iter()
            .any(|(_, s)| s.as_array().is_some_and(|s| truthy(s.get("exposed"))))
    {
        contexts.push("url.query_args:sort_order");
    }
    let mut tags: Vec<String> = Vec::new();
    let group_by = d.use_group_by();
    for kind in [
        "field",
        "sort",
        "filter",
        "relationship",
        "header",
        "footer",
        "empty",
    ] {
        for (_, item) in d.handlers(kind).iter() {
            let item = item.as_array()?;
            let (c, age) = handler_contexts(kind, item, multilingual, group_by)?;
            contexts.extend(c);
            // EntityField::getCacheTags(): the configurable field storage.
            if kind == "field"
                && crate::handler_options::aggregation_plugin(kind, item, group_by).is_none()
                && str_of(item, "plugin_id") == "field"
                && let Some(storage) = field_storage_config(&str_of(item, "table"))
            {
                tags.push(format!("config:{storage}"));
            }
            if let Some(age) = age {
                // Cache::mergeMaxAges(): the lowest, -1 (permanent) loses.
                max_age = if max_age == -1 { age } else { max_age.min(age) };
            }
        }
    }
    contexts.sort_unstable();
    contexts.dedup();
    tags.sort_unstable();
    tags.dedup();
    let mut tag_list = PhpArray::new();
    for t in tags {
        tag_list.push(Value::str(&t));
    }
    Some(arr(&[
        ("max-age", Value::Int(max_age)),
        ("contexts", rupal_form::php::list(&contexts)),
        ("tags", Value::Array(tag_list)),
    ]))
}

/// The config name of the field storage of a field table (`node__field_tags`
/// → `field.storage.node.field_tags`; revision tables too), `None` for
/// other tables.
#[must_use]
pub fn field_storage_config(table: &str) -> Option<String> {
    let (entity, field) = table.split_once("__")?;
    let entity = entity.strip_suffix("_revision").unwrap_or(entity);
    if entity.is_empty() || field.is_empty() {
        return None;
    }
    Some(format!("field.storage.{entity}.{field}"))
}

/// `View::addCacheMetadata()`: sets `cache_metadata` of each display Rupal
/// can calculate (the others keep theirs).
pub fn add_cache_metadata(values: &mut PhpArray, multilingual: bool) {
    let ids: Vec<String> = match values.get("display") {
        Some(Value::Array(d)) => d.iter().map(|(k, _)| rupal_form::php::key_str(k)).collect(),
        _ => return,
    };
    for id in ids {
        let Some(metadata) = calculate_for(values, &id, multilingual) else {
            continue;
        };
        if let Some(Value::Array(displays)) = values.get_mut("display")
            && let Some(Value::Array(display)) = displays.get_mut(id.as_str())
        {
            let target = rupal_form::php::arr_mut(display, "cache_metadata");
            for (k, v) in metadata.iter() {
                target.insert(k.clone(), v.clone());
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn field_tables_name_their_storage() {
        assert_eq!(
            field_storage_config("node__field_tags").as_deref(),
            Some("field.storage.node.field_tags")
        );
        assert_eq!(
            field_storage_config("node_revision__body").as_deref(),
            Some("field.storage.node.body")
        );
        assert_eq!(field_storage_config("node_field_data"), None);
    }

    #[test]
    fn an_exposed_sort_adds_its_query_args() {
        let sort = arr(&[
            ("plugin_id", Value::str("date")),
            ("exposed", Value::Bool(true)),
        ]);
        let (c, age) = handler_contexts("sort", &sort, false, false).unwrap();
        assert_eq!(c, vec!["url.query_args:sort_by"]);
        assert_eq!(age, None);
        // With aggregation, `max` swaps in `groupby_numeric`.
        let mut grouped = sort.clone();
        grouped.insert("group_type", Value::str("max"));
        assert!(handler_contexts("sort", &grouped, false, true).is_some());
    }
}
