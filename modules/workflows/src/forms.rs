//! The state and transition forms (`WorkflowStateAddForm`,
//! `WorkflowStateEditForm`, `WorkflowTransitionAddForm`,
//! `WorkflowTransitionEditForm` with content_moderation's
//! `ContentModerationStateForm`), the delete forms (`WorkflowStateDeleteForm`,
//! `WorkflowTransitionDeleteForm`, `WorkflowDeleteForm`) and `WorkflowAddForm`.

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
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::form::{can_delete_state, form_err, route_workflow, setup, url_value};
use crate::{Workflow, arr, list};

/// Which state or transition form.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    AddState,
    EditState(String),
    AddTransition,
    EditTransition(String),
}

/// PHP `ksort()` of string keys.
fn ksort(a: &PhpArray) -> PhpArray {
    let mut items: Vec<(ArrayKey, Value)> = a.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    items.sort_by_key(|x| x.0.to_php_string());
    let mut out = PhpArray::new();
    for (k, v) in items {
        out.insert(k, v);
    }
    out
}

/// `WorkflowTypeBase::getNextWeight()`.
fn next_weight(items: &PhpArray) -> i64 {
    items.iter().fold(0, |carry, (_, item)| {
        carry.max(rupal_typed_data::php::to_int(item.get("weight").unwrap_or(&Value::Int(0))) + 1)
    })
}

