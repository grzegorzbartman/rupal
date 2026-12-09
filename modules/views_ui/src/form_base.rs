//! `ViewsFormBase` of the Views UI item forms: `getForm()` with the form stack of `ViewUI::$stack`,
//! `ajaxFormWrapper()` (the modal dialog of `js = ajax`, the `renderRoot()`
//! boundary of `js = nojs`), the responses after a submission
//! (`CloseModalDialogCommand`, `ShowButtonsCommand`,
//! `TriggerPreviewCommand`, `ViewEditForm::rebuildCurrentTab()`), and
//! `ViewUI::cacheSet()`/`addFormToStack()`.

use std::sync::{Arc, Mutex};

use rupal_form::php::str_of;
use rupal_form::{BuildResult, FormBuilder, FormContext, FormInterface, FormState};
use rupal_page::{ControllerRequest, ControllerResponse, MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::Element;
use rupal_render::ajax::{AjaxCommand, AjaxResponse, InsertMethod};

use crate::edit::{EditSite, ViewEditForm};
use crate::ui::{ViewUi, ViewsTempStore};
use crate::{arr, form_err, load_view, setup, view_param};

/// The form of a `views_ui.form_*` route: `form_key`, display, `type`, `id`
/// (the stack identifier and the form URL of `buildFormUrl()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormKey {
    /// `getFormKey()`: `display`, `add-handler`, `handler`, `rearrange`, ...
    pub key: String,
    /// The display ID.
    pub display_id: String,
    /// `type` (`''` when the route has none).
    pub kind: String,
    /// `id` (`''` when the route has none).
    pub id: String,
}

impl FormKey {
    /// A form key.
    #[must_use]
    pub fn new(key: &str, display_id: &str, kind: &str, id: &str) -> Self {
        Self {
            key: key.into(),
            display_id: display_id.into(),
            kind: kind.into(),
            id: id.into(),
        }
    }

    /// `implode('-', array_filter([$key, $view_id, $display_id, $type,
    /// $id]))`.
    #[must_use]
    pub fn identifier(&self, view_id: &str) -> String {
        [
            self.key.as_str(),
            view_id,
            &self.display_id,
            &self.kind,
            &self.id,
        ]
        .iter()
        .filter(|s| !s.is_empty() && **s != "0")
        .copied()
        .collect::<Vec<_>>()
        .join("-")
    }

    /// `buildFormUrl()`: the route `views_ui.form_<key>` with `js`, `view`,
    /// `display_id` and the non-empty `type` and `id`.
    #[must_use]
    pub fn url(&self, view_id: &str, ajax: bool, absolute: bool) -> rupal_routing::Url {
        let mut params = PhpArray::new();
        params.insert("js", Value::str(if ajax { "ajax" } else { "nojs" }));
        params.insert("view", Value::str(view_id));
        params.insert("display_id", Value::str(&self.display_id));
        if !self.kind.is_empty() {
            params.insert("type", Value::str(&self.kind));
        }
        if !self.id.is_empty() {
            params.insert("id", Value::str(&self.id));
        }
        let mut options = PhpArray::new();
        if absolute {
            options.insert("absolute", Value::Bool(true));
        }
        rupal_routing::Url::from_route(
            &format!("views_ui.form_{}", self.key.replace('-', "_")),
            params,
            options,
        )
    }

    /// A stack entry of `addFormToStack()`: `[identifier, key, display_id,
    /// type, id]` (`type`/`id` NULL when absent).
    #[must_use]
    pub fn stack_entry(&self, view_id: &str) -> Value {
        let opt = |s: &str| {
            if s.is_empty() {
                Value::Null
            } else {
                Value::str(s)
            }
        };
        let mut a = PhpArray::new();
        a.push(Value::str(&self.identifier(view_id)));
        a.push(Value::str(&self.key));
        a.push(Value::str(&self.display_id));
        a.push(opt(&self.kind));
        a.push(opt(&self.id));
        Value::Array(a)
    }

