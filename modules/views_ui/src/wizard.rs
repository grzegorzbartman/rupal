//! `ViewAddForm` (`views_ui.add`) with the `node` wizard
//! (`WizardPluginBase` + `Drupal\node\Plugin\views\wizard\Node`).
//!
//! [`build_view`] makes the view values like `instantiateView()`:
//! `buildDisplayOptions()` (the node defaults, the status and bundle
//! filters, the sort of the form, the page, feed and block options with
//! `display_options_row()`), `addDisplays()` (`setDefaultOptions()` for the
//! page, `setOverrideOptions()` with the defaultable sections for the feed
//! and the block), `mergeDefaults()` (`mergePlugin()`/`mergeHandler()` with
//! PHP's option defaults, `src/data/plugin_defaults.rs`), the cache metadata of
//! `View::addCacheMetadata()` and `View::calculateDependencies()` for the
//! plugins the node wizard uses. The config schema cast of the save gives
//! the key order and the types (`save.rs`).

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, form_err, needs_request, setup};

/// PHP's `$handler->options`/`$plugin->options` defaults of the handlers and
/// plugins of the node wizard (`tests/fixtures/plugin_defaults.php`).
fn defaults() -> &'static PhpArray {
    static D: OnceLock<PhpArray> = OnceLock::new();
    D.get_or_init(|| crate::data::plugin_defaults::PLUGIN_DEFAULTS.to_array())
}

fn default_of(kind: &str, key: &str) -> Option<PhpArray> {
    php::arr(defaults(), kind)
        .get(key)
        .and_then(Value::as_array)
        .cloned()
}

/// The submitted values of the wizard form.
#[derive(Debug, Clone, Default)]
pub struct WizardInput {
    /// `show[wizard_key]`: `node` (also when empty) or `users` (the
    /// default wizard of a site without node).
    pub wizard: String,
    /// `label`.
    pub label: String,
    /// `id`.
    pub id: String,
    /// `description`.
    pub description: String,
    /// `show[type]` (`all` or a bundle).
    pub bundle: String,
    /// `show[sort]` (`none` or `<table>-<column>:<ASC|DESC>`).
    pub sort: String,
    /// `page[...]` when `page[create]` is checked.
    pub page: Option<PageInput>,
    /// `block[...]` when `block[create]` is checked.
    pub block: Option<BlockInput>,
    /// `rest_export[path]` when `rest_export[create]` is checked (the
    /// form offers it when rest is enabled).
    pub rest_export: Option<String>,
}

/// The page part of the wizard.
#[derive(Debug, Clone, Default)]
pub struct PageInput {
    /// `page[title]`.
    pub title: String,
    /// `page[path]`.
    pub path: String,
    /// `page[style][style_plugin]`.
    pub style: String,
    /// `page[style][row_plugin]`.
    pub row: String,
    /// `page[items_per_page]` (as submitted).
    pub items_per_page: String,
    /// `page[pager]`.
    pub pager: bool,
    /// `page[link]` with `page[link_properties][title]` and `[parent]`.
    pub link: Option<(String, String)>,
    /// `page[feed]` with `page[feed_properties][path]` and `[row_plugin]`.
    pub feed: Option<(String, String)>,
}

/// The block part of the wizard.
#[derive(Debug, Clone, Default)]
pub struct BlockInput {
    /// `block[title]`.
    pub title: String,
    /// `block[style][style_plugin]`.
    pub style: String,
    /// `block[style][row_plugin]`.
    pub row: String,
    /// `block[items_per_page]`.
    pub items_per_page: String,
    /// `block[pager]`.
    pub pager: bool,
}

const ROW_OPTIONS: [&str; 5] = ["teasers", "full_posts", "titles", "titles_linked", "fields"];

/// `Users::rowStyleOptions()` (`fetchPluginNames('row', 'normal',
/// ['users_field_data'])`, sorted by title).
const USERS_ROW_OPTIONS: [&str; 2] = ["fields", "entity:user"];

/// The wizard's base table facts.
struct Base {
    table: &'static str,
    entity_type: &'static str,
    label_field: &'static str,
    perm: &'static str,
}

fn base(users: bool) -> Base {
    if users {
        Base {
            table: "users_field_data",
            entity_type: "user",
            label_field: "name",
            perm: "access user profiles",
        }
    } else {
        Base {
            table: "node_field_data",
            entity_type: "node",
            label_field: "title",
            perm: "access content",
        }
    }
}

impl WizardInput {
    /// Whether the `users` wizard (`Drupal\user\Plugin\views\wizard\Users`)
    /// makes the view.
    #[must_use]
    pub fn users(&self) -> bool {
        self.wizard == "users"
    }
}

fn typed(type_id: &str) -> Value {
    Value::Array(arr(&[("type", Value::str(type_id))]))
}

fn typed_options(type_id: &str, options: PhpArray) -> Value {
    Value::Array(arr(&[
        ("type", Value::str(type_id)),
        ("options", Value::Array(options)),
    ]))
}

