//! The view-wide forms of the Views UI edit page: `Form\Ajax\Analyze` (`views_ui.form_analyze`, the messages
//! of `hook_views_analyze()` through `Analyzer`), `Form\Ajax\EditDetails`
//! (`views_ui.form_edit_details`: name, language, description, tags) with
//! `ViewsUIController::autocompleteTag()` (`views_ui.autocomplete`), and
//! `Form\Ajax\ReorderDisplays` (`views_ui.form_reorder_displays`: display
//! positions and removal). They run through
//! [`crate::form_base::get_form`]; the forms never initialize the view
//! executable, so a save adds no `changed_display` entry
//! ([`ViewsFormShared::cache_set_view`]).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{key_str, list, str_of, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::api::{
    ApiController, ApiControllerDefinition, ApiFuture, ApiHandler, ApiRequest, ApiResponse,
};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::form_base::{FormKey, ViewsForm, ViewsFormShared, standard_buttons};
use crate::handler_forms::form_controller;
use crate::summary::{Display, Labels};
use crate::{arr, needs_request, setup};

fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

/// `getStandardButtons()`'s bookkeeping: `title` and `#section` in the
/// form state.
fn standard_state(form: &PhpArray, state: &mut FormState) {
    if let Some(title) = form.get("#title") {
        state.set("title", title.clone());
    }
    if let Some(section) = form.get("#section") {
        state.set("#section", section.clone());
    }
}

// ---------------------------------------------------------------------------
// Analyze
// ---------------------------------------------------------------------------

/// One message of `Analyzer::formatMessage()`: the type (`ok`, `warning`,
/// `error`) and the text (HTML: `%display` placeholders are `<em>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyzeMessage {
    /// `ok`, `warning` or `error`.
    pub kind: String,
    /// The translated message (markup).
    pub message: String,
}

impl AnalyzeMessage {
    fn warning(message: Value) -> Self {
        Self {
            kind: "warning".into(),
            message: to_str(&message),
        }
    }
}

/// What the analysis reads besides the view: the `access content`
/// permission of the anonymous and authenticated roles, and the paths that
/// are path aliases (`AliasManager::getPathByAlias($path) != $path`).
#[derive(Debug, Clone, Default)]
pub struct AnalyzeFacts {
    /// `Role::load('anonymous')->hasPermission('access content')`.
    pub anonymous_access_content: bool,
    /// The same for `authenticated`.
    pub authenticated_access_content: bool,
    /// The display paths that are an alias of another path.
    pub alias_paths: Vec<String>,
}

fn placeholder_display(text: &str, d: &Display<'_>) -> Value {
    t(text, &[("%display", Value::str(&d.title()))])
}

/// `Analyzer::getMessages()`: `hook_views_analyze()` of node, then of
/// views_ui (module order), over every display of the view (`$view->
/// displayHandlers`, deleted displays included).
#[must_use]
pub fn analyze(storage: &PhpArray, facts: &AnalyzeFacts) -> Vec<AnalyzeMessage> {
    let mut out = Vec::new();
    let ids: Vec<String> = match storage.get("display") {
        Some(Value::Array(d)) => d.iter().map(|(k, _)| key_str(k)).collect(),
        _ => Vec::new(),
    };
    let displays: Vec<Display<'_>> = ids
        .iter()
        .filter_map(|id| Display::new(storage, id))
        .collect();
    // NodeViewsHooks::viewsAnalyze().
    if str_of(storage, "base_table") == "node" {
        for d in &displays {
            if d.is_defaulted("access") && d.is_defaulted("filters") {
                continue;
            }
            let access = d.plugin_of("access").0;
            if !access.is_empty() && access != "none" {
                continue;
            }
            if !facts.anonymous_access_content || !facts.authenticated_access_content {
                out.push(AnalyzeMessage::warning(placeholder_display(
                    "Some roles lack permission to access content, but display %display has no access control.",
                    d,
                )));
            }
            let has_status = d.handlers("filter").iter().any(|(_, f)| {
                f.as_array().is_some_and(|f| {
                    str_of(f, "table") == "node"
                        && matches!(str_of(f, "field").as_str(), "status" | "status_extra")
                })
            });
            if !has_status {
                out.push(AnalyzeMessage::warning(placeholder_display(
                    "Display %display has no access control but does not contain a filter for published nodes.",
                    d,
                )));
            }
        }
    }
    for d in &displays {
        if d.plugin == "page" && d.path() == "node/%" {
            out.push(AnalyzeMessage::warning(placeholder_display(
                "Display %display has set node/% as path. This will not produce what you want. If you want to have multiple versions of the node view, use Layout Builder.",
                d,
            )));
        }
    }
    // ViewsUiHooks::viewsAnalyze().
    if displays.len() < 2 {
        out.push(AnalyzeMessage::warning(t(
            "This view has only a default display and therefore will not be placed anywhere on your site; perhaps you want to add a page or a block display.",
            &[],
        )));
    }
    for d in &displays {
        let path = d.path();
        if d.has_path() && !path.is_empty() && facts.alias_paths.contains(&path) {
            out.push(AnalyzeMessage::warning(placeholder_display(
                "You have configured display %display with a path which is an path alias as well. This might lead to unwanted effects so better use an internal path.",
                d,
            )));
        }
    }
    out
}

