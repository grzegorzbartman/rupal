//! `EntityFormDisplayEditForm` and `EntityViewDisplayEditForm`
//! (`EntityDisplayFormBase`) for the modes of a bundle of node, user,
//! block_content and taxonomy_term: one row per display-configurable field
//! and extra field with weight, parent, region, plugin (and label for
//! formatters). The submit is `copyFormValuesToEntity()` + save
//! (`rupal_field::crud::EntityDisplay`). The multistep buttons open the
//! plugin settings forms of [`crate::plugin_settings`] (without JavaScript:
//! the form is rebuilt); the custom display settings of the default form
//! mode create and toggle the other modes' displays. Also
//! `EntityViewDisplayStatusController::toggleStatus()`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud::{self, DisplayContext, EntityDisplay};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::bundles::{self, timezone_configurable};
use crate::{Target, arr, form_err, langcode, list, plugin_settings, setup};

/// The `#src` of the plugin settings button: Drupal's cog below `core/` (the
/// legacy Drupal-theme path); without the `drupal-themes` feature Rupal's
/// own icon. A Rupal theme shows Rupal's icon either
/// way (`rupal_theme::client`).
#[cfg(feature = "drupal-themes")]
const SETTINGS_ICON: &str = "core/misc/icons/787878/cog.svg";
#[cfg(not(feature = "drupal-themes"))]
const SETTINGS_ICON: &str = rupal_theme::client::IMAGE_BUTTON_ICON;

/// One row: name, label, field type ("" for extra fields) and the field
/// settings the plugins read (`target_type`, `datetime_type`, the boolean
/// labels).
#[derive(Debug, Clone)]
struct Row {
    name: String,
    label: String,
    field_type: String,
    target_type: String,
    datetime_type: String,
    on_label: String,
    off_label: String,
}

impl Row {
    fn new(name: &str, label: &str, field_type: &str) -> Self {
        Self {
            name: name.to_owned(),
            label: label.to_owned(),
            field_type: field_type.to_owned(),
            // The base field `uid` references users.
            target_type: if field_type == "entity_reference" {
                "user".to_owned()
            } else {
                String::new()
            },
            datetime_type: String::new(),
            on_label: "On".to_owned(),
            off_label: "Off".to_owned(),
        }
    }

    /// A configurable field: the settings of its storage and field config.
    fn configurable(
        name: &str,
        label: &str,
        field_type: &str,
        storage: &PhpArray,
        field: &PhpArray,
    ) -> Self {
        let mut row = Self::new(name, label, field_type);
        let s = php::arr(storage, "settings");
        let f = php::arr(field, "settings");
        row.target_type = php::str_of(&s, "target_type");
        row.datetime_type = php::str_of(&s, "datetime_type");
        if f.contains_key("on_label") {
            row.on_label = php::str_of(&f, "on_label");
            row.off_label = php::str_of(&f, "off_label");
        }
        row
    }
}

/// The "Custom display settings" of the default form mode
/// (`EntityFormDisplayEditForm::form()`).
#[derive(Debug, Clone)]
struct CustomModes {
    /// `getDisplayModeOptions()` without `default`, `natcasesort()`ed:
    /// `(mode, label)`.
    options: Vec<(String, String)>,
    /// The modes whose display is enabled.
    enabled: Vec<String>,
}

/// The display edit form.
#[derive(Clone)]
pub struct DisplayForm {
    target: Target,
    display: EntityDisplay,
    rows: Vec<Row>,
    /// What the plugin settings forms and summaries read.
    site: plugin_settings::SiteFacts,
    /// `layout_builder` is enabled: its form class adds the layout options
    /// (`LayoutBuilderEntityViewDisplayForm`).
    layout_builder: bool,
    /// `LayoutBuilderEntityViewDisplayForm::hasOverrides()`: a node of the
    /// bundle has a layout override (the display allows them).
    has_overrides: bool,
    /// The custom display settings (form display of the default mode).
    modes: Option<CustomModes>,
    timezone: bool,
    langcode: String,
    services: RequestServices,
}

impl std::fmt::Debug for DisplayForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DisplayForm")
    }
}

/// The form state key of the field whose plugin settings are edited.
const EDIT_KEY: &str = "plugin_settings_edit";
/// The form state key of the components after "Update" (PHP keeps the
/// rebuilt entity in the form object; Rupal keeps its components).
const COMPONENTS_KEY: &str = "field_ui_components";

impl DisplayForm {
    fn context(&self) -> DisplayContext {
        self.display.spec().context
    }

    fn mode(&self) -> &str {
        &self.display.spec().mode
    }

    /// The display being edited: the stored one with the components of an
    /// earlier "Update" of this form.
    fn current(&self, state: &FormState) -> EntityDisplay {
        let mut display = self.display.clone();
        if let Some(Value::Array(c)) = state.get(COMPONENTS_KEY) {
            display.replace_components(php::arr(c, "content"), php::arr(c, "hidden"));
        }
        display
    }

    fn field_info<'a>(&'a self, row: &'a Row) -> plugin_settings::FieldInfo<'a> {
        plugin_settings::FieldInfo {
            name: &row.name,
            label: &row.label,
            entity_type: &self.target.entity_type,
            field_type: &row.field_type,
            target_type: &row.target_type,
            datetime_type: &row.datetime_type,
            on_label: &row.on_label,
            off_label: &row.off_label,
            site: &self.site,
        }
    }