    fn from_stack_entry(v: &Value) -> Option<Self> {
        let a = v.as_array()?;
        let s = |i: i64| {
            a.get(ArrayKey::Int(i))
                .map(rupal_form::php::to_str)
                .unwrap_or_default()
        };
        Some(Self::new(&s(1), &s(2), &s(3), &s(4)))
    }
}

/// The view, its store and the user of a Views UI form (`$form_state->get(
/// 'view')`, the `ViewUI` object the forms change in place).
pub struct ViewsFormShared {
    view: Mutex<ViewUi>,
    /// The shared tempstore `views`.
    pub store: ViewsTempStore,
    /// The current user.
    pub uid: u64,
    /// Site facts of the edit page.
    pub site: EditSite,
    /// `$form_state->get('ajax')`.
    pub ajax: bool,
}

impl std::fmt::Debug for ViewsFormShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewsFormShared")
            .field("uid", &self.uid)
            .field("ajax", &self.ajax)
            .finish_non_exhaustive()
    }
}

impl ViewsFormShared {
    /// The shared state of one form request.
    #[must_use]
    pub fn new(view: ViewUi, store: ViewsTempStore, uid: u64, site: EditSite, ajax: bool) -> Self {
        Self {
            view: Mutex::new(view),
            store,
            uid,
            site,
            ajax,
        }
    }

