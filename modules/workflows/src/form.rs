//! `WorkflowEditForm` (`entity.workflow.edit_form`) with the content
//! moderation type settings (`ContentModerationConfigureForm`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{State, Workflow, arr, list};

pub(crate) fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

pub(crate) fn url_value(route: &str, params: &[(&str, &str)]) -> Value {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    rupal_theme::values::url_value(&rupal_routing::Url::from_route(route, p, PhpArray::new()))
}

/// The workflow of the route (`{workflow}`).
///
/// # Errors
///
/// No parameter or no such workflow.
pub fn route_workflow(ctx: &PageContext) -> Result<(Workflow, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("workflow")
        .ok_or_else(|| setup("no workflow parameter"))?;
    let data = ctx
        .config
        .objects
        .get(&format!("workflows.workflow.{id}"))
        .ok_or_else(|| setup(format!("workflow {id} vanished")))?;
    Ok((Workflow::from_config(data), data.clone()))
}

/// `$workflow->access('delete-state:<id>')` for an administrator of
/// workflows: more than one state, not a required state, not the default
/// moderation state (content_moderation's `hook_entity_access()`).
pub(crate) fn can_delete_state(ctx: &PageContext, w: &Workflow, state: &str) -> bool {
    let default = w
        .type_settings
        .get("default_moderation_state")
        .map(php::to_str)
        .unwrap_or_default();
    ctx.account.has_permission("administer workflows")
        && w.states().len() > 1
        && !w.required_states().contains(&state)
        && !(w.type_id == "content_moderation" && !default.is_empty() && default == state)
}

/// The entity types that content moderation can moderate and that have a
/// bundle admin UI in the standard profile (`canModerateEntitiesOfEntityType()`,
/// recorded on a standard site): entity type ID, `@bundle types` label,
/// the module and the config prefix of the bundles with their label key.
pub const MODERATABLE: &[(&str, &str, &str, &str, &str)] = &[
    (
        "block_content",
        "Content block",
        "block_content",
        "block_content.type.",
        "label",
    ),
    ("media", "Media", "media", "media.type.", "label"),
    ("node", "Content", "node", "node.type.", "name"),
    (
        "taxonomy_term",
        "Taxonomy term",
        "taxonomy",
        "taxonomy.vocabulary.",
        "name",
    ),
];

/// The bundles of an entity type as (ID, label), in ID order
/// (`EntityTypeBundleInfo` from the bundle config entities).
pub(crate) fn bundles(ctx: &PageContext, prefix: &str, label_key: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ctx
        .config
        .with_prefix(prefix)
        .map(|(k, v)| {
            (
                k.trim_start_matches(prefix).to_owned(),
                v.get(label_key).map(php::to_str).unwrap_or_default(),
            )
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn weight_element(label: &str, weight: i64, class: &str, delta: i64) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("weight")),
        (
            "#title",
            t("Weight for @title", &[("@title", Value::str(label))]),
        ),
        ("#title_display", Value::str("invisible")),
        ("#default_value", Value::Int(weight)),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&[class]))])),
        ),
        ("#delta", Value::Int(delta)),
    ]))
}

fn op_link(title: &str, url: Value) -> Value {
    Value::Array(arr(&[("title", t(title, &[])), ("url", url)]))
}

fn drag(group: &str) -> Value {
    let mut d = PhpArray::new();
    d.push(Value::Array(arr(&[
        ("action", Value::str("order")),
        ("relationship", Value::str("sibling")),
        ("group", Value::str(group)),
    ])));
    Value::Array(d)
}

/// PHP `round(count / 2)` (half away from zero).
fn half(n: usize) -> i64 {
    i64::try_from(n.div_ceil(2)).unwrap_or(0)
}

/// `WorkflowEditForm`.
#[derive(Clone)]
pub struct WorkflowEditForm {
    workflow: Workflow,
    values: PhpArray,
    /// Per moderatable entity type: (entity type ID, label, selected bundle labels).
    entity_types: Vec<(String, String, Vec<String>)>,
    /// `access('delete-state:<id>')` per state ID.
    deletable: Vec<String>,
    services: RequestServices,
    /// `/admin/config/workflow/workflows/manage/<id>` as the page's URLs
    /// have it (with the language prefix): the "Add a new state" and "Add
    /// a new transition" links.
    manage_path: String,
}

impl std::fmt::Debug for WorkflowEditForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WorkflowEditForm")
    }
}

#[async_trait]
impl FormInterface for WorkflowEditForm {
    fn form_id(&self) -> String {
        "workflow_edit_form".into()
    }

