//! The other handler forms of the Views UI: `Form\Ajax\ConfigHandlerExtra` (`views_ui.form_handler_extra`, the
//! `buildExtraOptionsForm()` of a handler: the vocabulary, selection type
//! and hierarchy of the taxonomy term filters) and
//! `Form\Ajax\ConfigHandlerGroup` (`views_ui.form_handler_group`, the
//! aggregation type of `HandlerBase::buildGroupByForm()` and the group
//! columns of `EntityField`). Both store `$handler->options` (the plugin's
//! defaults with the item, [`Handler::of_plugin`]), the way PHP's
//! `setHandler()` does: a handler saved through them keeps every option.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{list, str_of, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::display_form::set_option;
use crate::form_base::{FormKey, ViewsForm, ViewsFormShared, standard_buttons};
use crate::handler_forms::form_controller;
use crate::handler_options::{Handler, aggregation_plugin};
use crate::summary::{Display, handler_labels, handler_type};
use crate::{arr, form_err, needs_request};

fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

/// `Sql::getAggregationInfo()`: (group type, title).
pub const AGGREGATION_TYPES: &[(&str, &str)] = &[
    ("group", "Group results together"),
    ("count", "Count"),
    ("count_distinct", "Count DISTINCT"),
    ("sum", "Sum"),
    ("avg", "Average"),
    ("min", "Minimum"),
    ("max", "Maximum"),
    ("stddev_pop", "Standard deviation"),
];

/// The handler of `$executable->display_handler->getHandler($type, $id)`
/// (with the aggregation swap) and its stored item.
fn display_handler(
    shared: &ViewsFormShared,
    key: &FormKey,
    form: &str,
) -> Result<(PhpArray, Handler), PageError> {
    if handler_type(&key.kind).is_none() {
        return Err(PageError::NotImplemented(format!(
            "views_ui {form}: handler type {}",
            key.kind
        )));
    }
    let view = shared.view();
    let d = Display::new(&view.storage, &key.display_id).ok_or_else(|| {
        PageError::NotImplemented(format!(
            "views_ui {form}: invalid display {}",
            key.display_id
        ))
    })?;
    let Some(Value::Array(item)) = d.handlers(&key.kind).get(key.id.as_str()).cloned() else {
        return Err(PageError::NotImplemented(format!(
            "views_ui {form}: no {} {}",
            key.kind, key.id
        )));
    };
    let plugin = aggregation_plugin(&key.kind, &item, d.use_group_by())
        .unwrap_or_else(|| str_of(&item, "plugin_id"));
    let table_style = d.plugin_of("style").0 == "table";
    let handler = Handler::of_plugin(&key.kind, &item, table_style, &plugin)
        .map_err(|m| PageError::NotImplemented(format!("views_ui {form}: {m}")))?;
    Ok((item, handler))
}

/// `ViewExecutable::setHandler($display_id, $type, $id, $item)`.
fn set_handler(shared: &ViewsFormShared, key: &FormKey, item: PhpArray) {
    let Some((plural, ..)) = handler_type(&key.kind) else {
        return;
    };
    let display_id = key.display_id.clone();
    let kind = key.kind.clone();
    let id = key.id.clone();
    shared.update(|v| {
        let mut fields = Display::new(&v.storage, &display_id)
            .map(|d| d.handlers(&kind))
            .unwrap_or_default();
        fields.insert(id.as_str(), Value::Array(item));
        set_option(&mut v.storage, &display_id, plural, Value::Array(fields));
    });
}

/// The `lstitle` of a handler type (`ViewExecutable::getHandlerTypes()`).
fn lstitle(kind: &str) -> &'static str {
    match kind {
        "field" => "field",
        "argument" => "contextual filter",
        "sort" => "sort criterion",
        "filter" => "filter criterion",
        "relationship" => "relationship",
        "header" => "header",
        "footer" => "footer",
        "empty" => "no results behavior",
        _ => "",
    }
}

fn options_container() -> PhpArray {
    arr(&[
        ("#tree", Value::Bool(true)),
        ("#theme_wrappers", list(&["container"])),
        (
            "#attributes",
            element(&[
                ("class", list(&["scroll"])),
                ("data-drupal-views-scroll", Value::Bool(true)),
            ]),
        ),
    ])
}

fn admin_label(shared: &ViewsFormShared, key: &FormKey, options: &PhpArray) -> String {
    let view = shared.view();
    Display::new(&view.storage, &key.display_id)
        .map(|d| handler_labels(&d, &key.kind, options, false).label)
        .unwrap_or_default()
}

