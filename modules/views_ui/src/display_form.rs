//! The display option form `views_ui.form_display`
//! (`/admin/structure/views/{js}/display/{view}/{display_id}/{type}`):
//! `Form\Ajax\Display` (`views_ui_edit_display_form`) with
//! `ViewsFormBase::getForm()` ([`crate::form_base`]: the dialog of
//! `js = ajax`, the page of `js = nojs`). Ported sections: [`PORTED_SECTIONS`]
//! (`DisplayPluginBase::buildOptionsForm()`/`validateOptionsForm()`/
//! `submitOptionsForm()`), with the override dropdown of
//! `ViewsFormHelperTrait::standardDisplayDropdown()` and
//! `ViewUI::standardSubmit()`/`standardCancel()`, and the plugin sections of
//! [`crate::sections::SECTIONS`]. The other sections answer 501.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{list, str_of, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::form_base::{FormKey, ViewsForm, ViewsFormShared, standard_buttons};
use crate::summary::Display;
use crate::{arr, form_err, needs_request};

/// The sections of the display form that Rupal builds.
pub const PORTED_SECTIONS: &[&str] = &[
    "display_title",
    "display_comment",
    "title",
    "css_class",
    "use_ajax",
    "hide_attachment_summary",
    "show_admin_links",
    "use_more",
    "group_by",
];

/// `DisplayPluginBase::defineOptions()` defaults of the ported options.
pub(crate) fn option_default(option: &str) -> Value {
    match option {
        "use_ajax" | "hide_attachment_summary" | "use_more" | "group_by" | "sitename_title" => {
            Value::Bool(false)
        }
        "show_admin_links" | "use_more_always" => Value::Bool(true),
        "use_more_text" => Value::str("more"),
        "fields" | "sorts" | "filters" | "arguments" | "relationships" | "header" | "footer"
        | "empty" => Value::Array(PhpArray::new()),
        _ => Value::str(""),
    }
}

/// `getOption($option)` with the plugin default.
fn get_option(d: &Display<'_>, option: &str) -> Value {
    d.option(option)
        .cloned()
        .unwrap_or_else(|| option_default(option))
}

/// `DisplayPluginBase::setOption($option, $value)`: on the default display
/// when the option is defaulted.
pub fn set_option(storage: &mut PhpArray, display_id: &str, option: &str, value: Value) {
    let target = match Display::new(storage, display_id) {
        Some(d) if d.is_defaulted(option) => "default".to_owned(),
        _ => display_id.to_owned(),
    };
    if let Some(options) = display_options_mut(storage, &target) {
        options.insert(option, value);
    }
}

/// `DisplayPluginBase::setOverride($section)` (toggle).
pub(crate) fn set_override(storage: &mut PhpArray, display_id: &str, section: &str) {
    let Some(d) = Display::new(storage, display_id) else {
        return;
    };
    if !d.defaultable_section(section) {
        return;
    }
    let new_state = !d.is_defaulted(section);
    let values: Vec<(String, Value)> = d
        .defaultable_options(section)
        .iter()
        .map(|o| {
            (
                (*o).to_owned(),
                d.option(o).cloned().unwrap_or_else(|| option_default(o)),
            )
        })
        .collect();
    let Some(options) = display_options_mut(storage, display_id) else {
        return;
    };
    for (option, value) in values {
        if new_state {
            options.remove(option.as_str());
        } else {
            options.insert(option.as_str(), value);
        }
        let defaults = rupal_form::php::arr_mut(options, "defaults");
        defaults.insert(option.as_str(), Value::Bool(new_state));
    }
}

/// The end of `DisplayPluginBase::submitOptionsForm()`: no display
/// extenders in core, `setOption()` of the extender options as they are.
pub(crate) fn submit_extenders(storage: &mut PhpArray, display_id: &str) {
    let extenders = Display::new(storage, display_id)
        .and_then(|d| d.option("display_extenders").cloned())
        .unwrap_or_else(|| Value::Array(PhpArray::new()));
    set_option(storage, display_id, "display_extenders", extenders);
}

/// `$view->display[$id]['display_options']`.
pub fn display_options_mut<'a>(
    storage: &'a mut PhpArray,
    display_id: &str,
) -> Option<&'a mut PhpArray> {
    let Some(Value::Array(displays)) = storage.get_mut("display") else {
        return None;
    };
    let Some(Value::Array(display)) = displays.get_mut(display_id) else {
        return None;
    };
    Some(rupal_form::php::arr_mut(display, "display_options"))
}

