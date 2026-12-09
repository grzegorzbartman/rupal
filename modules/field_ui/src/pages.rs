//! The Field UI pages without a form: Manage fields
//! (`FieldConfigListBuilder`), the field type choice of Add field
//! (`FieldStorageAddController::getFieldSelectionLinks()`) and the Manage
//! display overview (`EntityViewDisplayOverviewController::overview()`).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_entity::field_type::{FIELD_TYPES, FieldTypeDescription, FieldTypeInfo};
use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, t as tr};
use rupal_module_node::node_type::operation;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{Target, arr, dialog_options, list, route_url, setup};

fn page(build: &PhpArray, title: Option<Value>) -> Result<ControllerResponse, PageError> {
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: rupal_render::Element::from_php(build)?,
        title,
        parameters: Vec::new(),
    })))
}

/// The generated path of a URL.
pub(crate) fn url_string(
    ctx: &PageContext,
    req: &ControllerRequest,
    url: &rupal_routing::Url,
) -> Result<String, PageError> {
    let host = rupal_page::form::http_host(ctx);
    rupal_routing::UrlGenerator::new(
        &req.services.routes,
        rupal_routing::UrlContext::root("http", host),
    )
    .to_string(url)
    .map(|g| g.url)
    .map_err(setup)
}

fn html_tag(tag: &str, class: &[&str], value: Value) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("html_tag")),
        ("#tag", Value::str(tag)),
        ("#value", value),
        ("#attributes", Value::Array(arr(&[("class", list(class))]))),
    ]))
}

fn container(class: &[&str], children: &[(&str, Value)]) -> Value {
    let mut c = arr(&[
        ("#type", Value::str("container")),
        ("#attributes", Value::Array(arr(&[("class", list(class))]))),
    ]);
    for (k, v) in children {
        c.insert(*k, v.clone());
    }
    Value::Array(c)
}

/// `getStorageSettingsSummary()` + `getFieldSettingsSummary()` of the core
/// field types that have one (entity reference).
fn settings_summary(ctx: &PageContext, storage: &PhpArray, field: &PhpArray) -> Vec<String> {
    let mut out = Vec::new();
    if php::str_of(storage, "type") == "entity_reference" {
        let settings = php::arr(storage, "settings");
        let target = php::str_of(&settings, "target_type");
        let (label, bundle_label, prefix) = match target.as_str() {
            "taxonomy_term" => ("Taxonomy term", "Vocabulary", "taxonomy.vocabulary."),
            "node" => ("Content", "Content type", "node.type."),
            "user" => ("User", "", ""),
            other => (other, "", ""),
        };
        out.push(format!("Reference type: {label}"));
        let handler = php::arr(&php::arr(field, "settings"), "handler_settings");
        let bundles = php::arr(&handler, "target_bundles");
        if !bundle_label.is_empty() && !bundles.is_empty() {
            let names: Vec<String> = bundles
                .iter()
                .map(|(_, b)| {
                    let id = php::to_str(b);
                    ctx.config
                        .string(&format!("{prefix}{id}"), &["name"])
                        .unwrap_or(id)
                })
                .collect();
            out.push(format!("{bundle_label}: {}", names.join(", ")));
        }
    }
    out
}

