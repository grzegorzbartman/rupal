//! Node type config entity pages: `NodeTypeListBuilder`
//! (`entity.node_type.collection`), `NodeTypeForm` (`node.type_add`,
//! `entity.node_type.edit_form`) with the `menu_ui` and `field_ui` form
//! alters, and `NodeTypeDeleteConfirm` (`entity.node_type.delete_form`).
//!
//! Saving goes through `rupal_field::crud` (config entities on the cached
//! config storage): the `node.type.*` entity, the base field overrides
//! of `title`, `status`, `promote` and `sticky` that `NodeTypeForm::save()`
//! writes, and on delete the displays, fields (with their tables), base
//! field overrides and the type.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud;
use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    php::list(items)
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// The base fields of a node whose defaults `NodeTypeForm` edits:
/// `(field, label, default value of the base field)`.
const WORKFLOW: [(&str, &str, bool); 3] = [
    ("status", "Published", true),
    ("promote", "Promoted to front page", false),
    ("sticky", "Sticky at top of lists", false),
];

/// An operation link of a list builder (`#links` item).
#[must_use]
pub fn operation(title: &str, url: &rupal_routing::Url, attributes: Option<PhpArray>) -> Value {
    let mut item = arr(&[
        ("title", tr(title, &[])),
        ("url", rupal_theme::values::url_value(url)),
    ]);
    if let Some(a) = attributes {
        item.insert("attributes", Value::Array(a));
    }
    Value::Array(item)
}

fn route_url(
    route: &str,
    params: &[(&str, &str)],
    query: Option<(&str, &str)>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    let mut options = PhpArray::new();
    if let Some((k, v)) = query {
        options.insert("query", Value::Array(arr(&[(k, Value::str(v))])));
    }
    rupal_routing::Url::from_route(route, p, options)
}

fn dialog_attributes(width: Value) -> PhpArray {
    let options = rupal_page::json::encode(&Value::Array(arr(&[("width", width)])));
    arr(&[
        ("class", list(&["use-ajax"])),
        ("data-dialog-type", Value::str("modal")),
        ("data-dialog-options", Value::str(&options)),
    ])
}

/// The node types (`node.type.*` config) sorted like
/// `ConfigEntityBase::sort()` (weight, then label).
pub(crate) fn node_types(ctx: &PageContext) -> Vec<(String, PhpArray)> {
    let mut types: Vec<(String, PhpArray)> = ctx
        .config
        .objects
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix("node.type.")
                .map(|id| (id.to_owned(), v.clone()))
        })
        .collect();
    types.sort_by_key(|(_, v)| {
        v.get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase()
    });
    types
}