    fn row_element(&self, display: &EntityDisplay, row: &Row, editing: Option<&str>) -> PhpArray {
        let component = display.component(&row.name).cloned();
        let extra = row.field_type.is_empty();
        let options = plugin_settings::plugin_options_for_site(
            self.context(),
            &row.name,
            &row.field_type,
            &row.target_type,
            &self.site,
        );
        // EntityDisplayFormBase::buildFieldRow(): no applicable plugin, no
        // component.
        let component = if !extra && options.is_empty() {
            None
        } else {
            component
        };
        let region = component
            .as_ref()
            .and_then(|c| c.get("region").map(php::to_str))
            .unwrap_or_else(|| "hidden".into());
        let weight = component
            .as_ref()
            .and_then(|c| c.get("weight").cloned())
            .unwrap_or_else(|| {
                if extra {
                    Value::Int(0)
                } else {
                    Value::str("0")
                }
            });
        let mut regions = PhpArray::new();
        regions.insert("content", tr("Content", &[]));
        regions.insert("hidden", tr("Disabled", &[]));
        let mut parent_options = PhpArray::new();
        parent_options.insert("content", Value::str("content"));
        parent_options.insert("hidden", Value::str("hidden"));
        let title = |t: &str| tr(t, &[("@title", Value::str(&row.label))]);
        let mut js = arr(&[("rowHandler", Value::str("field"))]);
        if !extra {
            // getDefaultPlugin(): the field type's default widget or formatter.
            let default = rupal_entity::field_type::field_type(&row.field_type).and_then(|i| {
                match self.context() {
                    DisplayContext::Form => i.default_widget,
                    DisplayContext::View => i.default_formatter,
                }
            });
            js.insert("defaultPlugin", default.map_or(Value::Null, Value::str));
        }
        let mut el = arr(&[
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["draggable", "tabledrag-leaf"]))])),
            ),
            (
                "#row_type",
                Value::str(if extra { "extra_field" } else { "field" }),
            ),
            ("#region_callback", Value::str("::getRowRegion")),
            ("#js_settings", Value::Array(js)),
            (
                "human_name",
                Value::Array(if extra {
                    arr(&[("#markup", Value::str(&row.label))])
                } else {
                    arr(&[("#plain_text", Value::str(&row.label))])
                }),
            ),
            (
                "machine_name",
                Value::Array(arr(&[
                    ("#markup", Value::str(&row.name)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["machine-name"]))])),
                    ),
                ])),
            ),
            (
                "weight",
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", title("Weight for @title")),
                    ("#title_display", Value::str("invisible")),
                    ("#default_value", weight),
                    ("#size", Value::Int(3)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["field-weight"]))])),
                    ),
                ])),
            ),
            (
                "parent_wrapper",
                Value::Array(arr(&[
                    (
                        "parent",
                        Value::Array(arr(&[
                            ("#type", Value::str("select")),
                            (
                                "#title",
                                title(if extra {
                                    "Parents for @title"
                                } else {
                                    "Label display for @title"
                                }),
                            ),
                            ("#title_display", Value::str("invisible")),
                            ("#options", Value::Array(parent_options)),
                            ("#empty_value", Value::str("")),
                            (
                                "#attributes",
                                Value::Array(arr(&[(
                                    "class",
                                    list(&["js-field-parent", "field-parent"]),
                                )])),
                            ),
                            ("#parents", list(&["fields", &row.name, "parent"])),
                        ])),
                    ),
                    (
                        "hidden_name",
                        Value::Array(arr(&[
                            ("#type", Value::str("hidden")),
                            ("#default_value", Value::str(&row.name)),
                            (
                                "#attributes",
                                Value::Array(arr(&[("class", list(&["field-name"]))])),
                            ),
                        ])),
                    ),
                ])),
            ),
            (
                "region",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", title("Region for @title")),
                    ("#title_display", Value::str("invisible")),
                    ("#options", Value::Array(regions)),
                    ("#default_value", Value::str(&region)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["field-region"]))])),
                    ),
                ])),
            ),
        ]);
        if self.context() == DisplayContext::View {
            if extra {
                el.insert(
                    "empty_cell",
                    Value::Array(arr(&[("#markup", Value::str("&nbsp;"))])),
                );
            } else {
                let mut labels = PhpArray::new();
                labels.insert("above", tr("Above", &[]));
                labels.insert("inline", tr("Inline", &[]));
                labels.insert("hidden", Value::str("- Hidden -"));
                labels.insert("visually_hidden", Value::str("- Visually Hidden -"));
                let current = component
                    .as_ref()
                    .and_then(|c| c.get("label").map(php::to_str))
                    .unwrap_or_else(|| "above".into());
                el.insert(
                    "label",
                    Value::Array(arr(&[
                        ("#type", Value::str("select")),
                        ("#title", title("Label display for @title")),
                        ("#title_display", Value::str("invisible")),
                        ("#options", Value::Array(labels)),
                        ("#default_value", Value::str(&current)),
                    ])),
                );
            }
        }
        if extra {
            el.insert(
                "plugin",
                Value::Array(arr(&[(
                    "type",
                    Value::Array(arr(&[
                        ("#type", Value::str("hidden")),
                        (
                            "#value",
                            Value::str(if component.is_some() {
                                "visible"
                            } else {
                                "hidden"
                            }),
                        ),
                        ("#parents", list(&["fields", &row.name, "type"])),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["field-plugin-type"]))])),
                        ),
                    ])),
                )])),
            );
            el.insert("settings_summary", Value::Array(PhpArray::new()));
            el.insert("settings_edit", Value::Array(PhpArray::new()));
            return el;
        }
        let mut plugin_opts = PhpArray::new();
        for (id, label) in &options {
            plugin_opts.insert(*id, tr(label, &[]));
        }
        let current = component
            .as_ref()
            .and_then(|c| c.get("type").map(php::to_str))
            .unwrap_or_else(|| "hidden".into());
        let mut plugin = arr(&[
            (
                "type",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", title("Plugin for @title")),
                    ("#title_display", Value::str("invisible")),
                    ("#options", Value::Array(plugin_opts)),
                    ("#default_value", Value::str(&current)),
                    ("#parents", list(&["fields", &row.name, "type"])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["field-plugin-type"]))])),
                    ),
                ])),
            ),
            ("settings_edit_form", Value::Array(PhpArray::new())),
        ]);
        // Base button element for the various plugin settings actions.
        let base_button = |extra_pairs: &[(&str, Value)]| {
            let mut b = arr(&[
                ("#submit", list(&["::multistepSubmit"])),
                (
                    "#ajax",
                    Value::Array(arr(&[
                        ("callback", Value::str("::multistepAjax")),
                        ("wrapper", Value::str("field-display-overview-wrapper")),
                        ("effect", Value::str("fade")),
                    ])),
                ),
                ("#field_name", Value::str(&row.name)),
            ]);
            for (k, v) in extra_pairs {
                b.insert(*k, v.clone());
            }
            Value::Array(b)
        };
        let mut limit = PhpArray::new();
        limit.push(list(&["fields", &row.name, "type"]));
        let settings = component
            .as_ref()
            .map(|c| {
                crud::settings_with_defaults(
                    &crud::plugin_default_settings(self.context(), &current),
                    &php::arr(c, "settings"),
                )
            })
            .unwrap_or_default();
        let settings_form = component.as_ref().and_then(|_| {
            plugin_settings::settings_form(
                self.context(),
                &current,
                &settings,
                self.field_info(row),
            )
        });
        if editing == Some(row.name.as_str()) {
            // We are currently editing this field's plugin settings.
            if let Some(form) = settings_form {
                plugin.insert(
                    "#cell_attributes",
                    Value::Array(arr(&[("colspan", Value::Int(3))])),
                );
                let kind = match self.context() {
                    DisplayContext::Form => "Widget settings:",
                    DisplayContext::View => "Format settings:",
                };
                let label = plugin_settings::plugin_label(&options, &current);
                plugin.insert(
                    "settings_edit_form",
                    Value::Array(arr(&[
                        ("#type", Value::str("container")),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "class",
                                list(&["field-plugin-settings-edit-form"]),
                            )])),
                        ),
                        (
                            "#parents",
                            list(&["fields", &row.name, "settings_edit_form"]),
                        ),
                        (
                            "label",
                            Value::Array(arr(&[(
                                "#markup",
                                Value::str(&format!(
                                    "{} <span class=\"plugin-name\">{}</span>",
                                    php::to_str(&tr(kind, &[])),
                                    rupal_component::html::escape(&php::to_str(&tr(label, &[])))
                                )),
                            )])),
                        ),
                        ("settings", Value::Array(form)),
                        ("third_party_settings", Value::Array(PhpArray::new())),
                        (
                            "actions",
                            Value::Array(arr(&[
                                ("#type", Value::str("actions")),
                                (
                                    "save_settings",
                                    base_button(&[
                                        ("#type", Value::str("submit")),
                                        ("#button_type", Value::str("primary")),
                                        (
                                            "#name",
                                            Value::str(&format!(
                                                "{}_plugin_settings_update",
                                                row.name
                                            )),
                                        ),
                                        ("#value", tr("Update", &[])),
                                        ("#op", Value::str("update")),
                                    ]),
                                ),
                                (
                                    "cancel_settings",
                                    base_button(&[
                                        ("#type", Value::str("submit")),
                                        (
                                            "#name",
                                            Value::str(&format!(
                                                "{}_plugin_settings_cancel",
                                                row.name
                                            )),
                                        ),
                                        ("#value", tr("Cancel", &[])),
                                        ("#op", Value::str("cancel")),
                                        ("#limit_validation_errors", Value::Array(limit)),
                                    ]),
                                ),
                            ])),
                        ),
                    ])),
                );
                php::push(
                    php::arr_mut(&mut el, "#attributes"),
                    "class",
                    Value::str("field-plugin-settings-editing"),
                );
            }
            let plugin_title = "Formatter for @title";
            plugin.insert("#title", title(plugin_title));
            el.insert("plugin", Value::Array(plugin));
            return el;
        }
        let plugin_title = match self.context() {
            DisplayContext::View => "Formatter for @title",
            DisplayContext::Form => "Plugin for @title",
        };
        plugin.insert("#title", title(plugin_title));
        el.insert("plugin", Value::Array(plugin));
        let mut summary_cell = PhpArray::new();
        let mut edit_cell = PhpArray::new();
        if component.is_some() {
            let summary = plugin_settings::settings_summary(
                self.context(),
                &current,
                &settings,
                self.field_info(row),
            );
            // The cog: a settings form that is not empty (an unported
            // plugin shows it too and answers 501 when it is clicked).
            let has_form = settings_form.as_ref().is_none_or(|f| !f.is_empty());
            if !summary.is_empty() {
                // `{{ summary|safe_join("<br />") }}` of the inline template.
                let joined = summary
                    .iter()
                    .map(|line| line.as_str())
                    .collect::<Vec<_>>()
                    .join("<br />");
                summary_cell = arr(&[
                    (
                        "#markup",
                        rupal_render::markup::markup_value(&format!(
                            "<div class=\"field-plugin-summary\">{joined}</div>"
                        )),
                    ),
                    (
                        "#cell_attributes",
                        Value::Array(arr(&[("class", list(&["field-plugin-summary-cell"]))])),
                    ),
                ]);
            }
            if has_form {
                edit_cell = match base_button(&[
                    ("#type", Value::str("image_button")),
                    ("#name", Value::str(&format!("{}_settings_edit", row.name))),
                    ("#src", Value::str(SETTINGS_ICON)),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            ("class", list(&["field-plugin-settings-edit"])),
                            ("alt", tr("Edit", &[])),
                        ])),
                    ),
                    ("#op", Value::str("edit")),
                    ("#limit_validation_errors", Value::Array(limit)),
                    (
                        "#prefix",
                        Value::str("<div class=\"field-plugin-settings-edit-wrapper\">"),
                    ),
                    ("#suffix", Value::str("</div>")),
                ]) {
                    Value::Array(a) => a,
                    _ => PhpArray::new(),
                };
            }
        }
        el.insert("settings_summary", Value::Array(summary_cell));
        el.insert("settings_edit", Value::Array(edit_cell));
        el
    }

    /// `copyFormValuesToEntity()`: the submitted rows into the display;
    /// `update`: the field whose plugin settings subform is taken over.
    fn copy_form_values(
        &self,
        display: &mut EntityDisplay,
        state: &FormState,
        update: Option<&str>,
    ) -> rupal_form::Result<()> {
        let values = match state.get_value("fields") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        for row in &self.rows {
            let v = php::arr(&values, &row.name);
            if v.is_empty() {
                continue;
            }
            let region = php::str_of(&v, "region");
            let weight = php::str_of(&v, "weight").trim().parse::<i64>().unwrap_or(0);
            if region == "hidden" {
                display.remove_component(&row.name);
                continue;
            }
            if row.field_type.is_empty() {
                display.set_component(
                    &row.name,
                    arr(&[
                        ("weight", Value::Int(weight)),
                        ("region", Value::str(&region)),
                    ]),
                );
                continue;
            }
            let mut options = display.component(&row.name).cloned().unwrap_or_default();
            if update == Some(row.name.as_str()) {
                // Only store settings actually used by the selected plugin.
                let old_type = php::str_of(&options, "type");
                let defaults = crud::plugin_default_settings(self.context(), &old_type);
                let edit = php::arr(&v, "settings_edit_form");
                let mut kept = PhpArray::new();
                if let Some(Value::Array(submitted)) = edit.get("settings") {
                    for (k, s) in submitted.iter() {
                        if defaults.contains_key(k.clone()) {
                            kept.insert(k.clone(), s.clone());
                        }
                    }
                }
                options.insert("settings", Value::Array(kept));
                options.insert(
                    "third_party_settings",
                    Value::Array(php::arr(&edit, "third_party_settings")),
                );
            }
            options.insert("type", Value::str(&php::str_of(&v, "type")));
            options.insert("weight", Value::Int(weight));
            options.insert("region", Value::str(&region));
            if v.contains_key("label") {
                options.insert("label", Value::str(&php::str_of(&v, "label")));
            }
            display.set_component(&row.name, options);
        }
        Ok(())
    }

    /// `EntityDisplayFormBase::multistepSubmit()`.
    fn multistep_submit(&self, state: &mut FormState) -> rupal_form::Result<()> {
        let trigger = state.triggering_element.clone().unwrap_or_default();
        let field = php::str_of(&trigger, "#field_name");
        match php::str_of(&trigger, "#op").as_str() {
            "edit" => {
                // Rupal answers 501 before it shows a settings form it does
                // not have.
                let display = self.current(state);
                let plugin = state
                    .get_value("fields")
                    .and_then(Value::as_array)
                    .map(|f| php::str_of(&php::arr(f, &field), "type"))
                    .filter(|t| !t.is_empty())
                    .or_else(|| display.component(&field).map(|c| php::str_of(c, "type")))
                    .unwrap_or_default();
                let row = self.rows.iter().find(|r| r.name == field);
                let ported = row.is_some_and(|r| {
                    plugin_settings::settings_form(
                        self.context(),
                        &plugin,
                        &PhpArray::new(),
                        self.field_info(r),
                    )
                    .is_some()
                });
                if !ported {
                    return Err(rupal_form::FormError::NotImplemented(format!(
                        "field_ui: the settings form of the {plugin} plugin"
                    )));
                }
                state.set(EDIT_KEY, Value::str(&field));
            }
            "update" => {
                state.set(EDIT_KEY, Value::Null);
                let mut display = self.current(state);
                self.copy_form_values(&mut display, state, Some(&field))?;
                state.set(
                    COMPONENTS_KEY,
                    Value::Array(arr(&[
                        ("content", Value::Array(display.content().clone())),
                        ("hidden", Value::Array(display.hidden().clone())),
                    ])),
                );
            }
            "cancel" => state.set(EDIT_KEY, Value::Null),
            "refresh_table" => {
                let rows = state
                    .get_value("refresh_rows")
                    .map(php::to_str)
                    .unwrap_or_default();
                let editing = state.get(EDIT_KEY).map(php::to_str).unwrap_or_default();
                if !editing.is_empty() && rows.split(' ').any(|r| r == editing) {
                    state.set(EDIT_KEY, Value::Null);
                }
            }
            _ => {}
        }
        state.rebuild = true;
        Ok(())
    }

    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let mut display = self.current(state);
        // LayoutBuilderEntityViewDisplayForm::submitForm(): enabling or
        // disabling Layout Builder (the default section of the display's
        // components, `LayoutBuilderEntityViewDisplay::preSave()`) and
        // `allow_custom` (the `layout_builder__layout` field) are not
        // ported.
        if self.layout_builder
            && self.context() == DisplayContext::View
            && let Some(Value::Array(layout)) = state.get_value("layout")
        {
            let stored = php::get(&display.third_party_settings(), "layout_builder")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for key in ["enabled", "allow_custom"] {
                if php::truthy(layout, key) != php::truthy(&stored, key) {
                    return Err(rupal_form::FormError::NotImplemented(format!(
                        "layout builder: changing layout[{key}] of a display"
                    )));
                }
            }
        }
        // The main "Save" button while a settings subform is open takes the
        // subform's settings, as its "Update" button would.
        let editing = state
            .get(EDIT_KEY)
            .map(php::to_str)
            .filter(|s| !s.is_empty());
        self.copy_form_values(&mut display, state, editing.as_deref())?;
        ctx.messenger
            .add_message(tr("Your settings have been saved.", &[]), "status");
        // EntityFormDisplayEditForm::submitForm(): the custom display
        // settings (before `::save`, from the stored default display).
        if let Some(modes) = &self.modes
            && let Some(Value::Array(custom)) = state.get_value("display_modes_custom")
        {
            self.save_custom_modes(modes, custom, ctx).await?;
        }
        display.save(conn).await.map_err(form_err)?;
        Ok(())
    }

    /// The `display_modes_custom` checkboxes: a newly enabled mode without a
    /// display gets a copy of the default display; the statuses of the
    /// other displays follow the checkboxes (`saveDisplayStatuses()`).
    async fn save_custom_modes(
        &self,
        modes: &CustomModes,
        custom: &PhpArray,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let context = self.context();
        let fields = self.target.config_fields(conn).await.map_err(form_err)?;
        let spec = |mode: &str| {
            self.target
                .display_spec(context, mode, fields.clone(), &self.langcode, self.timezone)
        };
        let mut statuses: Vec<(String, bool)> = Vec::new();
        for (mode, value) in custom.iter() {
            let mode = php::to_str(&Value::str(&key_text(mode)));
            let on = !rupal_render::markup::php_empty(value);
            if on && !modes.enabled.contains(&mode) {
                let name = format!(
                    "{}{}.{}.{mode}",
                    context.prefix(),
                    self.target.entity_type,
                    self.target.bundle
                );
                if crud::read_config(conn, &name)
                    .await
                    .map_err(form_err)?
                    .is_none()
                {
                    let default = EntityDisplay::load(conn, spec("default"))
                        .await
                        .map_err(form_err)?;
                    let mut copy = default.create_copy(spec(&mode));
                    copy.save(conn).await.map_err(form_err)?;
                }
                let label = modes
                    .options
                    .iter()
                    .find(|(m, _)| *m == mode)
                    .map_or(mode.clone(), |(_, l)| l.clone());
                let url = format!("/{}/form-display/{mode}", self.target.base_path);
                ctx.messenger.add_message(
                    tr(
                        "The %display_mode mode now uses custom display settings. You might want to <a href=\":url\">configure them</a>.",
                        &[
                            ("%display_mode", Value::str(&label)),
                            (":url", Value::str(&url)),
                        ],
                    ),
                    "status",
                );
            }
            statuses.push((mode, on));
        }
        let prefix = format!(
            "{}{}.{}.",
            context.prefix(),
            self.target.entity_type,
            self.target.bundle
        );
        for name in crud::list_config(conn, &prefix).await.map_err(form_err)? {
            let mode = name.rsplit('.').next().unwrap_or("default").to_owned();
            if mode == "default" {
                continue;
            }
            let Some(new) = statuses.iter().find(|(m, _)| *m == mode).map(|(_, s)| *s) else {
                continue;
            };
            let mut d = EntityDisplay::load(conn, spec(&mode))
                .await
                .map_err(form_err)?;
            if d.status() != Some(new) {
                d.set_status(new);
                d.save(conn).await.map_err(form_err)?;
            }
        }
        Ok(())
    }
}

