//! Rupal port of the Drupal core module `workspaces_ui` (`docs/guides/modules/workspaces.md`): the workspace list
//! (`WorkspaceListBuilder`, page render), the manage page
//! (`WorkspaceViewBuilder` without changes), `WorkspaceForm` (add, edit),
//! `WorkspaceActivateForm`, `WorkspacePublishForm` and `SwitchToLiveForm`.
//!
//! Not ported (501): the delete form, the merge form, the off-canvas list
//! (`?_wrapper_format=drupal_dialog*`), the changes table of a workspace
//! with tracked entities, the workspace switcher block.

pub mod help;

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_entity::workspace_storage::{self, Workspace};
use rupal_form::admin_elements::{operations_element, table_element};
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

rupal_hook::module!("workspaces_ui");

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "workspaces_ui";

/// The session key of `SessionWorkspaceNegotiator`.
const SESSION_KEY: &str = "active_workspace_id";

/// The collection path (`$entity->toUrl('collection')->toString()`).
const COLLECTION: &str = "/admin/config/workflow/workspaces";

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

/// `$workspace->toUrl($rel)`: the entity's language (`und`) as the URL
/// language (the `hreflang` of links); `destination` as the query.
fn entity_url(route: &str, id: &str, destination: Option<&str>) -> rupal_routing::Url {
    let mut options = arr(&[("language", Value::str("und"))]);
    if let Some(d) = destination {
        options.insert(
            "query",
            Value::Array(arr(&[("destination", Value::str(d))])),
        );
    }
    rupal_routing::Url::from_route(route, arr(&[("workspace", Value::str(id))]), options)
}

fn url_value(url: &rupal_routing::Url) -> Value {
    rupal_theme::values::url_value(url)
}

/// The workspace of the `{workspace}` route parameter.
async fn route_workspace(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<Workspace, PageError> {
    let id = ctx
        .request
        .raw_parameter("workspace")
        .ok_or(PageError::NotFound)?;
    workspace_storage::load(&request.services.conn, id)
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)
}

/// `$account->getDisplayName()` of a user ID.
async fn display_name(
    conn: &rupal_database::Connection,
    uid: i64,
) -> Result<Option<String>, PageError> {
    Ok(conn
        .fetch_field(
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => uid],
        )
        .await
        .map_err(setup)?
        .and_then(|v| v.to_php_string()))
}

/// `WorkspaceAccessControlHandler::checkAccess()` for the page's account.
fn may(ctx: &PageContext, ws: &Workspace, op: &str) -> bool {
    let uid = i64::try_from(ctx.account.uid).unwrap_or(0);
    workspace_storage::check_access(ws, op, uid, &|p| ctx.account.has_permission(p))
        .unwrap_or(false)
}

/// `EntityTypeInterface::getCountLabel()` of the supported entity types.
fn count_label(entity_type: &str, count: usize) -> String {
    let (singular, plural) = match entity_type {
        "node" => ("@count content item", "@count content items"),
        "taxonomy_term" => ("@count taxonomy term", "@count taxonomy terms"),
        "block_content" => ("@count content block", "@count content blocks"),
        "menu_link_content" => ("@count custom menu link", "@count custom menu links"),
        "media" => ("@count media item", "@count media items"),
        _ => ("@count @label", "@count @label entities"),
    };
    #[allow(clippy::cast_precision_loss)]
    let n = count as f64;
    let label = rupal_entity::entity_type::entity_type(entity_type)
        .map_or(entity_type.to_owned(), |t| t.label.to_lowercase());
    rupal_string_translation::format_plural(n, singular, plural, "", None)
        .replace("@count", &count.to_string())
        .replace("@label", &label)
}

// ---------------------------------------------------------------------
// The list (`entity.workspace.collection`).
// ---------------------------------------------------------------------

/// An operation link (`EntityListBuilder::getDefaultOperations()` style:
/// the `aria-label` in the URL attributes).
fn operation(title: Value, weight: i64, url: rupal_routing::Url, aria: Option<String>) -> PhpArray {
    let mut url = url;
    if let Some(a) = aria {
        url.options.insert(
            "attributes",
            Value::Array(arr(&[("aria-label", Value::str(&a))])),
        );
    }
    arr(&[
        ("title", title),
        ("weight", Value::Int(weight)),
        ("url", url_value(&url)),
    ])
}

