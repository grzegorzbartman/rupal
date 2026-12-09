//! `ContentModerationConfigureEntityTypesForm`
//! (`content_moderation.workflow_type_edit_form`, the "Select" link of an
//! entity type on the workflow edit form):
//! the bundles of one entity type that no other workflow moderates, as a
//! `tableselect`, and the no-JS save of the chosen bundles into
//! `type_settings.entity_types`; the buttons' `#ajax` callback
//! `ajaxCallback()` (`CloseDialogCommand` + `HtmlCommand` with the selected
//! bundles on the edit form): Drupal's AJAX
//! commands on the legacy path, out-of-band swaps for htmx in Rupal themes.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::form::{FormAjaxCallback, FormAjaxFuture};
use rupal_page::{PageContext, PageError, RequestServices};
use rupal_php_compat::{PhpArray, Value};

use crate::form::{MODERATABLE, bundles, form_err, route_workflow};
use crate::{Workflow, arr};

/// `getPluralLabel()` of the bundle entity type of a moderatable type.
fn bundle_plural_label(entity_type: &str) -> &'static str {
    match entity_type {
        "node" => "content types",
        "block_content" => "block types",
        "media" => "media types",
        _ => "vocabularies",
    }
}

/// The selected bundles of an entity type in a workflow
/// (`appliesToEntityTypeAndBundle()`).
fn selected(workflow: &Workflow, entity_type: &str) -> Vec<String> {
    match workflow
        .type_settings
        .get("entity_types")
        .and_then(|e| e.get(entity_type))
    {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| php::to_str(v)).collect(),
        _ => Vec::new(),
    }
}

/// The `#ajax['callback']` of the Save and Cancel buttons
/// (`[$this, 'ajaxCallback']`).
pub const AJAX_CALLBACK: &str =
    "Drupal\\content_moderation\\Form\\ContentModerationConfigureEntityTypesForm::ajaxCallback";

/// The `#ajax` of a button.
fn ajax() -> Value {
    Value::Array(arr(&[("callback", Value::str(AJAX_CALLBACK))]))
}

/// `ContentModerationConfigureEntityTypesForm`.
#[derive(Clone)]
pub struct EntityTypesForm {
    /// The workflow config values.
    values: PhpArray,
    /// The workflow.
    workflow: Workflow,
    /// The entity type ID.
    entity_type: String,
    /// The bundles shown: (ID, label, moderated by this workflow), in
    /// label order.
    options: Vec<(String, String, bool)>,
    /// The request services.
    services: RequestServices,
}

