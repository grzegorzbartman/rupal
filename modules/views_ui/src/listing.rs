//! `ViewListBuilder` (`entity.view.collection`, `/admin/structure/views`).

use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::Arc;

use rupal_form::php::{self, list, t};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::{arr, load_views, needs_request, route_url, setup};

/// `ViewListBuilder` (`entity_list.view`).
#[plugin(Controller, id = "entity_list.view", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.view"),
})]
#[derive(Debug)]
pub struct ViewListController;

impl CreatePlugin<Controller> for ViewListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewListController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let list = render_list(ctx, request).await?;
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&list)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}

/// The `admin` label of a display plugin (`ViewsDisplay` attribute); the
/// `default`, `attachment` and `embed` displays have none.
#[must_use]
pub fn display_admin_label(plugin: &str) -> Option<&'static str> {
    Some(match plugin {
        "page" => "Page",
        "block" => "Block",
        "feed" => "Feed",
        "entity_reference" => "Entity Reference Source",
        "rest_export" => "REST export",
        _ => return None,
    })
}

/// `DisplayPluginBase::hasPath()` (the `PathPluginBase` displays).
fn has_path(plugin: &str) -> bool {
    matches!(plugin, "page" | "feed" | "rest_export")
}

/// `PathPluginBase::getPath()`: the path option, without its last part for
/// a default tab.
#[must_use]
pub fn display_path(options: &PhpArray) -> String {
    let path = php::str_of(options, "path");
    let menu = php::arr(options, "menu");
    if php::str_of(&menu, "type") == "default tab" {
        let mut bits: Vec<&str> = path.split('/').collect();
        bits.pop();
        return bits.join("/");
    }
    path
}

/// One entry of `getDisplaysList()`: the admin label and the rendered path
/// (`None` is PHP's `FALSE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayListItem {
    /// The display plugin's admin label.
    pub display: String,
    /// The path (a link for an enabled view and a path without `%`).
    pub path: Option<String>,
}

/// PHP 8 `<=>` of two strings (numeric strings compare as numbers).
fn php_str_cmp(a: &str, b: &str) -> Ordering {
    match (php::num(a), php::num(b)) {
        (Some(x), Some(y)) if !a.trim().is_empty() && !b.trim().is_empty() => {
            x.partial_cmp(&y).unwrap_or(Ordering::Equal)
        }
        _ => a.as_bytes().cmp(b.as_bytes()),
    }
}

/// `sort($displays)`: PHP array comparison, key by key (`display`, then
/// `path`; `FALSE` against a string compares as booleans).
fn cmp_items(a: &DisplayListItem, b: &DisplayListItem) -> Ordering {
    php_str_cmp(&a.display, &b.display).then_with(|| match (&a.path, &b.path) {
        (Some(x), Some(y)) => php_str_cmp(x, y),
        (None, None) => Ordering::Equal,
        (None, Some(y)) => {
            if y.is_empty() || y == "0" {
                Ordering::Equal
            } else {
                Ordering::Less
            }
        }
        (Some(x), None) => {
            if x.is_empty() || x == "0" {
                Ordering::Equal
            } else {
                Ordering::Greater
            }
        }
    })
}

/// `ViewListBuilder::getDisplaysList()`.
#[must_use]
pub fn displays_list(view: &PhpArray) -> Vec<DisplayListItem> {
    let enabled = php::truthy(view, "status");
    let mut out = Vec::new();
    for (_, display) in php::arr(view, "display").iter() {
        let Value::Array(display) = display else {
            continue;
        };
        let plugin = php::str_of(display, "display_plugin");
        let Some(admin) = display_admin_label(&plugin) else {
            continue;
        };
        let path = has_path(&plugin).then(|| {
            let path = display_path(&php::arr(display, "display_options"));
            if enabled && !path.contains('%') {
                let text = rupal_component::html::escape(&format!("/{path}"));
                format!("<a href=\"{text}\">{text}</a>")
            } else {
                format!("/{path}")
            }
        });
        out.push(DisplayListItem {
            display: admin.to_owned(),
            path,
        });
    }
    out.sort_by(cmp_items);
    out
}

fn header_cell(label: &str, class: &str) -> Value {
    Value::Array(arr(&[
        ("data", t(label, &[])),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&[class]))])),
        ),
    ]))
}

/// `ConfigEntityBase::sort()`: weight, then the label (`strnatcasecmp`).
fn sort_views(views: &mut [PhpArray]) {
    views.sort_by(|a, b| {
        let wa = a.get("weight").and_then(Value::as_int).unwrap_or(0);
        let wb = b.get("weight").and_then(Value::as_int).unwrap_or(0);
        wa.cmp(&wb).then_with(|| {
            php::str_of(a, "label")
                .to_lowercase()
                .cmp(&php::str_of(b, "label").to_lowercase())
        })
    });
}