fn sub(settings: &PhpArray, key: &str) -> PhpArray {
    match settings.get(key) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `array_filter($values['from'])` as the sorted list of state IDs
/// (`setTransitionFromStates()`).
fn from_ids(state: &FormState) -> Vec<String> {
    let mut ids: Vec<String> = match state.get_value("from") {
        Some(Value::Array(a)) => a
            .iter()
            .filter(|(_, v)| !rupal_render::markup::php_empty(v))
            .map(|(_, v)| php::to_str(v))
            .collect(),
        _ => Vec::new(),
    };
    ids.sort();
    ids
}

/// `Workflow::save()` of a changed workflow: the type settings in
/// `ContentModeration::getConfiguration()` order (states and entity types
/// sorted by key), then the config entity.
async fn save_workflow(
    services: &RequestServices,
    mut values: PhpArray,
    mut settings: PhpArray,
    is_new: bool,
) -> rupal_form::Result<()> {
    if php::str_of(&values, "type") == "content_moderation" {
        for key in ["states", "entity_types"] {
            if let Some(Value::Array(a)) = settings.get(key) {
                let sorted = ksort(a);
                settings.insert(key, Value::Array(sorted));
            }
        }
    }
    // `Config::save()` casts through the schema: the mappings of states
    // (`workflows.state` + `content_moderation.state`) and transitions
    // (`workflows.transition`) in schema key order.
    for (key, order) in [
        (
            "states",
            &["label", "weight", "published", "default_revision"][..],
        ),
        ("transitions", &["label", "from", "to", "weight"][..]),
    ] {
        if let Some(Value::Array(items)) = settings.get(key) {
            let mut out = PhpArray::new();
            for (id, item) in items.iter() {
                out.insert(id.clone(), schema_order(item, order));
            }
            settings.insert(key, Value::Array(out));
        }
    }
    values.insert("type_settings", Value::Array(settings));
    let langcode = values
        .get("langcode")
        .map(php::to_str)
        .unwrap_or_else(|| "en".into());
    rupal_field::crud::save_config_entity(&services.conn, "workflow", values, &langcode, is_new)
        .await
        .map_err(form_err)?;
    Ok(())
}

/// A mapping with the keys of `order` first (in that order), then the
/// others.
fn schema_order(item: &Value, order: &[&str]) -> Value {
    let Value::Array(a) = item else {
        return item.clone();
    };
    let mut out = PhpArray::new();
    for key in order {
        if let Some(v) = a.get(*key) {
            out.insert(*key, v.clone());
        }
    }
    for (k, v) in a.iter() {
        if out.get(k.clone()).is_none() {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Array(out)
}

/// `ContentModerationStateForm::buildConfigurationForm()`.
fn moderation_state_settings(w: &Workflow, state: Option<&str>) -> PhpArray {
    let current = state.and_then(|s| w.state(s));
    let required = state.is_some_and(|s| w.required_states().contains(&s));
    let checkbox = |title: &str, description: &str, value: bool| {
        Value::Array(arr(&[
            ("#type", Value::str("checkbox")),
            ("#title", t(title, &[])),
            ("#description", t(description, &[])),
            ("#default_value", Value::Bool(value)),
            ("#disabled", Value::Bool(required)),
        ]))
    };
    arr(&[
        ("#tree", Value::Bool(true)),
        (
            "published",
            checkbox(
                "Published",
                "When content reaches this state it should be published.",
                current.as_ref().is_some_and(|s| s.published),
            ),
        ),
        (
            "default_revision",
            checkbox(
                "Default revision",
                "When content reaches this state it should be made the default revision; this is implied for published states.",
                current.as_ref().is_some_and(|s| s.default_revision),
            ),
        ),
    ])
}

/// The add and edit forms of states and transitions.
#[derive(Clone)]
pub struct WorkflowItemForm {
    item: Item,
    workflow: Workflow,
    values: PhpArray,
    /// The access of the delete link.
    can_delete: bool,
    services: RequestServices,
}

impl std::fmt::Debug for WorkflowItemForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WorkflowItemForm({:?})", self.item)
    }
}

impl WorkflowItemForm {
    fn moderated(&self) -> bool {
        self.workflow.type_id == "content_moderation"
    }

    fn state_options(&self) -> PhpArray {
        let mut options = PhpArray::new();
        for s in self.workflow.states() {
            options.insert(s.id.as_str(), Value::str(&s.label));
        }
        options
    }

    fn label_field(title: &str, value: &str) -> Value {
        Value::Array(arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t(title, &[])),
            ("#maxlength", Value::Int(255)),
            ("#default_value", Value::str(value)),
            ("#required", Value::Bool(true)),
        ]))
    }

    fn machine_name(id: Option<&str>) -> Value {
        let mut el = arr(&[("#type", Value::str("machine_name"))]);
        if let Some(id) = id {
            el.insert("#default_value", Value::str(id));
        }
        el.insert(
            "#machine_name",
            Value::Array(arr(&[("exists", Value::str("::exists"))])),
        );
        if id.is_some() {
            el.insert("#disabled", Value::Bool(true));
        }
        Value::Array(el)
    }

    /// `WorkflowStateEditForm::form()`: the transitions from the state.
    fn transitions_table(&self, state_id: &str) -> Value {
        let w = &self.workflow;
        let mut header = PhpArray::new();
        header.insert("label", t("Transition", &[]));
        header.insert("state", t("To", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#empty",
                t("There are no transitions to or from this state yet.", &[]),
            ),
        ]);
        for tr in w
            .transitions()
            .into_iter()
            .filter(|tr| tr.from.iter().any(|f| f == state_id))
        {
            let mut links = PhpArray::new();
            for (key, title, route) in [
                ("edit", "Edit", "entity.workflow.edit_transition_form"),
                ("delete", "Delete", "entity.workflow.delete_transition_form"),
            ] {
                links.insert(
                    key,
                    Value::Array(arr(&[
                        ("title", t(title, &[])),
                        (
                            "url",
                            url_value(
                                route,
                                &[("workflow", &w.id), ("workflow_transition", &tr.id)],
                            ),
                        ),
                    ])),
                );
            }
            let to = w.state(&tr.to).map(|s| s.label).unwrap_or_default();
            table.insert(
                tr.id.as_str(),
                Value::Array(arr(&[
                    (
                        "label",
                        Value::Array(arr(&[("#markup", Value::str(&tr.label))])),
                    ),
                    ("state", Value::Array(arr(&[("#markup", Value::str(&to))]))),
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
        Value::Array(table)
    }

    fn actions(&self) -> PhpArray {
        let w = &self.workflow;
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
            ])),
        );
        let delete = match &self.item {
            Item::EditState(id) => Some((
                "entity.workflow.delete_state_form",
                "workflow_state",
                id.as_str(),
            )),
            Item::EditTransition(id) => Some((
                "entity.workflow.delete_transition_form",
                "workflow_transition",
                id.as_str(),
            )),
            _ => None,
        };
        if let Some((route, param, id)) = delete {
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    ("#access", Value::Bool(self.can_delete)),
                    // default_admin's entity form alter replaces the
                    // `button button--danger` classes.
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&[
                                "action-link",
                                "action-link--danger",
                                "action-link--icon-trash",
                            ]),
                        )])),
                    ),
                    (
                        "#url",
                        url_value(route, &[("workflow", &w.id), (param, id)]),
                    ),
                ])),
            );
        }
        rupal_entity_form::actions_element(actions)
    }

    /// The duplicate transition check of the transition forms.
    fn validate_transition(&self, state: &mut FormState) -> rupal_form::Result<()> {
        let w = &self.workflow;
        let to = state.get_value("to").map(php::to_str).unwrap_or_default();
        let own = match &self.item {
            Item::EditTransition(id) => Some(id.as_str()),
            _ => None,
        };
        for from in from_ids(state) {
            let existing = w
                .transitions()
                .into_iter()
                .find(|tr| tr.to == to && tr.from.contains(&from));
            if let Some(existing) = existing
                && Some(existing.id.as_str()) != own
            {
                let label = |id: &str| w.state(id).map(|s| s.label).unwrap_or_default();
                state.set_error_by_name(
                    &format!("from][{from}"),
                    t(
                        "The transition from %from to %to already exists.",
                        &[
                            ("%from", Value::str(&label(&from))),
                            ("%to", Value::str(&label(&to))),
                        ],
                    ),
                )?;
            }
        }
        Ok(())
    }

    /// `copyFormValuesToEntity()`, the type settings submit and `save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let w = &self.workflow;
        let mut settings = w.type_settings.clone();
        let mut states = sub(&settings, "states");
        let mut transitions = sub(&settings, "transitions");
        let label = state
            .get_value("label")
            .map(php::to_str)
            .unwrap_or_default();
        let id = match &self.item {
            Item::EditState(id) | Item::EditTransition(id) => id.clone(),
            _ => state.get_value("id").map(php::to_str).unwrap_or_default(),
        };
        let message = match &self.item {
            Item::AddState | Item::EditState(_) => {
                if self.item == Item::AddState {
                    // addState(): label and the next weight, sorted by ID.
                    let weight = next_weight(&states);
                    states.insert(
                        id.as_str(),
                        Value::Array(arr(&[
                            ("label", Value::str(&label)),
                            ("weight", Value::Int(weight)),
                        ])),
                    );
                    states = ksort(&states);
                } else if let Some(Value::Array(s)) = states.get_mut(id.as_str()) {
                    s.insert("label", Value::str(&label));
                }
                // WorkflowTypeStateFormBase::submitConfigurationForm():
                // `$values + $configuration['states'][$id]`.
                if self.moderated() {
                    let ts = match state.get_value("type_settings") {
                        Some(Value::Array(a)) => a.clone(),
                        _ => PhpArray::new(),
                    };
                    let mut merged = PhpArray::new();
                    for key in ["published", "default_revision"] {
                        let on = ts
                            .get(key)
                            .is_some_and(|v| !rupal_render::markup::php_empty(v));
                        merged.insert(key, Value::Bool(on));
                    }
                    if let Some(Value::Array(existing)) = states.get(id.as_str()) {
                        for (k, v) in existing.iter() {
                            if merged.get(k.clone()).is_none() {
                                merged.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    states.insert(id.as_str(), Value::Array(merged));
                }
                if self.item == Item::AddState {
                    "Created %label state."
                } else {
                    "Saved %label state."
                }
            }
            Item::AddTransition => {
                let to = state.get_value("to").map(php::to_str).unwrap_or_default();
                let weight = next_weight(&transitions);
                let mut from = PhpArray::new();
                for f in from_ids(state) {
                    from.push(Value::str(&f));
                }
                transitions.insert(
                    id.as_str(),
                    Value::Array(arr(&[
                        ("label", Value::str(&label)),
                        ("from", Value::Array(from)),
                        ("to", Value::str(&to)),
                        ("weight", Value::Int(weight)),
                    ])),
                );
                transitions = ksort(&transitions);
                "Created %label transition."
            }
            Item::EditTransition(_) => {
                if let Some(Value::Array(tr)) = transitions.get_mut(id.as_str()) {
                    tr.insert("label", Value::str(&label));
                    let mut from = PhpArray::new();
                    for f in from_ids(state) {
                        from.push(Value::str(&f));
                    }
                    tr.insert("from", Value::Array(from));
                }
                "Saved %label transition."
            }
        };
        settings.insert("states", Value::Array(states));
        settings.insert("transitions", Value::Array(transitions));
        save_workflow(&self.services, self.values.clone(), settings, false).await?;
        ctx.messenger
            .add_message(t(message, &[("%label", Value::str(&label))]), "status");
        state.set_redirect(
            "entity.workflow.edit_form",
            arr(&[("workflow", Value::str(&w.id))]),
        );
        Ok(())
    }
}

#[async_trait]
impl FormInterface for WorkflowItemForm {
    fn form_id(&self) -> String {
        match self.item {
            Item::AddState => "workflow_state_add_form",
            Item::EditState(_) => "workflow_state_edit_form",
            Item::AddTransition => "workflow_transition_add_form",
            Item::EditTransition(_) => "workflow_transition_edit_form",
        }
        .into()
    }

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
        rupal_entity_form::add_cache_dependency(
            &mut form,
            &format!("config:workflows.workflow.{}", w.id),
            true,
        );
        match &self.item {
            Item::AddState | Item::EditState(_) => {
                let current = match &self.item {
                    Item::EditState(id) => w.state(id),
                    _ => None,
                };
                let label = current
                    .as_ref()
                    .map(|s| s.label.clone())
                    .unwrap_or_default();
                set(&mut form, "label", Self::label_field("State label", &label));
                set(
                    &mut form,
                    "id",
                    Self::machine_name(current.as_ref().map(|s| s.id.as_str())),
                );
                if self.moderated() {
                    set(
                        &mut form,
                        "type_settings",
                        Value::Array(moderation_state_settings(
                            w,
                            current.as_ref().map(|s| s.id.as_str()),
                        )),
                    );
                }
                if let Some(s) = &current {
                    set(&mut form, "transitions", self.transitions_table(&s.id));
                }
            }
            Item::AddTransition | Item::EditTransition(_) => {
                let current = match &self.item {
                    Item::EditTransition(id) => w.transition(id),
                    _ => None,
                };
                let label = current
                    .as_ref()
                    .map(|t| t.label.clone())
                    .unwrap_or_default();
                set(
                    &mut form,
                    "label",
                    Self::label_field("Transition label", &label),
                );
                match &current {
                    Some(tr) => set(
                        &mut form,
                        "id",
                        Value::Array(arr(&[
                            ("#type", Value::str("value")),
                            ("#value", Value::str(&tr.id)),
                        ])),
                    ),
                    None => set(&mut form, "id", Self::machine_name(None)),
                }
                // `array_keys($transition->from())`: the from states in
                // workflow order.
                let mut from = PhpArray::new();
                if let Some(tr) = &current {
                    for s in w.states().iter().filter(|s| tr.from.contains(&s.id)) {
                        from.push(Value::str(&s.id));
                    }
                }
                set(
                    &mut form,
                    "from",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkboxes")),
                        ("#title", t("From", &[])),
                        ("#required", Value::Bool(true)),
                        ("#default_value", Value::Array(from)),
                        ("#options", Value::Array(self.state_options())),
                    ])),
                );
                let mut to = arr(&[
                    ("#type", Value::str("radios")),
                    ("#title", t("To", &[])),
                    ("#required", Value::Bool(true)),
                ]);
                if let Some(tr) = &current {
                    to.insert("#default_value", Value::str(&tr.to));
                }
                to.insert("#options", Value::Array(self.state_options()));
                if current.is_some() {
                    to.insert("#disabled", Value::Bool(true));
                }
                set(&mut form, "to", Value::Array(to));
            }
        }
        set(&mut form, "actions", Value::Array(self.actions()));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match self.item {
            Item::AddTransition | Item::EditTransition(_) => self.validate_transition(state),
            _ => Ok(()),
        }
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
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `content_moderation_state` rows of a workflow (and state):
/// `workflowHasData()`, `workflowStateHasData()`.
async fn has_data(
    services: &RequestServices,
    workflow: &str,
    state: Option<&str>,
) -> Result<bool, PageError> {
    let mut sql =
        "SELECT COUNT(*) AS [n] FROM {content_moderation_state_field_data} WHERE [workflow] = :w"
            .to_owned();
    let mut args = rupal_database::args![":w" => workflow];
    if let Some(s) = state {
        sql.push_str(" AND [moderation_state] = :s");
        args = rupal_database::args![":w" => workflow, ":s" => s];
    }
    let rows = services.conn.fetch_all(&sql, &args).await.map_err(setup)?;
    Ok(rows
        .first()
        .and_then(|r| r.get("n"))
        .and_then(rupal_database::Value::as_i64)
        .is_some_and(|n| n > 0))
}