/// `NodeTypeListBuilder::render()`.
fn node_type_list(ctx: &PageContext) -> PhpArray {
    let mut header = PhpArray::new();
    header.insert("title", tr("Name", &[]));
    header.insert(
        "description",
        Value::Array(arr(&[
            ("data", tr("Description", &[])),
            ("class", list(&["priority-medium"])),
        ])),
    );
    header.insert("operations", tr("Operations", &[]));
    let mut rows = PhpArray::new();
    // getDestinationArray(): the current URL (with its language prefix).
    let destination = ctx.request.destination.as_str();
    for (id, t) in node_types(ctx) {
        let label = t
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mut ops: Vec<(i64, &str, Value)> = Vec::new();
        let account = &ctx.account;
        if account.has_permission("administer node fields") {
            ops.push((
                15,
                "manage-fields",
                operation(
                    "Manage fields",
                    &route_url("entity.node.field_ui_fields", &[("node_type", &id)], None),
                    None,
                ),
            ));
        }
        if account.has_permission("administer node form display") {
            ops.push((
                20,
                "manage-form-display",
                operation(
                    "Manage form display",
                    &route_url(
                        "entity.entity_form_display.node.default",
                        &[("node_type", &id)],
                        None,
                    ),
                    None,
                ),
            ));
        }
        if account.has_permission("administer node display") {
            ops.push((
                25,
                "manage-display",
                operation(
                    "Manage display",
                    &route_url(
                        "entity.entity_view_display_overview.node",
                        &[("node_type", &id)],
                        None,
                    ),
                    None,
                ),
            ));
        }
        if account.has_permission("administer content types") {
            let attrs = arr(&[("aria-label", Value::str(&format!("Edit {label}")))]);
            let mut url = route_url(
                "entity.node_type.edit_form",
                &[("node_type", &id)],
                Some(("destination", destination)),
            );
            url.options.insert("attributes", Value::Array(attrs));
            ops.push((30, "edit", operation("Edit", &url, None)));
        }
        // ConfigTranslationHooks::entityOperation() runs before the user
        // module's "Manage permissions" (both weight 50).
        if let Some(url) =
            ctx.config_translation_overview_url(&format!("/admin/structure/types/manage/{id}"))
        {
            ops.push((50, "translate", operation("Translate", &url, None)));
        }
        if account.has_permission("administer permissions") {
            ops.push((
                50,
                "manage-permissions",
                operation(
                    "Manage permissions",
                    &route_url(
                        "entity.node_type.entity_permissions_form",
                        &[("node_type", &id)],
                        None,
                    ),
                    None,
                ),
            ));
        }
        let locked = matches!(t.get("locked"), Some(Value::Bool(true)));
        if account.has_permission("administer content types") && !locked {
            let attrs = arr(&[("aria-label", Value::str(&format!("Delete {label}")))]);
            let mut url = route_url(
                "entity.node_type.delete_form",
                &[("node_type", &id)],
                Some(("destination", destination)),
            );
            url.options.insert("attributes", Value::Array(attrs));
            ops.push((
                100,
                "delete",
                operation("Delete", &url, Some(dialog_attributes(Value::Int(880)))),
            ));
        }
        ops.sort_by_key(|(w, _, _)| *w);
        let mut links = PhpArray::new();
        for (_, k, v) in ops {
            links.insert(k, v);
        }
        let description = t
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mut row = PhpArray::new();
        row.insert(
            "title",
            Value::Array(arr(&[
                ("data", Value::str(&label)),
                ("class", list(&["menu-label"])),
            ])),
        );
        row.insert(
            "description",
            Value::Array(arr(&[
                (
                    "data",
                    Value::Array(arr(&[("#markup", Value::str(&description))])),
                ),
                ("class", list(&["priority-medium"])),
            ])),
        );
        row.insert(
            "operations",
            Value::Array(arr(&[(
                "data",
                Value::Array(operations_element(links, &ctx.theme)),
            )])),
        );
        rows.insert(id.as_str(), Value::Array(row));
    }
    let empty = tr(
        "No content types available. <a href=\":link\">Add content type</a>.",
        &[(":link", Value::str("/admin/structure/types/add"))],
    );
    let mut table = table_element(header, rows, empty, PhpArray::new(), &ctx.theme);
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", Value::Array(PhpArray::new())),
            ("tags", list(&["config:node_type_list"])),
        ])),
    );
    arr(&[("table", Value::Array(table))])
}

/// `entity_list.node_type` (`entity.node_type.collection`).
#[plugin(Controller, id = "entity_list.node_type", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.node_type"),
})]
#[derive(Debug)]
pub struct NodeTypeListController;

impl CreatePlugin<Controller> for NodeTypeListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for NodeTypeListController {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        Ok(MainContent {
            element: rupal_render::Element::from_php(&node_type_list(ctx))?,
            title: None,
            parameters: Vec::new(),
        })
    }
}

/// The add or edit operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeOp {
    /// `node_type.add`.
    Add,
    /// `node_type.edit`.
    Edit,
}

/// `NodeTypeForm` with its alters.
#[derive(Clone)]
pub struct NodeTypeForm {
    op: TypeOp,
    /// The stored values (edit) or the defaults (add).
    values: PhpArray,
    /// The type has content (machine name disabled).
    has_content: bool,
    title_label: String,
    workflow_defaults: Vec<(String, bool)>,
    menus: Vec<(String, String)>,
    menu_parents: Vec<(String, String)>,
    services: RequestServices,
    langcode: String,
    uid: u64,
    request_uri: String,
    ip: String,
}

impl std::fmt::Debug for NodeTypeForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeTypeForm")
    }
}

fn str_value(a: &PhpArray, k: &str) -> String {
    a.get(k).map(php::to_str).unwrap_or_default()
}

impl NodeTypeForm {
    fn id(&self) -> String {
        str_value(&self.values, "type")
    }

    fn label(&self) -> String {
        str_value(&self.values, "name")
    }