    /// A copy of the view.
    #[must_use]
    pub fn view(&self) -> ViewUi {
        self.view
            .lock()
            .map(|v| v.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// Changes the view in place.
    pub fn update<R>(&self, f: impl FnOnce(&mut ViewUi) -> R) -> R {
        match self.view.lock() {
            Ok(mut v) => f(&mut v),
            Err(e) => f(&mut e.into_inner()),
        }
    }

    /// `ViewUI::cacheSet()`: marks the view changed (and the executable's
    /// current display, `display_id`) and writes it to the shared tempstore.
    ///
    /// # Errors
    ///
    /// The tempstore write failed.
    pub async fn cache_set(&self, ctx: &FormContext, display_id: &str) -> rupal_form::Result<()> {
        if self.view().is_locked(self.uid) {
            ctx.messenger.add_message(
                rupal_form::php::t("Changes cannot be made to a locked view.", &[]),
                "error",
            );
            return Ok(());
        }
        self.update(|v| {
            v.changed = true;
            // The executable initialized `default` and the form's display.
            crate::save::init_display_extenders_of(&mut v.storage, Some(&["default", display_id]));
            if !display_id.is_empty() {
                v.changed_display.insert(display_id, Value::Bool(true));
            }
        });
        let view = self.view();
        self.store.set(&view.id(), &view).await.map_err(form_err)
    }

    /// `ViewUI::cacheSet()` of a form that never initialized the executable
    /// (`EditDetails`, `ReorderDisplays`): no current display, so no
    /// `changed_display` entry and no display extenders.
    ///
    /// # Errors
    ///
    /// The tempstore write failed.
    pub async fn cache_set_view(&self, ctx: &FormContext) -> rupal_form::Result<()> {
        if self.view().is_locked(self.uid) {
            ctx.messenger.add_message(
                rupal_form::php::t("Changes cannot be made to a locked view.", &[]),
                "error",
            );
            return Ok(());
        }
        self.update(|v| v.changed = true);
        let view = self.view();
        self.store.set(&view.id(), &view).await.map_err(form_err)
    }

    /// `ViewUI::standardCancel()`: a changed view drops its form cache
    /// (`RearrangeFilter`'s groups) and is stored again; the redirect is
    /// disabled by `getFormState()`.
    ///
    /// # Errors
    ///
    /// The tempstore write failed.
    pub async fn standard_cancel(
        &self,
        ctx: &FormContext,
        current_display: Option<&str>,
    ) -> rupal_form::Result<()> {
        let view = self.view();
        if view.changed && view.form_cache.is_some() {
            self.update(|v| v.form_cache = None);
            return match current_display {
                Some(d) => self.cache_set(ctx, d).await,
                None => self.cache_set_view(ctx).await,
            };
        }
        Ok(())
    }

    /// `ViewUI::addFormToStack($key, $display_id, $type, $id)` (at the
    /// bottom of the stack).
    pub fn add_form_to_stack(&self, key: &FormKey) {
        self.update(|v| {
            let entry = key.stack_entry(&v.id());
            let mut stack = match &v.stack {
                Value::Array(a) => a.clone(),
                _ => PhpArray::new(),
            };
            stack.push(entry);
            v.stack = Value::Array(stack);
        });
    }

    /// `ViewUI::addFormToStack($key, ..., $top = TRUE, $rebuild_keys)`: the
    /// form goes first; the other forms keep their integer keys (moved up
    /// by one), or the keys start from 0 again.
    pub fn add_form_to_stack_top(&self, key: &FormKey, rebuild_keys: bool) {
        self.update(|v| {
            let entry = key.stack_entry(&v.id());
            let stack = match &v.stack {
                Value::Array(a) if !a.is_empty() => a.clone(),
                _ => {
                    let mut s = PhpArray::new();
                    s.push(entry);
                    v.stack = Value::Array(s);
                    return;
                }
            };
            let first = stack.iter().find_map(|(k, _)| match k {
                ArrayKey::Int(i) => Some(*i),
                ArrayKey::Str(_) => None,
            });
            let mut out = PhpArray::new();
            let first = first.unwrap_or(0);
            let mut moved: Vec<(i64, Value)> = stack
                .iter()
                .filter_map(|(k, v)| match k {
                    ArrayKey::Int(i) => Some((i + 1, v.clone())),
                    ArrayKey::Str(_) => None,
                })
                .collect();
            moved.push((first, entry));
            moved.sort_by_key(|(i, _)| *i);
            for (i, v) in moved {
                if rebuild_keys {
                    out.push(v);
                } else {
                    out.insert(ArrayKey::Int(i), v);
                }
            }
            v.stack = Value::Array(out);
        });
    }

    /// `count($view->stack)`.
    #[must_use]
    pub fn stack_len(&self) -> usize {
        self.view().stack.as_array().map_or(0, PhpArray::len)
    }
}

/// A Views UI item form (`ViewsFormBase` subclass).
pub trait ViewsForm: FormInterface {
    /// The view state the form changes.
    fn shared(&self) -> &ViewsFormShared;
    /// The form key of the route.
    fn form_key(&self) -> &FormKey;
}

/// Builds the form object of a form key (the forms of `ViewUI::$forms`);
/// `NotImplemented` for the forms Rupal does not port.
///
/// # Errors
///
/// A form Rupal does not port, an unknown handler type or display.
pub fn make_form(
    key: FormKey,
    shared: ViewsFormShared,
    ctx: &PageContext,
) -> Result<Box<dyn ViewsForm>, PageError> {
    match key.key.as_str() {
        "display" => crate::display_form::DisplayForm::make(key, shared, ctx),
        "rearrange" => crate::handler_forms::RearrangeForm::make(key, shared, ctx),
        "add-handler" => crate::handler_forms::AddHandlerForm::make(key, shared, ctx),
        "handler" => crate::handler_forms::ConfigHandlerForm::make(key, shared, ctx),
        // revision 13.
        "analyze" => crate::view_forms::AnalyzeForm::make(key, shared, ctx),
        "edit-details" => crate::view_forms::EditDetailsForm::make(key, shared, ctx),
        "reorder-displays" => crate::view_forms::ReorderDisplaysForm::make(key, shared, ctx),
        "handler-extra" => crate::handler_extra::ConfigHandlerExtraForm::make(key, shared, ctx),
        "handler-group" => crate::handler_extra::ConfigHandlerGroupForm::make(key, shared, ctx),
        "rearrange-filter" => crate::rearrange_filter::RearrangeFilterForm::make(key, shared, ctx),
        other => Err(PageError::NotImplemented(format!("views_ui form {other}"))),
    }
}

/// `getStandardButtons()`: `#id` of the submit button and of the form
/// (`Html::getUniqueId($form_id)` twice: `--2` for the form, or random
/// suffixes in an AJAX request).
#[must_use]
pub fn standard_ids(form_id: &str, ajax: bool) -> (String, Option<String>) {
    let id = rupal_component::html::get_id(form_id);
    if ajax {
        // The form's own #id comes from the form builder (random).
        let rand = rupal_component::crypt::random_bytes_base64(8);
        (format!("edit-submit-{id}--{rand}"), None)
    } else {
        (format!("edit-submit-{id}"), Some(format!("{id}--2")))
    }
}

/// `getStandardButtons()`: the actions (Apply or "Apply and continue",
/// Cancel) of a Views UI form. `name` overrides the submit label.
pub fn standard_buttons(
    form: &mut PhpArray,
    form_id: &str,
    shared: &ViewsFormShared,
    name: Option<Value>,
    ok_button: bool,
) {
    let (submit_id, form_html_id) = standard_ids(form_id, shared.ajax);
    let mut actions = arr(&[("#type", Value::str("actions"))]);
    if !ok_button {
        let (value, names) = match name {
            Some(n) => (n, None),
            None => {
                let label = if shared.stack_len() > 1 {
                    "Apply and continue"
                } else {
                    "Apply"
                };
                let names = rupal_form::php::list(&["Apply", "Apply and continue"]);
                (rupal_form::php::t(label, &[]), Some(names))
            }
        };
        let mut submit = arr(&[
            ("#type", Value::str("submit")),
            ("#value", value),
            ("#id", Value::str(&submit_id)),
            ("#submit", rupal_form::php::list(&["::standardSubmit"])),
            ("#button_type", Value::str("primary")),
        ]);
        if let Some(names) = names {
            // formButtonWasClicked(): any of the labels.
            submit.insert("#values", names);
        }
        submit.insert("#validate", rupal_form::php::list(&["::validateForm"]));
        actions.insert("submit", Value::Array(submit));
    }
    actions.insert(
        "cancel",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            (
                "#value",
                rupal_form::php::t(if ok_button { "Ok" } else { "Cancel" }, &[]),
            ),
            ("#submit", rupal_form::php::list(&["::standardCancel"])),
            ("#validate", Value::Array(PhpArray::new())),
            ("#limit_validation_errors", Value::Array(PhpArray::new())),
        ])),
    );
    form.insert("actions", Value::Array(actions));
    if let Some(id) = form_html_id {
        form.insert("#id", Value::str(&id));
    }
    form.insert("#no_cache", Value::Bool(true));
    // The page of a no-JS form keeps PHP's `UNCACHEABLE (response policy)`
    // (renderRoot() boundary): the token stays cacheable.
    rupal_form::php::arr_mut(form, "#cache").insert("max-age", Value::Int(-1));
}