/// `Node::defaultDisplayOptions()` (or `Users::`) with `WizardPluginBase`'s.
fn default_display_options(users: bool) -> PhpArray {
    let b = base(users);
    let mut o = PhpArray::new();
    o.insert(
        "access",
        typed_options("perm", arr(&[("perm", Value::str(b.perm))])),
    );
    o.insert("cache", typed_options("tag", PhpArray::new()));
    o.insert("query", typed_options("views_query", PhpArray::new()));
    o.insert("exposed_form", typed_options("basic", PhpArray::new()));
    o.insert("pager", typed_options("mini", PhpArray::new()));
    o.insert("style", typed_options("default", PhpArray::new()));
    o.insert("row", typed_options("fields", PhpArray::new()));
    let zero = Value::Int(0);
    let alter = arr(&[
        ("alter_text", zero.clone()),
        ("make_link", zero.clone()),
        ("absolute", zero.clone()),
        ("trim", zero.clone()),
        ("word_boundary", zero.clone()),
        ("ellipsis", zero.clone()),
        ("strip_tags", zero.clone()),
        ("html", zero.clone()),
    ]);
    let mut title = arr(&[
        ("id", Value::str(b.label_field)),
        ("table", Value::str(b.table)),
        ("field", Value::str(b.label_field)),
        ("entity_type", Value::str(b.entity_type)),
        ("entity_field", Value::str(b.label_field)),
        ("label", Value::str("")),
        ("alter", Value::Array(alter)),
        ("hide_empty", zero.clone()),
        ("empty_zero", zero),
    ]);
    if !users {
        title.insert(
            "settings",
            Value::Array(arr(&[("link_to_entity", Value::Int(1))])),
        );
    }
    title.insert("plugin_id", Value::str("field"));
    o.insert(
        "fields",
        Value::Array(arr(&[(b.label_field, Value::Array(title))])),
    );
    o
}

/// `WizardPluginBase::getFilters()` + `defaultDisplayFiltersUser()`.
fn default_filters(users: bool, bundle: &str) -> PhpArray {
    let b = base(users);
    let mut filters = PhpArray::new();
    filters.insert(
        "status",
        Value::Array(arr(&[
            ("value", Value::Bool(true)),
            ("table", Value::str(b.table)),
            ("field", Value::str("status")),
            ("plugin_id", Value::str("boolean")),
            ("entity_type", Value::str(b.entity_type)),
            ("entity_field", Value::str("status")),
            ("id", Value::str("status")),
            (
                "expose",
                Value::Array(arr(&[("operator", Value::Bool(false))])),
            ),
            ("group", Value::Int(1)),
        ])),
    );
    if !users && !bundle.is_empty() && bundle != "all" {
        filters.insert(
            "type",
            Value::Array(arr(&[
                ("id", Value::str("type")),
                ("table", Value::str("node_field_data")),
                ("field", Value::str("type")),
                ("value", Value::Array(arr(&[(bundle, Value::str(bundle))]))),
                ("entity_type", Value::str("node")),
                ("entity_field", Value::str("type")),
                ("plugin_id", Value::str("bundle")),
            ])),
        );
    }
    filters
}

/// `defaultDisplaySortsUser()`: the node sorts of the form (`created`:
/// `date`, `title`: `standard`).
fn default_sorts(users: bool, sort: &str) -> PhpArray {
    let b = base(users);
    let mut sorts = PhpArray::new();
    if sort.is_empty() || sort == "none" {
        return sorts;
    }
    let Some((column, order)) = sort.split_once(':') else {
        return sorts;
    };
    let (table, column) = column.split_once('-').unwrap_or((b.table, column));
    let plugin = match (table, column) {
        ("node_field_data" | "users_field_data", "created" | "changed") => "date",
        ("node_field_data", "title" | "type" | "status" | "nid" | "langcode") => "standard",
        _ => return sorts,
    };
    sorts.insert(
        column,
        Value::Array(arr(&[
            ("id", Value::str(column)),
            ("table", Value::str(table)),
            ("field", Value::str(column)),
            ("order", Value::str(order)),
            ("entity_type", Value::str(b.entity_type)),
            ("entity_field", Value::str(column)),
            ("plugin_id", Value::str(plugin)),
        ])),
    );
    sorts
}

/// `Node::display_options_row()`.
fn display_options_row(o: &mut PhpArray, row_plugin: &str) {
    match row_plugin {
        "full_posts" | "teasers" => {
            let mode = if row_plugin == "teasers" {
                "teaser"
            } else {
                "full"
            };
            o.insert(
                "row",
                typed_options("entity:node", arr(&[("view_mode", Value::str(mode))])),
            );
        }
        "titles_linked" | "titles" => {
            o.insert("row", typed("fields"));
            o.insert(
                "fields",
                Value::Array(arr(&[(
                    "title",
                    Value::Array(arr(&[
                        ("id", Value::str("title")),
                        ("table", Value::str("node_field_data")),
                        ("field", Value::str("title")),
                        (
                            "settings",
                            Value::Array(arr(&[(
                                "link_to_entity",
                                Value::Bool(row_plugin == "titles_linked"),
                            )])),
                        ),
                        ("plugin_id", Value::str("field")),
                    ])),
                )])),
            );
        }
        _ => {}
    }
}

fn row_type(users: bool, row: &str) -> &str {
    let options: &[&str] = if users {
        &USERS_ROW_OPTIONS
    } else {
        &ROW_OPTIONS
    };
    if options.contains(&row) {
        row
    } else {
        "fields"
    }
}