/// `WorkspaceListBuilder::getDefaultOperations()` with the access checks
/// of the URLs, sorted by weight.
fn workspace_operations(ctx: &PageContext, ws: &Workspace, active: Option<&str>) -> PhpArray {
    let mut ops: Vec<(&str, PhpArray)> = Vec::new();
    let is_active = active == Some(ws.id.as_str());
    let view = may(ctx, ws, "view");
    if may(ctx, ws, "update") {
        let label = rupal_form::php::to_str(&t("Edit", &[]));
        ops.push((
            "edit",
            operation(
                t("Edit", &[]),
                10,
                entity_url("entity.workspace.edit_form", &ws.id, Some(COLLECTION)),
                Some(format!("{label} {}", ws.label)),
            ),
        ));
    }
    if may(ctx, ws, "delete") {
        let label = rupal_form::php::to_str(&t("Delete", &[]));
        let mut op = operation(
            t("Delete", &[]),
            100,
            // EntityListBuilder::ensureDestination(): the current request.
            entity_url(
                "entity.workspace.delete_form",
                &ws.id,
                Some(&ctx.request.destination),
            ),
            Some(format!("{label} {}", ws.label)),
        );
        let options = rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
        op.insert(
            "attributes",
            Value::Array(arr(&[
                ("class", list(&["use-ajax"])),
                ("data-dialog-type", Value::str("modal")),
                ("data-dialog-options", Value::str(&options)),
            ])),
        );
        ops.push(("delete", op));
    }
    if view {
        let label = rupal_form::php::to_str(&t("View", &[]));
        ops.push((
            "view",
            operation(
                t("View", &[]),
                110,
                entity_url("entity.workspace.canonical", &ws.id, None),
                Some(format!("{label} {}", ws.label)),
            ),
        ));
    }
    if !is_active && view {
        ops.push((
            "activate",
            operation(
                t(
                    "Switch to @workspace",
                    &[("@workspace", Value::str(&ws.label))],
                ),
                0,
                entity_url("entity.workspace.activate_form", &ws.id, Some(COLLECTION)),
                None,
            ),
        ));
    }
    if ws.has_parent() {
        // The merge form is not ported: no link.
    } else if ctx.account.has_permission("administer workspaces") {
        let url = rupal_routing::Url::from_route(
            "entity.workspace.publish_form",
            arr(&[("workspace", Value::str(&ws.id))]),
            arr(&[(
                "query",
                Value::Array(arr(&[("destination", Value::str(COLLECTION))])),
            )]),
        );
        ops.push((
            "publish",
            operation(
                t("Publish content", &[]),
                if is_active { 0 } else { 20 },
                url,
                None,
            ),
        ));
    }
    if view {
        ops.push((
            "manage",
            operation(
                t("Manage", &[]),
                5,
                entity_url("entity.workspace.canonical", &ws.id, None),
                None,
            ),
        ));
    }
    // uasort() by weight (stable).
    ops.sort_by_key(|(_, o)| match o.get("weight") {
        Some(Value::Int(w)) => *w,
        _ => 0,
    });
    let mut links = PhpArray::new();
    for (k, o) in ops {
        links.insert(k, Value::Array(o));
    }
    links
}

/// `WorkspaceListBuilder::render()` (not in a dialog).
async fn list_build(ctx: &PageContext, request: &ControllerRequest) -> Result<PhpArray, PageError> {
    let conn = &request.services.conn;
    let active = rupal_entity::workspaces::active_id();
    let mut rows = PhpArray::new();
    // The `Live` row first (array_unshift()).
    let mut live_ops = operations_element(
        arr(&[(
            "activate",
            Value::Array(arr(&[
                ("title", Value::str("Switch to Live")),
                ("weight", Value::Int(0)),
                (
                    "url",
                    url_value(&rupal_routing::Url::from_route(
                        "workspaces.switch_to_live",
                        PhpArray::new(),
                        arr(&[(
                            "query",
                            Value::Array(arr(&[(
                                "destination",
                                Value::str(&ctx.request.destination),
                            )])),
                        )]),
                    )),
                ),
            ])),
        )]),
        &ctx.theme,
    );
    live_ops.insert("#access", Value::Bool(active.is_some()));
    let mut live = arr(&[(
        "data",
        Value::Array(arr(&[
            (
                "label",
                Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[("#markup", t("Live", &[]))])),
                )])),
            ),
            ("owner", Value::str("")),
            (
                "operations",
                Value::Array(arr(&[("data", Value::Array(live_ops))])),
            ),
        ])),
    )]);
    if active.is_none() {
        live.insert(
            "class",
            list(&["active-workspace", "active-workspace--default"]),
        );
    }
    rows.push(Value::Array(live));
    for entry in workspace_storage::load_tree(conn).await.map_err(setup)? {
        let ws = &entry.workspace;
        if ws.provider != "default" {
            continue;
        }
        let prefix = "<div class=\"js-indentation indentation\">&nbsp;</div>".repeat(entry.depth);
        let owner = match display_name(conn, ws.uid).await? {
            Some(n) => Value::str(&n),
            None => t("N/A", &[]),
        };
        let mut row = arr(&[(
            "data",
            Value::Array(arr(&[
                (
                    "label",
                    Value::Array(arr(&[(
                        "data",
                        Value::Array(arr(&[
                            ("#prefix", Value::str(&prefix)),
                            ("#type", Value::str("link")),
                            ("#title", Value::str(&ws.label)),
                            (
                                "#url",
                                url_value(&entity_url("entity.workspace.canonical", &ws.id, None)),
                            ),
                        ])),
                    )])),
                ),
                ("owner", owner),
                (
                    "operations",
                    Value::Array(arr(&[(
                        "data",
                        Value::Array(operations_element(
                            workspace_operations(ctx, ws, active.as_deref()),
                            &ctx.theme,
                        )),
                    )])),
                ),
            ])),
        )]);
        if active.as_deref() == Some(ws.id.as_str()) {
            row.insert(
                "class",
                list(&["active-workspace", "active-workspace--not-default"]),
            );
        }
        rows.insert(ws.id.as_str(), Value::Array(row));
    }
    let mut header = PhpArray::new();
    header.insert("label", t("Workspace", &[]));
    header.insert("uid", t("Owner", &[]));
    header.insert("operations", t("Operations", &[]));
    let empty = t(
        "There are no @label yet.",
        &[("@label", Value::str("workspaces"))],
    );
    let mut table = table_element(header, rows, empty, PhpArray::new(), &ctx.theme);
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", list(&["workspace"])),
            ("tags", list(&["workspace_list"])),
        ])),
    );
    Ok(arr(&[
        ("table", Value::Array(table)),
        (
            "#attached",
            Value::Array(arr(&[(
                "library",
                list(&["workspaces_ui/drupal.workspaces_ui.overview"]),
            )])),
        ),
    ]))
}