/// Which delete form.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Delete {
    State(String),
    Transition(String),
    Workflow,
}

/// `WorkflowStateDeleteForm`, `WorkflowTransitionDeleteForm` and
/// `WorkflowDeleteForm`.
#[derive(Clone)]
pub struct WorkflowDeleteForm {
    what: Delete,
    workflow: Workflow,
    values: PhpArray,
    /// The workflow (state) has content (the form only explains that).
    in_use: bool,
    services: RequestServices,
}

impl std::fmt::Debug for WorkflowDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WorkflowDeleteForm({:?})", self.what)
    }
}

impl WorkflowDeleteForm {
    fn question(&self) -> Value {
        let w = &self.workflow;
        match &self.what {
            Delete::State(id) => t(
                "Are you sure you want to delete %state from %workflow?",
                &[
                    (
                        "%state",
                        Value::str(&w.state(id).map(|s| s.label).unwrap_or_default()),
                    ),
                    ("%workflow", Value::str(&w.label)),
                ],
            ),
            Delete::Transition(id) => t(
                "Are you sure you want to delete %transition from %workflow?",
                &[
                    (
                        "%transition",
                        Value::str(&w.transition(id).map(|t| t.label).unwrap_or_default()),
                    ),
                    ("%workflow", Value::str(&w.label)),
                ],
            ),
            Delete::Workflow => t(
                "Are you sure you want to delete %name?",
                &[("%name", Value::str(&w.label))],
            ),
        }
    }