/// `Node::pageDisplayOptions()` (`users`: `WizardPluginBase`'s).
fn page_display_options(users: bool, page: &PageInput) -> PhpArray {
    let mut o = PhpArray::new();
    o.insert("title", Value::str(&page.title));
    o.insert("path", Value::str(&page.path));
    o.insert("style", typed(&page.style));
    o.insert("row", typed(row_type(users, &page.row)));
    let empty = page.items_per_page.trim().is_empty() || page.items_per_page.trim() == "0";
    let pager_type = if empty {
        "none"
    } else if page.pager {
        "mini"
    } else {
        "some"
    };
    o.insert(
        "pager",
        typed_options(
            pager_type,
            arr(&[("items_per_page", Value::str(&page.items_per_page))]),
        ),
    );
    if let Some((title, parent)) = &page.link {
        let (menu, parent) = parent.split_once(':').unwrap_or((parent.as_str(), ""));
        o.insert(
            "menu",
            Value::Array(arr(&[
                ("type", Value::str("normal")),
                ("title", Value::str(title)),
                ("menu_name", Value::str(menu)),
                ("parent", Value::str(parent)),
            ])),
        );
    }
    if !users {
        display_options_row(&mut o, &page.row);
    }
    o
}

/// `Node::blockDisplayOptions()` (`users`: `WizardPluginBase`'s).
fn block_display_options(users: bool, block: &BlockInput) -> PhpArray {
    let mut o = PhpArray::new();
    o.insert("title", Value::str(&block.title));
    o.insert("style", typed(&block.style));
    o.insert("row", typed(row_type(users, &block.row)));
    let empty = block.items_per_page.trim().is_empty() || block.items_per_page.trim() == "0";
    let pager_type = if block.pager {
        "full"
    } else if empty {
        "none"
    } else {
        "some"
    };
    o.insert(
        "pager",
        typed_options(
            pager_type,
            arr(&[("items_per_page", Value::str(&block.items_per_page))]),
        ),
    );
    if !users {
        display_options_row(&mut o, &block.row);
    }
    o
}

/// `pageFeedDisplayOptions()`.
fn feed_display_options(page: &PageInput, path: &str, row: &str) -> PhpArray {
    arr(&[
        ("pager", typed("some")),
        ("style", typed("rss")),
        ("row", typed(row)),
        ("path", Value::str(path)),
        ("title", Value::str(&page.title)),
        (
            "displays",
            Value::Array(arr(&[
                ("default", Value::str("default")),
                ("page_1", Value::str("page_1")),
            ])),
        ),
    ])
}

/// The options of the default display (`DisplayPluginBase::defineOptions()`
/// gives every one of these a value, so `getOption()` is set).
const DEFAULT_DISPLAY_OPTIONS: &[&str] = &[
    "title",
    "access",
    "cache",
    "query",
    "exposed_form",
    "pager",
    "style",
    "row",
    "header",
    "footer",
    "empty",
    "relationships",
    "fields",
    "sorts",
    "arguments",
    "filters",
];

/// `DisplayPluginBase::defaultableSections()` of one option.
fn section_options(option: &str) -> Vec<&str> {
    match option {
        "style" | "row" => vec!["style", "row"],
        o => vec![o],
    }
}

/// `setOverrideOptions()` of a block display (with `overrideOption()` and
/// `setOverride()`).
fn set_override_options(
    display: &mut PhpArray,
    defaults_map: &mut PhpArray,
    options: PhpArray,
    default: &PhpArray,
) {
    for (k, value) in options.iter() {
        let option = php::key_str(k);
        if !DEFAULT_DISPLAY_OPTIONS.contains(&option.as_str()) {
            display.insert(option.as_str(), value.clone());
            continue;
        }
        if default.get(option.as_str()) == Some(value) {
            continue;
        }
        for o in section_options(&option) {
            if !display.contains_key(o)
                && let Some(v) = default.get(o)
            {
                display.insert(o, v.clone());
            }
            defaults_map.insert(o, Value::Bool(false));
        }
        display.insert(option.as_str(), value.clone());
    }
}

/// `mergePlugin()` of the plugin options of a display.
fn merge_plugins(o: &mut PhpArray) {
    for kind in [
        "access",
        "cache",
        "query",
        "exposed_form",
        "pager",
        "style",
        "row",
    ] {
        let Some(Value::Array(p)) = o.get_mut(kind) else {
            continue;
        };
        let Some(Value::Array(options)) = p.get("options").cloned() else {
            continue;
        };
        let type_id = php::str_of(p, "type");
        if let Some(defaults) = default_of("plugins", &format!("{kind}:{type_id}")) {
            let mut merged = options;
            for (k, v) in defaults.iter() {
                if !merged.contains_key(k.clone()) {
                    merged.insert(k.clone(), v.clone());
                }
            }
            p.insert("options", Value::Array(merged));
        }
    }
}