/// `ViewListBuilder::getDefaultOperations()` (with the parents
/// `ConfigEntityListBuilder` and `EntityListBuilder`), sorted by weight.
async fn operations(
    ctx: &PageContext,
    request: &ControllerRequest,
    view: &PhpArray,
) -> Result<PhpArray, PageError> {
    let id = php::str_of(view, "id");
    let label = php::str_of(view, "label");
    let selector = format!("views-listing-{id}");
    let mut ops: Vec<(i64, &str, PhpArray)> = Vec::new();
    let link = |title: &str, url: &rupal_routing::Url, attributes: PhpArray| {
        arr(&[
            ("title", t(title, &[])),
            ("url", rupal_theme::values::url_value(url)),
            ("attributes", Value::Array(attributes)),
        ])
    };
    let selector_attr = || arr(&[("data-drupal-selector", Value::str(&selector))]);
    ops.push((
        10,
        "edit",
        link(
            "Edit",
            &route_url("entity.view.edit_form", &[("view", &id)], &[]),
            selector_attr(),
        ),
    ));
    ops.push((
        15,
        "duplicate",
        link(
            "Duplicate",
            &route_url("entity.view.duplicate_form", &[("view", &id)], &[]),
            selector_attr(),
        ),
    ));
    let (op, weight, title) = if php::truthy(view, "status") {
        ("disable", 40, "Disable")
    } else {
        ("enable", -10, "Enable")
    };
    // RouteProcessorCsrf: the token of the route path with its parameters.
    let token = request
        .services
        .csrf
        .get(
            &*request.services.session,
            &format!("admin/structure/views/view/{id}/{op}"),
        )
        .await
        .map_err(setup)?;
    ops.push((
        weight,
        op,
        link(
            title,
            &route_url(
                &format!("entity.view.{op}"),
                &[("view", &id)],
                &[("token", &token)],
            ),
            arr(&[
                ("class", list(&["use-ajax"])),
                ("data-drupal-selector", Value::str(&selector)),
            ]),
        ),
    ));
    let mut delete_url = route_url(
        "entity.view.delete_form",
        &[("view", &id)],
        &[("destination", &ctx.request.path)],
    );
    delete_url.options.insert(
        "attributes",
        Value::Array(arr(&[(
            "aria-label",
            t("Delete @label", &[("@label", Value::str(&label))]),
        )])),
    );
    let dialog = rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
    ops.push((
        100,
        "delete",
        link(
            "Delete",
            &delete_url,
            arr(&[
                ("class", list(&["use-ajax"])),
                ("data-dialog-type", Value::str("modal")),
                ("data-dialog-options", Value::str(&dialog)),
                ("data-drupal-selector", Value::str(&selector)),
            ]),
        ),
    ));
    ops.sort_by_key(|(w, _, _)| *w);
    let mut links = PhpArray::new();
    for (w, k, mut v) in ops {
        v.insert("weight", Value::Int(w));
        links.insert(k, Value::Array(v));
    }
    Ok(links)
}

/// `ViewListBuilder::render()`.
///
/// # Errors
///
/// Database errors.
pub async fn render_list(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<PhpArray, PageError> {
    let mut views = load_views(&request.services.conn).await?;
    sort_views(&mut views);
    let mut header = PhpArray::new();
    header.insert("view_name", header_cell("View name", "views-ui-name"));
    header.insert(
        "machine_name",
        header_cell("Machine name", "views-ui-machine-name"),
    );
    header.insert(
        "description",
        header_cell("Description", "views-ui-description"),
    );
    header.insert("displays", header_cell("Displays", "views-ui-displays"));
    header.insert(
        "operations",
        header_cell("Operations", "views-ui-operations"),
    );
    let mut list_el = arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[("id", Value::str("views-entity-list"))])),
        ),
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&[
                    rupal_template::library_map::core::DRUPAL_AJAX,
                    "views_ui/views_ui.listing",
                ]),
            )])),
        ),
    ]);
    let mut search = arr(&[
        ("#type", Value::str("search")),
        ("#title", t("Filter", &[])),
        ("#title_display", Value::str("invisible")),
        ("#size", Value::Int(60)),
        (
            "#placeholder",
            t(
                "Filter by view name, machine name, description, or display path",
                &[],
            ),
        ),
        (
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&["views-filter-text"])),
                ("data-table", Value::str(".views-listing-table")),
                ("autocomplete", Value::str("off")),
                (
                    "title",
                    t(
                        "Enter a part of the view name, machine name, description, or display path to filter by.",
                        &[],
                    ),
                ),
            ])),
        ),
    ]);
    // A form element outside a form: the element info defaults only
    // (no #process, no name), like PHP.
    rupal_form::admin_elements::with_element_info(&mut search, "search", &ctx.theme);
    let filters = arr(&[
        ("#type", Value::str("container")),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["table-filter", "js-show"]))])),
        ),
        ("text", Value::Array(search)),
    ]);
    list_el.insert("filters", Value::Array(filters));
    for (status, heading, empty) in [
        ("enabled", "Enabled", "There are no enabled views."),
        ("disabled", "Disabled", "There are no disabled views."),
    ] {
        let mut rows = PhpArray::new();
        for v in views
            .iter()
            .filter(|v| php::truthy(v, "status") == (status == "enabled"))
        {
            rows.insert(
                php::str_of(v, "id").as_str(),
                Value::Array(build_row(ctx, request, v).await?),
            );
        }
        let mut table = arr(&[
            ("#theme", Value::str("views_ui_views_listing_table")),
            ("#headers", Value::Array(header.clone())),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["views-listing-table", status]))])),
            ),
        ]);
        if !rows.is_empty() {
            table.insert("#rows", Value::Array(rows));
        }
        table.insert("#empty", t(empty, &[]));
        let section = arr(&[
            (
                "heading",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!("<h2>{}</h2>", php::to_str(&t(heading, &[])))),
                )])),
            ),
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["views-list-section", status]))])),
            ),
            ("table", Value::Array(table)),
        ]);
        list_el.insert(status, Value::Array(section));
    }
    Ok(list_el)
}