/// Loads the [`AnalyzeFacts`] of a view.
///
/// # Errors
///
/// A database error.
pub async fn analyze_facts(
    conn: &rupal_database::Connection,
    storage: &PhpArray,
    langcode: &str,
) -> Result<AnalyzeFacts, PageError> {
    let mut facts = AnalyzeFacts::default();
    let config = rupal_config::DatabaseStorage::cached(conn);
    for (role, flag) in [
        ("anonymous", &mut facts.anonymous_access_content),
        ("authenticated", &mut facts.authenticated_access_content),
    ] {
        if let Some(Value::Array(data)) = config
            .read("", &format!("user.role.{role}"))
            .await
            .map_err(setup)?
        {
            *flag = rupal_form::php::truthy(&data, "is_admin")
                || match data.get("permissions") {
                    Some(Value::Array(p)) => p.iter().any(|(_, v)| to_str(v) == "access content"),
                    _ => false,
                };
        }
    }
    let paths: Vec<String> = match storage.get("display") {
        Some(Value::Array(d)) => d
            .iter()
            .filter_map(|(k, _)| Display::new(storage, &key_str(k)))
            .filter(|d| d.has_path())
            .map(|d| d.path())
            .filter(|p| !p.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    for path in paths {
        // AliasRepository::lookupByAlias(): `alias LIKE <escaped>` in the
        // current language or `und`, published aliases.
        let found = conn
            .fetch_field(
                "SELECT [path] FROM {path_alias} WHERE [alias] LIKE :alias ESCAPE '\\\\' AND [langcode] IN (:lc, 'und') AND [status] = 1",
                &rupal_database::args![
                    ":alias" => rupal_database::escape_like(&path),
                    ":lc" => langcode
                ],
            )
            .await;
        if let Ok(Some(rupal_database::Value::Str(p))) = found
            && p != path
        {
            facts.alias_paths.push(path);
        }
    }
    Ok(facts)
}

/// `Analyzer::formatMessages()` as a render array: one `<div class="<type>
/// messages">` per type (`ok`, `warning`, `error`), an item list when a
/// type has more than one message; "View analysis can find nothing to
/// report." when there is none.
#[must_use]
pub fn format_messages(messages: &[AnalyzeMessage]) -> PhpArray {
    let mut messages = messages.to_vec();
    if messages.is_empty() {
        messages.push(AnalyzeMessage {
            kind: "ok".into(),
            message: to_str(&t("View analysis can find nothing to report.", &[])),
        });
    }
    let mut kinds: Vec<String> = vec!["ok".into(), "warning".into(), "error".into()];
    for m in &messages {
        if !kinds.contains(&m.kind) {
            kinds.push(m.kind.clone());
        }
    }
    let mut out = PhpArray::new();
    for kind in kinds {
        let of_kind: Vec<&AnalyzeMessage> = messages.iter().filter(|m| m.kind == kind).collect();
        if of_kind.is_empty() {
            continue;
        }
        let body = if of_kind.len() > 1 {
            let mut items = PhpArray::new();
            for m in of_kind {
                items.push(rupal_render::markup::markup_value(&m.message));
            }
            element(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ])
        } else {
            element(&[(
                "#markup",
                rupal_render::markup::markup_value(&of_kind[0].message),
            )])
        };
        let mut wrapper = arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                element(&[("class", list(&[&kind, "messages"]))]),
            ),
        ]);
        wrapper.insert("message", body);
        out.insert(kind.as_str(), Value::Array(wrapper));
    }
    out
}