fn standard_state(form: &PhpArray, state: &mut FormState) {
    if let Some(title) = form.get("#title") {
        state.set("title", title.clone());
    }
    if let Some(section) = form.get("#section") {
        state.set("#section", section.clone());
    }
}

// ---------------------------------------------------------------------------
// ConfigHandlerExtra
// ---------------------------------------------------------------------------

/// The handler plugins whose `buildExtraOptionsForm()` Rupal builds
/// (`hasExtraOptions()` TRUE); a handler without extra options has an
/// empty form. `entity_reference` filters answer 501.
pub const EXTRA_OPTIONS_PLUGINS: &[&str] = &["taxonomy_index_tid", "taxonomy_index_tid_depth"];

/// `Form\Ajax\ConfigHandlerExtra` (`views_ui_config_item_extra_form`).
#[derive(Debug)]
pub struct ConfigHandlerExtraForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for ConfigHandlerExtraForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl ConfigHandlerExtraForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// An unknown handler type, display or item, a handler whose defaults
    /// are not dumped or whose extra options form is not ported.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        let (_, h) = display_handler(&shared, &key, "config handler extra")?;
        if h.plugin_type == "filter" && h.plugin == "entity_reference" {
            return Err(PageError::NotImplemented(
                "views_ui config handler extra: the entity_reference filter".into(),
            ));
        }
        Ok(Box::new(Self { shared, key }))
    }

    /// The handler with the changes of `buildExtraOptionsForm()` (a limited
    /// taxonomy filter without a vocabulary gets the first one).
    fn handler(&self) -> Result<Handler, rupal_form::FormError> {
        let (_, mut h) = display_handler(&self.shared, &self.key, "config handler extra")
            .map_err(|e| form_err(format!("{e:?}")))?;
        if EXTRA_OPTIONS_PLUGINS.contains(&h.plugin.as_str())
            && rupal_typed_data::php::to_bool(h.opt("limit").unwrap_or(&Value::Null))
            && !rupal_typed_data::php::to_bool(h.opt("vid").unwrap_or(&Value::Null))
            && let Some((vid, _)) = self.shared.site.vocabularies.first()
        {
            h.options.insert("vid", Value::str(vid));
        }
        Ok(h)
    }

    /// `ViewUI::standardSubmit()` and `ConfigHandlerExtra::submitForm()`:
    /// `$handler->options` with the submitted options.
    async fn standard_submit(
        &self,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut item = self.handler()?.options;
        if let Some(Value::Array(values)) = state.get_value("options") {
            for (k, v) in values.iter() {
                item.insert(k.clone(), v.clone());
            }
        }
        set_handler(&self.shared, &self.key, item);
        self.shared.cache_set(ctx, &self.key.display_id).await
    }
}

/// `TaxonomyIndexTid::buildExtraOptionsForm()` (+ `TaxonomyIndexTidDepth`).
fn taxonomy_extra_form(h: &Handler, vocabularies: &[(String, String)], form: &mut PhpArray) {
    let limit = rupal_typed_data::php::to_bool(h.opt("limit").unwrap_or(&Value::Null));
    if limit {
        let mut options = PhpArray::new();
        for (vid, label) in vocabularies {
            options.insert(vid.as_str(), Value::str(label));
        }
        form.insert(
            "vid",
            element(&[
                ("#type", Value::str("radios")),
                ("#title", t("Vocabulary", &[])),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "Select which vocabulary to show terms for in the regular options.",
                        &[],
                    ),
                ),
                (
                    "#default_value",
                    h.opt("vid").cloned().unwrap_or(Value::Null),
                ),
            ]),
        );
    }
    form.insert(
        "type",
        element(&[
            ("#type", Value::str("radios")),
            ("#title", t("Selection type", &[])),
            (
                "#options",
                element(&[
                    ("select", t("Dropdown", &[])),
                    ("textfield", t("Autocomplete", &[])),
                ]),
            ),
            (
                "#default_value",
                h.opt("type").cloned().unwrap_or(Value::Null),
            ),
        ]),
    );
    let mut visible = PhpArray::new();
    visible.insert(
        ":input[name=\"options[type]\"]",
        element(&[("value", Value::str("select"))]),
    );
    form.insert(
        "hierarchy",
        element(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Show hierarchy in dropdown", &[])),
            (
                "#default_value",
                Value::Bool(rupal_typed_data::php::to_bool(
                    h.opt("hierarchy").unwrap_or(&Value::Null),
                )),
            ),
            ("#states", element(&[("visible", Value::Array(visible))])),
        ]),
    );
    if h.plugin == "taxonomy_index_tid_depth" {
        form.insert(
            "depth",
            element(&[
                ("#type", Value::str("weight")),
                ("#title", t("Depth", &[])),
                ("#default_value", h.opt("depth").cloned().unwrap_or(Value::Int(0))),
                (
                    "#description",
                    t(
                        "The depth will match nodes tagged with terms in the hierarchy. For example, if you have the term \"fruit\" and a child term \"apple\", with a depth of 1 (or higher) then filtering for the term \"fruit\" will get nodes that are tagged with \"apple\" as well as \"fruit\". If negative, the reverse is true; searching for \"apple\" will also pick up nodes tagged with \"fruit\" if depth is -1 (or lower).",
                        &[],
                    ),
                ),
            ]),
        );
    }
}