impl std::fmt::Debug for EntityTypesForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityTypesForm")
            .field("workflow", &self.workflow.id)
            .field("entity_type", &self.entity_type)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for EntityTypesForm {
    fn form_id(&self) -> String {
        "workflow_type_edit_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if !self.options.is_empty() {
            let mut options = PhpArray::new();
            let mut defaults = PhpArray::new();
            for (id, label, enabled) in &self.options {
                options.insert(
                    id.as_str(),
                    Value::Array(arr(&[
                        (
                            "title",
                            Value::Array(arr(&[(
                                "data",
                                Value::Array(arr(&[("#title", Value::str(label))])),
                            )])),
                        ),
                        ("type", Value::str(label)),
                    ])),
                );
                defaults.insert(id.as_str(), Value::Bool(*enabled));
            }
            let header = t(
                "All @entity_type_plural_label",
                &[(
                    "@entity_type_plural_label",
                    Value::str(bundle_plural_label(&self.entity_type)),
                )],
            );
            form.insert(
                "bundles",
                Value::Array(arr(&[
                    ("#type", Value::str("tableselect")),
                    ("#header", Value::Array(arr(&[("type", header)]))),
                    ("#options", Value::Array(options)),
                    ("#default_value", Value::Array(defaults)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", crate::list(&["no-highlight"]))])),
                    ),
                ])),
            );
        }
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#button_type", Value::str("primary")),
                ("#value", t("Save", &[])),
                ("#ajax", ajax()),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("button")),
                ("#value", t("Cancel", &[])),
                ("#ajax", ajax()),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    /// `addEntityTypeAndBundle()`/`removeEntityTypeAndBundle()` of each
    /// shown bundle, then `$workflow->save()`.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let chosen = self.chosen(state);
        let mut settings = self.workflow.type_settings.clone();
        let mut entity_types = match settings.get("entity_types") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        if chosen.is_empty() {
            entity_types.remove(self.entity_type.as_str());
        } else {
            entity_types.insert(
                self.entity_type.as_str(),
                rupal_form::php::list(&chosen.iter().map(String::as_str).collect::<Vec<_>>()),
            );
        }
        let mut sorted: Vec<(String, Value)> = entity_types
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    v.clone(),
                )
            })
            .collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        let mut entity_types = PhpArray::new();
        for (k, v) in sorted {
            entity_types.insert(k.as_str(), v);
        }
        // ContentModeration::calculateDependencies(): the bundle config
        // entities of the moderated bundles, then the provider module.
        let mut config_deps: Vec<String> = Vec::new();
        for (entity_type, bundles) in entity_types.iter() {
            let entity_type = String::from_utf8_lossy(&entity_type.to_php_string()).into_owned();
            let Some((.., prefix, _)) = MODERATABLE.iter().find(|(id, ..)| *id == entity_type)
            else {
                continue;
            };
            if let Value::Array(bundles) = bundles {
                for (_, b) in bundles.iter() {
                    config_deps.push(format!("{prefix}{}", php::to_str(b)));
                }
            }
        }
        config_deps.sort();
        settings.insert("entity_types", Value::Array(entity_types));
        let mut values = self.values.clone();
        values.insert("type_settings", Value::Array(settings));
        let mut dependencies = match values.get("dependencies") {
            Some(Value::Array(d)) => d.clone(),
            _ => PhpArray::new(),
        };
        if config_deps.is_empty() {
            dependencies.remove("config");
        } else {
            dependencies.insert(
                "config",
                rupal_form::php::list(&config_deps.iter().map(String::as_str).collect::<Vec<_>>()),
            );
        }
        // The dependency types in key order (`config`, `module`, ...).
        let mut kinds: Vec<(String, Value)> = dependencies
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    v.clone(),
                )
            })
            .collect();
        kinds.sort_by(|a, b| a.0.cmp(&b.0));
        let mut dependencies = PhpArray::new();
        for (k, v) in kinds {
            dependencies.insert(k.as_str(), v);
        }
        values.insert("dependencies", Value::Array(dependencies));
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
        Ok(())
    }
}

impl EntityTypesForm {
    /// The bundles of the entity type in the workflow after the submitted
    /// checkboxes (`addEntityTypeAndBundle()`/`removeEntityTypeAndBundle()`
    /// of each shown bundle), sorted like `addEntityTypeAndBundle()`.
    fn chosen(&self, state: &FormState) -> Vec<String> {
        let mut chosen = selected(&self.workflow, &self.entity_type);
        if let Some(Value::Array(submitted)) = state.get_value("bundles").cloned() {
            for (key, checked) in submitted.iter() {
                let bundle = String::from_utf8_lossy(&key.to_php_string()).into_owned();
                let on = !matches!(checked, Value::Int(0) | Value::Bool(false) | Value::Null)
                    && php::to_str(checked) != "0";
                chosen.retain(|b| *b != bundle);
                if on {
                    chosen.push(bundle);
                }
            }
        }
        // An entity type without bundles is removed
        // (`removeEntityTypeAndBundle()`); the entity types stay in key order.
        chosen.sort();
        chosen
    }
}

/// `ajaxCallback()`: closes the dialog and prints the bundles of the entity
/// type that the workflow moderates (after the submit of Save; Cancel
/// submits nothing) into `#selected-<entity type>` of the edit form, as a
/// comma list in the order of `getBundleInfo()`.
fn ajax_callback<'a>(
    ctx: &'a PageContext,
    req: &'a Arc<ControllerRequest>,
    _form: &'a PhpArray,
    state: &'a FormState,
) -> FormAjaxFuture<'a> {
    Box::pin(async move {
        let form = entity_types_form(ctx, req)?;
        // The route's workflow is the one before the request; `submitForm()`
        // ran when the form was executed.
        let applies = if state.executed {
            form.chosen(state)
        } else {
            selected(&form.workflow, &form.entity_type)
        };
        let Some((.., prefix, label_key)) =
            MODERATABLE.iter().find(|(id, ..)| *id == form.entity_type)
        else {
            return Err(PageError::NotFound);
        };
        // getBundleInfo(): `loadMultiple()` of the bundle entities, in ID
        // order (no label sort).
        let info = bundles(ctx, prefix, label_key);
        let mut items = PhpArray::new();
        for (id, label) in info {
            if applies.contains(&id) {
                items.insert(id.as_str(), Value::str(&label));
            }
        }
        let list = arr(&[
            ("#theme", Value::str("item_list")),
            ("#items", Value::Array(items)),
            (
                "#context",
                Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
            ),
            ("#empty", t("none", &[])),
        ]);
        let element = rupal_render::Element::from_php(&list)
            .map_err(|e| PageError::Setup(format!("ajaxCallback: {e}")))?;
        let mut response = rupal_render::ajax::AjaxResponse::new();
        response.add_command(
            rupal_render::ajax::AjaxCommand::CloseDialog {
                selector: "#drupal-modal".into(),
                persist: false,
            },
            false,
        );
        response.add_insert_element(
            rupal_render::ajax::InsertMethod::Html,
            Some(&format!("#selected-{}", form.entity_type)),
            element,
        );
        Ok(ControllerResponse::Ajax(Box::new(response)))
    })
}