/// `Form\Ajax\Display` for one view, display and section.
#[derive(Debug)]
pub struct DisplayForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for DisplayForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

impl DisplayForm {
    /// The form of a route (`make` of [`crate::form_base::get_form`]).
    ///
    /// # Errors
    ///
    /// A section, display or display plugin Rupal does not build.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        if !PORTED_SECTIONS.contains(&key.kind.as_str())
            && !crate::sections::SECTIONS.contains(&key.kind.as_str())
        {
            return Err(PageError::NotImplemented(format!(
                "views_ui display form: section {}",
                key.kind
            )));
        }
        let view = shared.view();
        if Display::new(&view.storage, &key.display_id).is_none() {
            return Err(PageError::NotImplemented(format!(
                "views_ui display form: invalid display {}",
                key.display_id
            )));
        }
        Ok(Box::new(Self { shared, key }))
    }

    fn section(&self) -> &str {
        &self.key.kind
    }

    fn display_id(&self) -> &str {
        &self.key.display_id
    }

    /// `getOverrideValues()`: (was defaulted, is defaulted, revert).
    pub(crate) fn override_values(form: &PhpArray, state: &FormState) -> (bool, bool, bool) {
        let dropdown = state
            .get_value("override")
            .and_then(Value::as_array)
            .and_then(|o| o.get("dropdown"))
            .map(to_str);
        match dropdown {
            Some(dropdown) => {
                let was = form
                    .get("override")
                    .and_then(Value::as_array)
                    .and_then(|o| o.get("dropdown"))
                    .and_then(Value::as_array)
                    .and_then(|d| d.get("#default_value"))
                    .map(to_str)
                    .as_deref()
                    == Some("defaults");
                (was, dropdown == "default", dropdown == "default_revert")
            }
            None => (false, false, false),
        }
    }

    fn set_override(&self) {
        let section = self.section().to_owned();
        let display_id = self.display_id().to_owned();
        self.shared
            .update(|v| set_override(&mut v.storage, &display_id, &section));
    }

    /// `DisplayPluginBase::submitOptionsForm()` for the ported sections:
    /// `setOption()` (on the default display when the option is
    /// defaulted), then the display extenders' options.
    fn submit_options(&self, state: &FormState) {
        let section = self.section().to_owned();
        let display_id = self.display_id().to_owned();
        let value = |k: &str| state.get_value(k).cloned().unwrap_or(Value::Null);
        let bool_of = |k: &str| Value::Bool(rupal_typed_data::php::to_bool(&value(k)));
        let int_of = |k: &str| Value::Int(rupal_typed_data::php::to_int(&value(k)));
        let mut sets: Vec<(String, Value)> = Vec::new();
        let mut unsets: Vec<String> = Vec::new();
        let mut display_title = None;
        let mut new_id = None;
        let view = self.shared.view();
        let section_submit = Display::new(&view.storage, &display_id)
            .and_then(|d| crate::sections::submit_section(&section, &d, state));
        let plugin = Display::new(&view.storage, &display_id)
            .map(|d| d.plugin.clone())
            .unwrap_or_default();
        if let Some(submit) = section_submit {
            sets = submit.sets;
            unsets = submit.unsets;
            new_id = submit.new_id;
            if let Some(next) = submit.stack {
                self.shared
                    .add_form_to_stack(&FormKey::new("display", &display_id, &next, ""));
            }
        }
        match section.as_str() {
            "display_title" => {
                display_title = Some(value("display_title"));
                sets.push(("display_description".into(), value("display_description")));
            }
            "title" | "css_class" | "display_comment" | "group_by" => {
                sets.push((section.clone(), value(&section)));
                // Feed::submitOptionsForm().
                if section == "title" && plugin == "feed" {
                    sets.push(("sitename_title".into(), value("sitename_title")));
                }
            }
            "use_ajax" | "hide_attachment_summary" | "show_admin_links" => {
                sets.push((section.clone(), bool_of(&section)));
            }
            "use_more" => {
                sets.push(("use_more".into(), int_of("use_more")));
                sets.push(("use_more_always".into(), int_of("use_more_always")));
                sets.push(("use_more_text".into(), value("use_more_text")));
            }
            _ => {}
        }
        self.shared.update(|v| {
            if let Some(title) = display_title
                && let Some(Value::Array(displays)) = v.storage.get_mut("display")
                && let Some(Value::Array(display)) = displays.get_mut(display_id.as_str())
            {
                display.insert("display_title", title);
            }
            if let Some(new_id) = new_id
                && let Some(Value::Array(displays)) = v.storage.get_mut("display")
                && let Some(Value::Array(display)) = displays.get_mut(display_id.as_str())
            {
                display.insert("new_id", new_id);
            }
            for (option, value) in sets {
                set_option(&mut v.storage, &display_id, &option, value);
            }
            if let Some(options) = display_options_mut(&mut v.storage, &display_id) {
                for option in &unsets {
                    options.remove(option.as_str());
                }
            }
            submit_extenders(&mut v.storage, &display_id);
        });
    }

    /// `ViewUI::standardSubmit()`.
    async fn standard_submit(
        &self,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (was, is, revert) = Self::override_values(form, state);
        if revert {
            self.set_override();
            return self.shared.cache_set(ctx, self.display_id()).await;
        }
        if was != is {
            self.set_override();
            self.submit_options(state);
        }
        // Display::submitForm(): submitOptionsForm(), then cacheSet().
        self.submit_options(state);
        self.shared.cache_set(ctx, self.display_id()).await
    }

    /// The section's elements and the title suffix
    /// (`DisplayPluginBase::buildOptionsForm()`).
    fn section_elements(
        &self,
        d: &Display<'_>,
        options: &mut PhpArray,
    ) -> rupal_form::Result<Value> {
        let display = d.display();
        let checkbox = |title: &str, option: &str, description: Option<&str>| {
            let mut el = arr(&[]);
            if let Some(desc) = description {
                el.insert("#description", t(desc, &[]));
            }
            el.insert("#type", Value::str("checkbox"));
            el.insert("#title", t(title, &[]));
            el.insert("#default_value", get_option(d, option));
            el
        };
        let suffix = match self.section() {
            "display_title" => {
                options.insert(
                    "display_title",
                    element(&[
                        ("#title", t("Administrative name", &[])),
                        ("#type", Value::str("textfield")),
                        (
                            "#default_value",
                            display
                                .get("display_title")
                                .cloned()
                                .unwrap_or(Value::str("")),
                        ),
                    ]),
                );
                options.insert(
                    "display_description",
                    element(&[
                        ("#title", t("Administrative description", &[])),
                        ("#type", Value::str("textfield")),
                        ("#default_value", get_option(d, "display_description")),
                    ]),
                );
                "The name and the description of this display"
            }
            "display_comment" => {
                options.insert(
                    "display_comment",
                    element(&[
                        ("#type", Value::str("textarea")),
                        ("#title", t("Administrative comment", &[])),
                        (
                            "#description",
                            t("This description will only be seen within the administrative interface and can be used to document this display.", &[]),
                        ),
                        ("#default_value", get_option(d, "display_comment")),
                    ]),
                );
                "Administrative comment"
            }
            "title" => {
                // Feed::buildOptionsForm(): `sitename_title` before the title.
                let feed = d.plugin == "feed";
                if feed {
                    options.insert(
                        "sitename_title",
                        element(&[
                            ("#type", Value::str("checkbox")),
                            ("#title", t("Use the site name for the title", &[])),
                            ("#default_value", get_option(d, "sitename_title")),
                        ]),
                    );
                }
                options.insert(
                    "title",
                    element(&[
                        ("#title", t("Title", &[])),
                        ("#type", Value::str("textfield")),
                        (
                            "#description",
                            t("This title will be displayed with the view, wherever titles are normally displayed; i.e, as the page title, block title, etc.", &[]),
                        ),
                        ("#default_value", get_option(d, "title")),
                        ("#maxlength", Value::Int(255)),
                    ]),
                );
                if feed && let Some(Value::Array(title)) = options.get_mut("title") {
                    title.insert(
                        "#states",
                        element(&[(
                            "visible",
                            element(&[(
                                ":input[name=\"sitename_title\"]",
                                element(&[("checked", Value::Bool(false))]),
                            )]),
                        )]),
                    );
                }
                "The title of this view"
            }
            "css_class" => {
                options.insert(
                    "css_class",
                    element(&[
                        ("#type", Value::str("textfield")),
                        ("#title", t("CSS class name(s)", &[])),
                        (
                            "#description",
                            t("Separate multiple classes by spaces.", &[]),
                        ),
                        ("#default_value", get_option(d, "css_class")),
                    ]),
                );
                "CSS class"
            }
            "use_ajax" => {
                let mut el = checkbox(
                    "Use AJAX",
                    "use_ajax",
                    Some(
                        "Options such as paging, table sorting, and exposed filters will not initiate a page refresh.",
                    ),
                );
                let on = rupal_typed_data::php::to_bool(&get_option(d, "use_ajax"));
                el.insert("#default_value", Value::Int(i64::from(on)));
                options.insert("use_ajax", Value::Array(el));
                "AJAX"
            }
            "hide_attachment_summary" => {
                let mut el = arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t("Hide attachments in summary", &[])),
                ]);
                let on = rupal_typed_data::php::to_bool(&get_option(d, "hide_attachment_summary"));
                el.insert("#default_value", Value::Int(i64::from(on)));
                options.insert("hide_attachment_summary", Value::Array(el));
                "Hide attachments when displaying a contextual filter summary"
            }
            "show_admin_links" => {
                options.insert(
                    "show_admin_links",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Show contextual links", &[])),
                        ("#default_value", get_option(d, "show_admin_links")),
                    ]),
                );
                "Show contextual links on this view."
            }
            "use_more" => {
                options.insert(
                    "use_more",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Create more link", &[])),
                        (
                            "#description",
                            t("This will add a more link to the bottom of this view, which will link to the page view. If you have more than one page view, the link will point to the display specified in 'Link display' section under pager. You can override the URL at the link display setting.", &[]),
                        ),
                        ("#default_value", get_option(d, "use_more")),
                    ]),
                );
                let states = element(&[(
                    "visible",
                    element(&[(
                        ":input[name=\"use_more\"]",
                        element(&[("checked", Value::Bool(true))]),
                    )]),
                )]);
                options.insert(
                    "use_more_always",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Always display the more link", &[])),
                        (
                            "#description",
                            t("Check this to display the more link even if there are no more items to display.", &[]),
                        ),
                        ("#default_value", get_option(d, "use_more_always")),
                        ("#states", states.clone()),
                    ]),
                );
                options.insert(
                    "use_more_text",
                    element(&[
                        ("#type", Value::str("textfield")),
                        ("#title", t("More link text", &[])),
                        (
                            "#description",
                            t("The text to display for the more link.", &[]),
                        ),
                        ("#default_value", get_option(d, "use_more_text")),
                        ("#states", states),
                    ]),
                );
                "Add a more link to the bottom of the display."
            }
            "group_by" => {
                options.insert(
                    "group_by",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t("Aggregate", &[])),
                        (
                            "#description",
                            t("If enabled, some fields may become unavailable. All fields that are selected for grouping will be collapsed to one record per distinct value. Other fields which are selected for aggregation will have the function run on them. For example, you can group nodes on title and count the number of nids in order to get a list of duplicate titles.", &[]),
                        ),
                        ("#default_value", get_option(d, "group_by")),
                    ]),
                );
                "Allow grouping and aggregation (calculation) of fields."
            }
            other => {
                let view = self.shared.view();
                let cx = crate::sections::SectionCtx {
                    d,
                    storage: &view.storage,
                    site: &self.shared.site,
                    ajax: self.shared.ajax,
                };
                match crate::sections::build_section(other, &cx, options)? {
                    Some(suffix) => suffix,
                    None => {
                        return Err(rupal_form::FormError::NotImplemented(format!(
                            "the views_ui display form section {other}"
                        )));
                    }
                }
            }
        };
        Ok(t(suffix, &[]))
    }
}

