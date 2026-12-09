//! The mapper list pages: `ConfigTranslationMapperList::render()`
//! (`config_translation.mapper_list`, every mapper with its "Translate" or
//! "List" operation) and `ConfigTranslationListController::listing()`
//! (`config_translation.entity_list`: the `config_translation_list` handler
//! of the mapper's entity type, `ConfigTranslationEntityListBuilder`,
//! `ConfigTranslationFieldListBuilder`, `ConfigTranslationBlockListBuilder`).

use std::cmp::Ordering;

use rupal_form::php::{list, t};
use rupal_menu::config_translation::{CONFIG_ENTITY_MAPPERS, ConfigEntityMapperDef};
use rupal_page::admin_list::{
    arr, config_entities, natural_case_cmp, operation, operations_cell, page, route_url,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::MAPPERS;

/// One row of the mapper list: weight, type label, operation.
struct MapperRow {
    weight: i64,
    label: String,
    op_key: &'static str,
    op: Value,
}

/// The config entity and field mappers of the enabled modules
/// (`configTranslationInfo()`).
pub fn enabled_entity_mappers(ctx: &PageContext) -> Vec<&'static ConfigEntityMapperDef> {
    CONFIG_ENTITY_MAPPERS
        .iter()
        .filter(|m| m.enabled(|module| ctx.module_exists(module)))
        .collect()
}

/// `getTypeLabel()` of an entity or field mapper (translated).
fn type_label(m: &ConfigEntityMapperDef) -> Value {
    match m.base_entity_type {
        Some(_) => t("@label fields", &[("@label", t(m.label, &[]))]),
        None => t(m.label, &[]),
    }
}

/// `ConfigTranslationMapperList::render()`.
fn mapper_list(ctx: &PageContext) -> PhpArray {
    let mut rows: Vec<MapperRow> = Vec::new();
    for m in MAPPERS {
        rows.push(MapperRow {
            weight: 20,
            label: rupal_form::php::to_str(&t(m.title, &[])),
            op_key: "translate",
            op: operation(
                t("Translate", &[]),
                &Url::from_route(
                    &format!("config_translation.item.overview.{}", m.base_route_name),
                    PhpArray::new(),
                    PhpArray::new(),
                ),
            ),
        });
    }
    for m in enabled_entity_mappers(ctx) {
        rows.push(MapperRow {
            weight: 10,
            label: rupal_form::php::to_str(&type_label(m)),
            op_key: "list",
            op: operation(
                t("List", &[]),
                &route_url(
                    "config_translation.entity_list",
                    &[("mapper_id", m.id)],
                    None,
                ),
            ),
        });
    }
    // Grouped by weight, sorted by label (`strnatcasecmp()`).
    rows.sort_by(|a, b| {
        a.weight
            .cmp(&b.weight)
            .then_with(|| natural_case_cmp(&a.label, &b.label))
    });
    let mut header = PhpArray::new();
    header.insert("Label", t("Label", &[]));
    header.insert("operations", t("Operations", &[]));
    let mut table_rows = PhpArray::new();
    for r in rows {
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&r.label));
        row.insert(
            "operations",
            operations_cell(vec![(r.op_key, r.op)], &ctx.theme),
        );
        table_rows.push(Value::Array(row));
    }
    rupal_form::admin_elements::table_element(
        header,
        table_rows,
        Value::str(""),
        PhpArray::new(),
        &ctx.theme,
    )
}

rupal_page::request_controller!(
    /// `ConfigTranslationMapperList::render()`.
    MapperListController,
    "Drupal\\config_translation\\Controller\\ConfigTranslationMapperList.render",
    |ctx, _request| {
        let mut build = mapper_list(ctx);
        build.insert("#title", t("Configuration translation", &[]));
        page(&build)
    }
);

/// A table cell `['data' => $text, 'class' => 'table-filter-text-source']`.
fn source_cell(text: &str) -> Value {
    Value::Array(arr(&[
        ("data", Value::str(text)),
        ("class", list(&["table-filter-text-source"])),
    ]))
}