fn key_text(k: &rupal_php_compat::ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

#[async_trait]
impl FormInterface for DisplayForm {
    fn form_id(&self) -> String {
        match self.context() {
            DisplayContext::Form => "entity_form_display_edit_form".into(),
            DisplayContext::View => "entity_view_display_edit_form".into(),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some(match self.context() {
            DisplayContext::Form => "entity_form_display_form".into(),
            DisplayContext::View => "entity_view_display_form".into(),
        })
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let display = self.current(state);
        let editing = state
            .get(EDIT_KEY)
            .map(php::to_str)
            .filter(|s| !s.is_empty());
        let mut header = PhpArray::new();
        header.push(tr("Field", &[]));
        header.push(Value::Array(arr(&[
            ("data", tr("Machine name", &[])),
            ("class", list(&["priority-medium", "machine-name"])),
        ])));
        header.push(tr("Weight", &[]));
        header.push(tr("Parent", &[]));
        header.push(tr("Region", &[]));
        let plugin_header = match self.context() {
            DisplayContext::Form => tr("Widget", &[]),
            DisplayContext::View => {
                header.push(tr("Label", &[]));
                tr("Format", &[])
            }
        };
        header.push(Value::Array(arr(&[
            ("data", plugin_header),
            ("colspan", Value::Int(3)),
        ])));
        // EntityDisplayFormBase::getRegions().
        let regions = arr(&[
            (
                "content",
                Value::Array(arr(&[
                    ("title", tr("Content", &[])),
                    ("invisible", Value::Bool(true)),
                    ("message", tr("No field is displayed.", &[])),
                ])),
            ),
            (
                "hidden",
                Value::Array(arr(&[
                    ("title", tr("Disabled", &[])),
                    ("message", tr("No field is hidden.", &[])),
                ])),
            ),
        ]);
        let mut drag = PhpArray::new();
        drag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("field-weight")),
        ])));
        for group in ["field-parent", "field-region"] {
            drag.push(Value::Array(arr(&[
                ("action", Value::str("match")),
                ("relationship", Value::str("parent")),
                ("group", Value::str(group)),
                ("subgroup", Value::str(group)),
                ("source", Value::str("field-name")),
            ])));
        }
        let mut table = arr(&[
            ("#type", Value::str("field_ui_table")),
            ("#header", Value::Array(header)),
            ("#regions", Value::Array(regions)),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("class", list(&["field-ui-overview"])),
                    ("id", Value::str("field-display-overview")),
                ])),
            ),
            ("#tabledrag", Value::Array(drag)),
        ]);
        let mut fields = PhpArray::new();
        let mut extra = PhpArray::new();
        for row in &self.rows {
            table.insert(
                row.name.as_str(),
                Value::Array(self.row_element(&display, row, editing.as_deref())),
            );
            if row.field_type.is_empty() {
                extra.push(Value::str(&row.name));
            } else {
                fields.push(Value::str(&row.name));
            }
        }
        set(
            &mut form,
            "#entity_type",
            Value::str(&self.target.entity_type),
        );
        set(&mut form, "#bundle", Value::str(&self.target.bundle));
        set(&mut form, "#fields", Value::Array(fields));
        set(&mut form, "#extra", Value::Array(extra));
        if self.rows.is_empty() {
            // EntityDisplayFormBase::form(): nothing to configure.
            let url = format!("/{}/fields", self.target.base_path);
            _ctx.messenger.add_message(
                tr(
                    "There are no fields yet added. You can add new fields on the <a href=\":link\">Manage fields</a> page.",
                    &[(":link", Value::str(&url))],
                ),
                "warning",
            );
            return Ok(form);
        }
        set(&mut form, "fields", Value::Array(table));
        set(
            &mut form,
            "refresh_rows",
            Value::Array(arr(&[("#type", Value::str("hidden"))])),
        );
        set(
            &mut form,
            "refresh",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Refresh", &[])),
                ("#op", Value::str("refresh_table")),
                ("#submit", list(&["::multistepSubmit"])),
                (
                    "#ajax",
                    Value::Array(arr(&[
                        ("callback", Value::str("::multistepAjax")),
                        ("wrapper", Value::str("field-display-overview-wrapper")),
                        ("effect", Value::str("fade")),
                        // The button stays hidden: no spinner.
                        ("progress", Value::str("none")),
                    ])),
                ),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["visually-hidden"])),
                        ("tabindex", Value::str("-1")),
                    ])),
                ),
            ])),
        );
        if self.layout_builder && self.context() == DisplayContext::View {
            self.layout_options(&mut form, &display);
        }
        set(
            &mut form,
            "actions",
            Value::Array(arr(&[
                ("#type", Value::str("actions")),
                (
                    "submit",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#button_type", Value::str("primary")),
                        ("#value", tr("Save", &[])),
                        ("#submit", list(&["::submitForm", "::save"])),
                    ])),
                ),
            ])),
        );
        set(
            &mut form,
            "#attached",
            Value::Array(arr(&[("library", list(&["field_ui/drupal.field_ui"]))])),
        );
        if let Some(modes) = &self.modes {
            let mut options = PhpArray::new();
            for (m, l) in &modes.options {
                options.insert(m.as_str(), Value::str(l));
            }
            let mut default = PhpArray::new();
            for (m, _) in &modes.options {
                if modes.enabled.contains(m) {
                    default.push(Value::str(m));
                }
            }
            set(
                &mut form,
                "modes",
                Value::Array(arr(&[
                    ("#type", Value::str("details")),
                    ("#title", tr("Custom display settings", &[])),
                    (
                        "display_modes_custom",
                        Value::Array(arr(&[
                            ("#type", Value::str("checkboxes")),
                            (
                                "#title",
                                tr(
                                    "Use custom display settings for the following @display_context modes",
                                    &[("@display_context", Value::str("form"))],
                                ),
                            ),
                            ("#options", Value::Array(options)),
                            ("#default_value", Value::Array(default)),
                        ])),
                    ),
                    (
                        "display_modes_link",
                        Value::Array(arr(&[
                            ("#type", Value::str("link")),
                            ("#title", tr("Manage form modes", &[])),
                            (
                                "#url",
                                rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                                    "entity.entity_form_mode.collection",
                                    PhpArray::new(),
                                    PhpArray::new(),
                                )),
                            ),
                        ])),
                    ),
                ])),
            );
        }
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
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "save" => self.save(state, ctx).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => Ok(()),
            "multistepSubmit" => self.multistep_submit(state),
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