#[async_trait]
impl FormInterface for ConfigHandlerExtraForm {
    fn form_id(&self) -> String {
        "views_ui_config_item_extra_form".into()
    }

    async fn build_form(
        &self,
        _form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let h = self.handler()?;
        let mut form = PhpArray::new();
        let mut options = options_container();
        form.insert(
            "#title",
            t(
                "Configure extra settings for @type %item",
                &[
                    ("@type", t(lstitle(&self.key.kind), &[])),
                    (
                        "%item",
                        Value::str(&admin_label(&self.shared, &self.key, &h.options)),
                    ),
                ],
            ),
        );
        form.insert(
            "#section",
            Value::str(&format!(
                "{}-{}-{}",
                self.key.display_id, self.key.kind, self.key.id
            )),
        );
        if h.plugin_type == "filter" && EXTRA_OPTIONS_PLUGINS.contains(&h.plugin.as_str()) {
            taxonomy_extra_form(&h, &self.shared.site.vocabularies, &mut options);
        }
        form.insert("options", Value::Array(options));
        standard_buttons(
            &mut form,
            "views_ui_config_item_extra_form",
            &self.shared,
            None,
            false,
        );
        standard_state(&form, state);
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
            // validateExtraOptionsForm(): nothing in core's plugins.
            "validateForm" => Ok(()),
            "standardSubmit" => self.standard_submit(state, ctx).await,
            "standardCancel" => {
                self.shared
                    .standard_cancel(ctx, Some(&self.key.display_id))
                    .await
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui config handler extra form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// ConfigHandlerGroup
// ---------------------------------------------------------------------------

/// `Form\Ajax\ConfigHandlerGroup` (`views_ui_config_item_group_form`).
#[derive(Debug)]
pub struct ConfigHandlerGroupForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for ConfigHandlerGroupForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

/// `EntityField::buildGroupByForm()`'s column options: `entity_id` and the
/// field's columns (`ucfirst()`).
fn group_columns(h: &Handler) -> PhpArray {
    let mut out = arr(&[("entity_id", t("Entity ID", &[]))]);
    if let Some(Value::Array(columns)) = h.facts.get("columns") {
        for (_, c) in columns.iter() {
            let c = to_str(c);
            let mut chars = c.chars();
            let upper = chars
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default();
            out.insert(c.as_str(), Value::str(&upper));
        }
    }
    out
}

impl ConfigHandlerGroupForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// An unknown handler type, display or item, or a handler whose
    /// defaults are not dumped.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        let (_, h) = display_handler(&shared, &key, "config handler group")?;
        if h.plugin_type == "field" && h.plugin == "field" && !h.facts.contains_key("columns") {
            return Err(PageError::NotImplemented(format!(
                "views_ui config handler group: the columns of {}",
                key.id
            )));
        }
        Ok(Box::new(Self { shared, key }))
    }

    fn handler(&self) -> Result<Handler, rupal_form::FormError> {
        display_handler(&self.shared, &self.key, "config handler group")
            .map(|(_, h)| h)
            .map_err(|e| form_err(format!("{e:?}")))
    }

    /// `ViewUI::standardSubmit()` and `ConfigHandlerGroup::submitForm()`:
    /// `submitGroupByForm()` on the handler's options, `setHandler()`.
    async fn standard_submit(
        &self,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let h = self.handler()?;
        let mut item = h.options.clone();
        let values = match state.get_value("options") {
            Some(Value::Array(v)) => v.clone(),
            _ => PhpArray::new(),
        };
        item.insert(
            "group_type",
            values.get("group_type").cloned().unwrap_or(Value::Null),
        );
        if h.plugin_type == "field" && h.plugin == "field" {
            item.insert(
                "group_column",
                values.get("group_column").cloned().unwrap_or(Value::Null),
            );
            let mut columns = PhpArray::new();
            if let Some(Value::Array(c)) = values.get("group_columns") {
                for (k, v) in c.iter() {
                    if rupal_typed_data::php::to_bool(v) {
                        columns.insert(k.clone(), v.clone());
                    }
                }
            }
            item.insert("group_columns", Value::Array(columns));
        }
        set_handler(&self.shared, &self.key, item);
        self.shared.cache_set(ctx, &self.key.display_id).await
    }
}

#[async_trait]
impl FormInterface for ConfigHandlerGroupForm {
    fn form_id(&self) -> String {
        "views_ui_config_item_group_form".into()
    }