/// `FieldConfigListBuilder::render()` for a bundle.
fn field_list(ctx: &PageContext, target: &Target) -> PhpArray {
    let et = target.entity_type.as_str();
    let bundle = target.bundle.as_str();
    let mut header = PhpArray::new();
    header.insert("label", tr("Field", &[]));
    header.insert("settings_summary", tr("Field type", &[]));
    header.insert("operations", tr("Operations", &[]));
    let mut fields: Vec<(String, PhpArray)> = ctx
        .config
        .with_prefix(&format!("field.field.{et}.{bundle}."))
        .map(|(n, d)| (n.to_owned(), d.clone()))
        .collect();
    // ConfigEntityBase::sort(): weight, then label.
    fields.sort_by_key(|(_, d)| php::str_of(d, "label").to_lowercase());
    let mut rows = PhpArray::new();
    for (_, field) in fields {
        let name = php::str_of(&field, "field_name");
        let id = php::str_of(&field, "id");
        let storage = ctx
            .config
            .get(&format!("field.storage.{et}.{name}"))
            .cloned()
            .unwrap_or_default();
        let type_label = rupal_entity::field_type::field_type(&php::str_of(&storage, "type"))
            .map_or("", |t| t.label);
        let cardinality = storage
            .get("cardinality")
            .and_then(Value::as_int)
            .unwrap_or(1);
        let card_text = match cardinality {
            -1 => tr("Unlimited", &[]),
            1 => tr("Single", &[]),
            n => tr("Limited to @count", &[("@count", Value::Int(n))]),
        };
        let mut summary_items = arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["field-settings-summary-items"]))])),
            ),
        ]);
        for item in settings_summary(ctx, &storage, &field) {
            summary_items.push(html_tag(
                "div",
                &["field-ui-secondary-text"],
                Value::str(&item),
            ));
        }
        let mut label_span = arr(&[
            ("#type", Value::str("html_tag")),
            ("#tag", Value::str("span")),
            ("#plain_text", Value::str(&php::str_of(&field, "label"))),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["field-label-text"]))])),
            ),
        ]);
        let mut machine = label_span.clone();
        machine.insert("#plain_text", Value::str(&format!(" {name}")));
        machine.insert(
            "#attributes",
            Value::Array(arr(&[(
                "class",
                list(&["field-ui-secondary-text", "field-machine-name"]),
            )])),
        );
        label_span.remove("#value");
        let mut details: Vec<(&str, Value)> = vec![(
            "cardinality_pill",
            html_tag("span", &["field-ui-pill"], card_text),
        )];
        if matches!(field.get("required"), Some(Value::Bool(true))) {
            details.push((
                "required_pill",
                html_tag("span", &["field-ui-pill"], tr("Required", &[])),
            ));
        }
        let label_data = container(
            &["field-label-container"],
            &[
                (
                    "label_wrapper",
                    container(
                        &["field-label-wrapper"],
                        &[
                            ("label", Value::Array(label_span)),
                            ("machine_name", Value::Array(machine)),
                        ],
                    ),
                ),
                ("details", container(&["field-details-container"], &details)),
            ],
        );
        let settings = container(
            &["field-settings-summary-container"],
            &[
                (
                    "field_type",
                    html_tag("div", &["field-type-label"], Value::str(type_label)),
                ),
                ("summary_items", Value::Array(summary_items)),
            ],
        );
        let mut links = PhpArray::new();
        let mut edit_attrs = arr(&[
            ("title", tr("Edit field settings.", &[])),
            ("class", list(&["use-ajax"])),
            ("data-dialog-type", Value::str("modal")),
            (
                "data-dialog-options",
                Value::str(&dialog_options(Value::Int(1100))),
            ),
        ]);
        links.insert(
            "edit",
            operation(
                "Edit",
                &route_url(
                    &target.route("entity.field_config.", "_field_edit_form"),
                    &target.params(&[("field_config", &id)]),
                ),
                Some(edit_attrs.clone()),
            ),
        );
        edit_attrs.insert("title", tr("Delete field.", &[]));
        edit_attrs.insert(
            "data-dialog-options",
            Value::str(&dialog_options(Value::Int(880))),
        );
        let locked = matches!(storage.get("locked"), Some(Value::Bool(true)));
        if !locked {
            links.insert(
                "delete",
                operation(
                    "Delete",
                    &route_url(
                        &target.route("entity.field_config.", "_field_delete_form"),
                        &target.params(&[("field_config", &id)]),
                    ),
                    Some(edit_attrs),
                ),
            );
        }
        let mut data = PhpArray::new();
        data.insert("label", Value::Array(arr(&[("data", label_data)])));
        data.insert(
            "settings_summary",
            Value::Array(arr(&[
                ("data", settings),
                ("class", list(&["field-settings-summary-cell"])),
            ])),
        );
        data.insert(
            "operations",
            Value::Array(arr(&[(
                "data",
                Value::Array(operations_element(links, &ctx.theme)),
            )])),
        );
        let mut row = arr(&[
            ("id", Value::str(&rupal_component::html::get_class(&name))),
            ("data", Value::Array(data)),
        ]);
        if locked {
            row.insert("class", list(&["menu-disabled"]));
        }
        rows.insert(id.as_str(), Value::Array(row));
    }
    let mut table = table_element(
        header,
        rows,
        tr("No fields are present yet.", &[]),
        arr(&[("id", Value::str("field-overview"))]),
        &ctx.theme,
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[("tags", list(&["config:field_config_list"]))])),
    );
    arr(&[
        ("table", Value::Array(table)),
        (
            "#attached",
            Value::Array(arr(&[("library", list(&["field_ui/drupal.field_ui"]))])),
        ),
    ])
}