    fn cancel(&self) -> rupal_routing::Url {
        let mut params = PhpArray::new();
        let route = if self.what == Delete::Workflow {
            "entity.workflow.collection"
        } else {
            params.insert("workflow", Value::str(&self.workflow.id));
            "entity.workflow.edit_form"
        };
        rupal_routing::Url::from_route(route, params, PhpArray::new())
    }
}

#[async_trait]
impl FormInterface for WorkflowDeleteForm {
    fn form_id(&self) -> String {
        match self.what {
            Delete::State(_) => "workflow_state_delete_form",
            Delete::Transition(_) => "workflow_transition_delete_form",
            Delete::Workflow => "workflow_delete_form",
        }
        .into()
    }

    /// `EntityConfirmFormBase`: `workflow_confirm_form` for the workflow;
    /// the state and transition forms are plain `ConfirmFormBase` forms.
    fn base_form_id(&self) -> Option<String> {
        (self.what == Delete::Workflow).then(|| "workflow_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.in_use {
            set(&mut form, "#title", self.question());
            let text = if self.what == Delete::Workflow {
                "This workflow is in use. You cannot remove this workflow until you have removed all content using it."
            } else {
                "This workflow state is in use. You cannot remove this workflow state until you have removed all content using it."
            };
            set(
                &mut form,
                "description",
                Value::Array(arr(&[("#markup", t(text, &[]))])),
            );
            return Ok(form);
        }
        let mut form = rupal_entity_form::confirm_form(
            form,
            &format!("config:workflows.workflow.{}", self.workflow.id),
            self.question(),
            &self.cancel(),
        );
        // The state and transition forms are `ConfirmFormBase` forms: no
        // cacheable dependency on the workflow (FormBuilder makes the form
        // token uncacheable).
        if self.what != Delete::Workflow {
            form.remove("#cache");
        }
        // default_admin's form alter: the cancel link of a confirm form is a
        // secondary button.
        if let Some(Value::Array(actions)) = form.get_mut("actions")
            && let Some(Value::Array(cancel)) = actions.get_mut("cancel")
        {
            php::push(
                php::arr_mut(cancel, "#attributes"),
                "class",
                Value::str("button--secondary"),
            );
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if self.in_use {
            return Ok(());
        }
        let w = &self.workflow;
        let (message, label) = match &self.what {
            Delete::State(id) => {
                let label = w.state(id).map(|s| s.label).unwrap_or_default();
                let mut settings = w.type_settings.clone();
                settings.insert("transitions", Value::Array(delete_state_transitions(w, id)));
                let mut states = sub(&settings, "states");
                states.remove(id.as_str());
                settings.insert("states", Value::Array(states));
                save_workflow(&self.services, self.values.clone(), settings, false).await?;
                ("State %label deleted.", label)
            }
            Delete::Transition(id) => {
                let label = w.transition(id).map(|t| t.label).unwrap_or_default();
                let mut settings = w.type_settings.clone();
                let mut transitions = sub(&settings, "transitions");
                transitions.remove(id.as_str());
                settings.insert("transitions", Value::Array(transitions));
                save_workflow(&self.services, self.values.clone(), settings, false).await?;
                ("%label transition deleted.", label)
            }
            Delete::Workflow => {
                rupal_field::crud::delete_config(
                    &self.services.conn,
                    &format!("workflows.workflow.{}", w.id),
                )
                .await
                .map_err(form_err)?;
                rupal_field::crud::invalidate(&self.services.conn, &["config:workflow_list"])
                    .await
                    .map_err(form_err)?;
                ("Workflow %label deleted.", w.label.clone())
            }
        };
        ctx.messenger
            .add_message(t(message, &[("%label", Value::str(&label))]), "status");
        if self.what == Delete::Workflow {
            state.set_redirect("entity.workflow.collection", PhpArray::new());
        } else {
            state.set_redirect(
                "entity.workflow.edit_form",
                arr(&[("workflow", Value::str(&w.id))]),
            );
        }
        Ok(())
    }
}

/// `WorkflowTypeBase::deleteState()` on the transitions: a transition to
/// the state goes, the state leaves the `from` lists, a transition without
/// `from` states goes.
fn delete_state_transitions(w: &Workflow, state_id: &str) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in sub(&w.type_settings, "transitions").iter() {
        let Value::Array(tr) = v else {
            continue;
        };
        if tr.get("to").map(php::to_str).as_deref() == Some(state_id) {
            continue;
        }
        let from: Vec<String> = match tr.get("from") {
            Some(Value::Array(f)) => f.iter().map(|(_, s)| php::to_str(s)).collect(),
            _ => Vec::new(),
        };
        if !from.iter().any(|f| f == state_id) {
            out.insert(k.clone(), v.clone());
            continue;
        }
        let mut rest: Vec<String> = from.into_iter().filter(|f| f != state_id).collect();
        if rest.is_empty() {
            continue;
        }
        rest.sort();
        let mut list = PhpArray::new();
        for f in rest {
            list.push(Value::str(&f));
        }
        let mut tr = tr.clone();
        tr.insert("from", Value::Array(list));
        out.insert(k.clone(), Value::Array(tr));
    }
    out
}