/// A `CommandInterface` of views/views_ui: `command` and its keys.
fn command(name: &str, pairs: &[(&str, Value)]) -> AjaxCommand {
    let mut fields = PhpArray::new();
    for (k, v) in pairs {
        fields.insert(*k, v.clone());
    }
    AjaxCommand::Custom {
        command: name.to_owned(),
        fields,
    }
}

/// `ViewEditForm::rebuildCurrentTab()`: the display tab (`HtmlCommand`)
/// and the top (`ReplaceCommand`), rendered outside the form.
fn rebuild_current_tab(
    response: &mut AjaxResponse,
    view: &ViewUi,
    display_id: &str,
    shared: &ViewsFormShared,
    request: &ControllerRequest,
) -> Result<(), PageError> {
    let edit = ViewEditForm::for_tab(
        view.clone(),
        display_id,
        shared.site.clone(),
        shared.store.clone(),
        request.services.clone(),
        true,
    );
    let theme = shared.site.theme.clone();
    if let Some(mut tab) = edit.display_tab() {
        with_info_deep(&mut tab, &theme);
        response.add_insert_element(
            InsertMethod::Html,
            Some(&format!("#views-tab-{display_id}")),
            Element::from_php(&tab)?,
        );
    }
    let mut top = edit.render_display_top();
    with_info_deep(&mut top, &theme);
    response.add_insert_element(
        InsertMethod::ReplaceWith,
        Some("#views-display-top"),
        Element::from_php(&top)?,
    );
    Ok(())
}