impl DisplayForm {
    /// `LayoutBuilderEntityViewDisplayForm::form()`.
    fn layout_options(&self, form: &mut PhpArray, display: &EntityDisplay) {
        let lb = php::get(&display.third_party_settings(), "layout_builder")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let enabled = php::truthy(&lb, "enabled");
        // Overrides are only possible in the canonical mode (`full`, or
        // `default` when `full` is not enabled).
        let canonical = matches!(self.mode(), "default" | "full");
        if enabled {
            // Hide the table of fields.
            if let Some(Value::Array(table)) = form.get_mut("fields") {
                table.insert("#access", Value::Bool(false));
            }
            set(form, "#fields", Value::Array(PhpArray::new()));
            set(form, "#extra", Value::Array(PhpArray::new()));
        }
        let mut params = self.target.param_array(&[]);
        params.insert("view_mode_name", Value::str(self.mode()));
        set(
            form,
            "manage_layout",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Manage layout", &[])),
                ("#weight", Value::Int(-10)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button"]))])),
                ),
                (
                    "#url",
                    rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                        &format!("layout_builder.defaults.{}.view", self.target.entity_type),
                        params,
                        PhpArray::new(),
                    )),
                ),
                ("#access", Value::Bool(enabled)),
            ])),
        );
        let allow_custom = php::truthy(&lb, "allow_custom");
        let state = arr(&[(
            ":input[name=\"layout[enabled]\"]",
            Value::Array(arr(&[("checked", Value::Bool(false))])),
        )]);
        let entity_label = match self.target.entity_type.as_str() {
            "node" => "content item",
            "user" => "user",
            "block_content" => "content block",
            "media" => "media item",
            _ => "taxonomy term",
        };
        let mut allow = arr(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                tr(
                    "Allow each @entity to have its layout customized.",
                    &[("@entity", Value::str(entity_label))],
                ),
            ),
            ("#default_value", Value::Bool(allow_custom)),
            (
                "#states",
                Value::Array(arr(&[
                    ("disabled", Value::Array(state.clone())),
                    ("invisible", Value::Array(state)),
                ])),
            ),
        ]);
        if !canonical {
            allow.insert("#access", Value::Bool(false));
        }
        if !enabled {
            allow.insert(
                "#attributes",
                Value::Array(arr(&[("disabled", Value::str("disabled"))])),
            );
        }
        let mut enabled_el = arr(&[
            ("#type", Value::str("checkbox")),
            ("#title", tr("Use Layout Builder", &[])),
            ("#default_value", Value::Bool(enabled)),
        ]);
        // Prevent turning off overrides while any exist.
        if self.has_overrides {
            let description = tr(
                "You must revert all customized layouts of this display before you can disable this option.",
                &[],
            );
            enabled_el.insert("#disabled", Value::Bool(true));
            enabled_el.insert("#description", description.clone());
            allow.insert("#disabled", Value::Bool(true));
            allow.insert("#description", description);
            allow.remove("#states");
        }
        set(
            form,
            "layout",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#open", Value::Bool(true)),
                ("#title", tr("Layout options", &[])),
                ("#tree", Value::Bool(true)),
                ("enabled", Value::Array(enabled_el)),
                ("allow_custom", Value::Array(allow)),
            ])),
        );
    }
}