/// `WorkflowAddForm`.
#[derive(Clone)]
pub struct WorkflowAddForm {
    services: RequestServices,
}

impl std::fmt::Debug for WorkflowAddForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WorkflowAddForm")
    }
}

/// `ContentModeration::defaultConfiguration()`.
fn content_moderation_defaults() -> PhpArray {
    let state = |label: &str, published: bool, weight: i64| {
        Value::Array(arr(&[
            ("label", Value::str(label)),
            ("published", Value::Bool(published)),
            ("default_revision", Value::Bool(published)),
            ("weight", Value::Int(weight)),
        ]))
    };
    let transition = |label: &str, to: &str, weight: i64| {
        Value::Array(arr(&[
            ("label", Value::str(label)),
            ("to", Value::str(to)),
            ("weight", Value::Int(weight)),
            ("from", list(&["draft", "published"])),
        ]))
    };
    arr(&[
        (
            "states",
            Value::Array(arr(&[
                ("draft", state("Draft", false, 0)),
                ("published", state("Published", true, 1)),
            ])),
        ),
        (
            "transitions",
            Value::Array(arr(&[
                (
                    "create_new_draft",
                    transition("Create New Draft", "draft", 0),
                ),
                ("publish", transition("Publish", "published", 1)),
            ])),
        ),
        ("entity_types", Value::Array(PhpArray::new())),
    ])
}