/// The element info defaults of every typed child: arrays rendered outside
/// the form builder (submit buttons of the display tab).
pub(crate) fn with_info_deep(el: &mut PhpArray, theme: &str) {
    if let Some(t) = el.get("#type").map(rupal_form::php::to_str)
        && !el.contains_key("#defaults_loaded")
    {
        rupal_form::admin_elements::with_element_info(el, &t, theme);
        el.insert("#defaults_loaded", Value::Bool(true));
    }
    let keys: Vec<ArrayKey> = el
        .iter()
        .filter(|(k, v)| {
            !rupal_form::php::key_str(k).starts_with('#') && matches!(v, Value::Array(_))
        })
        .map(|(k, _)| k.clone())
        .collect();
    for k in keys {
        if let Some(Value::Array(child)) = el.get_mut(k) {
            with_info_deep(child, theme);
        }
    }
}

/// The messages of `Messenger::all()`.
type Messages = Vec<(String, Vec<Value>)>;

/// `StatusMessages::renderMessages()` wrapped like `ajaxFormWrapper()`:
/// `<div class="views-messages">`, nothing without messages.
fn status_messages(messages: &Messages) -> Option<PhpArray> {
    let mut list = PhpArray::new();
    for (kind, items) in messages {
        if items.is_empty() {
            continue;
        }
        let mut l = PhpArray::new();
        for m in items {
            l.push(m.clone());
        }
        list.insert(kind.as_str(), Value::Array(l));
    }
    if list.is_empty() {
        return None;
    }
    let headings = arr(&[
        ("status", rupal_form::php::t("Status message", &[])),
        ("error", rupal_form::php::t("Error message", &[])),
        ("warning", rupal_form::php::t("Warning message", &[])),
    ]);
    Some(arr(&[
        ("#theme", Value::str("status_messages")),
        ("#message_list", Value::Array(list)),
        ("#status_headings", Value::Array(headings)),
        ("#prefix", Value::str("<div class=\"views-messages\">")),
        ("#suffix", Value::str("</div>")),
    ]))
}

/// `ajaxFormWrapper()` of an AJAX request that shows the form: the modal
/// dialog with the form, `viewsSetForm` with the form URL and
/// `viewsHighlight` of the form's `#section`.
fn dialog_response(
    built: PhpArray,
    title: &str,
    form_url: &str,
    section: Option<String>,
    messages: Messages,
) -> Result<AjaxResponse, PageError> {
    let mut response = AjaxResponse::new();
    let mut attached = match built.get("#attached") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    rupal_form::php::arr_mut(&mut attached, "library").push(Value::str(
        rupal_template::library_map::core::DRUPAL_DIALOG_AJAX,
    ));
    response.add_attachments(&attached);
    let mut content = PhpArray::new();
    if let Some(el) = status_messages(&messages) {
        content.insert("messages", Value::Array(el));
    }
    content.insert("form", Value::Array(built));
    let options = arr(&[
        (
            "classes",
            Value::Array(arr(&[(
                "ui-dialog",
                Value::str("views-ui-dialog js-views-ui-dialog"),
            )])),
        ),
        ("width", Value::str("75%")),
    ]);
    response.add_open_modal_dialog_element(title, options, Element::from_php(&content)?);
    response.add_command(
        command("viewsSetForm", &[("url", Value::str(form_url))]),
        false,
    );
    if let Some(section) = section {
        response.add_command(
            command(
                "viewsHighlight",
                &[(
                    "selector",
                    Value::str(&format!(
                        ".{}",
                        rupal_component::html::clean_css_identifier(
                            &section,
                            rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER
                        )
                    )),
                )],
            ),
            false,
        );
    }
    Ok(response)
}

