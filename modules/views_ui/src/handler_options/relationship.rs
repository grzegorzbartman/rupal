//! The options forms of the relationship plugins: `RelationshipPluginBase::buildOptionsForm()` (the
//! administrative title first, "Require this relationship") for
//! `standard` and `entity_reverse`, and taxonomy's `NodeTermData` (the
//! vocabularies before the parent's elements; its submit stores the
//! checked vocabularies as a list).

use rupal_form::FormState;
use rupal_form::php::t;
use rupal_php_compat::{PhpArray, Value};

use super::{Cx, Handler, element, sub, truthy};
use crate::arr;

/// The relationship plugins whose options form Rupal builds.
pub const PLUGINS: &[&str] = &["standard", "entity_reverse", "node_term_data"];

/// `buildOptionsForm()` of a relationship (after `HandlerBase`'s part).
///
/// # Errors
///
/// None so far (the signature of the other plugin types).
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    _state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    if h.plugin == "node_term_data" {
        // NodeTermData builds `vids` before calling its parent: it comes
        // first.
        let mut options = PhpArray::new();
        for (vid, label) in &cx.site.vocabularies {
            options.insert(vid.as_str(), Value::str(label));
        }
        let vids = element(&[
            ("#type", Value::str("checkboxes")),
            ("#title", t("Vocabularies", &[])),
            ("#options", Value::Array(options)),
            (
                "#default_value",
                h.opt("vids")
                    .cloned()
                    .unwrap_or_else(|| Value::Array(PhpArray::new())),
            ),
            (
                "#description",
                t(
                    "Choose which vocabularies you wish to relate. Remember that every term found will create a new record, so this relationship is best used on just one vocabulary that has only one term per node.",
                    &[],
                ),
            ),
        ]);
        let mut out = arr(&[("vids", vids)]);
        for (k, v) in form.iter() {
            out.insert(k.clone(), v.clone());
        }
        *form = out;
    }
    if let Some(Value::Array(admin)) = form.get_mut("admin_label") {
        admin.remove("#fieldset");
        admin.insert("#weight", Value::Int(-1));
    }
    form.insert(
        "required",
        element(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Require this relationship", &[])),
            (
                "#description",
                t(
                    "Enable to hide items that do not contain this relationship",
                    &[],
                ),
            ),
            ("#default_value", Value::Bool(truthy(h.opt("required")))),
        ]),
    );
    Ok(())
}

/// `NodeTermData::submitOptionsForm()`: `array_values(array_filter($vids))`
/// (it does not call the parent).
pub fn submit(h: &Handler, state: &mut FormState) {
    if h.plugin != "node_term_data" {
        return;
    }
    let Some(Value::Array(mut options)) = state.get_value("options").cloned() else {
        return;
    };
    let mut vids = PhpArray::new();
    if let Some(v) = sub(&options, "vids") {
        for (_, v) in v.iter() {
            if rupal_typed_data::php::to_bool(v) {
                vids.push(v.clone());
            }
        }
    }
    options.insert("vids", Value::Array(vids));
    state.set_value("options", Value::Array(options));
}