/// `ViewListBuilder::buildRow()`.
async fn build_row(
    ctx: &PageContext,
    request: &ControllerRequest,
    view: &PhpArray,
) -> Result<PhpArray, PageError> {
    let plain = |s: String| {
        Value::Array(arr(&[(
            "data",
            Value::Array(arr(&[("#plain_text", Value::str(&s))])),
        )]))
    };
    let mut displays = PhpArray::new();
    for item in displays_list(view) {
        displays.push(Value::Array(arr(&[
            ("display", Value::str(&item.display)),
            (
                "path",
                item.path.map_or(Value::Bool(false), |p| {
                    rupal_render::markup::markup_value(&p)
                }),
            ),
        ])));
    }
    let operations = rupal_form::admin_elements::operations_element(
        operations(ctx, request, view).await?,
        &ctx.theme,
    );
    let mut data = PhpArray::new();
    data.insert("view_name", plain(php::str_of(view, "label")));
    data.insert("machine_name", plain(php::str_of(view, "id")));
    data.insert("description", plain(php::str_of(view, "description")));
    data.insert(
        "displays",
        Value::Array(arr(&[(
            "data",
            Value::Array(arr(&[
                ("#theme", Value::str("views_ui_view_displays_list")),
                ("#displays", Value::Array(displays)),
            ])),
        )])),
    );
    data.insert(
        "operations",
        Value::Array(arr(&[("data", Value::Array(operations))])),
    );
    let class = if php::truthy(view, "status") {
        "views-ui-list-enabled"
    } else {
        "views-ui-list-disabled"
    };
    Ok(arr(&[
        ("data", Value::Array(data)),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&[class]))])),
        ),
    ]))
}

/// `ViewsUiThemeHooks::preprocessViewsListingTable()`.
pub fn preprocess_views_listing_table(v: &mut PhpArray) {
    for key in ["headers", "rows"] {
        let Some(Value::Array(items)) = v.get_mut(key) else {
            continue;
        };
        for (_, item) in items.iter_mut() {
            if let Value::Array(item) = item {
                let attributes = php::arr(item, "#attributes");
                item.insert(
                    "attributes",
                    rupal_theme::values::attribute_value(attributes),
                );
            }
        }
    }
}

/// Registers the views_ui preprocess callbacks.
#[rupal_hook::hook(rupal_page::hooks::RenderSetup)]
pub fn render_setup(args: &mut rupal_page::hooks::RenderSetupArgs<'_>) {
    // The default label of a field under a table style (the views data
    // title), for the views renderer.
    let _ = rupal_module_views::handlers::FIELD_TITLE.set(|table, field| {
        crate::summary::Labels::get()
            .field(table, field)
            .and_then(|f| f.handler("field", "title"))
    });
    args.preprocess.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessViewsListingTable",
        |v, _| preprocess_views_listing_table(v),
    );
    args.preprocess.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessStylePluginTable",
        |v, _| crate::sections::preprocess_style_plugin_table(v),
    );
    crate::edit::register_preprocess(args.preprocess);
    crate::handler_options::register_callbacks(args.callbacks);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(plugin: &str, path: &str) -> Value {
        Value::Array(arr(&[
            ("display_plugin", Value::str(plugin)),
            (
                "display_options",
                Value::Array(arr(&[("path", Value::str(path))])),
            ),
        ]))
    }

    #[test]
    fn displays_list_sorts_like_php() {
        // views.view.files: page_1 (usage/%) and page_2 (the list).
        let view = arr(&[
            ("status", Value::Bool(true)),
            (
                "display",
                Value::Array(arr(&[
                    ("default", display("default", "")),
                    ("page_1", display("page", "admin/content/files")),
                    ("page_2", display("page", "admin/content/files/usage/%")),
                ])),
            ),
        ]);
        let list = displays_list(&view);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].path.as_deref(),
            Some("/admin/content/files/usage/%")
        );
        assert_eq!(
            list[1].path.as_deref(),
            Some("<a href=\"/admin/content/files\">/admin/content/files</a>")
        );
    }

    #[test]
    fn default_tab_path_drops_last_part() {
        let options = arr(&[
            ("path", Value::str("admin/content/node")),
            (
                "menu",
                Value::Array(arr(&[("type", Value::str("default tab"))])),
            ),
        ]);
        assert_eq!(display_path(&options), "admin/content");
    }
}