/// Shows a built form: the dialog (AJAX) or the page with the form's
/// markup only (no-JS: `renderRoot()`, its settings are not attached).
async fn show_form(
    ctx: &PageContext,
    mut built: PhpArray,
    state: &FormState,
    ajax: bool,
    form_url: String,
    messages: Messages,
) -> Result<ControllerResponse, PageError> {
    let title = state
        .get("title")
        .map(rupal_form::php::to_str)
        .unwrap_or_default();
    if ajax {
        let section = state
            .get("#section")
            .map(rupal_form::php::to_str)
            .filter(|s| !s.is_empty());
        let response = dialog_response(built, &title, &form_url, section, messages)?;
        return Ok(ControllerResponse::Ajax(Box::new(response)));
    }
    let _ = ctx;
    if let Some(Value::Array(attached)) = built.get_mut("#attached") {
        attached.remove("drupalSettings");
    }
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&built)?,
        title: (!title.is_empty()).then(|| Value::str(&title)),
        parameters: Vec::new(),
    })))
}

/// The `{js}` route parameter: `ajax` or `nojs`.
pub(crate) fn js_param(ctx: &PageContext) -> Result<bool, PageError> {
    match ctx.request.raw_parameter("js").unwrap_or_default() {
        "ajax" => Ok(true),
        "nojs" => Ok(false),
        other => Err(PageError::NotImplemented(format!("views_ui js {other}"))),
    }
}