    /// `EntityForm::getBaseFormId()`: the entity type ID plus `_form`.
    fn base_form_id(&self) -> Option<String> {
        Some("workflow_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let w = &self.workflow;
        set(
            &mut form,
            "#title",
            t("Edit %label workflow", &[("%label", Value::str(&w.label))]),
        );
        // EntityForm::buildForm(): addCacheableDependency($form, $entity).
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(
            cache,
            "tags",
            Value::str(&format!("config:workflows.workflow.{}", w.id)),
        );
        cache.insert("max-age", Value::Int(-1));
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Label", &[])),
                ("#maxlength", Value::Int(255)),
                ("#default_value", Value::str(&w.label)),
                ("#required", Value::Bool(true)),
            ])),
        );
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&w.id)),
                (
                    "#machine_name",
                    Value::Array(arr(&[(
                        "exists",
                        list(&["Drupal\\workflows\\Entity\\Workflow", "load"]),
                    )])),
                ),
                ("#disabled", Value::Bool(true)),
            ])),
        );

        // States.
        let mut header = PhpArray::new();
        header.insert("state", t("State", &[]));
        header.insert("weight", t("Weight", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut states_table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            ("#title", t("States", &[])),
            ("#empty", t("There are no states yet.", &[])),
            ("#tabledrag", drag("state-weight")),
        ]);
        let states = w.states();
        let delta = half(states.len());
        for s in &states {
            let mut links = PhpArray::new();
            links.insert(
                "edit",
                op_link(
                    "Edit",
                    url_value(
                        "entity.workflow.edit_state_form",
                        &[("workflow", &w.id), ("workflow_state", &s.id)],
                    ),
                ),
            );
            if self.deletable.contains(&s.id) {
                links.insert(
                    "delete",
                    op_link(
                        "Delete",
                        url_value(
                            "entity.workflow.delete_state_form",
                            &[("workflow", &w.id), ("workflow_state", &s.id)],
                        ),
                    ),
                );
            }
            states_table.insert(
                s.id.as_str(),
                Value::Array(arr(&[
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["draggable"]))])),
                    ),
                    (
                        "state",
                        Value::Array(arr(&[("#markup", Value::str(&s.label))])),
                    ),
                    ("#weight", Value::Int(s.weight)),
                    (
                        "weight",
                        weight_element(&s.label, s.weight, "state-weight", delta),
                    ),
                    (
                        "operations",
                        Value::Array(arr(&[
                            ("#type", Value::str("operations")),
                            ("#links", Value::Array(links)),
                        ])),
                    ),
                ])),
            );
        }
        let add_state = format!(
            "<a href=\"{}/add_state\">{}</a>",
            rupal_component::html::escape(&self.manage_path),
            php::to_str(&t("Add a new state", &[]))
        );
        set(
            &mut form,
            "states_container",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", t("States", &[])),
                ("#open", Value::Bool(true)),
                ("states", Value::Array(states_table)),
                (
                    "state_add",
                    Value::Array(arr(&[("#markup", Value::str(&add_state))])),
                ),
            ])),
        );

        // Transitions.
        let mut header = PhpArray::new();
        header.insert("label", t("Label", &[]));
        header.insert("weight", t("Weight", &[]));
        header.insert("from", t("From", &[]));
        header.insert("to", t("To", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            ("#title", t("Transitions", &[])),
            ("#empty", t("There are no transitions yet.", &[])),
            ("#tabledrag", drag("transition-weight")),
        ]);
        let transitions = w.transitions();
        let delta = half(transitions.len());
        let label_of = |id: &str| -> String {
            states
                .iter()
                .find(|s: &&State| s.id == id)
                .map(|s| s.label.clone())
                .unwrap_or_default()
        };
        for tr in &transitions {
            let mut links = PhpArray::new();
            links.insert(
                "edit",
                op_link(
                    "Edit",
                    url_value(
                        "entity.workflow.edit_transition_form",
                        &[("workflow", &w.id), ("workflow_transition", &tr.id)],
                    ),
                ),
            );
            links.insert(
                "delete",
                op_link(
                    "Delete",
                    url_value(
                        "entity.workflow.delete_transition_form",
                        &[("workflow", &w.id), ("workflow_transition", &tr.id)],
                    ),
                ),
            );
            // `Transition::from()`: the states in workflow (weight) order.
            let mut from = PhpArray::new();
            for s in states.iter().filter(|s| tr.from.contains(&s.id)) {
                from.insert(s.id.as_str(), Value::str(&s.label));
            }
            table.insert(
                tr.id.as_str(),
                Value::Array(arr(&[
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["draggable"]))])),
                    ),
                    (
                        "label",
                        Value::Array(arr(&[("#markup", Value::str(&tr.label))])),
                    ),
                    ("#weight", Value::Int(tr.weight)),
                    (
                        "weight",
                        weight_element(&tr.label, tr.weight, "transition-weight", delta),
                    ),
                    (
                        "from",
                        Value::Array(arr(&[
                            ("#theme", Value::str("item_list")),
                            ("#items", Value::Array(from)),
                            (
                                "#context",
                                Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                            ),
                        ])),
                    ),
                    (
                        "to",
                        Value::Array(arr(&[("#markup", Value::str(&label_of(&tr.to)))])),
                    ),
                    (
                        "operations",
                        Value::Array(arr(&[
                            ("#type", Value::str("operations")),
                            ("#links", Value::Array(links)),
                        ])),
                    ),
                ])),
            );
        }
        let add_transition = format!(
            "<a href=\"{}/add_transition\">{}</a>",
            rupal_component::html::escape(&self.manage_path),
            php::to_str(&t("Add a new transition", &[]))
        );
        set(
            &mut form,
            "transitions_container",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", t("Transitions", &[])),
                ("#open", Value::Bool(true)),
                ("transitions", Value::Array(table)),
                (
                    "transition_add",
                    Value::Array(arr(&[("#markup", Value::str(&add_transition))])),
                ),
            ])),
        );

        if w.type_id == "content_moderation" {
            set(
                &mut form,
                "type_settings",
                Value::Array(self.type_settings()),
            );
        }

        // EntityForm::actions() with default_admin's delete action link.
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
            ])),
        );
        actions.insert(
            "delete",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Delete", &[])),
                ("#access", Value::Bool(true)),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        (
                            "class",
                            list(&[
                                "use-ajax",
                                "action-link",
                                "action-link--danger",
                                "action-link--icon-trash",
                            ]),
                        ),
                        ("data-dialog-type", Value::str("modal")),
                        ("data-dialog-options", Value::str("{\"width\":880}")),
                    ])),
                ),
                (
                    "#url",
                    url_value("entity.workflow.delete_form", &[("workflow", &w.id)]),
                ),
                ("#weight", Value::Int(10)),
                (
                    "#attached",
                    Value::Array(arr(&[(
                        "library",
                        list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
                    )])),
                ),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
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
        method: &str,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" | "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl WorkflowEditForm {
    /// `ContentModerationConfigureForm::buildConfigurationForm()`.
    fn type_settings(&self) -> PhpArray {
        let w = &self.workflow;
        let mut header = PhpArray::new();
        header.insert("type", t("Items", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            ("#empty", t("There are no entity types.", &[])),
        ]);
        for (entity_type, label, selected) in &self.entity_types {
            let mut items = PhpArray::new();
            for s in selected {
                items.push(Value::str(s));
            }
            let mut url_params = PhpArray::new();
            url_params.insert("workflow", Value::str(&w.id));
            url_params.insert("entity_type_id", Value::str(entity_type));
            let url = rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                "content_moderation.workflow_type_edit_form",
                url_params,
                PhpArray::new(),
            ));
            let select = arr(&[
                ("title", t("Select", &[])),
                ("url", url),
                (
                    "attributes",
                    Value::Array(arr(&[
                        ("class", list(&["use-ajax"])),
                        ("data-dialog-type", Value::str("modal")),
                        ("data-dialog-options", Value::str("{\"width\":880}")),
                    ])),
                ),
            ]);
            table.insert(
                entity_type.as_str(),
                Value::Array(arr(&[
                    (
                        "type",
                        Value::Array(arr(&[
                            ("#type", Value::str("inline_template")),
                            (
                                "#template",
                                Value::str(
                                    "<strong>{{ label }}</strong><br><span id=\"selected-{{ entity_type_id }}\">{{ selected_bundles }}</span>",
                                ),
                            ),
                            (
                                "#context",
                                Value::Array(arr(&[
                                    (
                                        "label",
                                        t("@bundle types", &[("@bundle", Value::str(label))]),
                                    ),
                                    ("entity_type_id", Value::str(entity_type)),
                                    (
                                        "selected_bundles",
                                        Value::Array(arr(&[
                                            ("#theme", Value::str("item_list")),
                                            ("#items", Value::Array(items)),
                                            (
                                                "#context",
                                                Value::Array(arr(&[(
                                                    "list_style",
                                                    Value::str("comma-list"),
                                                )])),
                                            ),
                                            ("#empty", t("none", &[])),
                                        ])),
                                    ),
                                ])),
                            ),
                        ])),
                    ),
                    (
                        "operations",
                        Value::Array(arr(&[
                            ("#type", Value::str("operations")),
                            (
                                "#links",
                                Value::Array(arr(&[("select", Value::Array(select))])),
                            ),
                        ])),
                    ),
                ])),
            );
        }
        let mut options = PhpArray::new();
        for s in w.states() {
            options.insert(s.id.as_str(), Value::str(&s.label));
        }
        let default = w
            .type_settings
            .get("default_moderation_state")
            .map(php::to_str)
            .unwrap_or_else(|| "draft".into());
        arr(&[
            ("#tree", Value::Bool(true)),
            (
                "entity_types_container",
                Value::Array(arr(&[
                    ("#type", Value::str("details")),
                    ("#title", t("This workflow applies to:", &[])),
                    ("#open", Value::Bool(true)),
                    ("entity_types", Value::Array(table)),
                ])),
            ),
            (
                "workflow_settings",
                Value::Array(arr(&[
                    ("#type", Value::str("details")),
                    ("#title", t("Workflow Settings", &[])),
                    ("#open", Value::Bool(true)),
                    (
                        "default_moderation_state",
                        Value::Array(arr(&[
                            ("#title", t("Default moderation state", &[])),
                            ("#type", Value::str("select")),
                            ("#required", Value::Bool(true)),
                            ("#options", Value::Array(options)),
                            (
                                "#description",
                                t(
                                    "Select the state that new content will be assigned. This state will appear as the default in content forms and the available target states will be based on the transitions available from this state.",
                                    &[],
                                ),
                            ),
                            ("#default_value", Value::str(&default)),
                        ])),
                    ),
                ])),
            ),
        ])
    }

    /// `WorkflowEditForm::copyFormValuesToEntity()` (label, state and
    /// transition weights), the type settings submit
    /// (`default_moderation_state`) and `save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut values = self.values.clone();
        let label = state
            .get_value("label")
            .map(php::to_str)
            .unwrap_or_default();
        values.insert("label", Value::str(&label));
        let mut settings = self.workflow.type_settings.clone();
        for (group, key) in [("states", "states"), ("transitions", "transitions")] {
            let Some(Value::Array(submitted)) = state.get_value(group).cloned() else {
                continue;
            };
            let Some(Value::Array(stored)) = settings.get_mut(key) else {
                continue;
            };
            for (id, row) in submitted.iter() {
                let Some(weight) = row.get("weight") else {
                    continue;
                };
                if let Some(Value::Array(item)) = stored.get_mut(id.clone()) {
                    item.insert("weight", Value::Int(rupal_typed_data::php::to_int(weight)));
                }
            }
        }
        if self.workflow.type_id == "content_moderation"
            && let Some(Value::Array(ts)) = state.get_value("type_settings").cloned()
            && let Some(default) = ts
                .get("workflow_settings")
                .and_then(|s| s.get("default_moderation_state"))
        {
            settings.insert(
                "default_moderation_state",
                Value::str(&php::to_str(default)),
            );
        }
        values.insert("type_settings", Value::Array(settings));
        let langcode = values
            .get("langcode")
            .map(php::to_str)
            .unwrap_or_else(|| "en".into());
        rupal_field::crud::save_config_entity(
            &self.services.conn,
            "workflow",
            values,
            &langcode,
            false,
        )
        .await
        .map_err(form_err)?;
        ctx.messenger.add_message(
            t(
                "Saved the %label Workflow.",
                &[("%label", Value::str(&label))],
            ),
            "status",
        );
        Ok(())
    }
}