    /// `$entity->isNew()` (the add form).
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.op == TypeOp::Add
    }

    /// The menus (`Menu::loadMultiple()`): ID and label.
    #[must_use]
    pub fn menus(&self) -> &[(String, String)] {
        &self.menus
    }

    /// The options of the default parent select (menu_ui).
    #[must_use]
    pub fn menu_parents(&self) -> &[(String, String)] {
        &self.menu_parents
    }

    /// The menu_ui third party settings: available menus and parent.
    #[must_use]
    pub fn menu_settings(&self) -> (Vec<String>, String) {
        let tps = match self.values.get("third_party_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let menu = php::arr(&tps, "menu_ui");
        let available: Vec<String> = match menu.get("available_menus") {
            Some(Value::Array(a)) => a.iter().map(|(_, v)| php::to_str(v)).collect(),
            // getThirdPartySetting('menu_ui', 'available_menus', ['main']).
            _ => vec!["main".into()],
        };
        let parent = menu
            .get("parent")
            .map(php::to_str)
            .unwrap_or_else(|| "main:".into());
        (available, parent)
    }

    fn form(&self, mut form: PhpArray) -> PhpArray {
        let title = match self.op {
            TypeOp::Add => tr("Add content type", &[]),
            TypeOp::Edit => tr(
                "Edit %label content type",
                &[("%label", Value::str(&self.label()))],
            ),
        };
        set(&mut form, "#title", title);
        set(
            &mut form,
            "name",
            Value::Array(arr(&[
                ("#title", tr("Name", &[])),
                ("#type", Value::str("textfield")),
                ("#default_value", Value::str(&self.label())),
                (
                    "#description",
                    tr(
                        "The human-readable name for this content type, displayed on the <em>Content types</em> page.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
                ("#size", Value::Int(30)),
            ])),
        );
        let mut type_el = arr(&[
            ("#type", Value::str("machine_name")),
            ("#default_value", Value::str(&self.id())),
            ("#maxlength", Value::Int(32)),
            ("#disabled", Value::Bool(false)),
            (
                "#machine_name",
                Value::Array(arr(&[
                    ("exists", list(&["Drupal\\node\\Entity\\NodeType", "load"])),
                    ("source", list(&["name"])),
                ])),
            ),
            (
                "#description",
                tr(
                    "Unique machine-readable name: lowercase letters, numbers, and underscores only.",
                    &[],
                ),
            ),
        ]);
        // protectBundleIdElement(): no machine name change with content.
        if self.op == TypeOp::Edit && self.has_content {
            type_el.insert("#disabled", Value::Bool(true));
        }
        set(&mut form, "type", Value::Array(type_el));
        let description = self
            .values
            .get("description")
            .map(php::to_str)
            .unwrap_or_default();
        set(
            &mut form,
            "description",
            Value::Array(arr(&[
                ("#title", tr("Description", &[])),
                ("#type", Value::str("textarea")),
                ("#default_value", Value::str(&description)),
                (
                    "#description",
                    tr("Displays on the <em>Content types</em> page.", &[]),
                ),
            ])),
        );
        set(
            &mut form,
            "additional_settings",
            Value::Array(arr(&[
                ("#type", Value::str("vertical_tabs")),
                (
                    "#attached",
                    Value::Array(arr(&[("library", list(&["node/drupal.content_types"]))])),
                ),
            ])),
        );
        let preview = self
            .values
            .get("preview_mode")
            .and_then(Value::as_int)
            .unwrap_or(1);
        let help = self.values.get("help").map(php::to_str).unwrap_or_default();
        let mut preview_options = PhpArray::new();
        preview_options.insert(0, tr("Disabled", &[]));
        preview_options.insert(1, tr("Optional", &[]));
        preview_options.insert(2, tr("Required", &[]));
        set(
            &mut form,
            "submission",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Submission form settings", &[])),
                ("#group", Value::str("additional_settings")),
                ("#open", Value::Bool(true)),
                (
                    "title_label",
                    Value::Array(arr(&[
                        ("#title", tr("Title field label", &[])),
                        ("#type", Value::str("textfield")),
                        ("#default_value", Value::str(&self.title_label)),
                        ("#required", Value::Bool(true)),
                    ])),
                ),
                (
                    "preview_mode",
                    Value::Array(arr(&[
                        ("#type", Value::str("radios")),
                        ("#title", tr("Preview before submitting", &[])),
                        ("#default_value", Value::Int(preview)),
                        ("#options", Value::Array(preview_options)),
                    ])),
                ),
                (
                    "help",
                    Value::Array(arr(&[
                        ("#type", Value::str("textarea")),
                        ("#title", tr("Explanation or submission guidelines", &[])),
                        ("#default_value", Value::str(&help)),
                        (
                            "#description",
                            tr(
                                "This text will be displayed at the top of the page when creating or editing content of this type.",
                                &[],
                            ),
                        ),
                    ])),
                ),
            ])),
        );
        let new_revision = !matches!(self.values.get("new_revision"), Some(Value::Bool(false)));
        let mut defaults = PhpArray::new();
        for (k, v) in &self.workflow_defaults {
            if *v {
                defaults.insert(k.as_str(), Value::str(k));
            }
        }
        if new_revision {
            defaults.insert("revision", Value::str("revision"));
        }
        let mut options = PhpArray::new();
        options.insert("status", tr("Published", &[]));
        options.insert("promote", tr("Promoted", &[]));
        options.insert("sticky", tr("Sticky at top of lists", &[]));
        options.insert("revision", tr("Create new revision", &[]));
        set(
            &mut form,
            "workflow",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Publishing options", &[])),
                ("#group", Value::str("additional_settings")),
                (
                    "options",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkboxes")),
                        ("#title", tr("Default options", &[])),
                        ("#default_value", Value::Array(defaults)),
                        ("#options", Value::Array(options)),
                        (
                            "#description",
                            tr(
                                "Users with sufficient access rights will be able to override these options.",
                                &[],
                            ),
                        ),
                    ])),
                ),
            ])),
        );
        let submitted = !matches!(
            self.values.get("display_submitted"),
            Some(Value::Bool(false))
        );
        set(
            &mut form,
            "display",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Display settings", &[])),
                ("#group", Value::str("additional_settings")),
                (
                    "display_submitted",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", tr("Display author and date information", &[])),
                        ("#default_value", Value::Bool(submitted)),
                        (
                            "#description",
                            tr("Author username and publish date will be displayed.", &[]),
                        ),
                    ])),
                ),
            ])),
        );
        form
    }

    fn actions(&self) -> PhpArray {
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
            ])),
        );
        if self.op == TypeOp::Edit {
            let url = route_url(
                "entity.node_type.delete_form",
                &[("node_type", &self.id())],
                None,
            );
            let mut attrs = dialog_attributes(Value::Int(880));
            attrs.insert(
                "class",
                list(&[
                    "use-ajax",
                    "action-link",
                    "action-link--danger",
                    "action-link--icon-trash",
                ]),
            );
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", tr("Delete", &[])),
                    (
                        "#access",
                        Value::Bool(!matches!(
                            self.values.get("locked"),
                            Some(Value::Bool(true))
                        )),
                    ),
                    ("#attributes", Value::Array(attrs)),
                    ("#url", rupal_theme::values::url_value(&url)),
                    ("#weight", Value::Int(10)),
                ])),
            );
        }
        actions
    }

    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let id = if self.op == TypeOp::Edit && self.has_content {
            self.id()
        } else {
            value("type").trim().to_owned()
        };
        let name = value("name").trim().to_owned();
        let options = match state.get_value("options") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let checked = |k: &str| {
            options
                .get(k)
                .is_some_and(|v| !php::to_str(v).is_empty() && php::to_str(v) != "0")
        };
        let description = value("description");
        let help = value("help");
        // ContentEntityForm::buildEntity() + menu_ui's entity builder.
        let mut menus = PhpArray::new();
        if let Some(Value::Array(m)) = state.get_value("menu_options") {
            for (_, v) in m.iter() {
                let s = php::to_str(v);
                if !s.is_empty() && s != "0" {
                    menus.push(Value::str(&s));
                }
            }
        }
        let mut values = self.values.clone();
        values.insert("name", Value::str(&name));
        values.insert("type", Value::str(&id));
        values.insert(
            "description",
            if description.trim().is_empty() {
                Value::Null
            } else {
                Value::str(&description)
            },
        );
        values.insert(
            "help",
            if help.trim().is_empty() {
                Value::Null
            } else {
                Value::str(&help)
            },
        );
        values.insert("new_revision", Value::Bool(checked("revision")));
        values.insert(
            "preview_mode",
            Value::Int(value("preview_mode").parse::<i64>().unwrap_or(1)),
        );
        values.insert(
            "display_submitted",
            Value::Bool(
                !value("display_submitted").is_empty() && value("display_submitted") != "0",
            ),
        );
        values.insert(
            "third_party_settings",
            Value::Array(arr(&[(
                "menu_ui",
                Value::Array(arr(&[
                    ("available_menus", Value::Array(menus)),
                    ("parent", Value::str(&value("menu_parent"))),
                ])),
            )])),
        );
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        let is_new = self.op == TypeOp::Add;
        crud::save_config_entity(conn, "node_type", values, &self.langcode, is_new)
            .await
            .map_err(form_err)?;
        let args = [("%name", Value::str(&name))];
        if is_new {
            ctx.messenger.add_message(
                tr("The content type %name has been added.", &args),
                "status",
            );
            self.log(
                "Added content type %name.",
                &[("%name", name.clone())],
                "<a href=\"/admin/structure/types\">View</a>",
            )
            .await;
        } else {
            ctx.messenger.add_message(
                tr("The content type %name has been updated.", &args),
                "status",
            );
        }
        // The title label and the workflow defaults as base field overrides.
        let title_label = value("title_label");
        if title_label != self.title_label {
            self.save_override(
                &id,
                "title",
                "string",
                &title_label,
                Value::Array(PhpArray::new()),
            )
            .await?;
        }
        for (field, label, base) in WORKFLOW {
            let current = self
                .workflow_defaults
                .iter()
                .find(|(k, _)| k == field)
                .map_or(base, |(_, v)| *v);
            let wanted = checked(field);
            if current != wanted {
                let mut item = PhpArray::new();
                item.push(Value::Array(arr(&[(
                    "value",
                    Value::Int(i64::from(wanted)),
                )])));
                self.save_override(&id, field, "boolean", label, Value::Array(item))
                    .await?;
            }
        }
        let mut tags = vec!["config:node_type_list", "entity_field_info", "views_data"];
        if is_new {
            tags.push("entity_bundles");
            tags.push("node_view");
        }
        crud::invalidate(conn, &tags).await.map_err(form_err)?;
        let target = if state
            .triggering_element
            .as_ref()
            .and_then(|t| php::get(t, "#parents"))
            .and_then(|p| match p {
                Value::Array(a) => a.iter().next().map(|(_, v)| php::to_str(v)),
                _ => None,
            })
            .as_deref()
            == Some("save_continue")
        {
            ("entity.node.field_ui_fields", true)
        } else {
            ("entity.node_type.collection", false)
        };
        let mut params = PhpArray::new();
        if target.1 {
            params.insert("node_type", Value::str(&id));
        }
        state.set_redirect(target.0, params);
        Ok(())
    }

    /// `BaseFieldDefinition::getConfig($bundle)->set...()->save()`.
    async fn save_override(
        &self,
        bundle: &str,
        field: &str,
        field_type: &str,
        label: &str,
        default_value: Value,
    ) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let name = format!("core.base_field_override.node.{bundle}.{field}");
        let existing = crud::read_config(conn, &name).await.map_err(form_err)?;
        let mut values = match existing.clone() {
            Some(v) => v,
            None => {
                let settings = if field_type == "boolean" {
                    arr(&[
                        ("on_label", Value::str("On")),
                        ("off_label", Value::str("Off")),
                    ])
                } else {
                    PhpArray::new()
                };
                let label = if field == "title" {
                    "Title".to_owned()
                } else {
                    label.to_owned()
                };
                arr(&[
                    (
                        "dependencies",
                        Value::Array(arr(&[("config", list(&[&format!("node.type.{bundle}")]))])),
                    ),
                    ("id", Value::str(&format!("node.{bundle}.{field}"))),
                    ("field_name", Value::str(field)),
                    ("entity_type", Value::str("node")),
                    ("bundle", Value::str(bundle)),
                    ("label", Value::str(&label)),
                    ("description", Value::str("")),
                    ("required", Value::Bool(field == "title")),
                    ("translatable", Value::Bool(true)),
                    ("default_value", Value::Array(PhpArray::new())),
                    ("default_value_callback", Value::str("")),
                    ("settings", Value::Array(settings)),
                    ("field_type", Value::str(field_type)),
                ])
            }
        };
        if field == "title" {
            values.insert("label", Value::str(label));
        } else {
            values.insert("default_value", default_value);
        }
        crud::save_config_entity(
            conn,
            "base_field_override",
            values,
            &self.langcode,
            existing.is_none(),
        )
        .await
        .map_err(form_err)?;
        Ok(())
    }

    async fn log(&self, message: &str, placeholders: &[(&str, String)], link: &str) {
        log_node(
            &self.services,
            self.uid,
            &self.request_uri,
            &self.ip,
            message,
            placeholders,
            link,
        )
        .await;
    }
}