inventory::submit! {
    FormAjaxCallback {
        callback: AJAX_CALLBACK,
        module: "content_moderation",
        respond: ajax_callback,
    }
}

/// The form of the route's workflow and entity type.
fn entity_types_form(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<EntityTypesForm, PageError> {
    let (workflow, values) = route_workflow(ctx)?;
    let entity_type = ctx
        .request
        .raw_parameter("entity_type_id")
        .ok_or(PageError::NotFound)?
        .to_owned();
    // An entity type without a bundle admin UI here: PHP's form exists for
    // every entity type, Rupal knows the moderatable ones.
    let Some((_, _, module, prefix, label_key)) =
        MODERATABLE.iter().find(|(id, ..)| *id == entity_type)
    else {
        return Err(PageError::NotImplemented(format!(
            "the workflow type form of {entity_type}"
        )));
    };
    if !ctx.module_exists(module) {
        return Err(PageError::NotFound);
    }
    // shouldModerateEntitiesOfBundle(): any workflow moderates it.
    let others: Vec<Workflow> = ctx
        .config
        .with_prefix("workflows.workflow.")
        .map(|(_, v)| Workflow::from_config(v))
        .filter(|w| w.id != workflow.id)
        .collect();
    let mine = selected(&workflow, &entity_type);
    let mut options: Vec<(String, String, bool)> = bundles(ctx, prefix, label_key)
        .into_iter()
        .filter_map(|(id, label)| {
            let enabled = mine.contains(&id);
            let elsewhere = others
                .iter()
                .any(|w| selected(w, &entity_type).contains(&id));
            (enabled || !elsewhere).then_some((id, label, enabled))
        })
        .collect();
    // getBundleInfo(): `loadMultiple()` of the bundle config entities, in
    // ID order, except that `ConfigFactory::loadMultiple()` returns the
    // config objects the building request had already loaded first. PHP
    // builds the cached bundle info in the request that saved the workflow
    // (the bundles of its dependencies are loaded), so the bundles of this
    // workflow come first (PHP's scratch
    // site: article, blog, page with none moderated, article, page, blog
    // with article and page moderated).
    options.sort_by_key(|(id, _, enabled)| (!*enabled, id.clone()));
    Ok(EntityTypesForm {
        values,
        workflow,
        entity_type,
        options,
        services: request.services.clone(),
    })
}

rupal_page::request_controller!(
    /// `ContentModerationConfigureEntityTypesForm` (`_form`).
    EntityTypesController,
    "Drupal\\content_moderation\\Form\\ContentModerationConfigureEntityTypesForm",
    |ctx, request| {
        let form = entity_types_form(ctx, request)?;
        let mut page = rupal_page::form::run_form_with_ajax(
            &form,
            rupal_page::form::form_context(ctx, request),
            ctx,
            request,
        )
        .await?;
        // getTitle().
        if let rupal_page::ControllerResponse::Page(main) = &mut page
            && main.title.is_none()
        {
            main.title = Some(t(
                "Select the @entity_type_plural_label for the @workflow workflow",
                &[
                    (
                        "@entity_type_plural_label",
                        Value::str(bundle_plural_label(&form.entity_type)),
                    ),
                    ("@workflow", Value::str(&form.workflow.label)),
                ],
            ));
        }
        Ok(page)
    }
);