/// `LayoutBuilderEntityViewDisplayForm::hasOverrides()`: the display allows
/// overrides and an entity of the bundle has a `layout_builder__layout`
/// value.
async fn has_overrides(
    conn: &rupal_database::Connection,
    display: &EntityDisplay,
    target: &Target,
) -> bool {
    let overridable = php::get(&display.third_party_settings(), "layout_builder")
        .and_then(Value::as_array)
        .is_some_and(|l| php::truthy(l, "allow_custom"));
    if !overridable || target.entity_type != "node" {
        return false;
    }
    conn.fetch_field(
        "SELECT COUNT(*) FROM {node__layout_builder__layout} WHERE [bundle] = :bundle",
        &rupal_database::args![":bundle" => target.bundle.clone()],
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.to_php_string())
    .is_some_and(|n| n != "0")
}

/// The display mode labels of an entity type (`core.entity_<kind>_mode.*`,
/// read from the config storage: the page config has no form modes):
/// `(mode, label)`.
async fn display_modes(
    conn: &rupal_database::Connection,
    context: DisplayContext,
    entity_type: &str,
) -> Result<Vec<(String, String)>, PageError> {
    let kind = match context {
        DisplayContext::Form => "form",
        DisplayContext::View => "view",
    };
    let prefix = format!("core.entity_{kind}_mode.{entity_type}.");
    let mut out = Vec::new();
    for name in crud::list_config(conn, &prefix).await.map_err(setup)? {
        let label = crud::read_config(conn, &name)
            .await
            .map_err(setup)?
            .map(|d| php::str_of(&d, "label"))
            .unwrap_or_default();
        out.push((name.trim_start_matches(prefix.as_str()).to_owned(), label));
    }
    Ok(out)
}