/// A `node` channel `notice` in `watchdog`.
async fn log_node(
    services: &RequestServices,
    uid: u64,
    request_uri: &str,
    ip: &str,
    message: &str,
    placeholders: &[(&str, String)],
    link: &str,
) {
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    log_node_at(
        services,
        (uid, request_uri, ip),
        rupal_logger::RfcLogLevel::Notice,
        message,
        &vars,
        link,
    )
    .await;
}

/// A `node` channel entry at a log level, with typed placeholder values.
/// `who`: the user ID, the request URI without the scheme, the client IP.
async fn log_node_at(
    services: &RequestServices,
    who: (u64, &str, &str),
    level: rupal_logger::RfcLogLevel,
    message: &str,
    vars: &[(String, rupal_logger::LogValue)],
    link: &str,
) {
    let (uid, request_uri, ip) = who;
    let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
    let meta = rupal_logger::LogMeta {
        channel: "node".into(),
        link: link.into(),
        uid: i64::try_from(uid).unwrap_or(0),
        request_uri: format!("http://{request_uri}"),
        referer: String::new(),
        ip: ip.into(),
        timestamp: services.time.request_time(),
    };
    let _ = log.log(level, message, vars, &meta).await;
}

#[async_trait]
impl FormInterface for NodeTypeForm {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn form_id(&self) -> String {
        match self.op {
            TypeOp::Add => "node_type_add_form".into(),
            TypeOp::Edit => "node_type_edit_form".into(),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("node_type_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut form = self.form(form);
        set(&mut form, "actions", Value::Array(self.actions()));
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = state.get_value("type").map(php::to_str).unwrap_or_default();
        let id = id.trim();
        let type_el = php::arr(form, "type");
        if id == "0" {
            state.set_error(
                &type_el,
                tr(
                    "Invalid machine-readable name. Enter a name other than %invalid.",
                    &[("%invalid", Value::str(id))],
                ),
            )?;
        }
        if self.op == TypeOp::Add
            && !id.is_empty()
            && crud::read_config(&self.services.conn, &format!("node.type.{id}"))
                .await
                .map_err(form_err)?
                .is_some()
        {
            state.set_error(
                &type_el,
                tr(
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
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "save" => self.save(state, ctx).await,
            "manageFieldFormSubmit" => Ok(()),
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

async fn count_nodes(services: &RequestServices, bundle: &str) -> Result<i64, PageError> {
    services
        .conn
        .fetch_field(
            "SELECT COUNT(*) FROM {node} WHERE [type] = :t",
            &rupal_database::args![":t" => bundle],
        )
        .await
        .map_err(setup)
        .map(|v| v.and_then(|v| v.as_i64()).unwrap_or(0))
}

/// The menus (`system.menu.*`) sorted by label, and the parent options of
/// `menu.parent_form_selector` (all menus).
async fn menu_facts(
    ctx: &PageContext,
    services: &RequestServices,
) -> Result<(Vec<(String, String)>, Vec<(String, String)>), PageError> {
    let mut menus: Vec<(String, String)> = Vec::new();
    if let Ok(names) = crud::list_config(&services.conn, "system.menu.").await {
        for n in names {
            if let Ok(Some(data)) = crud::read_config(&services.conn, &n).await {
                let id = n.trim_start_matches("system.menu.").to_owned();
                menus.push((id, str_value(&data, "label")));
            }
        }
    }
    menus.sort_by_key(|(_, l)| l.to_lowercase());
    let mut by_id = menus.clone();
    by_id.sort();
    // menu.parent_form_selector (MAX_DEPTH - 1 for a new link).
    let m = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
    let parents = rupal_menu::tree::parent_select_options(
        &m.storage,
        m.access.as_ref(),
        &m.link,
        &by_id,
        "",
        rupal_menu::links::MAX_DEPTH - 1,
    )
    .map_err(rupal_page::context::menu_error)?;
    Ok((menus, parents))
}

async fn type_form(
    ctx: &PageContext,
    req: &ControllerRequest,
    op: TypeOp,
) -> Result<NodeTypeForm, PageError> {
    let (values, id) = match op {
        TypeOp::Add => (
            arr(&[
                ("new_revision", Value::Bool(true)),
                ("preview_mode", Value::Int(1)),
                ("display_submitted", Value::Bool(true)),
            ]),
            String::new(),
        ),
        TypeOp::Edit => {
            let id = ctx
                .request
                .raw_parameter("node_type")
                .ok_or_else(|| setup("no node_type parameter"))?
                .to_owned();
            let v = crud::read_config(&req.services.conn, &format!("node.type.{id}"))
                .await
                .map_err(setup)?
                .ok_or_else(|| setup(format!("node type {id} vanished")))?;
            (v, id)
        }
    };
    let override_of = |field: &str| {
        ctx.config
            .get(&format!("core.base_field_override.node.{id}.{field}"))
    };
    let title_label = override_of("title")
        .and_then(|o| o.get("label").map(php::to_str))
        .unwrap_or_else(|| "Title".into());
    let workflow_defaults = WORKFLOW
        .iter()
        .map(|(f, _, base)| {
            let v = override_of(f)
                .and_then(|o| match o.get("default_value") {
                    Some(Value::Array(items)) => items.iter().next().and_then(|(_, i)| match i {
                        Value::Array(i) => i.get("value").map(|v| php::to_str(v) == "1"),
                        _ => None,
                    }),
                    _ => None,
                })
                .unwrap_or(*base);
            ((*f).to_owned(), v)
        })
        .collect();
    let has_content = op == TypeOp::Edit && count_nodes(&req.services, &id).await? > 0;
    let (menus, menu_parents) = menu_facts(ctx, &req.services).await?;
    Ok(NodeTypeForm {
        op,
        values,
        has_content,
        title_label,
        workflow_defaults,
        menus,
        menu_parents,
        services: req.services.clone(),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        uid: ctx.account.uid,
        request_uri: format!("{}{}", rupal_page::form::http_host(ctx), req.request_uri),
        ip: req.client_ip.clone(),
    })
}

async fn type_form_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    op: TypeOp,
) -> Result<ControllerResponse, PageError> {
    let form = type_form(ctx, req, op).await?;
    let mut fctx = rupal_page::form::form_context(ctx, req);
    // `NodeType::load` as the machine name's `exists` callback.
    let existing: Vec<String> = node_types(ctx).into_iter().map(|(id, _)| id).collect();
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists("Drupal\\node\\Entity\\NodeType::load", move |v| {
        existing.iter().any(|e| e == v)
    });
    fctx.callbacks = Arc::new(callbacks);
    // menu_ui and field_ui alter the form through typed hooks
    // (`crate::FormNodeTypeFormAlter`, `rupal_form::FormAlter`).
    crate::form::run_form(&form, fctx).await
}

/// `entity_form.node_type.add` (`node.type_add`).
#[plugin(Controller, id = "entity_form.node_type.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node_type.add"),
})]
#[derive(Debug)]
pub struct NodeTypeAddController;

impl CreatePlugin<Controller> for NodeTypeAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `entity_form.node_type.edit` (`entity.node_type.edit_form`).
#[plugin(Controller, id = "entity_form.node_type.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node_type.edit"),
})]
#[derive(Debug)]
pub struct NodeTypeEditController;