async fn list_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    if ctx
        .request
        .query
        .iter()
        .any(|(k, v)| k == "_wrapper_format" && v.starts_with("drupal_"))
    {
        return Err(PageError::NotImplemented(
            "workspaces_ui: the off-canvas workspace list".into(),
        ));
    }
    let build = list_build(ctx, request).await?;
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: rupal_render::Element::from_php(&build)?,
        title: None,
        parameters: Vec::new(),
    })))
}

// ---------------------------------------------------------------------
// The manage page (`entity.workspace.canonical`).
// ---------------------------------------------------------------------

/// `WorkspaceViewBuilder::buildComponents()` for a workspace without
/// changes; a workspace with tracked entities answers 501.
async fn manage_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let ws = route_workspace(ctx, request).await?;
    let tracked = rupal_entity::workspaces::tracked_entities(&request.services.conn, &ws.id)
        .await
        .map_err(setup)?;
    if !tracked.is_empty() {
        return Err(PageError::NotImplemented(
            "workspaces_ui: the changes table of the workspace manage page".into(),
        ));
    }
    let mut header = PhpArray::new();
    header.insert("title", t("Title", &[]));
    header.insert("type", t("Type", &[]));
    header.insert("changed", t("Last changed", &[]));
    header.insert("owner", t("Author", &[]));
    header.insert("operations", t("Operations", &[]));
    let table = table_element(
        header,
        PhpArray::new(),
        t("This workspace has no changes.", &[]),
        PhpArray::new(),
        &ctx.theme,
    );
    let changes = arr(&[
        (
            "overview",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                ("#title", t("Workspace changes", &[])),
                // The `item` element info (Item::getInfo(); the page's
                // renderer has the core render elements only).
                ("#markup", Value::str("")),
                ("#theme_wrappers", list(&["form_element"])),
            ])),
        ),
        ("list", Value::Array(table)),
    ]);
    // EntityViewController::view(): the canonical and shortlink head links
    // (absolute; the workspace has no language prefix: `und`).
    let host = if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    };
    let href = format!(
        "http://{host}/admin/config/workflow/workspaces/manage/{}",
        rupal_component::php::rawurlencode(ws.id.as_bytes())
    );
    let mut links = PhpArray::new();
    for rel in ["canonical", "shortlink"] {
        let mut item = PhpArray::new();
        item.push(Value::Array(arr(&[
            ("rel", Value::str(rel)),
            ("href", Value::str(&href)),
        ])));
        links.push(Value::Array(item));
    }
    let build = arr(&[
        ("changes", Value::Array(changes)),
        (
            "#attached",
            Value::Array(arr(&[("html_head_link", Value::Array(links))])),
        ),
        (
            "#cache",
            Value::Array(arr(&[
                ("contexts", list(&["url.site"])),
                ("tags", list(&[&format!("workspace:{}", ws.id)])),
            ])),
        ),
    ]);
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: rupal_render::Element::from_php(&build)?,
        title: Some(Value::str(&ws.label)),
        parameters: Vec::new(),
    })))
}

// ---------------------------------------------------------------------
// WorkspaceForm (add, edit).
// ---------------------------------------------------------------------

/// `WorkspaceForm` of a new (`None`) or an existing workspace.
pub struct WorkspaceForm {
    workspace: Option<Workspace>,
    /// The other workspaces (the `parent` options): ID, label.
    others: Vec<(String, String)>,
    env: rupal_field::widget::WidgetEnv,
    uid_field: rupal_field::definitions::FieldDefinition,
    services: RequestServices,
    log_host: String,
}

impl std::fmt::Debug for WorkspaceForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspaceForm")
            .field("workspace", &self.workspace.as_ref().map(|w| &w.id))
            .finish_non_exhaustive()
    }
}