    async fn build_form(
        &self,
        _form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let h = self.handler()?;
        let mut form = PhpArray::new();
        let mut options = options_container();
        form.insert(
            "#title",
            t(
                "Configure aggregation settings for @type %item",
                &[
                    ("@type", t(lstitle(&self.key.kind), &[])),
                    (
                        "%item",
                        Value::str(&admin_label(&self.shared, &self.key, &h.options)),
                    ),
                ],
            ),
        );
        // buildGroupByForm() puts `#section` on the options element.
        options.insert(
            "#section",
            Value::str(&format!(
                "{}-{}-{}",
                self.key.display_id, self.key.kind, self.key.id
            )),
        );
        let mut group_types = PhpArray::new();
        for (id, title) in AGGREGATION_TYPES {
            group_types.insert(*id, t(title, &[]));
        }
        options.insert(
            "group_type",
            element(&[
                ("#type", Value::str("select")),
                ("#title", t("Aggregation type", &[])),
                (
                    "#default_value",
                    h.opt("group_type").cloned().unwrap_or(Value::Null),
                ),
                (
                    "#description",
                    t("Select the aggregation function to use on this field.", &[]),
                ),
                ("#options", Value::Array(group_types)),
            ]),
        );
        if h.plugin_type == "field" && h.plugin == "field" {
            let columns = group_columns(&h);
            options.insert(
                "group_column",
                element(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Group column", &[])),
                    (
                        "#default_value",
                        h.opt("group_column").cloned().unwrap_or(Value::Null),
                    ),
                    (
                        "#description",
                        t(
                            "Select the column of this field to apply the grouping function selected above.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(columns.clone())),
                ]),
            );
            let mut all = arr(&[
                ("bundle", Value::str("Bundle")),
                ("language", Value::str("Language")),
                ("entity_type", Value::str("Entity_type")),
            ]);
            for (k, v) in columns.iter() {
                if !all.contains_key(k.clone()) {
                    all.insert(k.clone(), v.clone());
                }
            }
            options.insert(
                "group_columns",
                element(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Group columns (additional)", &[])),
                    (
                        "#default_value",
                        h.opt("group_columns")
                            .cloned()
                            .unwrap_or_else(|| Value::Array(PhpArray::new())),
                    ),
                    (
                        "#description",
                        t(
                            "Select any additional columns of this field to include in the query and to group on.",
                            &[],
                        ),
                    ),
                    ("#options", Value::Array(all)),
                ]),
            );
        }
        form.insert("options", Value::Array(options));
        standard_buttons(
            &mut form,
            "views_ui_config_item_group_form",
            &self.shared,
            None,
            false,
        );
        standard_state(&form, state);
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
            "validateForm" => Ok(()),
            "standardSubmit" => self.standard_submit(state, ctx).await,
            "standardCancel" => {
                self.shared
                    .standard_cancel(ctx, Some(&self.key.display_id))
                    .await
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui config handler group form)"
            ))),
        }
    }
}

form_controller!(
    ConfigHandlerExtraController,
    "Drupal\\views_ui\\Form\\Ajax\\ConfigHandlerExtra.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\ConfigHandlerExtra::getForm",
    "handler-extra"
);

form_controller!(
    ConfigHandlerGroupController,
    "Drupal\\views_ui\\Form\\Ajax\\ConfigHandlerGroup.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\ConfigHandlerGroup::getForm",
    "handler-group"
);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rupal_form::php::key_str;

    #[test]
    fn group_columns_of_a_field() {
        let mut h = Handler::of_plugin(
            "field",
            &arr(&[
                ("id", Value::str("title")),
                ("table", Value::str("node_field_data")),
                ("field", Value::str("title")),
                ("plugin_id", Value::str("field")),
            ]),
            false,
            "field",
        )
        .unwrap();
        h.facts.insert("columns", list(&["value"]));
        let c = group_columns(&h);
        assert_eq!(
            c.iter().map(|(k, _)| key_str(k)).collect::<Vec<_>>(),
            vec!["entity_id", "value"]
        );
        assert_eq!(c.get("value"), Some(&Value::str("Value")));
    }
}