impl CreatePlugin<Controller> for NodeTypeEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `entity_form.node_type.delete` (`entity.node_type.delete_form`).
#[plugin(Controller, id = "entity_form.node_type.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node_type.delete"),
})]
#[derive(Debug)]
pub struct NodeTypeDeleteController;

impl CreatePlugin<Controller> for NodeTypeDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("node type forms need the request".into())
}

impl HtmlController for NodeTypeAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { type_form_page(ctx, request, TypeOp::Add).await })
    }
}

impl HtmlController for NodeTypeEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { type_form_page(ctx, request, TypeOp::Edit).await })
    }
}

/// `NodeTypeDeleteConfirm` (`EntityDeleteForm` of a bundle).
#[derive(Clone)]
pub struct NodeTypeDeleteForm {
    id: String,
    label: String,
    count: i64,
    services: RequestServices,
    langcode: String,
    uid: u64,
    request_uri: String,
    ip: String,
}

impl std::fmt::Debug for NodeTypeDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeTypeDeleteForm")
    }
}

/// The node base fields' display defaults for the Field UI and the delete
/// of a type: the form display (`configurable` as PHP's stored displays
/// show: `langcode` and `revision_log` are not stored).
#[must_use]
pub fn form_display_base_fields() -> Vec<rupal_field::entity_view::FieldDisplayDefault> {
    crate::form::node_base_field_form_options()
        .into_iter()
        .map(|mut d| {
            d.configurable = !matches!(d.name.as_str(), "langcode" | "revision_log");
            d
        })
        .collect()
}