impl WorkspaceForm {
    /// The `uid` component of the runtime form display
    /// (`setDisplayOptions('form', ['type' => 'entity_reference_autocomplete', 'weight' => 5])`).
    fn uid_component() -> rupal_field::widget::FormDisplayComponent {
        rupal_field::widget::FormDisplayComponent {
            name: "uid".into(),
            widget: "entity_reference_autocomplete".into(),
            settings: rupal_field::widget::widget_settings(
                "entity_reference_autocomplete",
                &PhpArray::new(),
            ),
            third_party_settings: PhpArray::new(),
            weight: Value::Int(5),
        }
    }

    /// `OptionsSelectWidget` of `parent` (weight 10): `- None -` and the
    /// other workspaces by label.
    fn parent_widget(&self) -> PhpArray {
        let mut options = PhpArray::new();
        options.insert("_none", t("- None -", &[]));
        for (id, label) in &self.others {
            options.insert(id.as_str(), Value::str(label));
        }
        // OptionsWidgetBase::getSelectedOptions(): no item, no selection.
        let default = match self.workspace.as_ref().and_then(|w| w.parent.clone()) {
            Some(p) => arr(&[("0", Value::str(&p))]),
            None => PhpArray::new(),
        };
        let select = arr(&[
            ("#title", t("Parent", &[])),
            ("#title_display", Value::str("before")),
            ("#description", t("The parent workspace.", &[])),
            ("#field_parents", Value::Array(PhpArray::new())),
            ("#required", Value::Bool(false)),
            ("#delta", Value::Int(0)),
            ("#weight", Value::Int(0)),
            ("#key_column", Value::str("target_id")),
            ("#type", Value::str("select")),
            ("#options", Value::Array(options)),
            ("#default_value", Value::Array(default)),
            ("#multiple", Value::Bool(false)),
            ("#field_name", Value::str("parent")),
            // WidgetBase::form(): the submitted structure.
            ("#parents", list(&["parent"])),
            ("#tree", Value::Bool(true)),
        ]);
        arr(&[
            ("#type", Value::str("container")),
            ("#parents", list(&["parent_wrapper"])),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&[
                        "field--type-entity-reference",
                        "field--name-parent",
                        "field--widget-options-select",
                    ]),
                )])),
            ),
            ("widget", Value::Array(select)),
            ("#access", Value::Bool(true)),
            ("#weight", Value::Int(10)),
        ])
    }

    fn submitted_uid(state: &FormState) -> Option<i64> {
        let v = state.get_value("uid")?;
        let first = match v {
            Value::Array(a) => a.iter().next().map(|(_, v)| v.clone())?,
            _ => return None,
        };
        let target = match first {
            Value::Array(i) => i.get("target_id").cloned()?,
            _ => return None,
        };
        php::to_str(&target).parse().ok()
    }
}