/// What the plugin settings forms and summaries of the display form read
/// (`plugin_settings::SiteFacts`).
async fn site_facts(
    ctx: &PageContext,
    req: &ControllerRequest,
    rows: &[Row],
) -> Result<plugin_settings::SiteFacts, PageError> {
    let image_styles = ctx
        .config
        .with_prefix("image.style.")
        .map(|(n, d)| {
            (
                n.trim_start_matches("image.style.").to_owned(),
                php::str_of(d, "label"),
            )
        })
        .collect();
    let date_formats = ctx
        .config
        .with_prefix("core.date_format.")
        .map(|(n, d)| {
            (
                n.trim_start_matches("core.date_format.").to_owned(),
                php::str_of(d, "label"),
                php::str_of(d, "pattern"),
            )
        })
        .collect();
    // EntityDisplayRepository::getViewModeOptions() of the reference
    // targets: `default` first, then the view modes by ID.
    let mut view_modes = Vec::new();
    for row in rows {
        if row.target_type.is_empty() || view_modes.iter().any(|(t, _)| *t == row.target_type) {
            continue;
        }
        let mut modes = vec![("default".to_owned(), "Default".to_owned())];
        modes.extend(
            display_modes(&req.services.conn, DisplayContext::View, &row.target_type).await?,
        );
        view_modes.push((row.target_type.clone(), modes));
    }
    Ok(plugin_settings::SiteFacts {
        image_styles,
        view_modes,
        date_formats,
        request_time: req.services.time.request_time(),
        timezone: ctx
            .config
            .string("system.date", &["timezone", "default"])
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "UTC".into()),
        administer_image_styles: ctx.account.has_permission("administer image styles"),
        responsive_image_styles: ctx.module_exists("responsive_image").then(|| {
            ctx.config
                .with_prefix("responsive_image.styles.")
                .map(|(n, d)| {
                    (
                        n.trim_start_matches("responsive_image.styles.").to_owned(),
                        php::str_of(d, "label"),
                        plugin_settings::has_image_style_mappings(
                            d.get("image_style_mappings").unwrap_or(&Value::Null),
                        ),
                    )
                })
                .collect()
        }),
        administer_responsive_image_styles: ctx
            .account
            .has_permission("administer responsive image styles"),
    })
}