/// `Form\Ajax\Analyze` (`views_ui_analyze_view_form`).
#[derive(Debug)]
pub struct AnalyzeForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for AnalyzeForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl AnalyzeForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// None (the signature of [`crate::form_base::make_form`]).
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        Ok(Box::new(Self { shared, key }))
    }
}

#[async_trait]
impl FormInterface for AnalyzeForm {
    fn form_id(&self) -> String {
        "views_ui_analyze_view_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        form.insert("#title", t("View analysis", &[]));
        form.insert("#section", Value::str("analyze"));
        let messages = analyze(&view.storage, &self.shared.site.analyze);
        let mut analysis = format_messages(&messages);
        analysis.insert(
            "#prefix",
            Value::str("<div class=\"js-form-item form-item\">"),
        );
        analysis.insert("#suffix", Value::str("</div>"));
        form.insert("analysis", Value::Array(analysis));
        state.set("ok_button", Value::Bool(true));
        standard_buttons(
            &mut form,
            "views_ui_analyze_view_form",
            &self.shared,
            None,
            true,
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
        // setRedirectUrl() of the edit form: getFormState() disabled it.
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
            "validateForm" => Ok(()),
            "standardCancel" => self.shared.standard_cancel(ctx, None).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui analyze form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// EditDetails
// ---------------------------------------------------------------------------

/// `Form\Ajax\EditDetails` (`views_ui_edit_details_form`).
#[derive(Debug)]
pub struct EditDetailsForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for EditDetailsForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl EditDetailsForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// None (the signature of [`crate::form_base::make_form`]).
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        Ok(Box::new(Self { shared, key }))
    }

    /// The keys of `$form['details']` (the view properties the form sets).
    const DETAILS: [&'static str; 4] = ["label", "langcode", "description", "tag"];

    /// `ViewUI::standardSubmit()` (no override dropdown) and
    /// `EditDetails::submitForm()`.
    async fn standard_submit(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let values: Vec<(&str, Value)> = Self::DETAILS
            .iter()
            .filter_map(|k| state.get_value(k).map(|v| (*k, v.clone())))
            .collect();
        self.shared.update(|v| {
            for (k, value) in values {
                v.storage.insert(k, value);
            }
        });
        let view = self.shared.view();
        let mut page_title = str_of(&view.storage, "label");
        if let Some(title) = Labels::get().base_title(&str_of(&view.storage, "base_table")) {
            page_title = format!("{page_title} ({title})");
        }
        state.set("page_title", Value::str(&page_title));
        self.shared.cache_set_view(ctx).await
    }
}

#[async_trait]
impl FormInterface for EditDetailsForm {
    fn form_id(&self) -> String {
        "views_ui_edit_details_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let get = |k: &str| view.storage.get(k).cloned().unwrap_or(Value::Null);
        form.insert("#title", t("Name and description", &[]));
        form.insert("#section", Value::str("details"));
        let details = arr(&[
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                element(&[
                    ("class", list(&["scroll"])),
                    ("data-drupal-views-scroll", Value::Bool(true)),
                ]),
            ),
            (
                "label",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Administrative name", &[])),
                    ("#default_value", get("label")),
                ]),
            ),
            (
                "langcode",
                element(&[
                    ("#type", Value::str("language_select")),
                    ("#title", t("View language", &[])),
                    (
                        "#description",
                        t(
                            "Language of labels and other textual elements in this view.",
                            &[],
                        ),
                    ),
                    ("#default_value", get("langcode")),
                ]),
            ),
            (
                "description",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Administrative description", &[])),
                    ("#default_value", get("description")),
                ]),
            ),
            (
                "tag",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Administrative tags", &[])),
                    (
                        "#description",
                        t(
                            "Enter a comma-separated list of words to describe your view.",
                            &[],
                        ),
                    ),
                    ("#default_value", get("tag")),
                    (
                        "#autocomplete_route_name",
                        Value::str("views_ui.autocomplete"),
                    ),
                ]),
            ),
        ]);
        form.insert("details", Value::Array(details));
        standard_buttons(
            &mut form,
            "views_ui_edit_details_form",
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
            "standardCancel" => self.shared.standard_cancel(ctx, None).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui edit details form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// ReorderDisplays
// ---------------------------------------------------------------------------

/// `Form\Ajax\ReorderDisplays` (`views_ui_reorder_displays_form`).
#[derive(Debug)]
pub struct ReorderDisplaysForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for ReorderDisplaysForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

/// PHP's `<=>` of two display positions (numbers, or strings).
fn compare_positions(a: &Value, b: &Value) -> std::cmp::Ordering {
    let num = |v: &Value| match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => String::from_utf8_lossy(s).trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Null => Some(0.0),
        _ => None,
    };
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => to_str(a).cmp(&to_str(b)),
    }
}

