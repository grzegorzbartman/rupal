//! `WorkflowListBuilder` (`entity.workflow.collection`,
//! `/admin/config/workflow/workflows`).

use std::borrow::Cow;

use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::t as tr;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{Workflow, arr, list, workflows};

/// A route URL with `?destination=` of the page (`getDestinationArray()`)
/// and an aria label (`EntityListBuilder::getDefaultOperations()`).
fn operation(
    ctx: &PageContext,
    route: &str,
    id: &str,
    title: &str,
    label: &str,
    delete: bool,
) -> Value {
    let mut params = PhpArray::new();
    params.insert("workflow", Value::str(id));
    let mut options = PhpArray::new();
    options.insert(
        "query",
        Value::Array(arr(&[(
            "destination",
            Value::str(&ctx.request.destination),
        )])),
    );
    let mut url = rupal_routing::Url::from_route(route, params, options);
    url.options.insert(
        "attributes",
        Value::Array(arr(&[(
            "aria-label",
            Value::str(&format!("{title} {label}")),
        )])),
    );
    let mut item = arr(&[
        ("title", tr(title, &[])),
        ("url", rupal_theme::values::url_value(&url)),
    ]);
    if delete {
        let options = rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
        item.insert(
            "attributes",
            Value::Array(arr(&[
                ("class", list(&["use-ajax"])),
                ("data-dialog-type", Value::str("modal")),
                ("data-dialog-options", Value::str(&options)),
            ])),
        );
    }
    Value::Array(item)
}

/// The operations of a workflow: edit (10) and delete (100) with
/// `administer workflows` (the admin permission of the entity type).
fn operations(ctx: &PageContext, w: &Workflow) -> PhpArray {
    let mut links = PhpArray::new();
    if ctx.account.has_permission("administer workflows") {
        links.insert(
            "edit",
            operation(
                ctx,
                "entity.workflow.edit_form",
                &w.id,
                "Edit",
                &w.label,
                false,
            ),
        );
    }
    // ConfigTranslationHooks::entityOperation() (weight 50).
    if let Some(url) = ctx.config_translation_overview_url(&format!(
        "/admin/config/workflow/workflows/manage/{}",
        w.id
    )) {
        links.insert(
            "translate",
            Value::Array(arr(&[
                ("title", tr("Translate", &[])),
                ("url", rupal_theme::values::url_value(&url)),
            ])),
        );
    }
    if ctx.account.has_permission("administer workflows") {
        links.insert(
            "delete",
            operation(
                ctx,
                "entity.workflow.delete_form",
                &w.id,
                "Delete",
                &w.label,
                true,
            ),
        );
    }
    links
}

/// `WorkflowListBuilder::render()`.
fn workflow_list(ctx: &PageContext) -> PhpArray {
    let mut header = PhpArray::new();
    header.insert("label", tr("Workflow", &[]));
    header.insert("type", tr("Type", &[]));
    header.insert("states", tr("States", &[]));
    header.insert("operations", tr("Operations", &[]));
    let mut rows = PhpArray::new();
    for w in workflows(&ctx.config) {
        let mut items = PhpArray::new();
        for s in w.states() {
            items.push(Value::str(&s.label));
        }
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&w.label));
        row.insert(
            "type",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[("#markup", Value::str(w.type_label()))])),
            )])),
        );
        row.insert(
            "states",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    (
                        "#context",
                        Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                    ),
                    ("#items", Value::Array(items)),
                ])),
            )])),
        );
        row.insert(
            "operations",
            Value::Array(arr(&[(
                "data",
                Value::Array(operations_element(operations(ctx, &w), &ctx.theme)),
            )])),
        );
        rows.insert(w.id.as_str(), Value::Array(row));
    }
    let empty = tr(
        "There are no @label yet.",
        &[("@label", Value::str("workflows"))],
    );
    let mut table = table_element(header, rows, empty, PhpArray::new(), &ctx.theme);
    table.insert("#title", tr("Workflows", &[]));
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", Value::Array(PhpArray::new())),
            ("tags", list(&["config:workflow_list"])),
        ])),
    );
    arr(&[("table", Value::Array(table))])
}

/// `entity_list.workflow` (`entity.workflow.collection`).
#[plugin(Controller, id = "entity_list.workflow", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.workflow"),
})]
#[derive(Debug)]
pub struct WorkflowListController;

impl CreatePlugin<Controller> for WorkflowListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for WorkflowListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(MainContent {
            element: rupal_render::Element::from_php(&workflow_list(ctx))?,
            title: None,
            parameters: Vec::new(),
        })
    }
}