/// `mergeHandler()` of the fields and sorts of a display.
fn merge_handlers(o: &mut PhpArray) {
    for (option, kind) in [("fields", "field"), ("sorts", "sort")] {
        let Some(Value::Array(handlers)) = o.get_mut(option) else {
            continue;
        };
        for (_, h) in handlers.iter_mut() {
            let Value::Array(h) = h else { continue };
            let key = format!(
                "{kind}:{}.{}",
                php::str_of(h, "table"),
                php::str_of(h, "field")
            );
            if let Some(defaults) = default_of("handlers", &key) {
                for (k, v) in defaults.iter() {
                    if !h.contains_key(k.clone()) {
                        h.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }
}

/// `View::addCacheMetadata()` for the plugins of the node wizard: the
/// language contexts of entity fields and rows, `url.query_args` of a pager
/// with links, the node grants of the `node_access` query tag and the
/// permissions of the `perm` access plugin (`Cache::mergeContexts()`
/// sorts).
fn cache_metadata(users: bool, pager_type: &str, style_type: &str) -> Value {
    let mut contexts = vec![
        "languages:language_content",
        "languages:language_interface",
        "user.permissions",
    ];
    // Serializer::getCacheContexts().
    if style_type == "serializer" {
        contexts.push("request_format");
    }
    if !users {
        contexts.push("user.node_grants:view");
    }
    if matches!(pager_type, "mini" | "full") {
        contexts.push("url.query_args");
    }
    contexts.sort_unstable();
    Value::Array(arr(&[
        ("max-age", Value::Int(-1)),
        ("contexts", list(&contexts)),
        ("tags", Value::Array(PhpArray::new())),
    ]))
}

fn display(id: &str, title: &str, plugin: &str, position: i64, options: PhpArray) -> PhpArray {
    arr(&[
        ("id", Value::str(id)),
        ("display_title", Value::str(title)),
        ("display_plugin", Value::str(plugin)),
        ("position", Value::Int(position)),
        ("display_options", Value::Array(options)),
    ])
}

/// `View::calculateDependencies()` of the node wizard's plugins: the bundle
/// of the type filter, the view modes of `entity:node` and `node_rss` rows,
/// the modules `node` (base table, fields) and `user` (`perm` access).
fn dependencies(users: bool, bundle: &str, view_modes: &[String]) -> PhpArray {
    let entity_type = base(users).entity_type;
    let mut config: Vec<String> = view_modes
        .iter()
        .map(|m| format!("core.entity_view_mode.{entity_type}.{m}"))
        .collect();
    if !users && !bundle.is_empty() && bundle != "all" {
        config.push(format!("node.type.{bundle}"));
    }
    config.sort();
    config.dedup();
    let mut deps = PhpArray::new();
    if !config.is_empty() {
        deps.insert("config", list(&config));
    }
    let modules: &[&str] = if users { &["user"] } else { &["node", "user"] };
    deps.insert("module", list(modules));
    deps
}

/// The view values that the node wizard saves (`instantiateView()` +
/// `addDisplays()` + `mergeDefaults()` + `View::preSave()`), before the
/// schema cast. `status`, `uuid` and `langcode` are added by the entity
/// create.
#[must_use]
pub fn build_view(input: &WizardInput) -> PhpArray {
    let users = input.users();
    let b = base(users);
    // buildDisplayOptions().
    let mut default = default_display_options(users);
    default.insert(
        "filters",
        Value::Array(default_filters(users, &input.bundle)),
    );
    default.insert("sorts", Value::Array(default_sorts(users, &input.sort)));
    let mut page_1 = PhpArray::new();
    let mut displays: Vec<(String, PhpArray)> = Vec::new();
    let mut view_modes: Vec<String> = Vec::new();
    // addDisplays(): the page options become the defaults
    // (setDefaultOptions()).
    let primary = input
        .page
        .as_ref()
        .map(|p| page_display_options(users, p))
        .or_else(|| {
            input
                .block
                .as_ref()
                .map(|b| block_display_options(users, b))
        });
    if let Some(options) = primary {
        for (k, v) in options.iter() {
            let option = php::key_str(k);
            if DEFAULT_DISPLAY_OPTIONS.contains(&option.as_str()) {
                default.insert(option.as_str(), v.clone());
            } else {
                page_1.insert(option.as_str(), v.clone());
            }
        }
    }
    let mut position = 0;
    if let Some(page) = &input.page {
        position += 1;
        page_1.insert("display_extenders", Value::Array(PhpArray::new()));
        displays.push((
            "page_1".into(),
            display("page_1", "Page", "page", position, page_1.clone()),
        ));
        if let Some((path, row)) = &page.feed {
            position += 1;
            let mut feed = PhpArray::new();
            for (k, v) in feed_display_options(page, path, row).iter() {
                let option = php::key_str(k);
                // Feed::defaultableSections(): style and row are never
                // defaults; the title is only stored when it differs.
                if option == "title" && default.get("title") == Some(v) {
                    continue;
                }
                feed.insert(option.as_str(), v.clone());
            }
            if row == "node_rss" {
                view_modes.push("rss".into());
            }
            feed.insert("display_extenders", Value::Array(PhpArray::new()));
            displays.push((
                "feed_1".into(),
                display("feed_1", "Feed", "feed", position, feed),
            ));
        }
    }
    if let Some(block) = &input.block {
        position += 1;
        let mut options = PhpArray::new();
        if input.page.is_some() {
            let mut defaults_map = PhpArray::new();
            set_override_options(
                &mut options,
                &mut defaults_map,
                block_display_options(users, block),
                &default,
            );
            merge_plugins(&mut options);
            merge_handlers(&mut options);
            if !defaults_map.is_empty() {
                options.insert("defaults", Value::Array(defaults_map));
            }
        }
        options.insert("display_extenders", Value::Array(PhpArray::new()));
        displays.push((
            "block_1".into(),
            display("block_1", "Block", "block", position, options),
        ));
    }
    // restExportDisplayOptions(): `path` and the `serializer` style.
    if let Some(path) = &input.rest_export {
        position += 1;
        let mut options = PhpArray::new();
        // mergePlugin() of the display's own pager (`usesPager()` FALSE:
        // `some` with PagerPluginBase's options).
        options.insert(
            "pager",
            typed_options(
                "some",
                arr(&[
                    ("offset", Value::Int(0)),
                    ("items_per_page", Value::Int(10)),
                ]),
            ),
        );
        let row = typed_options("data_entity", PhpArray::new());
        if input.page.is_none() && input.block.is_none() {
            // setDefaultOptions(): the style goes to the default display
            // (without options); the display keeps its own style and row
            // (RestExport: never defaults), merged with the plugin options.
            default.insert("style", typed("serializer"));
            options.insert(
                "style",
                typed_options(
                    "serializer",
                    arr(&[
                        ("grouping", Value::Array(PhpArray::new())),
                        ("uses_fields", Value::Bool(false)),
                        ("formats", Value::Array(PhpArray::new())),
                    ]),
                ),
            );
            options.insert("row", row);
        } else {
            // setOverrideOptions(): overrideOption('style') copies the
            // display's own style and row, then sets the style.
            options.insert("style", typed("serializer"));
            options.insert("row", row);
            options.insert(
                "defaults",
                Value::Array(arr(&[
                    ("style", Value::Bool(false)),
                    ("row", Value::Bool(false)),
                ])),
            );
        }
        options.insert("display_extenders", Value::Array(PhpArray::new()));
        options.insert("path", Value::str(path));
        displays.push((
            "rest_export_1".into(),
            display(
                "rest_export_1",
                "REST export",
                "rest_export",
                position,
                options,
            ),
        ));
    }
    // mergeDefaults() of the default display: mergeHandler() sets every
    // handler option, also the empty ones.
    for option in [
        "empty",
        "arguments",
        "relationships",
        "header",
        "footer",
        "fields",
        "sorts",
    ] {
        if !default.contains_key(option) {
            default.insert(option, Value::Array(PhpArray::new()));
        }
    }
    merge_plugins(&mut default);
    merge_handlers(&mut default);
    // alterDisplayOptions(): Table::wizardSubmit() unsets the field labels
    // of the default display when a display uses the table style; the
    // label default is then the views data title under a table style
    // (FieldPluginBase::defineOptions(), defaultFieldLabels()).
    let uses_table = |style: Option<&String>| style.is_some_and(|s| s == "table");
    if uses_table(input.page.as_ref().map(|p| &p.style))
        || uses_table(input.block.as_ref().map(|b| &b.style))
    {
        let default_is_table = php::str_of(&php::arr(&default, "style"), "type") == "table";
        if let Some(Value::Array(fields)) = default.get_mut("fields") {
            for (_, field) in fields.iter_mut() {
                if let Value::Array(field) = field {
                    let title = if default_is_table {
                        crate::summary::Labels::get()
                            .field(&php::str_of(field, "table"), &php::str_of(field, "field"))
                            .and_then(|f| f.handler("field", "title"))
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    field.insert("label", Value::str(&title));
                }
            }
        }
    }
    for row_holder in std::iter::once(&default).chain(displays.iter().map(|(_, d)| d)) {
        let options = if row_holder.contains_key("display_options") {
            php::arr(row_holder, "display_options")
        } else {
            row_holder.clone()
        };
        let row = php::arr(&options, "row");
        let row_type = php::str_of(&row, "type");
        if row_type == "entity:node" {
            let mode = php::str_of(&php::arr(&row, "options"), "view_mode");
            if mode != "full" {
                view_modes.push(mode);
            }
        } else if row_type == "entity:user" {
            // The users wizard stores no row options: `EntityRow`'s default
            // view mode `full` (`core.entity_view_mode.user.full`, shipped
            // by user) is the dependency.
            let mode = php::str_of(&php::arr(&row, "options"), "view_mode");
            view_modes.push(if mode.is_empty() { "full".into() } else { mode });
        }
    }
    let default_pager = php::str_of(&php::arr(&default, "pager"), "type");
    let default_style = php::str_of(&php::arr(&default, "style"), "type");
    let mut all = PhpArray::new();
    let mut d = display("default", "Default", "default", 0, default);
    d.insert(
        "cache_metadata",
        cache_metadata(users, &default_pager, &default_style),
    );
    all.insert("default", Value::Array(d));
    for (id, mut d) in displays {
        let options = php::arr(&d, "display_options");
        let pager = match options.get("pager") {
            Some(Value::Array(p)) => php::str_of(p, "type"),
            _ => default_pager.clone(),
        };
        let style = match options.get("style") {
            Some(Value::Array(p)) => php::str_of(p, "type"),
            _ => default_style.clone(),
        };
        d.insert("cache_metadata", cache_metadata(users, &pager, &style));
        all.insert(id.as_str(), Value::Array(d));
    }
    let mut dependencies = dependencies(users, &input.bundle, &view_modes);
    // The providers of the REST export's plugins (rest) and
    // Serializer::calculateDependencies() (serialization).
    if input.rest_export.is_some() {
        let mut modules: Vec<String> = php::arr(&dependencies, "module")
            .iter()
            .filter_map(|(_, v)| v.as_str().map(str::to_owned))
            .chain(["rest".to_owned(), "serialization".to_owned()])
            .collect();
        modules.sort();
        modules.dedup();
        dependencies.insert("module", list(&modules));
    }
    arr(&[
        ("dependencies", Value::Array(dependencies)),
        ("id", Value::str(&input.id)),
        ("label", Value::str(&input.label)),
        ("module", Value::str("views")),
        ("description", Value::str(&input.description)),
        ("tag", Value::str("")),
        ("base_table", Value::str(b.table)),
        // `instantiateView()` never sets `base_field`: every wizard saves
        // the `View` entity's default `nid`, the users wizard too.
        ("base_field", Value::str("nid")),
        ("display", Value::Array(crate::save::sort_displays(&all))),
    ])
}

/// Reads the wizard input from the submitted form values.
#[must_use]
pub fn input_from_values(values: &PhpArray) -> WizardInput {
    let sub = |k: &str| php::arr(values, k);
    let s = |a: &PhpArray, k: &str| php::str_of(a, k);
    let show = sub("show");
    let page = sub("page");
    let block = sub("block");
    let page = php::truthy(&page, "create").then(|| {
        let style = php::arr(&page, "style");
        let link_props = php::arr(&page, "link_properties");
        let feed_props = php::arr(&page, "feed_properties");
        PageInput {
            title: s(&page, "title"),
            path: s(&page, "path"),
            style: s(&style, "style_plugin"),
            row: s(&style, "row_plugin"),
            items_per_page: s(&page, "items_per_page"),
            pager: php::truthy(&page, "pager"),
            link: php::truthy(&page, "link")
                .then(|| (s(&link_props, "title"), s(&link_props, "parent"))),
            feed: php::truthy(&page, "feed")
                .then(|| (s(&feed_props, "path"), s(&feed_props, "row_plugin"))),
        }
    });
    let rest = sub("rest_export");
    let rest_export = php::truthy(&rest, "create").then(|| s(&rest, "path"));
    let block = php::truthy(&block, "create").then(|| {
        let style = php::arr(&block, "style");
        BlockInput {
            title: s(&block, "title"),
            style: s(&style, "style_plugin"),
            row: s(&style, "row_plugin"),
            items_per_page: s(&block, "items_per_page"),
            pager: php::truthy(&block, "pager"),
        }
    });
    WizardInput {
        wizard: s(&show, "wizard_key"),
        label: s(values, "label"),
        id: s(values, "id"),
        description: s(values, "description"),
        bundle: s(&show, "type"),
        sort: s(&show, "sort"),
        page,
        block,
        rest_export,
    }
}

/// `views_ui.add` (`_entity_form: view.add`).
#[plugin(Controller, id = "entity_form.view.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.view.add"),
})]
#[derive(Debug)]
pub struct ViewAddController;

impl CreatePlugin<Controller> for ViewAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let schema = crate::save::site_schema(ctx).map_err(setup)?;
            let form = ViewAddForm {
                services: request.services.clone(),
                schema,
                langcode: ctx
                    .config
                    .string("system.site", &["default_langcode"])
                    .unwrap_or_else(|| "en".into()),
                bundles: node_bundles(ctx),
                // `ViewAddForm::buildForm()`: `node` when the module exists,
                // `users` otherwise.
                users: !ctx.module_exists("node"),
                rest: ctx.module_exists("rest"),
            };
            let fctx = crate::form_context(ctx, request).await?;
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// The node types: `(id, label)` sorted by label.
fn node_bundles(ctx: &PageContext) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ctx
        .config
        .objects
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix("node.type.")
                .map(|id| (id.to_owned(), php::str_of(v, "name")))
        })
        .collect();
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