/// The node base fields' `view` display options (not configurable).
#[must_use]
pub fn view_display_base_fields() -> Vec<rupal_field::entity_view::FieldDisplayDefault> {
    // `langcode` (`ContentEntityBase::baseFieldDefinitions()`: `['region' =>
    // 'hidden']`): stored only with the language module
    // (`rupal_field::crud::language_base_field_alter()`).
    let langcode = rupal_field::entity_view::FieldDisplayDefault {
        name: "langcode".into(),
        configurable: false,
        options: arr(&[("region", Value::str("hidden"))]),
    };
    std::iter::once(langcode)
        .chain(view_display_fields())
        .collect()
}

fn view_display_fields() -> Vec<rupal_field::entity_view::FieldDisplayDefault> {
    [
        ("title", "string", -5),
        ("uid", "author", 0),
        ("created", "timestamp", 0),
    ]
    .into_iter()
    .map(
        |(name, formatter, weight)| rupal_field::entity_view::FieldDisplayDefault {
            name: name.into(),
            configurable: false,
            options: arr(&[
                ("label", Value::str("hidden")),
                ("type", Value::str(formatter)),
                ("weight", Value::Int(weight)),
            ]),
        },
    )
    .collect()
}

/// The configurable fields of a node bundle: `(name, type)` from the
/// `field.field.node.<bundle>.*` config.
///
/// # Errors
///
/// A database error.
pub async fn bundle_config_fields(
    conn: &rupal_database::Connection,
    bundle: &str,
) -> Result<Vec<(String, String)>, crud::CrudError> {
    let mut out = Vec::new();
    for name in crud::list_config(conn, &format!("field.field.node.{bundle}.")).await? {
        if let Some(data) = crud::read_config(conn, &name).await? {
            out.push((
                str_value(&data, "field_name"),
                str_value(&data, "field_type"),
            ));
        }
    }
    Ok(out)
}