async fn edit_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let (workflow, values) = route_workflow(ctx)?;
    let selected = |entity_type: &str| -> Vec<String> {
        match workflow
            .type_settings
            .get("entity_types")
            .and_then(|e| e.get(entity_type))
        {
            Some(Value::Array(a)) => a.iter().map(|(_, v)| php::to_str(v)).collect(),
            _ => Vec::new(),
        }
    };
    let mut entity_types = Vec::new();
    for (id, label, module, prefix, label_key) in MODERATABLE {
        if !ctx.module_exists(module) {
            continue;
        }
        let chosen = selected(id);
        let labels = bundles(ctx, prefix, label_key)
            .into_iter()
            .filter(|(b, _)| chosen.contains(b))
            .map(|(_, l)| l)
            .collect();
        entity_types.push(((*id).to_owned(), (*label).to_owned(), labels));
    }
    let deletable = workflow
        .states()
        .iter()
        .filter(|s| can_delete_state(ctx, &workflow, &s.id))
        .map(|s| s.id.clone())
        .collect();
    let manage_path = ctx.url_path(&format!(
        "/admin/config/workflow/workflows/manage/{}",
        workflow.id
    ));
    let form = WorkflowEditForm {
        workflow,
        values,
        entity_types,
        deletable,
        services: request.services.clone(),
        manage_path,
    };
    let fctx = rupal_page::form::form_context(ctx, request);
    rupal_page::form::run_form(&form, fctx).await
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the workflow forms need the request".into())
}

/// `entity_form.workflow.edit` (`entity.workflow.edit_form`).
#[plugin(Controller, id = "entity_form.workflow.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.workflow.edit"),
})]
#[derive(Debug)]
pub struct WorkflowEditController;

impl CreatePlugin<Controller> for WorkflowEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for WorkflowEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { edit_page(ctx, request).await })
    }
}