#[async_trait]
impl FormInterface for WorkflowAddForm {
    fn form_id(&self) -> String {
        "workflow_add_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("workflow_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // EntityController::addTitle() of the route.
        set(
            &mut form,
            "#title",
            t(
                "Add @entity-type",
                &[("@entity-type", Value::str("workflow"))],
            ),
        );
        set(
            &mut form,
            "label",
            WorkflowItemForm::label_field("Label", ""),
        );
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::Null),
                (
                    "#machine_name",
                    Value::Array(arr(&[(
                        "exists",
                        list(&["Drupal\\workflows\\Entity\\Workflow", "load"]),
                    )])),
                ),
            ])),
        );
        set(
            &mut form,
            "workflow_type",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#title", t("Workflow type", &[])),
                ("#required", Value::Bool(true)),
                (
                    "#options",
                    Value::Array(arr(&[("content_moderation", t("Content moderation", &[]))])),
                ),
            ])),
        );
        let actions = arr(&[(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
            ])),
        )]);
        set(
            &mut form,
            "actions",
            Value::Array(rupal_entity_form::actions_element(actions)),
        );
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
            "save" => {
                let label = state
                    .get_value("label")
                    .map(php::to_str)
                    .unwrap_or_default();
                let id = state.get_value("id").map(php::to_str).unwrap_or_default();
                let type_id = state
                    .get_value("workflow_type")
                    .map(php::to_str)
                    .unwrap_or_default();
                if type_id != "content_moderation" {
                    return Err(form_err(format!("workflow type {type_id} is not ported")));
                }
                let values = arr(&[
                    (
                        "dependencies",
                        Value::Array(arr(&[("module", list(&["content_moderation"]))])),
                    ),
                    ("id", Value::str(&id)),
                    ("label", Value::str(&label)),
                    ("type", Value::str(&type_id)),
                ]);
                save_workflow(&self.services, values, content_moderation_defaults(), true).await?;
                ctx.messenger.add_message(
                    t(
                        "Created the %label Workflow.",
                        &[("%label", Value::str(&label))],
                    ),
                    "status",
                );
                state.set_redirect(
                    "entity.workflow.edit_form",
                    arr(&[("workflow", Value::str(&id))]),
                );
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the workflow forms need the request".into())
}