/// The display spec of a node bundle.
#[must_use]
pub fn display_spec(
    context: crud::DisplayContext,
    bundle: &str,
    mode: &str,
    config_fields: Vec<(String, String)>,
    langcode: &str,
) -> crud::DisplaySpec {
    let (base_fields, extra) = match context {
        crud::DisplayContext::Form => (form_display_base_fields(), Vec::new()),
        crud::DisplayContext::View => (
            view_display_base_fields(),
            vec![rupal_field::entity_view::ExtraField {
                name: "links".into(),
                weight: 100,
                visible: true,
            }],
        ),
    };
    crud::DisplaySpec {
        context,
        entity_type: "node".into(),
        bundle: bundle.into(),
        mode: mode.into(),
        base_fields,
        extra,
        config_fields,
        bundle_config: format!("node.type.{bundle}").into(),
        langcode: langcode.into(),
        mode_config: None,
    }
}

/// Deletes a node type and what depends on it: `ConfigEntityBundleBase::
/// preDelete()` (displays), `field_entity_bundle_delete()` (fields and
/// orphaned storages with their tables), the base field overrides.
///
/// # Errors
///
/// A config or database error.
pub async fn delete_node_type(
    conn: &rupal_database::Connection,
    bundle: &str,
) -> Result<(), crud::CrudError> {
    let fields = bundle_config_fields(conn, bundle).await?;
    for (name, _) in &fields {
        crud::delete_field(conn, Vec::new(), "node", bundle, name).await?;
    }
    for prefix in [
        format!("core.entity_form_display.node.{bundle}."),
        format!("core.entity_view_display.node.{bundle}."),
        format!("core.base_field_override.node.{bundle}."),
    ] {
        for name in crud::list_config(conn, &prefix).await? {
            crud::delete_config(conn, &name).await?;
        }
    }
    crud::delete_config(conn, &format!("node.type.{bundle}")).await?;
    crud::invalidate(
        conn,
        &[
            "config:node_type_list",
            "config:entity_form_display_list",
            "config:entity_view_display_list",
            "entity_bundles",
            "entity_field_info",
            "views_data",
        ],
    )
    .await
}