/// `ViewsFormBase::getForm($view, $display_id, $js)` of a route.
///
/// # Errors
///
/// A form Rupal does not port (`NotImplemented`), a missing view, a
/// tempstore or form error.
pub async fn get_form(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    key: FormKey,
) -> Result<ControllerResponse, PageError> {
    let ajax = js_param(ctx)?;
    let view_id = view_param(ctx)?;
    let config = load_view(&request.services.conn, &view_id)
        .await?
        .ok_or(PageError::NotFound)?;
    let store = ViewsTempStore::for_request(&request.services, ctx.account.uid);
    let mut view = store.load(config).await.map_err(setup)?;
    // The top of the stack is this form: pop it; else the user went
    // elsewhere and the stack is dropped.
    let first = view
        .stack
        .as_array()
        .and_then(|s| s.iter().next().map(|(k, v)| (k.clone(), v.clone())));
    if let Some((first, top)) = first
        && let Value::Array(stack) = &mut view.stack
    {
        stack.remove(first);
        let top_id = top
            .as_array()
            .and_then(|t| t.get(ArrayKey::Int(0)))
            .map(rupal_form::php::to_str)
            .unwrap_or_default();
        if top_id != key.identifier(&view_id) {
            view.stack = Value::Array(PhpArray::new());
        }
    }
    // The form cache of another form (the user went elsewhere without
    // "Apply") is dropped.
    if view
        .form_cache
        .as_ref()
        .and_then(Value::as_array)
        .is_some_and(|c| str_of(c, "key") != key.key)
    {
        view.form_cache = None;
    }
    let mut site = EditSite::from_page(ctx);
    site.load_roles(&request.services.conn).await?;
    site.load_date_formats(&request.services.conn, request.services.time.request_time())
        .await?;
    if key.key == "display" && key.kind == "menu" {
        let exclude = format!("views_view:views.{view_id}.{}", key.display_id);
        site.load_menu_parents(ctx, &request.services.conn, &exclude)
            .await?;
    }
    if key.key == "analyze" {
        site.analyze = crate::view_forms::analyze_facts(
            &request.services.conn,
            &view.storage,
            &ctx.request.language.content,
        )
        .await?;
    }
    if matches!(key.key.as_str(), "handler-extra" | "handler") {
        site.load_vocabularies(&request.services.conn).await?;
    }
    if key.key == "handler" {
        site.load_handler_facts(&request.services.conn).await?;
    }
    let shared = ViewsFormShared::new(view, store, ctx.account.uid, site, ajax);
    let form = make_form(key.clone(), shared, ctx)?;
    let fctx = crate::form_context(ctx, request).await?;
    let url = fctx.url.clone();
    let messenger = fctx.messenger.clone();
    let mut builder = FormBuilder::new(fctx);
    let mut state = FormState::new();
    // getFormState(): disableRedirect(); ajaxFormWrapper(): disableCache().
    state.no_redirect = true;
    state.no_cache = true;
    let built = match builder
        .build_form(form.as_ref(), &mut state)
        .await
        .map_err(map_form_error)?
    {
        BuildResult::Form(f) => f,
        BuildResult::Response(r) => return Ok(crate::edit::response(r)),
    };
    let generate = |u: &rupal_routing::Url| {
        url.as_ref()
            .and_then(|g| g(u))
            .ok_or_else(|| setup("no URL generator"))
    };
    let current = ctx.request.path.clone();
    let rerender = state
        .get("rerender")
        .is_some_and(rupal_typed_data::php::to_bool);
    // ajaxFormWrapper(): renderRoot() of `status_messages` takes the
    // messages (deleteAll()) in an AJAX request only.
    let has_messages = || {
        if ajax {
            messenger.delete_all()
        } else {
            Vec::new()
        }
    };
    if !state.submitted || rerender {
        return show_form(ctx, built, &state, ajax, current, has_messages()).await;
    }
    if ajax && !state.executed {
        // A validation error: ajaxFormWrapper() showed the dialog again,
        // getForm() goes on with the submitted form state.
        let response = show_form(ctx, built, &state, ajax, current, has_messages()).await?;
        return Ok(response);
    }
    let shared = form.shared();
    let view = shared.view();
    let next = view
        .stack
        .as_array()
        .and_then(|s| s.iter().next().map(|(_, v)| v.clone()))
        .and_then(|v| FormKey::from_stack_entry(&v));
    let mut response = AjaxResponse::new();
    if let Some(next) = next {
        if !ajax {
            let location = generate(&next.url(&view_id, false, true))?;
            return Ok(ControllerResponse::Redirect {
                status: 302,
                location,
            });
        }
        // The next form of the stack, built with no user input.
        let next_shared = ViewsFormShared::new(
            view.clone(),
            shared.store.clone(),
            shared.uid,
            shared.site.clone(),
            true,
        );
        let next_form = make_form(next.clone(), next_shared, ctx)?;
        let mut next_state = FormState::new();
        next_state.no_redirect = true;
        next_state.no_cache = true;
        next_state.input = Some(PhpArray::new());
        let built = match builder
            .build_form(next_form.as_ref(), &mut next_state)
            .await
            .map_err(map_form_error)?
        {
            BuildResult::Form(f) => f,
            BuildResult::Response(r) => return Ok(crate::edit::response(r)),
        };
        let form_url = generate(&next.url(&view_id, true, false))?;
        let title = next_state
            .get("title")
            .map(rupal_form::php::to_str)
            .unwrap_or_default();
        let section = next_state
            .get("#section")
            .map(rupal_form::php::to_str)
            .filter(|s| !s.is_empty());
        response = dialog_response(built, &title, &form_url, section, has_messages())?;
    } else if !ajax {
        // Nothing on the stack: back to the edit page of the display.
        let mut params = PhpArray::new();
        params.insert("view", Value::str(&view_id));
        params.insert("display_id", Value::str(&key.display_id));
        let target = rupal_routing::Url::from_route(
            "entity.view.edit_display_form",
            params,
            arr(&[("absolute", Value::Bool(true))]),
        );
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: generate(&target)?,
        });
    } else {
        response.add_command(
            AjaxCommand::CloseDialog {
                selector: "#drupal-modal".into(),
                persist: false,
            },
            false,
        );
        response.add_command(
            command(
                "viewsShowButtons",
                &[("changed", Value::Bool(view.changed))],
            ),
            false,
        );
        response.add_command(command("viewsTriggerPreview", &[]), false);
        if let Some(title) = state
            .get("page_title")
            .filter(|v| !matches!(v, Value::Null))
        {
            response.add_command(
                command(
                    "viewsReplaceTitle",
                    &[
                        ("title", title.clone()),
                        (
                            "siteName",
                            Value::str(&str_of(
                                ctx.config
                                    .objects
                                    .get("system.site")
                                    .unwrap_or(&PhpArray::new()),
                                "name",
                            )),
                        ),
                    ],
                ),
                false,
            );
        }
    }
    if !key.display_id.is_empty() {
        rebuild_current_tab(&mut response, &view, &key.display_id, shared, request)?;
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

fn map_form_error(e: rupal_form::FormError) -> PageError {
    match e {
        rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
        e => setup(format!("form: {e}")),
    }
}
