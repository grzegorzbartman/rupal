//! The Form API parts of page assembly: the `#pre_render` callbacks of the
//! form elements `textfield`, `password`, `hidden` and `submit`
//! (`Drupal\Core\Render\Element\*`) as the error pages use them, and the
//! lazy builders of the form action placeholders. Forms are built by
//! rupal-form; the login block is in the user module.
//!
//! The form page helpers of every module are here too: [`form_context()`]
//! (the form services of a request), [`get_form()`] (`FormBuilder::getForm()`),
//! [`form_page()`] (`HtmlFormController`) and [`run_form()`] (moved from the user module).

use std::sync::Arc;

use rupal_form::php;
use rupal_form::{BuildResult, Csrf, FormBuilder, FormContext, FormInterface, FormRequest};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::UrlGenerator;

use crate::{ControllerRequest, ControllerResponse, MainContent, PageContext, PageError};
use rupal_render::markup::php_empty;
use rupal_render::{CallbackRegistry, Element, RenderError};

/// `Element::setAttributes($element, $map)`: copies `#<name>` properties to
/// attributes that are not set yet.
fn set_attributes(el: &mut Element, names: &[&str]) -> Result<(), RenderError> {
    let mut attrs = el.attributes.clone().unwrap_or_default();
    for name in names {
        if let Some(v) = el.get_prop(&format!("#{name}"))
            && !attrs.contains_key(*name)
            && !matches!(v, Value::Null)
        {
            attrs.insert(*name, v);
        }
    }
    el.attributes = Some(attrs);
    Ok(())
}

fn push_class(attrs: &mut PhpArray, class: &str) {
    match attrs.get_mut("class") {
        Some(Value::Array(a)) => {
            a.push(Value::str(class));
        }
        _ => {
            let mut a = PhpArray::new();
            a.push(Value::str(class));
            attrs.insert("class", Value::Array(a));
        }
    }
}

/// `RenderElementBase::setAttributes($element, $class)`.
fn set_form_attributes(el: &mut Element, classes: &[&str]) {
    let mut attrs = el.attributes.clone().unwrap_or_default();
    for c in classes {
        push_class(&mut attrs, c);
    }
    if el.get_prop("#required").is_some_and(|v| !php_empty(&v)) {
        push_class(&mut attrs, "required");
        attrs.insert("required", Value::str("required"));
    }
    if el.has_prop("#parents")
        && el
            .get_prop("#errors")
            .is_some_and(|v| !matches!(v, Value::Null))
        && el.get_prop("#validated").is_some_and(|v| !php_empty(&v))
    {
        push_class(&mut attrs, "error");
        attrs.insert("aria-invalid", Value::str("true"));
    }
    el.attributes = Some(attrs);
}

fn set_type(el: &mut Element, t: &str) {
    let mut attrs = el.attributes.clone().unwrap_or_default();
    attrs.insert("type", Value::str(t));
    el.attributes = Some(attrs);
}

/// Registers the form element `#pre_render` callbacks.
pub fn register_form_callbacks(callbacks: &mut CallbackRegistry) {
    const E: &str = "Drupal\\Core\\Render\\Element\\";
    callbacks.pre_render(format!("{E}Textfield::preRenderTextfield"), |mut el, _| {
        set_type(&mut el, "text");
        set_attributes(
            &mut el,
            &["id", "name", "value", "size", "maxlength", "placeholder"],
        )?;
        set_form_attributes(&mut el, &["form-text"]);
        Ok(el)
    });
    callbacks.pre_render(format!("{E}Password::preRenderPassword"), |mut el, _| {
        set_type(&mut el, "password");
        set_attributes(&mut el, &["id", "name", "size", "maxlength", "placeholder"])?;
        set_form_attributes(&mut el, &["form-text"]);
        Ok(el)
    });
    callbacks.pre_render(format!("{E}Hidden::preRenderHidden"), |mut el, _| {
        set_type(&mut el, "hidden");
        set_attributes(&mut el, &["name", "value"])?;
        Ok(el)
    });
    callbacks.pre_render(format!("{E}Submit::preRenderButton"), |mut el, _| {
        let submit = el
            .get_prop("#submit_button")
            .is_some_and(|v| !php_empty(&v));
        set_type(&mut el, if submit { "submit" } else { "button" });
        set_attributes(&mut el, &["id", "name", "value"])?;
        let mut attrs = el.attributes.clone().unwrap_or_default();
        push_class(&mut attrs, "button");
        if let Some(t) = el.get_prop("#button_type").filter(|v| !php_empty(v)) {
            let t = crate::context::php_text(&t);
            push_class(&mut attrs, &format!("button--{t}"));
        }
        push_class(&mut attrs, "js-form-submit");
        push_class(&mut attrs, "form-submit");
        if attrs.get("disabled").is_some_and(|v| !php_empty(v)) {
            push_class(&mut attrs, "is-disabled");
        }
        el.attributes = Some(attrs);
        Ok(el)
    });
}