#[async_trait]
impl FormInterface for WorkspaceForm {
    fn form_id(&self) -> String {
        if self.workspace.is_some() {
            "workspace_edit_form".into()
        } else {
            "workspace_add_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("workspace_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let ws = self.workspace.as_ref();
        if let Some(w) = ws {
            set(
                &mut form,
                "#title",
                t("Edit workspace %label", &[("%label", Value::str(&w.label))]),
            );
        }
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Label", &[])),
                ("#maxlength", Value::Int(255)),
                (
                    "#default_value",
                    ws.map_or(Value::Null, |w| Value::str(&w.label)),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#title", t("Workspace ID", &[])),
                ("#maxlength", Value::Int(255)),
                (
                    "#default_value",
                    ws.map_or(Value::Null, |w| Value::str(&w.id)),
                ),
                ("#disabled", Value::Bool(ws.is_some())),
                (
                    "#machine_name",
                    Value::Array(arr(&[(
                        "exists",
                        Value::str("\\Drupal\\workspaces\\Entity\\Workspace::load"),
                    )])),
                ),
                ("#element_validate", Value::Array(PhpArray::new())),
            ])),
        );
        // ContentEntityForm::form(): EntityFormDisplay::buildForm().
        set(&mut form, "#parents", Value::Array(PhpArray::new()));
        let uid = ws.map_or(self.env.current_uid, |w| w.uid);
        let items = vec![arr(&[("target_id", Value::Int(uid))])];
        let Some(mut uid_widget) = rupal_field::widget::widget_form(
            &Self::uid_component(),
            &self.uid_field,
            &items,
            &[],
            &self.env,
        ) else {
            return Err(rupal_form::FormError::NotImplemented(
                "workspace form: the uid widget".into(),
            ));
        };
        // EntityReferenceAutocompleteWidget: the saved entity in the
        // autocomplete query (WidgetEnv::entity_id is numeric).
        if let Some(w) = ws
            && let Some(Value::Array(widget)) = uid_widget.get_mut("widget")
            && let Some(Value::Array(delta)) = widget.get_mut(0)
            && let Some(Value::Array(target)) = delta.get_mut("target_id")
        {
            target.insert(
                "#autocomplete_query_parameters",
                Value::Array(arr(&[
                    ("entity_type", Value::str("workspace")),
                    ("entity_id", Value::str(&w.id)),
                ])),
            );
        }
        uid_widget.insert("#access", Value::Bool(true));
        uid_widget.insert("#weight", Value::Int(5));
        set(&mut form, "uid", Value::Array(uid_widget));
        set(&mut form, "parent", Value::Array(self.parent_widget()));
        rupal_entity_form::add_update_form_langcode(&mut form);
        set(
            &mut form,
            "footer",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                ("#weight", Value::Int(99)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["entity-content-form-footer"]))])),
                ),
                ("#optional", Value::Bool(true)),
            ])),
        );
        // actions(): "Save and switch" and "Save" on the add form.
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        if ws.is_none() {
            actions.insert(
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save and switch", &[])),
                    ("#submit", list(&["::submitForm", "::save", "::activate"])),
                    ("#button_type", Value::str("primary")),
                ])),
            );
            actions.insert(
                "save",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save", &[])),
                    ("#submit", list(&["::submitForm", "::save"])),
                ])),
            );
        } else {
            actions.insert(
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save", &[])),
                    ("#submit", list(&["::submitForm", "::save"])),
                    ("#button_type", Value::str("primary")),
                ])),
            );
            if let Some(w) = ws {
                let url = entity_url("entity.workspace.delete_form", &w.id, None);
                actions.insert(
                    "delete",
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", t("Delete", &[])),
                        ("#access", Value::Bool(true)),
                        // EntityForm::actions(): the delete link opens a
                        // modal (rupal_entity_form::delete_link(), string ID).
                        (
                            "#attributes",
                            Value::Array(arr(&[
                                ("class", list(&["button", "button--danger", "use-ajax"])),
                                ("data-dialog-type", Value::str("modal")),
                                ("data-dialog-options", Value::str("{\"width\":880}")),
                            ])),
                        ),
                        ("#url", url_value(&url)),
                        (
                            "#attached",
                            Value::Array(arr(&[(
                                "library",
                                list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
                            )])),
                        ),
                    ])),
                );
            }
        }
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    /// `::submitForm` builds the entity, `::save` saves it (and logs),
    /// `::activate` ("Save and switch") switches: one Rust step, run on
    /// `::save` ([`FormInterface::submit_form`]).
    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" | "activate" => Ok(()),
            "save" => self.submit_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let now = self.services.time.request_time();
        let label = state
            .get_value("label")
            .map(php::to_str)
            .unwrap_or_default();
        let parent = state
            .get_value("parent")
            .map(php::to_str)
            .filter(|p| !p.is_empty() && p != "_none");
        let uid = Self::submitted_uid(state).unwrap_or(0);
        let mut ws = match &self.workspace {
            Some(w) => {
                let mut w = w.clone();
                w.label.clone_from(&label);
                w
            }
            None => {
                let id = state.get_value("id").map(php::to_str).unwrap_or_default();
                Workspace::create(&id, &label, uid, rupal_component::uuid::generate(), now)
            }
        };
        ws.uid = uid;
        ws.parent = parent;
        let is_new = workspace_storage::save(conn, &mut ws, now)
            .await
            .map_err(form_err)?;
        let (log, message) = if is_new {
            ("@type: added %info.", "Workspace %info has been created.")
        } else {
            ("@type: updated %info.", "Workspace %info has been updated.")
        };
        log_notice(
            &self.services,
            ctx,
            &self.log_host,
            log,
            &[
                ("@type", "workspace".to_owned()),
                ("%info", ws.label.clone()),
            ],
        )
        .await;
        ctx.messenger
            .add_message(t(message, &[("%info", Value::str(&ws.label))]), "status");
        state.set_value("id", Value::str(&ws.id));
        state.set("id", Value::str(&ws.id));
        // The collection URL is accessible to the form's users.
        state.set_redirect("entity.workspace.collection", PhpArray::new());
        // "Save and switch": ::activate().
        let switch = state
            .triggering_element
            .as_ref()
            .and_then(|e| e.get("#parents"))
            .and_then(|p| match p {
                Value::Array(a) => a.iter().next().map(|(_, v)| php::to_str(v)),
                _ => None,
            })
            .is_some_and(|k| k == "submit")
            && self.workspace.is_none();
        if switch {
            self.services
                .session
                .set(SESSION_KEY, serde_json::Value::String(ws.id.clone()));
            ctx.messenger.add_message(
                t(
                    "%label is now the active workspace.",
                    &[("%label", Value::str(&ws.label))],
                ),
                "status",
            );
        }
        Ok(())
    }
}

/// A `notice` of the `workspaces` channel (`$this->logger('workspaces')`).
async fn log_notice(
    services: &RequestServices,
    ctx: &FormContext,
    host: &str,
    message: &str,
    placeholders: &[(&str, String)],
) {
    let db = rupal_logger::DbLog::new(Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: "workspaces".to_owned(),
        link: String::new(),
        uid: i64::try_from(ctx.uid).unwrap_or(0),
        request_uri: format!("{host}{}", ctx.request.request_uri),
        referer: String::new(),
        ip: ctx.request.client_ip.clone(),
        timestamp: services.time.request_time(),
    };
    let _ = db
        .log(rupal_logger::RfcLogLevel::Notice, message, &vars, &meta)
        .await;
}

