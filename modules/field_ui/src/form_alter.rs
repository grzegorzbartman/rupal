//! The form alter of field_ui (`FieldUiHooks::formAlter()`) as a typed hook:
//! the "Save and manage fields" button of a new
//! bundle form. Ported for the node type and block type forms.

use rupal_form::FormAlterArgs;
use rupal_form::php::{self, t};
use rupal_module_node::node_type::NodeTypeForm;
use rupal_php_compat::Value;

/// `FieldUiHooks::formAlter()`: a bundle entity form of a new bundle with a
/// `field_ui_base_route` gets the `save_continue` action.
#[rupal_hook::hook(rupal_form::FormAlter)]
pub fn form_alter(args: &mut FormAlterArgs<'_>) {
    let is_new = if let Some(f) = args.form_object::<NodeTypeForm>() {
        f.is_new()
    } else if let Some(f) =
        args.form_object::<rupal_module_block_content::type_form::BlockContentTypeForm>()
    {
        f.is_new()
    } else {
        return;
    };
    if is_new
        && let Some(Value::Array(actions)) = args.form.get_mut("actions")
        && let Some(Value::Array(submit)) = actions.get("submit").cloned()
    {
        let mut cont = submit.clone();
        cont.insert("#value", t("Save and manage fields", &[]));
        let w = cont.get("#weight").and_then(Value::as_int).unwrap_or(5);
        cont.insert("#weight", Value::Int(w - 5));
        php::push(&mut cont, "#submit", Value::str("::manageFieldFormSubmit"));
        actions.insert("save_continue", Value::Array(cont));
        if let Some(Value::Array(s)) = actions.get_mut("submit") {
            s.remove("#button_type");
        }
    }
}