async fn display_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    context: DisplayContext,
) -> Result<ControllerResponse, PageError> {
    let target = Target::of(ctx)?;
    let conn = &req.services.conn;
    let mode_param = match context {
        DisplayContext::Form => "form_mode_name",
        DisplayContext::View => "view_mode_name",
    };
    let mode = ctx
        .request
        .raw_parameter(mode_param)
        .or_else(|| ctx.request.route_default(mode_param))
        .unwrap_or("default")
        .to_owned();
    let timezone = timezone_configurable(&ctx.config);
    let langcode = langcode(ctx);
    let fields = target.config_fields(conn).await.map_err(setup)?;
    let spec = target.display_spec(context, &mode, fields.clone(), &langcode, timezone);
    let display = EntityDisplay::load(conn, spec).await.map_err(setup)?;
    let et = target.entity_type.as_str();
    let b = target.bundle.as_str();
    let mut rows: Vec<Row> = Vec::new();
    for base in bundles::base_rows(et, context) {
        // A base field override of the bundle has its own label.
        let label = ctx
            .config
            .string(
                &format!("core.base_field_override.{et}.{b}.{}", base.name),
                &["label"],
            )
            .unwrap_or_else(|| base.label.to_owned());
        rows.push(Row::new(base.name, &label, base.field_type));
    }
    for (name, t) in &fields {
        let field = ctx
            .config
            .get(&format!("field.field.{et}.{b}.{name}"))
            .cloned()
            .unwrap_or_default();
        let storage = ctx
            .config
            .get(&format!("field.storage.{et}.{name}"))
            .cloned()
            .unwrap_or_default();
        let label = field.get("label").map_or_else(|| name.clone(), php::to_str);
        rows.push(Row::configurable(name, &label, t, &storage, &field));
    }
    for extra in bundles::extra_fields(et, context, timezone) {
        rows.push(Row::new(&extra.field.name, extra.label, ""));
    }
    let layout_builder = ctx.modules.iter().any(|m| m == "layout_builder");
    // LayoutBuilderEntityViewDisplayForm::form(): no row of the Layout
    // Builder field.
    if layout_builder && context == DisplayContext::View {
        rows.retain(|r| r.name != "layout_builder__layout");
    }
    let has_overrides = layout_builder
        && context == DisplayContext::View
        && has_overrides(conn, &display, &target).await;
    // The rows stay in field definition order: `field_ui_table` orders them
    // by region and weight (FieldUiTable::tablePreRender()).
    let site = site_facts(ctx, req, &rows).await?;
    // EntityFormDisplayEditForm::form(): the custom display settings of the
    // default form mode, when the entity type has form modes.
    let modes = if context == DisplayContext::Form && mode == "default" {
        let mut options = display_modes(conn, context, et).await?;
        if options.is_empty() {
            None
        } else {
            options.sort_by_key(|(_, l)| l.to_lowercase());
            let prefix = format!("{}{et}.{b}.", context.prefix());
            let mut enabled = Vec::new();
            for name in crud::list_config(conn, &prefix).await.map_err(setup)? {
                let mode = name.trim_start_matches(prefix.as_str()).to_owned();
                let on = crud::read_config(conn, &name)
                    .await
                    .map_err(setup)?
                    .is_some_and(|d| matches!(d.get("status"), Some(Value::Bool(true))));
                if on && mode != "default" {
                    enabled.push(mode);
                }
            }
            Some(CustomModes { options, enabled })
        }
    } else {
        None
    };
    let form = DisplayForm {
        target,
        display,
        rows,
        site,
        layout_builder,
        has_overrides,
        modes,
        timezone,
        langcode,
        services: req.services.clone(),
    };
    let mut fctx = rupal_page::form::form_context(ctx, req);
    // The multistep buttons keep the edited field and components in the
    // cached form state.
    fctx.cache = Some(rupal_page::form::form_cache(&req.services));
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut state = FormState::new();
    state
        .build_info
        .insert("args", Value::Array(PhpArray::new()));
    let built = match builder
        .build_form_ajax(&form, &mut state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            e => PageError::Setup(format!("form: {e}")),
        })? {
        rupal_form::AjaxBuildResult::Ajax(built) => return multistep_ajax(&built, &state),
        rupal_form::AjaxBuildResult::Build(b) => b,
    };
    match built {
        rupal_form::BuildResult::Form(f) => Ok(ControllerResponse::Page(Box::new(MainContent {
            element: rupal_render::Element::from_php(&f)?,
            title: None,
            parameters: Vec::new(),
        }))),
        rupal_form::BuildResult::Response(r) => Ok(match r.location {
            Some(location) => ControllerResponse::Redirect {
                status: r.status,
                location,
            },
            None => ControllerResponse::Response {
                status: r.status,
                body: r.content,
            },
        }),
    }
}

