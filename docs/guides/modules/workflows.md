# Workflows module (`modules/workflows`)

## What is ported

- `Workflow` (`src/lib.rs`): the `workflows.workflow.<id>` config entity as a typed value with
  its `content_moderation` type settings: `State` (label, weight, published, default revision),
  `Transition` (label, from, to, weight), `states()`/`transitions()` in PHP's order (weight,
  then label), `required_states()` (`draft`, `published`), `workflows(config)` sorted by label.
- `WorkflowListController` (`src/list.rs`, controller `entity_list.workflow`): the
  `WorkflowListBuilder` table (Workflow, Type, States as an item list, Operations with edit and
  the delete modal), cache tag `config:workflow_list`.
- `WorkflowEditForm` (`src/form.rs`, controller `entity_form.workflow.edit`, form ID
  `workflow_edit_form`, base form ID `workflow_form`): label, machine name, the states table and
  the transitions table (tabledrag weights, `#delta` = `round(count / 2)`), the "Add a new
  state"/"Add a new transition" links, and `ContentModerationConfigureForm` (the entity types
  table with the "Select" modal links, the default moderation state). Save:
  `rupal_field::crud::save_config_entity()` with the message "Saved the %label Workflow.".
- The other forms (`src/forms.rs`):
  - `WorkflowItemForm`: `WorkflowStateAddForm`/`WorkflowStateEditForm` (state label, machine
    name, `ContentModerationStateForm`'s published and default revision checkboxes, disabled
    for the required states; the edit form lists the transitions from the state) and
    `WorkflowTransitionAddForm`/`WorkflowTransitionEditForm` (label, machine name or value,
    the from checkboxes, the to radios, the duplicate transition error). Controllers
    `entity_form.workflow.{add-state,edit-state,add-transition,edit-transition}`.
  - `WorkflowDeleteForm`: `WorkflowStateDeleteForm` and `WorkflowTransitionDeleteForm`
    (`ConfirmFormBase`, no cacheable dependency) and `WorkflowDeleteForm` (entity confirm
    form); "in use" text when `content_moderation_state` rows have the workflow (state).
    `deleteState()` removes the transitions to the state and the state from the `from` lists.
  - `WorkflowAddForm` (`entity_form.workflow.add`): a `content_moderation` workflow with
    `ContentModeration::defaultConfiguration()`.
  - Saves: `save_workflow()` keeps PHP's order: `getConfiguration()` sorts states and entity
    types by key, `addState()`/`addTransition()` sort by key, and the config schema cast puts the
    state (`label`, `weight`, `published`, `default_revision`) and transition (`label`, `from`,
    `to`, `weight`) keys in schema order.
- Access (rupal-http `pipeline.rs`): `_workflow_access` (`WorkflowAccessControlHandler`:
  `administer workflows`; `delete-state:<id>` needs more than one state and is forbidden for a
  required state and for content_moderation's default moderation state), create access
  `administer workflows`. Parameter `workflow` (`params.rs`), breadcrumb title (`breadcrumb.rs`).
- Routes: generated into `crates/rupal-extension/src/defs/workflows.rs` (dynamic routes)
  (`generate.py`, golden `crates/rupal-routing/tests/fixtures/routes_content_moderation.json`).

## Proof

Scratch site `parity/journeys/content_moderation/scratch.sh up`, then
`scripts/parity-html-admin.sh` with `SCENARIOS=parity/scenarios-html-workflows` (see the
scratch script for the variables): the list, the edit page and the 9 pages of the other forms 0 differing lines, headers equal
(revision 1). Submitting the edit form with the same values on PHP and Rupal saves a byte-equal
`workflows.workflow.editorial` row. `parity/journeys/content_moderation/workflow_config.py`
runs add state, edit state, add transition, edit transition, delete transition, delete state,
add workflow and delete workflow on both sides: 8/8 steps with equal config rows (the new
workflow's UUID masked) and equal redirects.

- `ContentModerationConfigureEntityTypesForm` (`src/entity_types_form.rs`, the "Select" modal): the `tableselect` of the bundles (this workflow's
  first, then ID order), the no-JS save, and the AJAX Save/Cancel (`ajaxCallback()`:
  `closeDialog` + the `html` insert into `#selected-<entity type>`; htmx out-of-band swaps in
  Rupal's themes). Proof: `parity/journeys/content_moderation/entity_types_ajax.sh` 3/3
  responses and configs equal to PHP, `crates/rupal-cli/tests/workflow_entity_types_ajax.rs`.

## Not ported (answer 501)

The `workflow_type_test` and other workflow type plugins: only `content_moderation` is known (the add
form refuses other types). The delete link of the edit form opens the non-JS page (the modal
dialog of the AJAX request is not tested).