/// The lazy builders of the form action placeholders:
/// `FormBuilder::renderPlaceholderFormAction()` (`form_action`: the request
/// URI) and `UserLoginBlock::renderPlaceholderFormAction()` (`current`:
/// `<current>` with the destination query), as plain strings.
pub fn register_form_action_builders(
    callbacks: &mut CallbackRegistry,
    form_action: String,
    current: String,
) {
    for (name, action) in [
        ("form_builder:renderPlaceholderFormAction", form_action),
        (
            "\\Drupal\\user\\Plugin\\Block\\UserLoginBlock::renderPlaceholderFormAction",
            current,
        ),
    ] {
        // Both PHP builders return `UrlHelper::filterBadProtocol()` of the
        // URL: HTML-escaped (`&` of a query string is `&amp;`).
        let action = rupal_component::url_helper::filter_bad_protocol(
            &action,
            &rupal_render::default_filter_protocols(),
        );
        callbacks.lazy_builder_sync(name, move |_| {
            let mut el = Element::markup(action.clone());
            let c = el.cache_mut();
            c.contexts = Some(vec!["url.path".into(), "url.query_args".into()]);
            Ok(el)
        });
    }
}

// ------------------------------------------------- form pages

/// `Request::getHttpHost()`: the host with a non-default port (absolute
/// URLs of redirects).
pub fn http_host(page: &PageContext) -> &str {
    if page.request.http_host.is_empty() {
        &page.request.host
    } else {
        &page.request.http_host
    }
}

/// `LanguageHooks::processLanguageSelect()` (a `#process` callback).
const PROCESS_LANGUAGE_SELECT: &str = "Drupal\\language\\Hook\\LanguageHooks:processLanguageSelect";

/// The language module's `hook_element_info_alter()` for `language_select`
/// (rendered as a select of the languages of `#languages`) and its
/// `processLanguageSelect()` with the site's `language.entity.*`.
fn language_select_alter(page: &PageContext, ctx: &mut FormContext) {
    fn int(v: &Value) -> i64 {
        php::to_str(v).trim().parse().unwrap_or(0)
    }
    let mut info = (*ctx.element_info).clone();
    info.alter(|types| {
        if let Some(t) = types.get_mut("language_select") {
            let mut process = match t.get("#process") {
                Some(Value::Array(p)) => p.clone(),
                _ => PhpArray::new(),
            };
            for name in [
                PROCESS_LANGUAGE_SELECT,
                "Drupal\\Core\\Render\\Element\\Select::processSelect",
                "Drupal\\Core\\Render\\Element\\RenderElementBase::processAjaxForm",
            ] {
                process.push(Value::str(name));
            }
            t.insert("#process", Value::Array(process));
            t.insert("#theme", Value::str("select"));
            let mut wrappers = match t.get("#theme_wrappers") {
                Some(Value::Array(w)) => w.clone(),
                _ => PhpArray::new(),
            };
            wrappers.push(Value::str("form_element"));
            t.insert("#theme_wrappers", Value::Array(wrappers));
            // LanguageInterface::STATE_CONFIGURABLE.
            t.insert("#languages", Value::Int(1));
            t.insert("#multiple", Value::Bool(false));
        }
    });
    ctx.element_info = Arc::new(info);
    // getLanguages(): weight, then name.
    let mut languages: Vec<(i64, String, String, bool)> = page
        .config
        .objects
        .iter()
        .filter(|(name, _)| name.starts_with("language.entity."))
        .map(|(_, d)| {
            let get = |k: &str| d.get(k);
            (
                get("weight").map_or(0, int),
                get("label").map(php::to_str).unwrap_or_default(),
                get("id").map(php::to_str).unwrap_or_default(),
                get("locked").is_some_and(|v| !php_empty(v)),
            )
        })
        .collect();
    languages.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let default_langcode = page
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let default_name = languages
        .iter()
        .find(|(_, _, id, _)| *id == default_langcode)
        .map_or_else(|| default_langcode.clone(), |(_, name, _, _)| name.clone());
    let mut callbacks = (*ctx.callbacks).clone();
    callbacks.process(PROCESS_LANGUAGE_SELECT, move |mut el, _, _| {
        if !el.contains_key("#options") {
            // STATE_CONFIGURABLE (1), STATE_LOCKED (2), STATE_ALL (3),
            // STATE_SITE_DEFAULT (4: `site_default` first, named after the
            // default language).
            let state = el.get("#languages").map_or(1, int);
            let mut options = PhpArray::new();
            if state & 4 != 0 {
                options.insert(
                    "site_default",
                    php::t(
                        "Site's default language (@lang_name)",
                        &[("@lang_name", Value::str(&default_name))],
                    ),
                );
            }
            for (_, name, id, locked) in &languages {
                let wanted = if *locked {
                    state & 2 != 0
                } else {
                    state & 1 != 0
                };
                if wanted {
                    let label = if *locked {
                        php::t("- @name -", &[("@name", Value::str(name))])
                    } else {
                        Value::str(name)
                    };
                    options.insert(id.as_str(), label);
                }
            }
            el.insert("#options", Value::Array(options));
        }
        Ok(el)
    });
    ctx.callbacks = Arc::new(callbacks);
}