/// The override dropdown of `ViewsFormHelperTrait::standardDisplayDropdown()`
/// for a display and section (`None` when the section is not defaultable).
pub(crate) fn standard_display_dropdown(
    shared: &ViewsFormShared,
    d: &Display<'_>,
    display_id: &str,
    section: &str,
) -> Option<PhpArray> {
    if !d.defaultable_section(section) {
        return None;
    }
    let view = shared.view();
    let mut el = arr(&[
        (
            "#prefix",
            // default_admin's form_alter: form--inline → form--flex.
            Value::str(
                "<div class=\"views-override clearfix form--flex views-offset-top\" data-drupal-views-offset=\"top\">",
            ),
        ),
        ("#suffix", Value::str("</div>")),
        ("#weight", Value::Int(-1000)),
        ("#tree", Value::Bool(true)),
    ]);
    let displays = view.displays();
    let defaulted = d.is_defaulted(section);
    let skip = d.is_default_display()
        || (defaulted && !shared.site.show_default_display && displays.len() <= 2);
    if !skip {
        let overrides = displays.iter().any(|(k, _)| {
            let id = rupal_form::php::key_str(k);
            id != "default"
                && id != display_id
                && Display::new(&view.storage, &id).is_some_and(|o| !o.is_defaulted(section))
        });
        let mut dropdown = PhpArray::new();
        dropdown.insert(
            "default",
            t(
                if overrides {
                    "All displays (except overridden)"
                } else {
                    "All displays"
                },
                &[],
            ),
        );
        dropdown.insert(
            display_id,
            t(
                "This @display_type (override)",
                &[("@display_type", Value::str(&d.plugin))],
            ),
        );
        if !defaulted {
            dropdown.insert("default_revert", t("Revert to default", &[]));
        }
        el.insert(
            "dropdown",
            element(&[
                ("#type", Value::str("select")),
                ("#title", t("For", &[])),
                ("#options", Value::Array(dropdown)),
                (
                    "#default_value",
                    Value::str(if defaulted { "defaults" } else { display_id }),
                ),
            ]),
        );
    }
    Some(el)
}