/// `FieldConfigListController::listing()` (`entity.node.field_ui_fields`).
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\FieldConfigListController.listing", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\field_ui\\Controller\\FieldConfigListController::listing"),
})]
#[derive(Debug)]
pub struct FieldListController;

impl CreatePlugin<Controller> for FieldListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for FieldListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        let target = Target::of(ctx)?;
        Ok(MainContent {
            element: rupal_render::Element::from_php(&field_list(ctx, &target))?,
            title: None,
            parameters: Vec::new(),
        })
    }
}

/// A field type category (`*.field_type_categories.yml`).
struct Category {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    weight: i64,
    libraries: &'static [&'static str],
}

const CATEGORIES: &[Category] = &[
    Category {
        id: "plain_text",
        label: "Plain text",
        description: "Text without markup and formatting",
        weight: -50,
        libraries: &[],
    },
    Category {
        id: "number",
        label: "Number",
        description: "Numeric value like quantity or radio frequency",
        weight: -40,
        libraries: &[],
    },
    Category {
        id: "reference",
        label: "Reference",
        description: "Reference other content",
        weight: -30,
        libraries: &[],
    },
    Category {
        id: "date_time",
        label: "Date and time",
        description: "A date and/or time value",
        weight: -10,
        libraries: &[],
    },
    Category {
        id: "file_upload",
        label: "File upload",
        description: "Upload any type of files",
        weight: -15,
        libraries: &["file/drupal.file-icon"],
    },
    Category {
        id: "selection_list",
        label: "Selection list",
        description: "Create text or number based list with predefined options",
        weight: -15,
        libraries: &["options/drupal.options-icon"],
    },
    Category {
        id: "formatted_text",
        label: "Formatted text",
        description: "Text that supports markup, with a choice of text formats",
        weight: -45,
        libraries: &["text/drupal.text-icon"],
    },
];

fn category(id: &str) -> Option<&'static Category> {
    CATEGORIES.iter().find(|c| c.id == id)
}

/// The field types of the UI (`getEntityTypeUiDefinitions()`): not `no_ui`,
/// provided by core or an enabled module.
pub(crate) fn ui_field_types(ctx: &PageContext) -> Vec<&'static FieldTypeInfo> {
    FIELD_TYPES
        .iter()
        .filter(|t| !t.no_ui)
        .filter(|t| t.provider == "core" || ctx.modules.iter().any(|m| m == t.provider))
        .collect()
}

/// The description of a field type as text.
pub(crate) fn description_lines(t: &FieldTypeInfo) -> Vec<String> {
    match t.description {
        FieldTypeDescription::None => Vec::new(),
        FieldTypeDescription::Text(s) => vec![s.to_owned()],
        FieldTypeDescription::Lines(l) => l.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// The description of a field type as `#description`: a string, or an
/// `item_list` of its lines.
pub(crate) fn description_value(t: &FieldTypeInfo) -> Value {
    match t.description {
        FieldTypeDescription::None => Value::Null,
        FieldTypeDescription::Text(s) => Value::str(s),
        FieldTypeDescription::Lines(l) => {
            let mut items = PhpArray::new();
            for line in l {
                items.push(Value::str(line));
            }
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ]))
        }
    }
}