/// `getPluralLabel()` of the mapper's config entity type (lower case).
fn plural_label(m: &ConfigEntityMapperDef) -> &'static str {
    match m.entity_type {
        "field_config" => "fields",
        "block" => "blocks",
        "block_content_type" => "block types",
        "comment_type" => "comment types",
        "configurable_language" => "languages",
        "date_format" => "date formats",
        "entity_form_mode" => "form modes",
        "entity_view_mode" => "view modes",
        "filter_format" => "text formats",
        "image_style" => "image styles",
        "media_type" => "media types",
        "menu" => "menus",
        "node_type" => "content types",
        "responsive_image_style" => "responsive image styles",
        "taxonomy_vocabulary" => "vocabularies",
        "user_role" => "roles",
        "view" => "views",
        "workflow" => "workflows",
        _ => "items",
    }
}

/// One row of an entity list: the sort keys and the cells.
struct EntityRow {
    keys: Vec<String>,
    cells: PhpArray,
}

/// `ConfigTranslationListController::listing()`.
async fn entity_list(
    ctx: &PageContext,
    conn: &std::sync::Arc<rupal_database::Connection>,
    m: &ConfigEntityMapperDef,
) -> Result<PhpArray, PageError> {
    let prefix = format!(
        "{}.",
        rupal_config::entity::core_config_entity_type(m.entity_type)
            .and_then(|t| t.config_prefix().ok())
            .ok_or(PageError::NotFound)?
    );
    let translate = t("Translate", &[]);
    let mut header = PhpArray::new();
    let mut rows: Vec<EntityRow> = Vec::new();
    let mut filter_placeholder = t("Enter label", &[]);
    let mut filter_description = t(
        "Enter a part of the label or description to filter by.",
        &[],
    );
    if let Some(base) = m.base_entity_type {
        // ConfigTranslationFieldListBuilder.
        let (bundle_param, bundle_config) = crate::mapper::bundle_info(base);
        let mut bundles: Vec<(String, String)> = Vec::new();
        if let Some((bundle_prefix, label_key)) = bundle_config {
            for (id, data) in config_entities(conn, bundle_prefix).await? {
                let label = data
                    .get(label_key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                bundles.push((id, label));
            }
        }
        // `displayBundle()`: the entity type has a bundle key (every type
        // with a bundle config entity type here).
        let display_bundle = bundle_config.is_some();
        let bundle_label = match base {
            "node" => "Content type",
            "taxonomy_term" => "Vocabulary",
            "block_content" => "Block type",
            "media" => "Media type",
            "comment" => "Comment type",
            _ => "Bundle",
        };
        filter_placeholder = t(
            "Enter field or @bundle",
            &[("@bundle", Value::str(&bundle_label.to_lowercase()))],
        );
        filter_description = t(
            "Enter a part of the field or @bundle to filter by.",
            &[("@bundle", Value::str(&bundle_label.to_lowercase()))],
        );
        header.insert("label", t("Field", &[]));
        if display_bundle {
            header.insert("bundle", t(bundle_label, &[]));
        }
        for (id, data) in config_entities(conn, &format!("{prefix}{base}.")).await? {
            let id = format!("{base}.{id}");
            let label = data
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let bundle = data
                .get("bundle")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let bundle_name = bundles
                .iter()
                .find(|(b, _)| *b == bundle)
                .map(|(_, l)| l.clone())
                .unwrap_or_default();
            let mut cells = PhpArray::new();
            cells.insert("label", source_cell(&label));
            if display_bundle {
                cells.insert("bundle", source_cell(&bundle_name));
            }
            let url = route_url(
                &m.overview_route_name(),
                &[
                    (bundle_param, bundle.as_str()),
                    ("field_config", id.as_str()),
                ],
                None,
            );
            cells.insert(
                "operations",
                operations_cell(
                    vec![("translate", operation(translate.clone(), &url))],
                    &ctx.theme,
                ),
            );
            rows.push(EntityRow {
                keys: vec![bundle_name, label],
                cells,
            });
        }
    } else if m.entity_type == "block" {
        // ConfigTranslationBlockListBuilder.
        filter_placeholder = t("Enter block, theme or category", &[]);
        filter_description = t(
            "Enter a part of the block, theme or category to filter by.",
            &[],
        );
        header.insert("label", t("Block", &[]));
        header.insert("theme", t("Theme", &[]));
        header.insert("category", t("Category", &[]));
        let defs = rupal_module_block::admin::plugin_definitions();
        let content = rupal_module_block::admin::content_block_definitions(conn, &ctx.modules)
            .await
            .map_err(PageError::Setup)?;
        for (id, data) in config_entities(conn, &prefix).await? {
            let label = crate::mapper::entity_label("block", &data);
            let theme = data
                .get("theme")
                .and_then(Value::as_str)
                .unwrap_or_default();
            // `ThemeHandler::listInfo()[$theme]->info['name']`: a Rupal theme's label.
            let theme_name = rupal_template::theme(theme)
                .map(|d| d.label)
                .or_else(|| rupal_extension::find(theme).map(|e| e.label()))
                .unwrap_or(theme);
            let plugin = data
                .get("plugin")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let category = defs
                .iter()
                .chain(content.iter())
                .find(|d| d.id == plugin)
                .map(|d| d.category.clone())
                .unwrap_or_default();
            let mut cells = PhpArray::new();
            cells.insert("label", source_cell(&label));
            cells.insert("theme", source_cell(theme_name));
            cells.insert("category", source_cell(&category));
            let url = Url::from_route(
                &m.overview_route_name(),
                arr(&[(m.entity_type, Value::str(&id))]),
                PhpArray::new(),
            );
            cells.insert(
                "operations",
                operations_cell(
                    vec![("translate", operation(translate.clone(), &url))],
                    &ctx.theme,
                ),
            );
            rows.push(EntityRow {
                keys: vec![theme_name.to_owned(), category, label],
                cells,
            });
        }
    } else {
        // ConfigTranslationEntityListBuilder.
        header.insert("label", t("Label", &[]));
        let mut entities = config_entities(conn, &prefix).await?;
        rupal_page::admin_list::sort_config_entities(&mut entities, "label");
        for (id, data) in entities {
            let label = crate::mapper::entity_label(m.entity_type, &data);
            let mut cells = PhpArray::new();
            cells.insert("label", source_cell(&label));
            let url = Url::from_route(
                &m.overview_route_name(),
                arr(&[(m.entity_type, Value::str(&id))]),
                PhpArray::new(),
            );
            cells.insert(
                "operations",
                operations_cell(
                    vec![("translate", operation(translate.clone(), &url))],
                    &ctx.theme,
                ),
            );
            rows.push(EntityRow {
                keys: vec![label],
                cells,
            });
        }
    }
    header.insert("operations", t("Operations", &[]));
    // `sortRows()` / `sortRowsMultiple()`.
    rows.sort_by(|a, b| {
        for (x, y) in a.keys.iter().zip(&b.keys) {
            let o = natural_case_cmp(x, y);
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
    let mut table_rows = PhpArray::new();
    for r in rows {
        table_rows.push(Value::Array(r.cells));
    }
    let mut table = rupal_form::admin_elements::table_element(
        header,
        table_rows,
        t(
            "There are no @label yet.",
            &[("@label", Value::str(plural_label(m)))],
        ),
        arr(&[("class", list(&["config-translation-entity-list"]))]),
        &ctx.theme,
    );
    table.insert("#weight", Value::Int(0));
    let mut build = PhpArray::new();
    let mut filters = arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["table-filter", "js-show"]))])),
        ),
        ("#weight", Value::Int(-10)),
    ]);
    filters.insert(
        "text",
        Value::Array(arr(&[
            ("#type", Value::str("search")),
            ("#title", t("Search", &[])),
            ("#size", Value::Int(30)),
            ("#placeholder", filter_placeholder),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("class", list(&["table-filter-text"])),
                    ("data-table", Value::str(".config-translation-entity-list")),
                    ("autocomplete", Value::str("off")),
                    ("title", filter_description),
                ])),
            ),
        ])),
    );
    build.insert("filters", Value::Array(filters));
    build.insert("table", Value::Array(table));
    build.insert(
        "#attached",
        Value::Array(arr(&[("library", list(&["system/drupal.system.modules"]))])),
    );
    build.insert("#title", type_label(m));
    Ok(build)
}

rupal_page::request_controller!(
    /// `ConfigTranslationListController::listing()`.
    EntityListController,
    "Drupal\\config_translation\\Controller\\ConfigTranslationListController.listing",
    |ctx, request| {
        let id = ctx.request.raw_parameter("mapper_id").unwrap_or_default();
        let m = enabled_entity_mappers(ctx)
            .into_iter()
            .find(|m| m.id == id)
            .ok_or(PageError::NotFound)?;
        page(&entity_list(ctx, &request.services.conn, m).await?)
    }
);