/// `ViewAddForm` with the node wizard's part of `WizardPluginBase::
/// buildForm()` (no AJAX: the wizard type stays the default one, `node`, or
/// `users` on a site without node).
#[derive(Clone)]
pub struct ViewAddForm {
    services: rupal_page::RequestServices,
    schema: Arc<rupal_config::schema::SchemaRegistry>,
    langcode: String,
    bundles: Vec<(String, String)>,
    users: bool,
    /// The rest module is enabled: the "Provide a REST export" part.
    rest: bool,
}

impl std::fmt::Debug for ViewAddForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewAddForm")
    }
}

fn options(pairs: &[(&str, &str)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, t(v, &[]));
    }
    Value::Array(a)
}

fn field(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

#[async_trait]
impl FormInterface for ViewAddForm {
    fn form_id(&self) -> String {
        "view_add_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(
            &mut form,
            "#attached",
            field(&[("library", list(&["views_ui/views_ui.admin"]))]),
        );
        set(
            &mut form,
            "#attributes",
            field(&[("class", list(&["views-admin"]))]),
        );
        let mut name = arr(&[
            ("#type", Value::str("fieldset")),
            (
                "#attributes",
                field(&[("class", list(&["fieldset-no-legend"]))]),
            ),
        ]);
        name.insert(
            "label",
            field(&[
                ("#type", Value::str("textfield")),
                ("#title", t("View name", &[])),
                ("#required", Value::Bool(true)),
                ("#size", Value::Int(32)),
                ("#default_value", Value::str("")),
                ("#maxlength", Value::Int(255)),
            ]),
        );
        name.insert(
            "id",
            field(&[
                ("#type", Value::str("machine_name")),
                ("#maxlength", Value::Int(128)),
                (
                    "#machine_name",
                    field(&[
                        ("exists", Value::str("\\Drupal\\views\\Views::getView")),
                        ("source", list(&["name", "label"])),
                    ]),
                ),
                (
                    "#description",
                    t(
                        "A unique machine-readable name for this View. It must only contain lowercase letters, numbers, and underscores.",
                        &[],
                    ),
                ),
            ]),
        );
        name.insert(
            "description_enable",
            field(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Description", &[])),
            ]),
        );
        name.insert(
            "description",
            field(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Provide description", &[])),
                ("#title_display", Value::str("invisible")),
                ("#size", Value::Int(64)),
                ("#default_value", Value::str("")),
            ]),
        );
        set(&mut form, "name", Value::Array(name));
        let mut bundles: Vec<(&str, &str)> = vec![("all", "All")];
        for (id, label) in &self.bundles {
            bundles.push((id, label));
        }
        let users = self.users;
        // The users wizard: no bundle select, `created` sorts of the
        // base table (`buildSorts()`), the row plugins of `users_field_data`.
        let (wizard, sorts, sort_default): (_, &[(&str, &str)], _) = if users {
            (
                ("users", "Users"),
                &[
                    ("none", "Unsorted"),
                    ("created:DESC", "Newest first"),
                    ("created:ASC", "Oldest first"),
                ],
                "created:DESC",
            )
        } else {
            (
                ("node", "Content"),
                &[
                    ("none", "Unsorted"),
                    ("node_field_data-created:DESC", "Newest first"),
                    ("node_field_data-created:ASC", "Oldest first"),
                    ("node_field_data-title:ASC", "Title"),
                ],
                "node_field_data-created:DESC",
            )
        };
        let mut show = arr(&[
            ("#type", Value::str("fieldset")),
            ("#tree", Value::Bool(true)),
            (
                "wizard_key",
                field(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Show", &[])),
                    ("#options", options(&[wizard])),
                    ("#default_value", Value::str(wizard.0)),
                ]),
            ),
        ]);
        if !users {
            show.insert(
                "type",
                field(&[
                    ("#type", Value::str("select")),
                    ("#title", t("of type", &[])),
                    ("#options", options(&bundles)),
                    ("#default_value", Value::str("all")),
                ]),
            );
        }
        show.insert(
            "sort",
            field(&[
                ("#type", Value::str("select")),
                ("#title", t("sorted by", &[])),
                ("#options", options(sorts)),
                ("#default_value", Value::str(sort_default)),
            ]),
        );
        let styles = options(&[
            ("grid", "Grid"),
            ("html_list", "HTML List"),
            ("grid_responsive", "Responsive Grid"),
            ("table", "Table"),
            ("default", "Unformatted list"),
        ]);
        let rows = if users {
            options(&[("fields", "Fields"), ("entity:user", "User view mode")])
        } else {
            options(&[
                ("teasers", "teasers"),
                ("full_posts", "full posts"),
                ("titles", "titles"),
                ("titles_linked", "titles (linked)"),
                ("fields", "fields"),
            ])
        };
        let (feed_rows, feed_row_default) = if users {
            (
                options(&[("rss_fields", "Fields"), ("opml_fields", "OPML fields")]),
                "rss_fields",
            )
        } else {
            (
                options(&[
                    ("node_rss", "Content"),
                    ("rss_fields", "Fields"),
                    ("opml_fields", "OPML fields"),
                ]),
                "node_rss",
            )
        };
        let style = |row_default: &str| {
            field(&[
                ("#type", Value::str("container")),
                (
                    "style_plugin",
                    field(&[
                        ("#type", Value::str("select")),
                        ("#title", t("Display format", &[])),
                        ("#options", styles.clone()),
                        ("#default_value", Value::str("default")),
                    ]),
                ),
                (
                    "row_plugin",
                    field(&[
                        ("#type", Value::str("select")),
                        ("#title", t("of", &[])),
                        ("#options", rows.clone()),
                        ("#default_value", Value::str(row_default)),
                    ]),
                ),
            ])
        };
        let page = arr(&[
            ("#type", Value::str("fieldset")),
            ("#tree", Value::Bool(true)),
            (
                "create",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Create a page", &[])),
                ]),
            ),
            (
                "title",
                field(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Page title", &[])),
                ]),
            ),
            (
                "path",
                field(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Path", &[])),
                    ("#maxlength", Value::Int(254)),
                ]),
            ),
            ("style", style(if users { "fields" } else { "teasers" })),
            (
                "items_per_page",
                field(&[
                    ("#type", Value::str("number")),
                    ("#title", t("Items to display", &[])),
                    ("#default_value", Value::Int(10)),
                    ("#min", Value::Int(0)),
                ]),
            ),
            (
                "pager",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Use a pager", &[])),
                    ("#default_value", Value::Bool(true)),
                ]),
            ),
            (
                "link",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Create a menu link", &[])),
                ]),
            ),
            (
                "link_properties",
                field(&[
                    ("#type", Value::str("container")),
                    (
                        "parent",
                        field(&[
                            ("#type", Value::str("select")),
                            ("#title", t("Parent", &[])),
                            ("#options", options(&[("admin:", "<Administration>")])),
                            ("#default_value", Value::str("admin:")),
                        ]),
                    ),
                    (
                        "title",
                        field(&[
                            ("#type", Value::str("textfield")),
                            ("#title", t("Link text", &[])),
                        ]),
                    ),
                ]),
            ),
            (
                "feed",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Include an RSS feed", &[])),
                ]),
            ),
            (
                "feed_properties",
                field(&[
                    ("#type", Value::str("container")),
                    (
                        "path",
                        field(&[
                            ("#type", Value::str("textfield")),
                            ("#title", t("Feed path", &[])),
                            ("#maxlength", Value::Int(254)),
                        ]),
                    ),
                    (
                        "row_plugin",
                        field(&[
                            ("#type", Value::str("select")),
                            ("#title", t("Feed row style", &[])),
                            ("#options", feed_rows),
                            ("#default_value", Value::str(feed_row_default)),
                        ]),
                    ),
                ]),
            ),
        ]);
        let block = arr(&[
            ("#type", Value::str("fieldset")),
            ("#tree", Value::Bool(true)),
            (
                "create",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Create a block", &[])),
                ]),
            ),
            (
                "title",
                field(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Block title", &[])),
                ]),
            ),
            (
                "style",
                style(if users { "fields" } else { "titles_linked" }),
            ),
            (
                "items_per_page",
                field(&[
                    ("#type", Value::str("number")),
                    ("#title", t("Items per block", &[])),
                    ("#default_value", Value::Int(5)),
                    ("#min", Value::Int(0)),
                ]),
            ),
            (
                "pager",
                field(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Use a pager", &[])),
                ]),
            ),
        ]);
        let mut displays = arr(&[
            ("show", Value::Array(show)),
            ("page", Value::Array(page)),
            ("block", Value::Array(block)),
        ]);
        // "Only offer the REST export settings if the module is enabled".
        if self.rest {
            displays.insert(
                "rest_export",
                field(&[
                    ("#type", Value::str("fieldset")),
                    ("#title", t("REST export settings", &[])),
                    ("#tree", Value::Bool(true)),
                    (
                        "create",
                        field(&[
                            ("#type", Value::str("checkbox")),
                            ("#title", t("Provide a REST export", &[])),
                        ]),
                    ),
                    (
                        "path",
                        field(&[
                            ("#type", Value::str("textfield")),
                            ("#title", t("REST export path", &[])),
                            ("#maxlength", Value::Int(254)),
                        ]),
                    ),
                ]),
            );
        }
        set(&mut form, "displays", Value::Array(displays));
        let actions = arr(&[
            ("#type", Value::str("actions")),
            (
                "submit",
                field(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save and edit", &[])),
                    ("#button_type", Value::str("primary")),
                ]),
            ),
            (
                "cancel",
                field(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Cancel", &[])),
                    ("#limit_validation_errors", Value::Array(PhpArray::new())),
                ]),
            ),
        ]);
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let cancel = state
            .triggering_element
            .as_ref()
            .is_some_and(|e| php::str_of(e, "#value") == "Cancel");
        if cancel {
            return Ok(());
        }
        let values = state.values.clone();
        let id = php::str_of(&values, "id");
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            state.set_error_by_name(
                "id",
                t(
                    "The machine-readable name must contain only lowercase letters, numbers, and underscores.",
                    &[],
                ),
            )?;
        } else if crate::load_view(&self.services.conn, &id)
            .await
            .map_err(form_err)?
            .is_some()
        {
            state.set_error_by_name(
                "id",
                t(
                    "The machine-readable name is already in use. It must be unique.",
                    &[],
                ),
            )?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let cancel = state
            .triggering_element
            .as_ref()
            .is_some_and(|e| php::str_of(e, "#value") == "Cancel");
        if cancel {
            state.set_redirect("entity.view.collection", PhpArray::new());
            return Ok(());
        }
        let input = input_from_values(&state.values);
        let values = build_view(&input);
        crate::save::save_view(
            &self.services.conn,
            &self.schema,
            values,
            &self.langcode,
            true,
        )
        .await
        .map_err(form_err)?;
        let _ = ctx;
        state.set_redirect(
            "entity.view.edit_form",
            arr(&[("view", Value::str(&input.id))]),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    /// `rest_export[create]` and `rest_export[path]` of the form
    /// (`restExportDisplayOptions()` reads `rest_export.path`).
    #[test]
    fn rest_export_values_make_the_input() {
        let values = arr(&[
            ("id", Value::str("v")),
            ("label", Value::str("V")),
            (
                "show",
                Value::Array(arr(&[
                    ("wizard_key", Value::str("node")),
                    ("type", Value::str("all")),
                    ("sort", Value::str("none")),
                ])),
            ),
            (
                "rest_export",
                Value::Array(arr(&[
                    ("create", Value::Int(1)),
                    ("path", Value::str("api/v")),
                ])),
            ),
        ]);
        let input = input_from_values(&values);
        assert_eq!(input.rest_export.as_deref(), Some("api/v"));
        let view = build_view(&input);
        let rest = php::arr(&php::arr(&view, "display"), "rest_export_1");
        assert_eq!(php::str_of(&rest, "display_plugin"), "rest_export");
        let mut unchecked = values.clone();
        unchecked.insert(
            "rest_export",
            Value::Array(arr(&[("create", Value::Int(0))])),
        );
        assert_eq!(input_from_values(&unchecked).rest_export, None);
    }
}