/// The form cache of a request (`form` and `form_state` in
/// `key_value_expire`, 6 hours): multistep forms keep their state there
/// between the rebuilds.
#[must_use]
pub fn form_cache(services: &crate::RequestServices) -> rupal_form::FormCache {
    let store = |collection: &str| -> Arc<dyn rupal_keyvalue::KeyValueStoreExpirable> {
        Arc::new(rupal_keyvalue::DatabaseStorageExpirable::new(
            Arc::clone(&services.conn),
            collection,
            Arc::clone(&services.time),
        ))
    };
    rupal_form::FormCache {
        form: store("form"),
        form_state: store("form_state"),
        expire: 21600,
    }
}

/// The form services of one request (`form_builder` with its context).
pub fn form_context(page: &PageContext, req: &ControllerRequest) -> FormContext {
    let mut ctx = FormContext::new(FormRequest {
        method: req.method.clone(),
        request_uri: req.request_uri.clone(),
        query: req.query.clone(),
        post: req.post.clone(),
        client_ip: req.client_ip.clone(),
        current_url: Some(
            page.request
                .language
                .path_in_language(&page.request.path, &page.request.language.url),
        ),
    });
    if page.theme == "default_admin" {
        let mut info = (*ctx.element_info).clone();
        rupal_form::element_info::default_admin_alter(&mut info);
        ctx.element_info = Arc::new(info);
    }
    if page.module_exists("language") {
        language_select_alter(page, &mut ctx);
    }
    let registrations: Vec<_> = inventory::iter::<FormCallbacksRegistration>
        .into_iter()
        .filter(|r| page.module_exists(r.module))
        .collect();
    if !registrations.is_empty() {
        let mut callbacks = (*ctx.callbacks).clone();
        for r in registrations {
            (r.register)(&mut callbacks);
        }
        ctx.callbacks = Arc::new(callbacks);
    }
    ctx.uid = page.account.uid;
    // The `key_value` rows of `#process` callbacks (the selection settings
    // of `entity_autocomplete` elements).
    ctx.key_value_conn = Some(Arc::clone(&req.services.conn));
    // The request's hook registry (module form alters) and the theme whose
    // form alters run after them (no base theme has ported form alters).
    ctx.hooks = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    ctx.theme_chain = vec![page.theme.clone()];
    ctx.csrf = Some(Csrf {
        generator: Arc::clone(&req.services.csrf),
        session: Arc::clone(&req.services.session) as Arc<dyn rupal_keyvalue::CsrfTokenSeed>,
    });
    ctx.messenger = Arc::new(rupal_form::SessionMessenger(Arc::clone(
        &req.services.session,
    )));
    let routes = Arc::clone(&req.services.routes);
    // The URL language's outbound path processors.
    let url_context = page.request.language.url_context(http_host(page));
    ctx.url = Some(Arc::new(move |url| {
        UrlGenerator::new(&routes, url_context.clone())
            .to_string(url)
            .ok()
            .map(|g| g.url)
    }));
    ctx
}