/// One option of the field type choice: (id, label, description, weight,
/// grouped, icon class, libraries).
struct Choice {
    id: String,
    label: String,
    description: String,
    weight: i64,
    group: bool,
    icon: String,
    libraries: Vec<String>,
}

fn choices(ctx: &PageContext) -> Vec<Choice> {
    let mut types = ui_field_types(ctx);
    types.sort_by_key(|t| t.label.to_lowercase());
    let mut out: Vec<Choice> = Vec::new();
    for t in types {
        match category(t.category) {
            Some(c) => {
                if !out.iter().any(|x| x.id == c.id) {
                    out.push(Choice {
                        id: c.id.into(),
                        label: c.label.into(),
                        description: c.description.into(),
                        weight: c.weight,
                        group: true,
                        icon: format!("field-icon-{}", c.id),
                        libraries: c.libraries.iter().map(|s| (*s).to_owned()).collect(),
                    });
                }
            }
            None => out.push(Choice {
                id: t.id.into(),
                label: t.label.into(),
                description: description_lines(t).join(" "),
                weight: i64::from(t.weight),
                group: false,
                icon: format!("field-icon-{}", rupal_component::html::get_class(t.id)),
                // The fallback category `general`: link's
                // hook_field_type_category_info_alter() adds its library.
                libraries: if ctx.modules.iter().any(|m| m == "link") {
                    vec!["link/drupal.link-icon".to_owned()]
                } else {
                    Vec::new()
                },
            }),
        }
    }
    out.sort_by_key(|c| c.weight);
    out
}

fn add_links(
    ctx: &PageContext,
    req: &ControllerRequest,
    target: &Target,
) -> Result<PhpArray, PageError> {
    let mut options = PhpArray::new();
    for c in choices(ctx) {
        let mut url = route_url(
            &target.route("field_ui.field_storage_config_add_sub_", ""),
            &target.params(&[
                ("selected_field_type", &c.id),
                ("display_as_group", if c.group { "true" } else { "false" }),
            ]),
        );
        url.options.insert(
            "query",
            Value::Array(arr(&[("entity_type", Value::str(&target.entity_type))])),
        );
        let href = url_string(ctx, req, &url)?;
        let title = php::format("Add field: @type", &[("@type", Value::str(&c.label))]);
        let dialog = rupal_page::json::encode(&Value::Array(arr(&[
            ("width", Value::Int(1100)),
            ("title", Value::str(&title)),
        ])));
        let mut link = arr(&[
            ("#type", Value::str("html_tag")),
            ("#tag", Value::str("a")),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("class", list(&["field-option", "use-ajax"])),
                    ("role", Value::str("button")),
                    ("tabindex", Value::str("0")),
                    ("data-dialog-type", Value::str("modal")),
                    ("data-dialog-options", Value::str(&dialog)),
                    ("href", Value::str(&href)),
                ])),
            ),
            ("#weight", Value::Int(c.weight)),
            (
                "thumb",
                container(
                    &["field-option__thumb"],
                    &[("icon", container(&["field-option__icon", &c.icon], &[]))],
                ),
            ),
            (
                "words",
                container(
                    &["field-option__words"],
                    &[
                        (
                            "label",
                            html_tag("span", &["field-option__label"], Value::str(&c.label)),
                        ),
                        ("description", {
                            let mut d = arr(&[
                                ("#type", Value::str("container")),
                                (
                                    "#attributes",
                                    Value::Array(arr(&[(
                                        "class",
                                        list(&["field-option__description"]),
                                    )])),
                                ),
                                ("#markup", Value::str(&c.description)),
                            ]);
                            d.remove("#value");
                            Value::Array(d)
                        }),
                    ],
                ),
            ),
        ]);
        if !c.libraries.is_empty() {
            let libs: Vec<&str> = c.libraries.iter().map(String::as_str).collect();
            link.insert("#attached", Value::Array(arr(&[("library", list(&libs))])));
        }
        options.insert(c.id.as_str(), Value::Array(link));
    }
    Ok(arr(&[
        (
            "add-label",
            Value::Array(arr(&[
                ("#theme", Value::str("form_element_label")),
                ("#title", tr("Choose a type of field", &[])),
                ("#title_display", Value::str("before")),
                ("#required", Value::Bool(true)),
            ])),
        ),
        (
            "add",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", Value::str("add-field-container"))])),
                ),
                ("new_storage_type", Value::Array(options)),
            ])),
        ),
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&[
                    "field_ui/drupal.field_ui",
                    "field_ui/drupal.field_ui.manage_fields",
                    rupal_template::library_map::core::DRUPAL_DIALOG_AJAX,
                ]),
            )])),
        ),
    ]))
}