async fn workspace_form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    edit: bool,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let workspace = if edit {
        Some(route_workspace(ctx, request).await?)
    } else {
        None
    };
    let all = workspace_storage::load_multiple(conn)
        .await
        .map_err(setup)?;
    let mut others: Vec<(String, String)> = all
        .iter()
        // WorkspaceSelection lists every workspace (the edited one too).
        .map(|w| (w.id.clone(), w.label.clone()))
        .collect();
    others.sort_by(|a, b| a.1.cmp(&b.1));
    let fields = rupal_field::definitions::field_definitions(
        "workspace",
        "workspace",
        &rupal_field::definitions::FieldConfigSet::default(),
    )
    .map_err(setup)?;
    let uid_field = fields
        .into_iter()
        .find(|f| f.name == "uid")
        .ok_or_else(|| setup("workspace: no uid field"))?;
    let current_uid = i64::try_from(ctx.account.uid).unwrap_or(0);
    let owner = workspace.as_ref().map_or(current_uid, |w| w.uid);
    let mut labels = Vec::new();
    if let Some(name) = display_name(conn, owner).await? {
        labels.push((format!("user:{owner}"), name));
    }
    let env = rupal_field::widget::WidgetEnv {
        entity_is_new: workspace.is_none(),
        entity_type: "workspace".into(),
        entity_bundle: "workspace".into(),
        entity_langcode: "und".into(),
        labels,
        timezone: ctx
            .config
            .string("system.date", &["timezone", "default"])
            .unwrap_or_else(|| "UTC".into()),
        hash_salt: ctx.config.hash_salt.clone(),
        current_uid,
        ..Default::default()
    };
    let ids: Vec<String> = all.iter().map(|w| w.id.clone()).collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    for name in [
        "\\Drupal\\workspaces\\Entity\\Workspace::load",
        "Drupal\\workspaces\\Entity\\Workspace::load",
    ] {
        let ids = ids.clone();
        callbacks.exists(name, move |v| ids.iter().any(|i| i == v));
    }
    fctx.callbacks = Arc::new(callbacks);
    rupal_entity_form::register_selection_settings_key(&mut fctx, ctx.config.hash_salt.clone());
    let title = workspace.is_none();
    let form = WorkspaceForm {
        workspace,
        others,
        env,
        uid_field,
        services: request.services.clone(),
        log_host: format!("http://{}", rupal_page::form::http_host(ctx)),
    };
    let mut response = rupal_page::form::run_form(&form, fctx).await?;
    // EntityController::addTitle(): "Add workspace".
    if title && let ControllerResponse::Page(c) = &mut response {
        c.title = Some(t(
            "Add @entity-type",
            &[("@entity-type", Value::str("workspace"))],
        ));
    }
    Ok(response)
}

// ---------------------------------------------------------------------
// The confirm forms.
// ---------------------------------------------------------------------

/// `ConfirmFormBase::buildForm()`: question as `#title`, description,
/// `confirm`, the actions (`Confirm`, the cancel link).
fn confirm_form(
    mut form: PhpArray,
    question: Value,
    description: Value,
    submit: Value,
    cancel: &rupal_routing::Url,
) -> PhpArray {
    set(&mut form, "#title", question);
    php::push(
        php::arr_mut(&mut form, "#attributes"),
        "class",
        Value::str("confirmation"),
    );
    set(
        &mut form,
        "description",
        Value::Array(arr(&[("#markup", description)])),
    );
    set(
        &mut form,
        "confirm",
        Value::Array(arr(&[
            ("#type", Value::str("hidden")),
            ("#value", Value::Int(1)),
        ])),
    );
    let mut actions = PhpArray::new();
    actions.insert("#type", Value::str("actions"));
    actions.insert(
        "submit",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#value", submit),
            ("#button_type", Value::str("primary")),
        ])),
    );
    actions.insert(
        "cancel",
        Value::Array(arr(&[
            ("#type", Value::str("link")),
            ("#title", t("Cancel", &[])),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
            ),
            ("#url", url_value(cancel)),
            (
                "#cache",
                Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
            ),
        ])),
    );
    set(&mut form, "actions", Value::Array(actions));
    if !php::isset(&form, "#theme") {
        set(&mut form, "#theme", Value::str("confirm_form"));
    }
    form
}

/// Which confirm form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Confirm {
    Activate,
    Publish,
    SwitchToLive,
}

/// `WorkspaceActivateForm`, `WorkspacePublishForm`, `SwitchToLiveForm`.
pub struct WorkspaceConfirmForm {
    what: Confirm,
    workspace: Option<Workspace>,
    /// The tracked entities of the workspace (the publish form).
    tracked: Vec<rupal_entity::workspaces::Tracked>,
    services: RequestServices,
    /// The page has a `destination` query.
    has_destination: bool,
    /// The current path with its query (`<current>`, `getDestinationArray()`).
    current: String,
}