/// The response a form handler enforced (`$form_state->setResponse()`, a
/// redirect, or a file download such as locale's `ExportForm`).
#[must_use]
pub fn form_response(r: rupal_form::FormResponse) -> ControllerResponse {
    if let Some(file) = r.file {
        return ControllerResponse::Binary {
            status: r.status,
            headers: file.headers,
            body: file.body,
        };
    }
    match r.location {
        Some(location) => ControllerResponse::Redirect {
            status: r.status,
            location,
        },
        None => ControllerResponse::Response {
            status: r.status,
            body: r.content,
        },
    }
}

fn form_error(e: &rupal_form::FormError) -> PageError {
    PageError::Setup(format!("form: {e}"))
}

/// `FormBuilder::getForm()`: the processed form, or the response a submit
/// handler enforced (a redirect).
///
/// # Errors
///
/// Form API errors as [`PageError::Setup`].
pub async fn get_form(
    form: &dyn FormInterface,
    page: &PageContext,
    req: &ControllerRequest,
) -> Result<Result<PhpArray, ControllerResponse>, PageError> {
    let mut builder = FormBuilder::new(form_context(page, req));
    match builder
        .get_form(form, Vec::new())
        .await
        .map_err(|e| form_error(&e))?
    {
        BuildResult::Form(form) => Ok(Ok(form)),
        BuildResult::Response(r) => Ok(Err(form_response(r))),
    }
}

/// `HtmlFormController::getContentResult()`: the form as the main content.
///
/// # Errors
///
/// Form API and render errors.
pub async fn form_page(
    form: &dyn FormInterface,
    page: &PageContext,
    req: &ControllerRequest,
    title: Option<Value>,
) -> Result<ControllerResponse, PageError> {
    match get_form(form, page, req).await? {
        Ok(form) => Ok(ControllerResponse::Page(Box::new(MainContent {
            element: Element::from_php(&form)?,
            title,
            parameters: Vec::new(),
        }))),
        Err(response) => Ok(response),
    }
}

/// Runs a form with a prepared form context (alters, callbacks): the
/// processed form as the main content (its `#title` as the title), or the
/// response of a submit handler.
///
/// # Errors
///
/// Form API and render errors.
pub async fn run_form(
    form: &dyn FormInterface,
    fctx: FormContext,
) -> Result<ControllerResponse, PageError> {
    let mut builder = FormBuilder::new(fctx);
    match builder
        .get_form(form, Vec::new())
        .await
        .map_err(|e| form_error(&e))?
    {
        BuildResult::Form(f) => {
            let title = f.get("#title").cloned();
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&f)?,
                title,
                parameters: Vec::new(),
            })))
        }
        BuildResult::Response(r) => Ok(form_response(r)),
    }
}

/// A future of [`FormAjaxCallback::respond`].
pub type FormAjaxFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<ControllerResponse, PageError>> + Send + 'a>,
>;

/// The `#ajax['callback']` of an element that a module adds to another
/// module's form (a field widget on an entity form: the media library's
/// `MediaLibraryWidget::openMediaLibrary()`, registered with `inventory::submit!`. `respond` gets the
/// processed form and its state (`FormAjaxException`).
pub struct FormAjaxCallback {
    /// The callback as [`rupal_form::ajax::triggering_callback`] gives it.
    pub callback: &'static str,
    /// The module that provides it (enabled on the site).
    pub module: &'static str,
    /// The response.
    pub respond: for<'a> fn(
        &'a PageContext,
        &'a Arc<ControllerRequest>,
        &'a PhpArray,
        &'a rupal_form::FormState,
    ) -> FormAjaxFuture<'a>,
}

impl std::fmt::Debug for FormAjaxCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormAjaxCallback")
            .field("callback", &self.callback)
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}

inventory::collect!(FormAjaxCallback);

fn build_result_response(r: BuildResult) -> Result<ControllerResponse, PageError> {
    Ok(match r {
        BuildResult::Form(f) => {
            let title = f.get("#title").cloned();
            ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&f)?,
                title,
                parameters: Vec::new(),
            }))
        }
        BuildResult::Response(r) => form_response(r),
    })
}