/// The form context with the `exists` callbacks of the machine names.
fn form_context(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    workflow: Option<&Workflow>,
    workflows: Vec<String>,
) -> FormContext {
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists("Drupal\\workflows\\Entity\\Workflow::load", move |v| {
        workflows.iter().any(|w| w == v)
    });
    if let Some(w) = workflow {
        let states: Vec<String> = w.states().into_iter().map(|s| s.id).collect();
        let transitions: Vec<String> = w.transitions().into_iter().map(|t| t.id).collect();
        let is_state = ctx.request.route.contains("state");
        callbacks.exists("::exists", move |v| {
            if is_state {
                states.iter().any(|s| s == v)
            } else {
                transitions.iter().any(|t| t == v)
            }
        });
    }
    fctx.callbacks = Arc::new(callbacks);
    fctx
}

async fn item_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    kind: &str,
) -> Result<ControllerResponse, PageError> {
    let (workflow, values) = route_workflow(ctx)?;
    let param = |name: &str| ctx.request.raw_parameter(name).map(str::to_owned);
    let item = match kind {
        "add-state" => Item::AddState,
        "edit-state" => Item::EditState(param("workflow_state").ok_or(PageError::NotFound)?),
        "add-transition" => Item::AddTransition,
        _ => Item::EditTransition(param("workflow_transition").ok_or(PageError::NotFound)?),
    };
    let exists = match &item {
        Item::EditState(id) => workflow.state(id).is_some(),
        Item::EditTransition(id) => workflow.transition(id).is_some(),
        _ => true,
    };
    if !exists {
        return Err(PageError::NotFound);
    }
    let can_delete = match &item {
        Item::EditState(id) => can_delete_state(ctx, &workflow, id),
        Item::EditTransition(_) => ctx.account.has_permission("administer workflows"),
        _ => false,
    };
    let fctx = form_context(ctx, request, Some(&workflow), Vec::new());
    let form = WorkflowItemForm {
        item,
        workflow,
        values,
        can_delete,
        services: request.services.clone(),
    };
    rupal_page::form::run_form(&form, fctx).await
}