impl std::fmt::Debug for WorkspaceConfirmForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WorkspaceConfirmForm({:?})", self.what)
    }
}

impl WorkspaceConfirmForm {
    fn label(&self) -> String {
        self.workspace
            .as_ref()
            .map(|w| w.label.clone())
            .unwrap_or_default()
    }
}

#[async_trait]
impl FormInterface for WorkspaceConfirmForm {
    fn form_id(&self) -> String {
        match self.what {
            Confirm::Activate => "workspace_activate_form",
            Confirm::Publish => "workspace_publish_form",
            Confirm::SwitchToLive => "switch_to_live_form",
        }
        .into()
    }

    fn base_form_id(&self) -> Option<String> {
        (self.what == Confirm::Activate).then(|| "workspace_confirm_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = Value::str(&self.label());
        match self.what {
            Confirm::Activate => {
                // toUrl('collection'): no `language` option for the
                // collection link relation.
                let cancel = rupal_routing::Url::from_route(
                    "entity.workspace.collection",
                    PhpArray::new(),
                    PhpArray::new(),
                );
                let mut form = confirm_form(
                    form,
                    t(
                        "Would you like to activate the %workspace workspace?",
                        &[("%workspace", label.clone())],
                    ),
                    t(
                        "Activate the %workspace workspace.",
                        &[("%workspace", label)],
                    ),
                    t("Confirm", &[]),
                    &cancel,
                );
                // EntityForm::buildForm(): the existing entity's cacheability.
                if let Some(w) = &self.workspace {
                    rupal_entity_form::add_cache_dependency(
                        &mut form,
                        &format!("workspace:{}", w.id),
                        true,
                    );
                }
                Ok(form)
            }
            Confirm::SwitchToLive => {
                let cancel =
                    rupal_routing::Url::from_route("<current>", PhpArray::new(), PhpArray::new());
                Ok(confirm_form(
                    form,
                    t(
                        "Would you like to switch to the live version of the site?",
                        &[],
                    ),
                    t("Switch to the live version of the site.", &[]),
                    t("Confirm", &[]),
                    &cancel,
                ))
            }
            Confirm::Publish => {
                let cancel = rupal_routing::Url::from_route(
                    "entity.workspace.collection",
                    PhpArray::new(),
                    arr(&[(
                        "query",
                        Value::Array(arr(&[("destination", Value::str(&self.current))])),
                    )]),
                );
                let mut form = confirm_form(
                    form,
                    t(
                        "Would you like to publish the contents of the %label workspace?",
                        &[("%label", label.clone())],
                    ),
                    t("Publish workspace contents.", &[]),
                    t("Publish", &[]),
                    &cancel,
                );
                let args = [
                    ("%source_label", label.clone()),
                    ("%target_label", t("Live", &[])),
                ];
                set(
                    &mut form,
                    "#title",
                    t("Publish %source_label workspace", &args),
                );
                if self.tracked.is_empty() {
                    set(
                        &mut form,
                        "help",
                        Value::Array(arr(&[(
                            "#markup",
                            t(
                                "There are no changes that can be published from %source_label to %target_label.",
                                &args,
                            ),
                        )])),
                    );
                    if let Some(Value::Array(actions)) = form.get_mut("actions")
                        && let Some(Value::Array(submit)) = actions.get_mut("submit")
                    {
                        submit.insert("#disabled", Value::Bool(true));
                    }
                } else {
                    let total = self.tracked.len();
                    #[allow(clippy::cast_precision_loss)]
                    let n = total as f64;
                    let title = rupal_string_translation::format_plural(
                        n,
                        "There is @count item that can be published from %source_label to %target_label",
                        "There are @count items that can be published from %source_label to %target_label",
                        "",
                        None,
                    );
                    let mut items = PhpArray::new();
                    let mut types: Vec<&str> = Vec::new();
                    for (t, _, _) in &self.tracked {
                        if !types.contains(&t.as_str()) {
                            types.push(t);
                        }
                    }
                    for ty in types {
                        let count = self.tracked.iter().filter(|(t, _, _)| t == ty).count();
                        items.insert(ty, Value::str(&count_label(ty, count)));
                    }
                    let count = Value::str(&total.to_string());
                    set(
                        &mut form,
                        "description",
                        Value::Array(arr(&[
                            ("#theme", Value::str("item_list")),
                            (
                                "#title",
                                rupal_render::markup::markup_value(&php::format(
                                    &title,
                                    &[
                                        ("@count", count.clone()),
                                        ("%source_label", label.clone()),
                                        ("%target_label", t("Live", &[])),
                                    ],
                                )),
                            ),
                            ("#items", Value::Array(items)),
                            (
                                "#total_count",
                                Value::Int(i64::try_from(total).unwrap_or(0)),
                            ),
                        ])),
                    );
                    let submit_label = rupal_string_translation::format_plural(
                        n,
                        "Publish @count item to @target",
                        "Publish @count items to @target",
                        "",
                        None,
                    );
                    let submit_label = php::format(
                        &submit_label,
                        &[("@count", count), ("@target", t("Live", &[]))],
                    );
                    if let Some(Value::Array(actions)) = form.get_mut("actions")
                        && let Some(Value::Array(submit)) = actions.get_mut("submit")
                    {
                        submit.insert("#value", Value::str(&submit_label));
                    }
                }
                Ok(form)
            }
        }
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let session = &self.services.session;
        match self.what {
            Confirm::Activate => {
                let Some(ws) = &self.workspace else {
                    return Ok(());
                };
                session.set(SESSION_KEY, serde_json::Value::String(ws.id.clone()));
                ctx.messenger.add_message(
                    t(
                        "%workspace_label is now the active workspace.",
                        &[("%workspace_label", Value::str(&ws.label))],
                    ),
                    "status",
                );
                if !self.has_destination {
                    state.redirect = Some(entity_url("entity.workspace.canonical", &ws.id, None));
                }
            }
            Confirm::SwitchToLive => {
                session.remove(SESSION_KEY);
                ctx.messenger.add_message(
                    t("You are now viewing the live version of the site.", &[]),
                    "status",
                );
            }
            Confirm::Publish => {
                let Some(ws) = &self.workspace else {
                    return Ok(());
                };
                let langcode = "en".to_owned();
                let save_ctx = rupal_entity::save::SaveContext {
                    time: self.services.time.as_ref(),
                    current_user: i64::try_from(ctx.uid).unwrap_or(0),
                    default_langcode: &langcode,
                };
                match rupal_entity::workspaces::publish(&self.services.conn, ws, &save_ctx).await {
                    Ok(()) => ctx
                        .messenger
                        .add_message(t("Successful publication.", &[]), "status"),
                    Err(rupal_entity::sql::SqlStorageError::NotImplemented(m)) => {
                        return Err(rupal_form::FormError::NotImplemented(m));
                    }
                    Err(e) => return Err(form_err(e)),
                }
            }
        }
        Ok(())
    }
}

async fn confirm_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    what: Confirm,
) -> Result<ControllerResponse, PageError> {
    let workspace = match what {
        Confirm::SwitchToLive => None,
        _ => Some(route_workspace(ctx, request).await?),
    };
    let tracked = match (&workspace, what) {
        (Some(w), Confirm::Publish) => {
            rupal_entity::workspaces::tracked_entities(&request.services.conn, &w.id)
                .await
                .map_err(setup)?
        }
        _ => Vec::new(),
    };
    let form = WorkspaceConfirmForm {
        what,
        workspace,
        tracked,
        services: request.services.clone(),
        has_destination: ctx.request.query.iter().any(|(k, _)| k == "destination"),
        current: ctx.request.destination.clone(),
    };
    let fctx = rupal_page::form::form_context(ctx, request);
    rupal_page::form::run_form(&form, fctx).await
}