/// `EntityDisplayFormBase::multistepAjax()`: the table of the rebuilt form
/// replaces `#field-display-overview-wrapper`; the updated cells are wrapped
/// in `<div class="ajax-new-content">`.
fn multistep_ajax(built: &PhpArray, state: &FormState) -> Result<ControllerResponse, PageError> {
    let callback = rupal_form::ajax::triggering_callback(state).unwrap_or_default();
    if !callback.ends_with("::multistepAjax") {
        return Err(PageError::NotImplemented(format!(
            "the #ajax callback {callback}"
        )));
    }
    let trigger = state.triggering_element.clone().unwrap_or_default();
    let op = php::str_of(&trigger, "#op");
    let rows: Vec<String> = match op.as_str() {
        "refresh_table" => state
            .get_value("refresh_rows")
            .map(php::to_str)
            .unwrap_or_default()
            .split(' ')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => vec![php::str_of(&trigger, "#field_name")],
    };
    let columns: &[&str] = match op.as_str() {
        "edit" => &["plugin"],
        "update" | "cancel" => &["plugin", "settings_summary", "settings_edit"],
        _ => &["settings_summary", "settings_edit"],
    };
    let mut fields = php::arr(built, "fields");
    for name in &rows {
        if let Some(Value::Array(row)) = fields.get_mut(name.as_str()) {
            for key in columns {
                if let Some(Value::Array(cell)) = row.get_mut(*key) {
                    let prefix = php::str_of(cell, "#prefix");
                    let suffix = php::str_of(cell, "#suffix");
                    cell.insert(
                        "#prefix",
                        Value::str(&format!("<div class=\"ajax-new-content\">{prefix}")),
                    );
                    cell.insert("#suffix", Value::str(&format!("{suffix}</div>")));
                }
            }
        }
    }
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(
        rupal_render::ajax::InsertMethod::ReplaceWith,
        Some("#field-display-overview-wrapper"),
        rupal_render::Element::from_php(&fields)?,
    );
    let old = php::str_of(built, "#build_id_old");
    let new = php::str_of(built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

/// `entity_form.entity_form_display.edit`.
#[plugin(Controller, id = "entity_form.entity_form_display.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.entity_form_display.edit"),
})]
#[derive(Debug)]
pub struct FormDisplayController;

impl CreatePlugin<Controller> for FormDisplayController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for FormDisplayController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { display_page(ctx, request, DisplayContext::Form).await })
    }
}

/// `entity_form.entity_view_display.edit`.
#[plugin(Controller, id = "entity_form.entity_view_display.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.entity_view_display.edit"),
})]
#[derive(Debug)]
pub struct ViewDisplayController;

impl CreatePlugin<Controller> for ViewDisplayController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewDisplayController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { display_page(ctx, request, DisplayContext::View).await })
    }
}

/// `EntityViewDisplayStatusController::toggleStatus()`: enables (a copy of
/// the default display when the mode has none) or disables a view mode's
/// display, then back to the Manage display overview.
#[plugin(Controller, id = "Drupal\\field_ui\\Controller\\EntityViewDisplayStatusController.toggleStatus", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\field_ui\\Controller\\EntityViewDisplayStatusController::toggleStatus"),
})]
#[derive(Debug)]
pub struct ToggleStatusController;

impl CreatePlugin<Controller> for ToggleStatusController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ToggleStatusController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { toggle_status(ctx, request).await })
    }
}

async fn toggle_status(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let target = Target::of(ctx)?;
    let conn = &req.services.conn;
    let mode = ctx
        .request
        .raw_parameter("view_mode_name")
        .unwrap_or_default()
        .to_owned();
    let operation = ctx
        .request
        .raw_parameter("operation")
        .unwrap_or_default()
        .to_owned();
    let modes = display_modes(conn, DisplayContext::View, &target.entity_type).await?;
    // InvalidArgumentException: an unknown mode, or disabling `default`.
    if mode != "default" && !modes.iter().any(|(m, _)| *m == mode) {
        return Err(setup(format!(
            "Invalid view mode '{mode}' for entity type '{}'.",
            target.entity_type
        )));
    }
    if mode == "default" && operation == "disable" {
        return Err(setup("The default view mode cannot be disabled."));
    }
    let langcode = langcode(ctx);
    let timezone = timezone_configurable(&ctx.config);
    let fields = target.config_fields(conn).await.map_err(setup)?;
    let spec =
        |m: &str| target.display_spec(DisplayContext::View, m, fields.clone(), &langcode, timezone);
    let requested = EntityDisplay::load(conn, spec(&mode))
        .await
        .map_err(setup)?;
    let default = EntityDisplay::load(conn, spec("default"))
        .await
        .map_err(setup)?;
    let mut display = if !requested.is_new() || mode == "default" || default.is_new() {
        requested
    } else {
        let mut copy = default.create_copy(spec(&mode));
        // LayoutBuilderEntityViewDisplay::createCopy(): no sections, Layout
        // Builder disabled.
        if ctx.modules.iter().any(|m| m == "layout_builder") {
            crate::modes::reset_layout_builder(&mut copy);
        }
        copy
    };
    display.set_status(operation == "enable");
    display.save(conn).await.map_err(setup)?;
    let label = modes
        .iter()
        .find(|(m, _)| *m == mode)
        .map_or(mode.clone(), |(_, l)| l.clone());
    let message = if operation == "enable" {
        "The %view_mode view mode has been enabled."
    } else {
        "The %view_mode view mode has been disabled."
    };
    let messenger = rupal_page::form::form_context(ctx, req).messenger;
    messenger.add_message(tr(message, &[("%view_mode", Value::str(&label))]), "status");
    let url = target.url("entity.entity_view_display_overview.", "", &[]);
    let location = crate::pages::url_string(ctx, req, &url)?;
    Ok(ControllerResponse::Redirect {
        status: 302,
        location,
    })
}