#[async_trait]
impl FormInterface for DisplayForm {
    fn form_id(&self) -> String {
        "views_ui_edit_display_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let d = Display::new(&view.storage, self.display_id())
            .ok_or_else(|| form_err(format!("no display {}", self.display_id())))?;
        let mut options = arr(&[
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                element(&[
                    ("class", list(&["scroll"])),
                    ("data-drupal-views-scroll", Value::Bool(true)),
                ]),
            ),
        ]);
        let override_el =
            standard_display_dropdown(&self.shared, &d, self.display_id(), self.section());
        let suffix = self.section_elements(&d, &mut options)?;
        let title = format!(
            "{}: {}",
            str_of(&d.display(), "display_title"),
            to_str(&suffix)
        );
        form.insert("options", Value::Array(options));
        form.insert("#title", Value::str(&title));
        if let Some(el) = override_el {
            form.insert("override", Value::Array(el));
        }
        standard_buttons(
            &mut form,
            "views_ui_edit_display_form",
            &self.shared,
            None,
            false,
        );
        state.set("title", Value::str(&title));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if self.section() == "css_class" {
            let css = state.get_value("css_class").map(to_str).unwrap_or_default();
            if css
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' '))
            {
                state.set_error_by_name(
                    "css_class",
                    t("CSS classes must be alphanumeric or dashes only.", &[]),
                )?;
            }
        }
        if let Some(d) = Display::new(&self.shared.view().storage, self.display_id()) {
            crate::sections::validate_section(self.section(), &d, state)?;
        }
        if !state.errors.is_empty() {
            // Display::validateForm(): the dialog shows the errors again.
            state.set("rerender", Value::Bool(true));
        }
        Ok(())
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
            "submitForm" => self.submit_form(form, state, ctx).await,
            "standardSubmit" => self.standard_submit(form, state, ctx).await,
            // standardCancel(): the view is unchanged (no form_cache);
            // getForm() answers like after a submission.
            "standardCancel" => Ok(()),
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui display form)"
            ))),
        }
    }
}

/// `Form\Ajax\Display::getForm()` (`views_ui.form_display`).
#[plugin(Controller, id = "Drupal\\views_ui\\Form\\Ajax\\Display.getForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\views_ui\\Form\\Ajax\\Display::getForm"),
})]
#[derive(Debug)]
pub struct DisplayFormController;

impl CreatePlugin<Controller> for DisplayFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DisplayFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let param = |n: &str| ctx.request.raw_parameter(n).unwrap_or_default().to_owned();
            let key = FormKey::new("display", &param("display_id"), &param("type"), "");
            crate::form_base::get_form(ctx, request, key).await
        })
    }
}