/// `ReorderDisplays::submitForm()` on the display array: the kept displays
/// (`$order`: display → submitted weight, in input order) get positions
/// 1, 2, ... in the order of their weights (`asort()`, stable); `default`
/// keeps position 0; the others are marked `deleted`.
#[must_use]
pub fn reorder(displays: &PhpArray, order: &[(String, String)]) -> PhpArray {
    let mut order: Vec<(String, String)> = order.to_vec();
    order.sort_by(|a, b| compare_positions(&Value::str(&a.1), &Value::str(&b.1)));
    let kept: Vec<String> = order
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| id != "default")
        .collect();
    let mut out = PhpArray::new();
    for (k, display) in displays.iter() {
        let id = key_str(k);
        let mut display = match display {
            Value::Array(d) => d.clone(),
            other => {
                out.insert(k.clone(), other.clone());
                continue;
            }
        };
        if id == "default" {
            display.insert("position", Value::Int(0));
        } else if let Some(pos) = kept.iter().position(|d| *d == id) {
            display.insert("position", Value::Int(i64::try_from(pos).unwrap_or(0) + 1));
        } else {
            display.insert("deleted", Value::Bool(true));
        }
        out.insert(k.clone(), Value::Array(display));
    }
    out
}

impl ReorderDisplaysForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// None (the signature of [`crate::form_base::make_form`]).
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        Ok(Box::new(Self { shared, key }))
    }

    /// `ViewUI::standardSubmit()` (no override dropdown) and
    /// `ReorderDisplays::submitForm()`: the order comes from the user input
    /// (`getUserInput()`), not the values.
    async fn standard_submit(
        &self,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut order = Vec::new();
        if let Some(Value::Array(displays)) = state.input.as_ref().and_then(|i| i.get("displays")) {
            for (k, info) in displays.iter() {
                let Value::Array(info) = info else { continue };
                let Some(weight) = info.get("weight") else {
                    continue;
                };
                let removed = match info.get("removed") {
                    Some(Value::Array(r)) => rupal_form::php::truthy(r, "checkbox"),
                    _ => false,
                };
                if removed {
                    continue;
                }
                order.push((key_str(k), to_str(weight)));
            }
        }
        self.shared.update(|v| {
            let displays = reorder(&v.displays(), &order);
            v.storage.insert("display", Value::Array(displays));
        });
        self.shared.cache_set_view(ctx).await
    }
}