/// The page of `FieldStorageAddController::getFieldSelectionLinks()`.
pub(crate) fn add_links_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    target: &Target,
) -> Result<ControllerResponse, PageError> {
    page(&add_links(ctx, request, target)?, None)
}

/// The label of an entity type (`getLabel()`) of the reference targets.
pub(crate) fn entity_type_label(id: &str) -> String {
    match id {
        "taxonomy_term" => "Taxonomy term".to_owned(),
        "node" => "Content".to_owned(),
        "user" => "User".to_owned(),
        "block_content" => "Content block".to_owned(),
        "media" => "Media".to_owned(),
        "file" => "File".to_owned(),
        "comment" => "Comment".to_owned(),
        other => other.to_owned(),
    }
}

/// `FieldStorageAddController::getFieldSelectionLinks()`.
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\FieldStorageAddController.getFieldSelectionLinks", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\field_ui\\Controller\\FieldStorageAddController::getFieldSelectionLinks"),
})]
#[derive(Debug)]
pub struct FieldSelectionController;

impl CreatePlugin<Controller> for FieldSelectionController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for FieldSelectionController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            add_links_page(ctx, request, &target)
        })
    }
}

/// `EntityViewDisplayOverviewController::overview()`.
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\EntityViewDisplayOverviewController.overview", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\field_ui\\Controller\\EntityViewDisplayOverviewController::overview"),
})]
#[derive(Debug)]
pub struct DisplayOverviewController;

impl CreatePlugin<Controller> for DisplayOverviewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