#[async_trait]
impl FormInterface for NodeTypeDeleteForm {
    fn form_id(&self) -> String {
        "node_type_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("node_type_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.count > 0 {
            let caption = rupal_form::php::format(
                "%type is used by @count pieces of content on your site. You may not remove %type until you have removed all of the %type content.",
                &[
                    ("%type", Value::str(&self.label)),
                    ("@count", Value::Int(self.count)),
                ],
            );
            set(&mut form, "#title", tr("Delete", &[]));
            set(
                &mut form,
                "description",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!("<p>{caption}</p>")),
                )])),
            );
            return Ok(form);
        }
        set(
            &mut form,
            "#title",
            tr(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("content type")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                tr("This action cannot be undone.", &[]),
            )])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        set(&mut form, "#theme", Value::str("confirm_form"));
        let url = route_url("entity.node_type.collection", &[], None);
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Delete", &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button--danger"]))])),
                ),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["button", "dialog-cancel", "button--secondary"]),
                    )])),
                ),
                ("#url", rupal_theme::values::url_value(&url)),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
                ("#weight", Value::Int(10)),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        delete_node_type(&self.services.conn, &self.id)
            .await
            .map_err(form_err)?;
        let _ = &self.langcode;
        ctx.messenger.add_message(
            tr(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("content type")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            "status",
        );
        // EntityDeleteFormTrait::logDeletionMessage(): `info`, the entity
        // type's singular label as a TranslatableMarkup.
        log_node_at(
            &self.services,
            (self.uid, &self.request_uri, &self.ip),
            rupal_logger::RfcLogLevel::Info,
            "The @entity-type %label has been deleted.",
            &[
                (
                    "@entity-type".to_owned(),
                    rupal_logger::LogValue::Translatable("content type".into()),
                ),
                (
                    "%label".to_owned(),
                    rupal_logger::LogValue::Str(self.label.clone()),
                ),
            ],
            "",
        )
        .await;
        state.set_redirect("entity.node_type.collection", PhpArray::new());
        Ok(())
    }
}

impl HtmlController for NodeTypeDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = ctx
                .request
                .raw_parameter("node_type")
                .ok_or_else(|| setup("no node_type parameter"))?
                .to_owned();
            let label = ctx
                .config
                .string(&format!("node.type.{id}"), &["name"])
                .unwrap_or_else(|| id.clone());
            let form = NodeTypeDeleteForm {
                count: count_nodes(&request.services, &id).await?,
                id,
                label,
                services: request.services.clone(),
                langcode: ctx
                    .config
                    .string("system.site", &["default_langcode"])
                    .unwrap_or_else(|| "en".into()),
                uid: ctx.account.uid,
                request_uri: format!(
                    "{}{}",
                    rupal_page::form::http_host(ctx),
                    request.request_uri
                ),
                ip: request.client_ip.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            crate::form::run_form(&form, fctx).await
        })
    }
}