// ---------------------------------------------------------------------
// Controllers.
// ---------------------------------------------------------------------

fn needs_request() -> PageError {
    PageError::NotImplemented("the workspaces_ui pages need the request".into())
}

macro_rules! workspace_controller {
    ($name:ident, $id:literal, |$ctx:ident, $request:ident| $body:expr) => {
        #[plugin(Controller, id = $id, definition = ControllerDefinition { callable: Cow::Borrowed($id) })]
        #[derive(Debug)]
        #[doc = concat!("`", $id, "`.")]
        pub struct $name;

        impl CreatePlugin<Controller> for $name {
            fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }

        impl HtmlController for $name {
            fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
                Err(needs_request())
            }

            fn handle<'a>(
                &'a self,
                $ctx: &'a PageContext,
                $request: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move { $body.await })
            }
        }
    };
}

workspace_controller!(
    WorkspaceListController,
    "entity_list.workspace",
    |ctx, request| list_page(ctx, request)
);
workspace_controller!(
    WorkspaceViewController,
    "entity_view.workspace",
    |ctx, request| manage_page(ctx, request)
);
workspace_controller!(
    WorkspaceAddController,
    "entity_form.workspace.add",
    |ctx, request| workspace_form_page(ctx, request, false)
);
workspace_controller!(
    WorkspaceEditController,
    "entity_form.workspace.edit",
    |ctx, request| workspace_form_page(ctx, request, true)
);
workspace_controller!(
    WorkspaceActivateController,
    "entity_form.workspace.activate",
    |ctx, request| confirm_page(ctx, request, Confirm::Activate)
);
workspace_controller!(
    WorkspacePublishController,
    "Drupal\\workspaces_ui\\Form\\WorkspacePublishForm",
    |ctx, request| confirm_page(ctx, request, Confirm::Publish)
);
workspace_controller!(
    SwitchToLiveController,
    "Drupal\\workspaces_ui\\Form\\SwitchToLiveForm",
    |ctx, request| confirm_page(ctx, request, Confirm::SwitchToLive)
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_labels_follow_the_entity_types() {
        assert_eq!(count_label("node", 1), "1 content item");
        assert_eq!(count_label("node", 2), "2 content items");
        assert_eq!(count_label("taxonomy_term", 3), "3 taxonomy terms");
    }
}