/// [`run_form()`] that answers an AJAX submission of the form
/// (`?ajax_form=1`) with the [`FormAjaxCallback`] of the triggering
/// element, after `update_build_id` (`FormAjaxResponseBuilder`).
///
/// # Errors
///
/// `NotImplemented` for a callback without a registration; form errors.
pub async fn run_form_with_ajax(
    form: &dyn FormInterface,
    fctx: FormContext,
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    if !rupal_form::ajax::is_ajax_form_request(&fctx.request) {
        return run_form(form, fctx).await;
    }
    let mut builder = FormBuilder::new(fctx);
    let mut state = rupal_form::FormState::new();
    state
        .build_info
        .insert("args", Value::Array(PhpArray::new()));
    let built = match builder
        .build_form_ajax(form, &mut state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => form_error(&other),
        })? {
        rupal_form::AjaxBuildResult::Ajax(b) => b,
        rupal_form::AjaxBuildResult::Build(b) => return build_result_response(b),
    };
    let callback = rupal_form::ajax::triggering_callback(&state).unwrap_or_default();
    if callback.ends_with("::addMoreAjax") {
        return add_more_ajax(&built, &state);
    }
    if callback.ends_with("::deleteAjax") {
        return delete_ajax(&built, &state);
    }
    let Some(handler) = inventory::iter::<FormAjaxCallback>
        .into_iter()
        .find(|c| c.callback == callback && ctx.modules.iter().any(|m| m == c.module))
    else {
        return Err(PageError::NotImplemented(format!(
            "the #ajax callback {callback}"
        )));
    };
    let mut response = (handler.respond)(ctx, req, &built, &state).await?;
    if let ControllerResponse::Ajax(r) = &mut response {
        let old = rupal_form::php::str_of(&built, "#build_id_old");
        let new = rupal_form::php::str_of(&built, "#build_id");
        if built.contains_key("#build_id_old") && old != new {
            r.add_command(
                rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
                true,
            );
        }
    }
    Ok(response)
}

/// `WidgetBase::addMoreAjax()`: the widget element of the rebuilt form
/// replaces the AJAX wrapper; its last item is wrapped in
/// `<div class="ajax-new-content">` (the client focuses its first input),
/// after `update_build_id`.
fn add_more_ajax(
    built: &PhpArray,
    state: &rupal_form::FormState,
) -> Result<ControllerResponse, PageError> {
    let Some(mut element) = rupal_form::ajax::widget_of_button(built, state) else {
        return Err(PageError::NotImplemented(
            "addMoreAjax without a widget element".into(),
        ));
    };
    if rupal_form::php::get(&element, "#cardinality").map(rupal_form::php::to_str)
        != Some("-1".to_owned())
    {
        return Ok(ControllerResponse::Ajax(Box::default()));
    }
    let delta = rupal_form::php::str_of(&element, "#max_delta");
    if let Some(Value::Array(item)) = element.get_mut(delta.as_str()) {
        let prefix = rupal_form::php::str_of(item, "#prefix");
        let suffix = rupal_form::php::str_of(item, "#suffix");
        item.insert(
            "#prefix",
            Value::str(&format!("<div class=\"ajax-new-content\">{prefix}")),
        );
        item.insert("#suffix", Value::str(&format!("{suffix}</div>")));
    }
    let element = Element::from_php(&element)?;
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(rupal_render::ajax::InsertMethod::ReplaceWith, None, element);
    let old = rupal_form::php::str_of(built, "#build_id_old");
    let new = rupal_form::php::str_of(built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

/// `WidgetBase::deleteAjax()`: the widget element of the rebuilt form
/// (without the removed item) replaces the AJAX wrapper.
fn delete_ajax(
    built: &PhpArray,
    state: &rupal_form::FormState,
) -> Result<ControllerResponse, PageError> {
    let Some(element) = rupal_form::ajax::widget_above_button(built, state, 3) else {
        return Err(PageError::NotImplemented(
            "deleteAjax without a widget element".into(),
        ));
    };
    let element = Element::from_php(&element)?;
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.add_insert_element(rupal_render::ajax::InsertMethod::ReplaceWith, None, element);
    let old = rupal_form::php::str_of(built, "#build_id_old");
    let new = rupal_form::php::str_of(built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

/// Form callbacks (`#submit`, `#validate`, `#element_validate`, `#process`)
/// that a module's elements bring into other modules' forms (the media
/// library widget's buttons on entity forms, registered with `inventory::submit!` and added to every
/// form context of a site where the module is enabled.
#[derive(Debug)]
pub struct FormCallbacksRegistration {
    /// The module.
    pub module: &'static str,
    /// Adds the callbacks.
    pub register: fn(&mut rupal_form::FormCallbacks),
}

inventory::collect!(FormCallbacksRegistration);