#[async_trait]
impl FormInterface for ReorderDisplaysForm {
    fn form_id(&self) -> String {
        "views_ui_reorder_displays_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        form.insert("#title", t("Reorder displays", &[]));
        form.insert("#section", Value::str("reorder"));
        let mut displays: Vec<(String, PhpArray)> = view
            .displays()
            .iter()
            .filter_map(|(k, d)| d.as_array().map(|d| (key_str(k), d.clone())))
            .collect();
        let count = i64::try_from(displays.len()).unwrap_or(0);
        // uasort() by position (stable).
        displays.sort_by(|a, b| {
            compare_positions(
                a.1.get("position").unwrap_or(&Value::Null),
                b.1.get("position").unwrap_or(&Value::Null),
            )
        });
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#id", Value::str("reorder-displays")),
            (
                "#header",
                Value::Array({
                    let mut h = PhpArray::new();
                    h.push(t("Display", &[]));
                    h.push(t("Weight", &[]));
                    h.push(t("Remove", &[]));
                    h
                }),
            ),
            ("#empty", t("No displays available.", &[])),
            (
                "#tabledrag",
                Value::Array({
                    let mut l = PhpArray::new();
                    l.push(element(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("weight")),
                    ]));
                    l
                }),
            ),
            ("#tree", Value::Bool(true)),
            (
                "#prefix",
                Value::str("<div class=\"scroll\" data-drupal-views-scroll>"),
            ),
            ("#suffix", Value::str("</div>")),
        ]);
        for (id, display) in &displays {
            let title = str_of(display, "display_title");
            let deleted = rupal_form::php::truthy(display, "deleted");
            let position = display.get("position").cloned().unwrap_or(Value::Null);
            let mut classes = Vec::new();
            if id != "default" {
                classes.push("draggable");
            }
            if deleted {
                classes.push("hidden");
            }
            let mut attributes = arr(&[("id", Value::str(&format!("display-row-{id}")))]);
            if !classes.is_empty() {
                attributes.insert("class", list(&classes));
            }
            let mut row = arr(&[
                ("#attributes", Value::Array(attributes)),
                ("#weight", position.clone()),
                ("title", element(&[("#plain_text", Value::str(&title))])),
                (
                    "weight",
                    element(&[
                        ("#type", Value::str("weight")),
                        ("#value", position),
                        ("#delta", Value::Int(count)),
                        (
                            "#title",
                            t("Weight for @display", &[("@display", Value::str(&title))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#attributes", element(&[("class", list(&["weight"]))])),
                    ]),
                ),
                (
                    "removed",
                    element(&[
                        (
                            "checkbox",
                            element(&[
                                ("#title", t("Remove @id", &[("@id", Value::str(id))])),
                                ("#title_display", Value::str("invisible")),
                                ("#type", Value::str("checkbox")),
                                ("#id", Value::str(&format!("display-removed-{id}"))),
                                (
                                    "#attributes",
                                    element(&[("class", list(&["views-remove-checkbox"]))]),
                                ),
                                ("#default_value", Value::Bool(deleted)),
                            ]),
                        ),
                        ("#access", Value::Bool(id != "default")),
                    ]),
                ),
            ]);
            if deleted {
                row.insert(
                    "deleted",
                    element(&[
                        ("#type", Value::str("value")),
                        ("#value", Value::Bool(true)),
                    ]),
                );
            }
            table.insert(id.as_str(), Value::Array(row));
        }
        form.insert("displays", Value::Array(table));
        standard_buttons(
            &mut form,
            "views_ui_reorder_displays_form",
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
            "standardCancel" => self.shared.standard_cancel(ctx, None).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui reorder displays form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// Controllers
// ---------------------------------------------------------------------------

form_controller!(
    AnalyzeController,
    "Drupal\\views_ui\\Form\\Ajax\\Analyze.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\Analyze::getForm",
    "analyze"
);

form_controller!(
    EditDetailsController,
    "Drupal\\views_ui\\Form\\Ajax\\EditDetails.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\EditDetails::getForm",
    "edit-details"
);

form_controller!(
    ReorderDisplaysController,
    "Drupal\\views_ui\\Form\\Ajax\\ReorderDisplays.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\ReorderDisplays::getForm",
    "reorder-displays"
);

/// `ViewsUIController::autocompleteTag()` on the tags of the views (config
/// name order, `Tags::explode()`), first seen first: the tags that contain
/// `q` (`mb_stripos()`), at most 10.
#[must_use]
pub fn autocomplete_tags(views: &[PhpArray], typed: &str) -> Vec<String> {
    let needle = typed.to_lowercase();
    let mut seen: Vec<String> = Vec::new();
    let mut matches = Vec::new();
    for view in views {
        for tag in rupal_form::entity_elements::tags_explode(&str_of(view, "tag")) {
            if tag.is_empty() || seen.contains(&tag) {
                continue;
            }
            seen.push(tag.clone());
            if tag.to_lowercase().contains(&needle) {
                matches.push(tag);
                if matches.len() >= 10 {
                    return matches;
                }
            }
        }
    }
    matches
}

/// `ViewsUIController::autocompleteTag()` (`views_ui.autocomplete`): a
/// `JsonResponse` of `[{value, label}]` (`label` escaped).
#[plugin(ApiController, id = "Drupal\\views_ui\\Controller\\ViewsUIController.autocompleteTag", definition = ApiControllerDefinition {
    callable: Cow::Borrowed("Drupal\\views_ui\\Controller\\ViewsUIController::autocompleteTag"),
})]
#[derive(Debug)]
pub struct AutocompleteTag;

impl CreatePlugin<ApiController> for AutocompleteTag {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for AutocompleteTag {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(async move {
            let typed = request
                .request
                .query
                .get("q")
                .map(to_str)
                .unwrap_or_default();
            let mut cacheability = rupal_cache::CacheableMetadata::new();
            cacheability.max_age = rupal_cache::MaxAge::Seconds(0);
            let (status, body) = match crate::load_views(&request.request.services.conn).await {
                Ok(views) => {
                    let mut out = PhpArray::new();
                    for tag in autocomplete_tags(&views, &typed) {
                        out.push(element(&[
                            ("value", Value::str(&tag)),
                            ("label", Value::str(&rupal_component::html::escape(&tag))),
                        ]));
                    }
                    (200, rupal_page::json::encode(&Value::Array(out)))
                }
                Err(e) => (500, format!("{{\"message\":\"{e}\"}}")),
            };
            ApiResponse {
                status,
                headers: vec![("content-type".into(), "application/json".into())],
                body,
                cacheability,
                routing_exception: false,
                cacheable_response: true,
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn display(id: &str, plugin: &str, position: i64, path: Option<&str>) -> Value {
        let mut options = PhpArray::new();
        if let Some(p) = path {
            options.insert("path", Value::str(p));
        }
        element(&[
            ("id", Value::str(id)),
            ("display_title", Value::str(&id.to_uppercase())),
            ("display_plugin", Value::str(plugin)),
            ("position", Value::Int(position)),
            ("display_options", Value::Array(options)),
        ])
    }

    fn view(displays: &[(&str, Value)]) -> PhpArray {
        let mut d = PhpArray::new();
        for (k, v) in displays {
            d.insert(*k, v.clone());
        }
        arr(&[
            ("base_table", Value::str("node_field_data")),
            ("display", Value::Array(d)),
        ])
    }

    #[test]
    fn only_a_default_display_is_reported() {
        let v = view(&[("default", display("default", "default", 0, None))]);
        let m = analyze(&v, &AnalyzeFacts::default());
        assert_eq!(m.len(), 1);
        assert!(
            m[0].message
                .starts_with("This view has only a default display")
        );
        let v = view(&[
            ("default", display("default", "default", 0, None)),
            ("page_1", display("page_1", "page", 1, Some("node/%"))),
        ]);
        let m = analyze(&v, &AnalyzeFacts::default());
        assert_eq!(m.len(), 1);
        assert!(
            m[0].message
                .contains("<em class=\"placeholder\">PAGE_1</em> has set node/%")
        );
    }

    #[test]
    fn nothing_to_report() {
        let out = format_messages(&[]);
        let ok = out.get("ok").and_then(Value::as_array).unwrap();
        assert!(
            to_str(
                &ok.get("message")
                    .and_then(Value::as_array)
                    .unwrap()
                    .get("#markup")
                    .cloned()
                    .unwrap()
            )
            .contains("nothing to report")
        );
    }

    #[test]
    fn reorder_renumbers_and_deletes() {
        let v = view(&[
            ("default", display("default", "default", 0, None)),
            ("page_1", display("page_1", "page", 1, None)),
            ("block_1", display("block_1", "block", 2, None)),
            ("feed_1", display("feed_1", "feed", 3, None)),
        ]);
        let displays = match v.get("display") {
            Some(Value::Array(d)) => d.clone(),
            _ => unreachable!(),
        };
        let out = reorder(
            &displays,
            &[
                ("default".into(), "0".into()),
                ("page_1".into(), "3".into()),
                ("block_1".into(), "-1".into()),
            ],
        );
        let pos = |id: &str| {
            out.get(id)
                .and_then(Value::as_array)
                .and_then(|d| d.get("position"))
                .cloned()
        };
        assert_eq!(pos("default"), Some(Value::Int(0)));
        assert_eq!(pos("block_1"), Some(Value::Int(1)));
        assert_eq!(pos("page_1"), Some(Value::Int(2)));
        let feed = out.get("feed_1").and_then(Value::as_array).unwrap();
        assert_eq!(feed.get("deleted"), Some(&Value::Bool(true)));
        assert_eq!(feed.get("position"), Some(&Value::Int(3)));
    }

    #[test]
    fn tags_are_unique_and_limited() {
        let views: Vec<PhpArray> = ["Default, Content", "content, Media", "\"a, b\""]
            .iter()
            .map(|t| arr(&[("tag", Value::str(t))]))
            .collect();
        assert_eq!(autocomplete_tags(&views, "CON"), vec!["Content", "content"]);
        assert_eq!(autocomplete_tags(&views, "a, "), vec!["a, b"]);
        assert_eq!(autocomplete_tags(&views, "").len(), 5);
    }
}