async fn delete_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    kind: &str,
) -> Result<ControllerResponse, PageError> {
    let (workflow, values) = route_workflow(ctx)?;
    let param = |name: &str| ctx.request.raw_parameter(name).map(str::to_owned);
    let what = match kind {
        "state" => Delete::State(param("workflow_state").ok_or(PageError::NotFound)?),
        "transition" => {
            Delete::Transition(param("workflow_transition").ok_or(PageError::NotFound)?)
        }
        _ => Delete::Workflow,
    };
    let in_use = match &what {
        Delete::State(id) => {
            if workflow.state(id).is_none() {
                return Err(PageError::NotFound);
            }
            workflow.type_id == "content_moderation"
                && has_data(&request.services, &workflow.id, Some(id)).await?
        }
        Delete::Transition(id) => {
            if workflow.transition(id).is_none() {
                return Err(PageError::NotFound);
            }
            false
        }
        Delete::Workflow => {
            workflow.type_id == "content_moderation"
                && has_data(&request.services, &workflow.id, None).await?
        }
    };
    let form = WorkflowDeleteForm {
        what,
        workflow,
        values,
        in_use,
        services: request.services.clone(),
    };
    let fctx = rupal_page::form::form_context(ctx, request);
    rupal_page::form::run_form(&form, fctx).await
}

async fn add_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let workflows = ctx
        .config
        .with_prefix("workflows.workflow.")
        .map(|(k, _)| k.trim_start_matches("workflows.workflow.").to_owned())
        .collect();
    let fctx = form_context(ctx, request, None, workflows);
    let form = WorkflowAddForm {
        services: request.services.clone(),
    };
    rupal_page::form::run_form(&form, fctx).await
}

macro_rules! workflow_controller {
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

workflow_controller!(
    WorkflowAddController,
    "entity_form.workflow.add",
    |ctx, request| add_page(ctx, request)
);
workflow_controller!(
    WorkflowAddStateController,
    "entity_form.workflow.add-state",
    |ctx, request| item_page(ctx, request, "add-state")
);
workflow_controller!(
    WorkflowEditStateController,
    "entity_form.workflow.edit-state",
    |ctx, request| item_page(ctx, request, "edit-state")
);
workflow_controller!(
    WorkflowAddTransitionController,
    "entity_form.workflow.add-transition",
    |ctx, request| item_page(ctx, request, "add-transition")
);
workflow_controller!(
    WorkflowEditTransitionController,
    "entity_form.workflow.edit-transition",
    |ctx, request| item_page(ctx, request, "edit-transition")
);
workflow_controller!(
    WorkflowDeleteController,
    "entity_form.workflow.delete",
    |ctx, request| delete_page(ctx, request, "workflow")
);
workflow_controller!(
    WorkflowStateDeleteController,
    "Drupal\\workflows\\Form\\WorkflowStateDeleteForm",
    |ctx, request| delete_page(ctx, request, "state")
);
workflow_controller!(
    WorkflowTransitionDeleteController,
    "Drupal\\workflows\\Form\\WorkflowTransitionDeleteForm",
    |ctx, request| delete_page(ctx, request, "transition")
);
