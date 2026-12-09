//! Rupal port of the Drupal core module `workspaces` (`docs/guides/modules/workspaces.md`).
//!
//! - The entity type (`workspace`) is generated into rupal-entity
//!   (`definitions.rs`, golden `tests/fixtures/definitions_workspaces.json`);
//!   its install tables, `hook_schema()` (`workspace_association*`) and the
//!   `workspace` revision metadata column of the supported entity types are
//!   in rupal-installer.
//! - The entity layer is in rupal-entity, because every content entity save
//!   and load goes through it: `rupal_entity::workspaces` (the active
//!   workspace scope, `WorkspaceInformation`, `WorkspaceTracker`, the
//!   `EntityOperations` hooks, `WorkspacePublisher::publish()`) and
//!   `rupal_entity::workspace_storage` (the string-ID workspace storage,
//!   `WorkspaceRepository::loadTree()`, `WorkspaceAccessControlHandler`, the
//!   query parameter token).
//! - The negotiators (`SessionWorkspaceNegotiator`,
//!   `QueryParameterWorkspaceNegotiator`), the entity access hooks and
//!   `ActiveWorkspaceCheck` run in rupal-http (`src/workspaces.rs`).
//! - This crate: `FormOperations::formAlter()` ([`form_alter`]).

use rupal_form::alter::FormAlterArgs;
use rupal_form::php::{set, t};
use rupal_php_compat::{PhpArray, Value};

rupal_hook::module!("workspaces");

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "workspaces";

/// The form IDs of the core forms that implement
/// `WorkspaceSafeFormInterface`, besides the entity forms.
const SAFE_FORMS: &[&str] = &[
    "user_login_form",
    "user_pass",
    "user_pass_reset",
    "user_logout_confirm",
    "views_exposed_form",
    "dblog_filter_form",
    "dblog_clear_log_confirm_form",
    "path_filter_form",
    "system_clear_cache",
    "taxonomy_overview_terms",
    "taxonomy_vocabulary_confirm_reset_alphabetical",
    "content_moderation_entity_moderation_form",
    "node_revision_delete_confirm",
    "node_revision_revert_confirm",
    "workspace_activate_form",
    "workspace_switcher_form",
    "switch_to_live_form",
    "workspace_publish_form",
    "workspace_merge_form",
    "view_preview_form",
];

/// `EntityOperations::entityFormAlter()` (the `workspace_safe` flag of the
/// entity forms of supported and ignored entity types): the entity type of
/// an entity form's base form ID (`node_form`, `node_confirm_form`).
fn entity_form_is_safe(base_form_id: Option<&str>) -> bool {
    let Some(base) = base_form_id else {
        return false;
    };
    let Some(entity_type) = base
        .strip_suffix("_confirm_form")
        .or_else(|| base.strip_suffix("_form"))
    else {
        return false;
    };
    entity_type_is_safe(entity_type)
}

/// `WorkspaceSafeFormTrait::isWorkspaceSafeEntityType()`: a supported or
/// an ignored entity type.
fn entity_type_is_safe(entity_type: &str) -> bool {
    rupal_entity::entity_type::entity_type(entity_type).is_some_and(|t| {
        rupal_entity::workspaces::is_entity_type_supported(t)
            || rupal_entity::workspaces::is_entity_type_ignored(t)
    })
}

/// `DeleteMultipleForm::isWorkspaceSafeForm()`
/// (`<type>_delete_multiple_confirm_form`). The views form of a bulk form
/// field sets `workspace_safe` in its build (rupal-module-views).
fn dynamic_form_is_safe(form_id: &str, base: Option<&str>) -> bool {
    base == Some("entity_delete_multiple_confirm_form")
        && form_id
            .strip_suffix("_delete_multiple_confirm_form")
            .is_some_and(entity_type_is_safe)
}

/// `FormOperations::formAlter()`: in a workspace, a workspace-safe form
/// carries the `active_workspace_id` hidden input; another form gets the
/// `workspace_safe` value and cannot be submitted ("This form can only be
/// submitted in the default workspace."). Not ported: the `#ajax` URL options (`setAjaxWorkspace()`), a form's initial
/// workspace from its `active_workspace_id` input, and the entity forms'
/// conflict constraint (`EntityWorkspaceConflict`).
#[rupal_hook::hook(rupal_form::alter::FormAlter)]
pub fn form_alter(args: &mut FormAlterArgs<'_>) {
    let Some(active) = rupal_entity::workspaces::active() else {
        return;
    };
    let base = args.base_form_id();
    // A form that marked itself (`$form_state->set('workspace_safe', ...)`),
    // else the form classes of the safe interfaces.
    let safe = match args.state.get("workspace_safe") {
        Some(v) => matches!(v, Value::Bool(true)),
        None => {
            SAFE_FORMS.contains(&args.form_id)
                || entity_form_is_safe(base.as_deref())
                || dynamic_form_is_safe(args.form_id, base.as_deref())
        }
    };
    if safe {
        let mut hidden = PhpArray::new();
        hidden.insert("#type", Value::str("hidden"));
        hidden.insert("#value", Value::str(&active.id));
        set(args.form, "active_workspace_id", Value::Array(hidden));
        return;
    }
    let mut value = PhpArray::new();
    value.insert("#type", Value::str("value"));
    value.insert("#value", Value::Bool(false));
    set(args.form, "workspace_safe", Value::Array(value));
    // validateDefaultWorkspace() on a submission of this form.
    if args.state.input.is_some() {
        let _ = args.state.set_error_by_name(
            "workspace_safe",
            t(
                "This form can only be submitted in the default workspace.",
                &[],
            ),
        );
    }
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_forms_of_supported_types_are_safe() {
        assert!(entity_form_is_safe(Some("node_form")));
        assert!(entity_form_is_safe(Some("node_confirm_form")));
        assert!(!entity_form_is_safe(Some("user_form")));
        assert!(!entity_form_is_safe(None));
    }

    #[test]
    fn delete_multiple_forms_follow_their_entity_type() {
        let base = Some("entity_delete_multiple_confirm_form");
        assert!(dynamic_form_is_safe(
            "node_delete_multiple_confirm_form",
            base
        ));
        assert!(!dynamic_form_is_safe(
            "user_delete_multiple_confirm_form",
            base
        ));
        assert!(!dynamic_form_is_safe(
            "node_delete_multiple_confirm_form",
            None
        ));
    }
}