async fn overview(
    ctx: &PageContext,
    req: &ControllerRequest,
    target: &Target,
) -> Result<PhpArray, PageError> {
    let et = target.entity_type.as_str();
    let bundle = target.bundle.as_str();
    let mode_prefix = format!("core.entity_view_mode.{et}.");
    let mut modes: Vec<(String, String)> = ctx
        .config
        .with_prefix(&mode_prefix)
        .map(|(n, d)| {
            (
                n.trim_start_matches(mode_prefix.as_str()).to_owned(),
                php::str_of(d, "label"),
            )
        })
        .collect();
    // strnatcasecmp() of the labels.
    modes.sort_by_key(|(_, l)| l.to_lowercase());
    let header = || {
        let mut h = PhpArray::new();
        h.insert("label", tr("View mode", &[]));
        h.insert("description", tr("Description", &[]));
        h.insert("operations", tr("Operations", &[]));
        h
    };
    let markup = |s: &str| Value::Array(arr(&[("#markup", Value::str(s))]));
    let op_link = |verb: &str, label: &str, url: &rupal_routing::Url| {
        let title = php::format(
            &format!("{verb} <span class=\"visually-hidden\">(@view_mode)</span>"),
            &[("@view_mode", Value::str(label))],
        );
        Value::Array(arr(&[
            ("title", rupal_render::markup::markup_value(&title)),
            ("url", rupal_theme::values::url_value(url)),
        ]))
    };
    let row = |id: &str, label: &str, links: PhpArray| {
        // Table::preRenderTable(): the row's #attributes and its cells.
        let mut data = PhpArray::new();
        data.push(Value::Array(arr(&[("data", markup(label))])));
        data.push(Value::Array(arr(&[("data", markup(""))])));
        data.push(Value::Array(arr(&[(
            "data",
            Value::Array(operations_element(links, &ctx.theme)),
        )])));
        Value::Array(arr(&[
            ("data", Value::Array(data)),
            (
                "id",
                Value::str(&format!("display-mode-{et}-{bundle}-{id}").replace('_', "-")),
            ),
        ]))
    };
    let table = || {
        table_element(
            header(),
            PhpArray::new(),
            Value::str(""),
            arr(&[("class", list(&["display-mode-overview-table"]))]),
            &ctx.theme,
        )
    };
    let add_row = |t: &mut PhpArray, key: &str, r: Value| {
        if let Some(Value::Array(rows)) = t.get_mut("#rows") {
            rows.insert(key, r);
        }
    };
    let mut enabled = table();
    let mut links = PhpArray::new();
    links.insert(
        "manage",
        op_link(
            "Manage",
            "Default",
            &route_url(
                &target.route("entity.entity_view_display.", ".default"),
                &target.params(&[]),
            ),
        ),
    );
    add_row(&mut enabled, "default", row("default", "Default", links));
    let mut disabled = table();
    let mut any_disabled = false;
    for (id, label) in &modes {
        let status = ctx
            .config
            .get(&format!("core.entity_view_display.{et}.{bundle}.{id}"))
            .is_some_and(|d| matches!(d.get("status"), Some(Value::Bool(true))));
        let operation = if status { "disable" } else { "enable" };
        let path = format!("{}/display/{id}/{operation}", target.base_path);
        let token = req
            .services
            .csrf
            .get(req.services.session.as_ref(), &path)
            .await
            .map_err(setup)?;
        let mut toggle = route_url(
            &target.route("entity.entity_view_display.", ".toggle_status"),
            &target.params(&[("view_mode_name", id), ("operation", operation)]),
        );
        toggle
            .options
            .insert("query", Value::Array(arr(&[("token", Value::str(&token))])));
        let mut links = PhpArray::new();
        if status {
            let edit = route_url(
                &target.route("entity.entity_view_display.", ".view_mode"),
                &target.params(&[("view_mode_name", id)]),
            );
            links.insert("manage", op_link("Manage", label, &edit));
            links.insert("disable", op_link("Disable", label, &toggle));
            add_row(&mut enabled, id, row(id, label, links));
        } else {
            links.insert("enable", op_link("Enable", label, &toggle));
            add_row(&mut disabled, id, row(id, label, links));
            any_disabled = true;
        }
    }
    let h2 = |text: &str| {
        Value::Array(arr(&[
            ("#type", Value::str("html_tag")),
            ("#tag", Value::str("h2")),
            ("#value", tr(text, &[])),
        ]))
    };
    let mut build = arr(&[
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&["field_ui/drupal.field_ui_display_overview"]),
            )])),
        ),
        (
            "enabled_wrapper",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("id", Value::str("enabled-display-modes-wrapper"))])),
                ),
                (
                    "heading_wrapper",
                    container(
                        &["field-ui-display-overview-heading"],
                        &[
                            ("heading", h2("Enabled view modes")),
                            (
                                "manage_view_modes",
                                Value::Array(arr(&[
                                    ("#type", Value::str("link")),
                                    ("#title", tr("Manage view modes", &[])),
                                    (
                                        "#url",
                                        rupal_theme::values::url_value(&route_url(
                                            "entity.entity_view_mode.collection",
                                            &[],
                                        )),
                                    ),
                                    (
                                        "#attributes",
                                        Value::Array(arr(&[(
                                            "class",
                                            list(&[
                                                "action-link",
                                                "action-link--small",
                                                "action-link--icon-cog",
                                            ]),
                                        )])),
                                    ),
                                ])),
                            ),
                        ],
                    ),
                ),
                ("table", Value::Array(enabled)),
            ])),
        ),
    ]);
    if any_disabled {
        build.insert(
            "disabled_wrapper",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                (
                    "#attributes",
                    Value::Array(arr(&[("id", Value::str("disabled-display-modes-wrapper"))])),
                ),
                ("heading", h2("Disabled view modes")),
                ("table", Value::Array(disabled)),
            ])),
        );
    }
    Ok(build)
}

impl HtmlController for DisplayOverviewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let target = Target::of(ctx)?;
            page(&overview(ctx, request, &target).await?, None)
        })
    }
}
