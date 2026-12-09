//! `FormBuilder`, `FormValidator`, `FormSubmitter`, `FormErrorHandler` and
//! `FormCache` (`Drupal\Core\Form`).
//!
//! Forms are PHP-shaped arrays ([`PhpArray`]): `#process` callbacks,
//! `hook_form_alter()` and the golden fixtures work on that shape, and the
//! key order is part of the output (render order, `Html::getUniqueId()`).
//! [`rupal_render::Element::from_php`] turns the processed form into a
//! render element.

use crate::elements;
use crate::php::{self, children, get, implode_parents, isset, set, to_str, truthy};
use crate::state::{FormResponse, FormState};
use crate::{FormError, Result};
use async_trait::async_trait;
use rupal_component::crypt;
use rupal_component::html::{self, HtmlIds};
use rupal_keyvalue::{CsrfTokenGenerator, CsrfTokenSeed, KeyValueStoreExpirable};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::ElementInfoManager;
use rupal_render::markup::php_empty;
use rupal_render::php_json::{array_from_json, array_to_json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// `form_action_p_` placeholder (`Crypt::hashBase64('Drupal\Core\Form\FormBuilder::prepareForm')`).
pub const FORM_ACTION_PLACEHOLDER: &str = "form_action_p_pvdeGsVG5zNF_XLGPTvYSKCf43t8qZYSwcfZl2uzM";
/// Lazy builder of the form action placeholder.
pub const RENDER_FORM_ACTION: &str = "form_builder:renderPlaceholderFormAction";
/// Lazy builder of the CSRF token placeholder.
pub const RENDER_FORM_TOKEN: &str = "form_builder:renderFormTokenPlaceholder";

/// `FormInterface` (+ `BaseFormIdInterface`): a form class.
#[async_trait]
pub trait FormInterface: Send + Sync {
    /// `getFormId()`.
    fn form_id(&self) -> String;

    /// `getBaseFormId()`.
    fn base_form_id(&self) -> Option<String> {
        None
    }

    /// The form object for alter hooks that read it
    /// (`$form_state->getFormObject()`, [`FormAlterArgs::form_object`](crate::FormAlterArgs::form_object)):
    /// forms that alters of other modules read return `Some(self)`.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// `buildForm($form, $form_state)`.
    async fn build_form(
        &self,
        form: PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<PhpArray>;

    /// Runs after the form alter hooks, before `doBuildForm()`: the place of
    /// a `#process` callback on the form root that needs async services
    /// (`ConfigFormBase::loadDefaultValuesFromConfig()` reads config; the
    /// root's `#process` callbacks run before any child is processed, so
    /// the result is the same).
    async fn after_alter(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> Result<()> {
        Ok(())
    }

    /// `validateForm()`.
    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> Result<()> {
        Ok(())
    }

    /// `submitForm()`.
    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()>;

    /// Other `::method` handlers of the form (`#validate`, `#submit`).
    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            other => Err(FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `MessengerInterface` (stub): messages by type, in order.
pub trait Messenger: Send + Sync {
    /// `addMessage($message, $type)`.
    fn add_message(&self, message: Value, kind: &str);
    /// `all()`.
    fn all(&self) -> Vec<(String, Vec<Value>)>;
    /// `deleteAll()`.
    fn delete_all(&self) -> Vec<(String, Vec<Value>)>;
}

/// The session-backed messenger (`messenger` service): messages go to the
/// flash bag of the session (`rupal_session::messenger`). A `Markup`
/// object stays markup; other values are strings.
#[derive(Debug, Clone)]
pub struct SessionMessenger(pub Arc<rupal_session::Session>);

fn message_of(v: &Value) -> rupal_session::messenger::Message {
    use rupal_session::messenger::Message;
    match rupal_render::markup::value_as_markup(v) {
        Some(s) => Message::Markup(s.to_owned()),
        None => Message::Plain(rupal_render::markup::scalar_to_string(v).unwrap_or_default()),
    }
}

fn value_of(m: rupal_session::messenger::Message) -> Value {
    match m {
        rupal_session::messenger::Message::Markup(s) => rupal_render::markup::markup_value(&s),
        rupal_session::messenger::Message::Plain(s) => Value::str(&s),
    }
}

fn values_of(all: rupal_session::messenger::Messages) -> Vec<(String, Vec<Value>)> {
    all.into_iter()
        .map(|(k, l)| (k, l.into_iter().map(value_of).collect()))
        .collect()
}

impl Messenger for SessionMessenger {
    fn add_message(&self, message: Value, kind: &str) {
        rupal_session::messenger::Messenger::new(&self.0).add_message(
            message_of(&message),
            kind,
            false,
        );
    }

    fn all(&self) -> Vec<(String, Vec<Value>)> {
        values_of(rupal_session::messenger::Messenger::new(&self.0).all())
    }

    fn delete_all(&self) -> Vec<(String, Vec<Value>)> {
        values_of(rupal_session::messenger::Messenger::new(&self.0).delete_all())
    }
}

/// A messenger in memory (one request).
#[derive(Debug, Default)]
pub struct MemoryMessenger {
    messages: Mutex<Vec<(String, Vec<Value>)>>,
}

impl Messenger for MemoryMessenger {
    fn add_message(&self, message: Value, kind: &str) {
        let mut m = self.messages.lock().unwrap_or_else(|e| e.into_inner());
        match m.iter_mut().find(|(k, _)| k == kind) {
            // PHP's messenger skips repeated identical messages.
            Some((_, list)) => {
                if !list.contains(&message) {
                    list.push(message);
                }
            }
            None => m.push((kind.to_owned(), vec![message])),
        }
    }

    fn all(&self) -> Vec<(String, Vec<Value>)> {
        self.messages
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn delete_all(&self) -> Vec<(String, Vec<Value>)> {
        std::mem::take(&mut *self.messages.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// The input of `$input` in a value callback: PHP `FALSE` (no input: the
/// default value is asked for) or the submitted value (`NULL` included).
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// `FALSE`.
    None,
    /// The value.
    Value(Value),
}

/// A `#process` callback.
pub type ProcessFn =
    Arc<dyn Fn(PhpArray, &mut FormState, &mut BuildContext) -> Result<PhpArray> + Send + Sync>;
/// A `#value_callback`: returns `None` for PHP `NULL`.
pub type ValueFn =
    Arc<dyn Fn(&mut PhpArray, &Input, &mut FormState) -> Option<Value> + Send + Sync>;
/// An `#element_validate` callback.
pub type ElementValidateFn =
    Arc<dyn Fn(&mut PhpArray, &mut FormState, &FormContext) -> Result<()> + Send + Sync>;
/// A form-level `#validate` / `#submit` handler that is not a `::method`.
pub type HandlerFn = Arc<dyn Fn(&mut PhpArray, &mut FormState) -> Result<()> + Send + Sync>;
/// The future of an [`AsyncHandlerFn`].
pub type HandlerFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;
/// A form-level `#submit` / `#validate` handler that needs async services
/// (a module's handler that saves config, `FileFormHooks:settingsSubmit`);
/// it reads its services from [`FormContext::services`].
pub type AsyncHandlerFn = Arc<
    dyn for<'a> Fn(&'a mut PhpArray, &'a mut FormState, &'a FormContext) -> HandlerFuture<'a>
        + Send
        + Sync,
>;

/// The trusted form callbacks (`CallableResolver` without strings to code).
#[derive(Clone, Default)]
pub struct FormCallbacks {
    process: HashMap<String, ProcessFn>,
    value: HashMap<String, ValueFn>,
    element_validate: HashMap<String, ElementValidateFn>,
    handlers: HashMap<String, HandlerFn>,
    async_handlers: HashMap<String, AsyncHandlerFn>,
    exists: HashMap<String, ExistsFn>,
}

/// A `#machine_name['exists']` callback.
pub type ExistsFn = Arc<dyn Fn(&str) -> bool + Send + Sync>;

impl std::fmt::Debug for FormCallbacks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormCallbacks")
            .field("process", &self.process.len())
            .field("value", &self.value.len())
            .finish_non_exhaustive()
    }
}

/// Core element classes: callbacks resolve by method name for every class
/// in `Drupal\Core\Render\Element\` (static::class of the plugin).
const CORE_ELEMENT_NS: &str = "Drupal\\Core\\Render\\Element\\";

impl FormCallbacks {
    /// The callbacks of the core form elements.
    pub fn with_core() -> Self {
        let mut c = Self::default();
        elements::register(&mut c);
        crate::entity_elements::register(&mut c);
        crate::vertical_tabs::register(&mut c);
        // WidgetBase::addMoreSubmit() of every widget class (the "Add
        // another item" button of unlimited fields).
        c.handler("core::addMoreSubmit", crate::ajax::add_more_submit);
        c.handler("core::deleteSubmit", crate::ajax::delete_submit);
        c
    }

    /// Registers a `#process` callback.
    pub fn process(
        &mut self,
        name: &str,
        f: impl Fn(PhpArray, &mut FormState, &mut BuildContext) -> Result<PhpArray>
        + Send
        + Sync
        + 'static,
    ) {
        self.process.insert(name.to_owned(), Arc::new(f));
    }

    /// Registers a `#value_callback`.
    pub fn value(
        &mut self,
        name: &str,
        f: impl Fn(&mut PhpArray, &Input, &mut FormState) -> Option<Value> + Send + Sync + 'static,
    ) {
        self.value.insert(name.to_owned(), Arc::new(f));
    }

    /// Registers an `#element_validate` callback.
    pub fn element_validate(
        &mut self,
        name: &str,
        f: impl Fn(&mut PhpArray, &mut FormState, &FormContext) -> Result<()> + Send + Sync + 'static,
    ) {
        self.element_validate.insert(name.to_owned(), Arc::new(f));
    }

    /// Registers a `#validate` / `#submit` handler.
    pub fn handler(
        &mut self,
        name: &str,
        f: impl Fn(&mut PhpArray, &mut FormState) -> Result<()> + Send + Sync + 'static,
    ) {
        self.handlers.insert(name.to_owned(), Arc::new(f));
    }

    /// Registers an async `#validate` / `#submit` handler.
    pub fn async_handler(
        &mut self,
        name: &str,
        f: impl for<'a> Fn(&'a mut PhpArray, &'a mut FormState, &'a FormContext) -> HandlerFuture<'a>
        + Send
        + Sync
        + 'static,
    ) {
        self.async_handlers.insert(name.to_owned(), Arc::new(f));
    }

    /// Registers a `#machine_name['exists']` callback.
    pub fn exists(&mut self, name: &str, f: impl Fn(&str) -> bool + Send + Sync + 'static) {
        self.exists.insert(name.to_owned(), Arc::new(f));
    }

    pub(crate) fn machine_name_exists(&self, name: &str) -> Result<ExistsFn> {
        self.exists
            .get(name)
            .cloned()
            .ok_or_else(|| FormError::UnknownCallback(name.to_owned()))
    }

    fn lookup<'a, T>(map: &'a HashMap<String, T>, name: &str) -> Option<&'a T> {
        if let Some(f) = map.get(name) {
            return Some(f);
        }
        if let Some(local) = name.strip_prefix(CORE_ELEMENT_NS)
            && let Some(f) = map.get(&format!("core::{local}"))
        {
            return Some(f);
        }
        // Element classes outside `Render\Element` (Datetime,
        // EntityAutocomplete) inherit the core methods of `FormElementBase`.
        let method = name.split_once("::")?.1;
        map.get(&format!("core::{method}"))
    }

    fn get_process(&self, name: &str) -> Result<ProcessFn> {
        Self::lookup(&self.process, name)
            .cloned()
            .ok_or_else(|| FormError::UnknownCallback(name.to_owned()))
    }

    fn get_value(&self, name: &str) -> Result<ValueFn> {
        Self::lookup(&self.value, name)
            .cloned()
            .ok_or_else(|| FormError::UnknownCallback(name.to_owned()))
    }

    fn get_element_validate(&self, name: &str) -> Result<ElementValidateFn> {
        Self::lookup(&self.element_validate, name)
            .cloned()
            .ok_or_else(|| FormError::UnknownCallback(name.to_owned()))
    }

    fn get_handler(&self, name: &str) -> Result<HandlerFn> {
        Self::lookup(&self.handlers, name)
            .cloned()
            .ok_or_else(|| FormError::UnknownCallback(name.to_owned()))
    }
}

/// A callback name from a PHP callable value.
pub fn callback_name(v: &Value) -> Option<String> {
    rupal_render::CallbackId::from_value(v).map(|c| c.as_str().to_owned())
}

/// The request of one form build.
#[derive(Debug, Clone)]
pub struct FormRequest {
    /// HTTP method (`GET`, `POST`).
    pub method: String,
    /// The request URI of the main request (`buildFormAction()`): path and query.
    pub request_uri: String,
    /// `$request->query->all()`.
    pub query: PhpArray,
    /// `$request->request->all()`.
    pub post: PhpArray,
    /// `getClientIp()`.
    pub client_ip: String,
    /// `Url::fromRoute('<current>')->toString()` without a query: the
    /// current path with the outbound path processing (the language
    /// prefix); `None`: the path of `request_uri`.
    pub current_url: Option<String>,
}

impl Default for FormRequest {
    fn default() -> Self {
        Self {
            method: "GET".into(),
            request_uri: "/".into(),
            query: PhpArray::new(),
            post: PhpArray::new(),
            client_ip: "127.0.0.1".into(),
            current_url: None,
        }
    }
}

/// CSRF tokens of the current session.
#[derive(Clone)]
pub struct Csrf {
    /// `csrf_token`.
    pub generator: Arc<CsrfTokenGenerator>,
    /// The session (metadata bag seed).
    pub session: Arc<dyn CsrfTokenSeed>,
}

impl std::fmt::Debug for Csrf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Csrf")
    }
}

/// `FormCache` on `key_value_expire` (`form` and `form_state`
/// collections). Values are Rust format: JSON of the PHP-shaped arrays.
#[derive(Clone)]
pub struct FormCache {
    /// The `form` collection.
    pub form: Arc<dyn KeyValueStoreExpirable>,
    /// The `form_state` collection.
    pub form_state: Arc<dyn KeyValueStoreExpirable>,
    /// `$settings['form_cache_expiration']` (21600).
    pub expire: i64,
}

impl std::fmt::Debug for FormCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormCache")
            .field("expire", &self.expire)
            .finish()
    }
}

impl FormCache {
    /// `getCache()`: the cached form (and loads the cached form state).
    pub async fn get(
        &self,
        build_id: &str,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<Option<PhpArray>> {
        let Some(json) = self.form.get(build_id).await? else {
            return Ok(None);
        };
        let Some(form) = array_from_json(&json) else {
            return Ok(None);
        };
        let token_ok = match get(&form, "#cache_token") {
            Some(t) => match &ctx.csrf {
                Some(c) => {
                    c.generator
                        .validate(c.session.as_ref(), &to_str(t), "")
                        .await?
                }
                None => false,
            },
            None => !ctx.authenticated(),
        };
        if !token_ok {
            return Ok(None);
        }
        if let Some(json) = self.form_state.get(build_id).await?
            && let Some(a) = array_from_json(&json)
        {
            state.restore_cacheable(&a);
        }
        Ok(Some(form))
    }

    /// `setCache()`.
    pub async fn set(
        &self,
        build_id: &str,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        if let Some(id) = get(form, "#build_id")
            && to_str(id) != build_id
        {
            return Ok(());
        }
        let mut form = form.clone();
        if ctx.authenticated()
            && let Some(c) = &ctx.csrf
        {
            let token = c.generator.get(c.session.as_ref(), "").await?;
            set(&mut form, "#cache_token", Value::str(&token));
        }
        php::unset(&mut form, "#build_id_old");
        self.form
            .set_with_expire(build_id, &array_to_json(&form), self.expire)
            .await?;
        self.form_state
            .set_with_expire(
                build_id,
                &array_to_json(&state.cacheable_array()),
                self.expire,
            )
            .await?;
        Ok(())
    }

    /// `deleteCache()`.
    pub async fn delete(&self, build_id: &str) -> Result<()> {
        self.form.delete(build_id).await?;
        self.form_state.delete(build_id).await?;
        Ok(())
    }
}

/// Generates the absolute URL of a redirect.
pub type UrlFn = Arc<dyn Fn(&rupal_routing::Url) -> Option<String> + Send + Sync>;

/// The services of one request.
#[derive(Clone)]
pub struct FormContext {
    /// `element_info` (with the form elements registered).
    pub element_info: Arc<ElementInfoManager>,
    /// Trusted callbacks.
    pub callbacks: Arc<FormCallbacks>,
    /// The request.
    pub request: FormRequest,
    /// The current user ID (0: anonymous).
    pub uid: u64,
    /// CSRF token generator and session (needed for authenticated users).
    pub csrf: Option<Csrf>,
    /// The messenger.
    pub messenger: Arc<dyn Messenger>,
    /// The form cache (`None`: forms are not cached).
    pub cache: Option<FormCache>,
    /// `system.site:weight_select_max` (100).
    pub weight_select_max: i64,
    /// The hook registry of the request (module form alters); `None`: no module alters run.
    pub hooks: Option<Arc<rupal_kernel::RegistrySnapshot>>,
    /// The theme chain whose form alters run after the modules' (base
    /// themes first, the active theme last).
    pub theme_chain: Vec<String>,
    /// `url_generator`: absolute URL of a redirect (`None`: no redirect response).
    pub url: Option<UrlFn>,
    /// Shared extra services for form classes (database, flood ...).
    pub services: Arc<dyn std::any::Any + Send + Sync>,
    /// The database of the `key_value` rows that `#process` callbacks ask
    /// for ([`BuildContext::key_value_writes`], written after the build);
    /// `None`: they are not written (tests).
    pub key_value_conn: Option<Arc<rupal_database::Connection>>,
}

/// A `key_value` row that a `#process` callback writes in PHP format when
/// it is missing (`if (!$store->has($name)) { $store->set($name, $value);
/// }`, `EntityAutocomplete::processEntityAutocomplete()`): the callbacks
/// are synchronous, the builder writes the rows after the element walk.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyValueWrite {
    /// The collection (`entity_autocomplete`).
    pub collection: String,
    /// The key.
    pub name: String,
    /// The value (stored with PHP `serialize()`).
    pub value: Value,
}

impl std::fmt::Debug for FormContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormContext")
            .field("uid", &self.uid)
            .field("request", &self.request)
            .finish_non_exhaustive()
    }
}

impl FormContext {
    /// A context with the core form elements, an anonymous user, a memory
    /// messenger and no cache.
    pub fn new(request: FormRequest) -> Self {
        let mut info = ElementInfoManager::with_core();
        crate::element_info::register(&mut info);
        Self {
            element_info: Arc::new(info),
            callbacks: Arc::new(FormCallbacks::with_core()),
            request,
            uid: 0,
            csrf: None,
            messenger: Arc::new(MemoryMessenger::default()),
            cache: None,
            weight_select_max: 100,
            hooks: None,
            theme_chain: Vec::new(),
            url: None,
            services: Arc::new(()),
            key_value_conn: None,
        }
    }

    /// `$user->isAuthenticated()`.
    pub fn authenticated(&self) -> bool {
        self.uid > 0
    }
}

/// The mutable part of a build that `#process` callbacks see.
#[derive(Debug)]
pub struct BuildContext {
    /// `Html::getUniqueId()` state.
    pub ids: HtmlIds,
    /// Element info.
    pub element_info: Arc<ElementInfoManager>,
    /// `system.site:weight_select_max`.
    pub weight_select_max: i64,
    /// The `#array_parents` of every processed element whose `#groups` is the
    /// form state's groups (PHP reference): set after the build.
    pub group_refs: Vec<Vec<ArrayKey>>,
    /// `MachineName::processMachineName()` reads its source element in the
    /// complete form and appends the live preview to it (PHP:
    /// `NestedArray::setValue()` on `$form_state->getCompleteForm()`): the
    /// machine name element's and the source's `#array_parents`, finished
    /// after the build.
    pub machine_names: Vec<(Vec<ArrayKey>, Vec<ArrayKey>)>,
    /// The request (`#ajax` URLs: `Url::fromRoute('<current>')` and the
    /// current query).
    pub request: FormRequest,
    /// The URL generator of the request ([`FormContext::url`]): routed URLs
    /// of `#process` callbacks with the outbound path processors (the
    /// language prefix).
    pub url: BuildUrl,
    /// The `key_value` rows the `#process` callbacks of this build ask for,
    /// written after the element walk ([`FormContext::key_value_conn`]).
    pub key_value_writes: Vec<KeyValueWrite>,
}

/// [`FormContext::url`] in a [`BuildContext`].
#[derive(Clone, Default)]
pub struct BuildUrl(pub Option<UrlFn>);

impl BuildUrl {
    /// The URL as a string, `None` without a generator or for a route that
    /// does not exist.
    #[must_use]
    pub fn generate(&self, url: &rupal_routing::Url) -> Option<String> {
        self.0.as_ref().and_then(|f| f(url))
    }
}

impl std::fmt::Debug for BuildUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "BuildUrl(Some)"
        } else {
            "BuildUrl(None)"
        })
    }
}

/// The form builder of one request (`form_builder`).
#[derive(Debug)]
pub struct FormBuilder {
    /// Services.
    pub ctx: FormContext,
    /// Build state (HTML IDs).
    pub build: BuildContext,
}

/// The result of [`FormBuilder::build_form`].
#[derive(Debug)]
pub enum BuildResult {
    /// The (processed) form to render.
    Form(PhpArray),
    /// `EnforcedResponseException`: a redirect or a handler's response.
    Response(FormResponse),
}

/// The result of [`FormBuilder::build_form_ajax`].
#[derive(Debug)]
pub enum AjaxBuildResult {
    /// Not an AJAX submission of this form.
    Build(BuildResult),
    /// `FormAjaxException`: the processed form of an AJAX form request
    /// (`?ajax_form=1`), with `#build_id_old` from the request; the form
    /// state is the one given to [`FormBuilder::build_form_ajax`].
    Ajax(PhpArray),
}

impl FormBuilder {
    /// A builder for one request.
    pub fn new(ctx: FormContext) -> Self {
        let mut ids = HtmlIds::new();
        // AjaxResponseSubscriber::onRequest(): Html::setIsAjax().
        ids.set_is_ajax(crate::ajax::is_ajax_request(&ctx.request));
        let build = BuildContext {
            ids,
            request: ctx.request.clone(),
            element_info: ctx.element_info.clone(),
            weight_select_max: ctx.weight_select_max,
            group_refs: Vec::new(),
            machine_names: Vec::new(),
            url: BuildUrl(ctx.url.clone()),
            key_value_writes: Vec::new(),
        };
        Self { ctx, build }
    }

    fn init_form_id(&self, form: &dyn FormInterface, state: &mut FormState) -> String {
        if let Some(base) = form.base_form_id() {
            set(&mut state.build_info, "base_form_id", Value::str(&base));
        }
        form.form_id()
    }

    /// `getForm($form_arg, ...$args)`.
    pub async fn get_form(
        &mut self,
        form: &dyn FormInterface,
        args: Vec<Value>,
    ) -> Result<BuildResult> {
        let mut state = FormState::new();
        let mut a = PhpArray::new();
        for v in args {
            a.push(v);
        }
        set(&mut state.build_info, "args", Value::Array(a));
        self.build_form(form, &mut state).await
    }

    /// `buildForm($form_arg, $form_state)`. An AJAX submission of the form
    /// (`FormAjaxException`) is an error here: callers that answer AJAX
    /// requests use [`FormBuilder::build_form_ajax`].
    pub async fn build_form(
        &mut self,
        form_obj: &dyn FormInterface,
        state: &mut FormState,
    ) -> Result<BuildResult> {
        match self.build_form_ajax(form_obj, state).await? {
            AjaxBuildResult::Build(b) => Ok(b),
            AjaxBuildResult::Ajax(_) => Err(FormError::NotImplemented(format!(
                "the #ajax callbacks of form {}",
                php::str_of(&state.build_info, "form_id")
            ))),
        }
    }

    /// `buildForm()` with the `FormAjaxException` of an AJAX form request as
    /// a result.
    pub async fn build_form_ajax(
        &mut self,
        form_obj: &dyn FormInterface,
        state: &mut FormState,
    ) -> Result<AjaxBuildResult> {
        let form_id = self.init_form_id(form_obj, state);
        state.request_method = self.ctx.request.method.clone();
        if state.input.is_none() {
            state.input = Some(if state.is_method_type("get") {
                self.ctx.request.query.clone()
            } else {
                self.ctx.request.post.clone()
            });
        }
        let input = state.input.clone().unwrap_or_default();
        let check_cache = get(&input, "form_id").is_some_and(|v| to_str(v) == form_id)
            && php::truthy(&input, "form_build_id");
        let mut form = None;
        if check_cache && let Some(cache) = self.ctx.cache.clone() {
            form = cache
                .get(&php::str_of(&input, "form_build_id"), state, &self.ctx)
                .await?;
        }
        let mut form = match form {
            Some(f) => f,
            None => {
                let before = check_cache.then(|| state.clone());
                let mut f = self.retrieve_form(&form_id, form_obj, state).await?;
                self.prepare_form(&form_id, form_obj, &mut f, state).await?;
                if let Some(mut before) = before {
                    let cacheable = state.cacheable_array();
                    let always = state.always_process;
                    before.restore_cacheable(&cacheable);
                    before.always_process = always;
                    *state = before;
                }
                f
            }
        };
        let ajax_form_request = crate::ajax::is_ajax_form_request(&self.ctx.request);
        if ajax_form_request {
            state.no_redirect = true;
        }
        let response = self
            .process_form(&form_id, form_obj, &mut form, state)
            .await?;
        let request_form_id = get(&self.ctx.request.query, "form_id")
            .or_else(|| get(&self.ctx.request.post, "form_id"))
            .map(to_str);
        if ajax_form_request && request_form_id.is_none() {
            // BrokenPostRequestException (a body over post_max_size).
            return Err(FormError::NotImplemented(
                "AJAX form request without form_id (BrokenPostRequestException)".into(),
            ));
        }
        if ajax_form_request && state.process_input && request_form_id.as_deref() == Some(&form_id)
        {
            // FormAjaxException: FormAjaxSubscriber::onException() sets the
            // build ID of the request as the old one.
            let old = get(&self.ctx.request.post, "form_build_id")
                .cloned()
                .unwrap_or(Value::Null);
            set(&mut form, "#build_id_old", old);
            return Ok(AjaxBuildResult::Ajax(form));
        }
        if let Some(r) = response {
            return Ok(AjaxBuildResult::Build(BuildResult::Response(r)));
        }
        Ok(AjaxBuildResult::Build(BuildResult::Form(form)))
    }

    /// `submitForm($form_arg, $form_state)`: a programmatic submission with
    /// `$form_state->getValues()` as input.
    pub async fn submit_form(
        &mut self,
        form_obj: &dyn FormInterface,
        state: &mut FormState,
    ) -> Result<()> {
        state.input = Some(state.values.clone());
        state.programmed = true;
        let form_id = self.init_form_id(form_obj, state);
        let mut form = self.retrieve_form(&form_id, form_obj, state).await?;
        state.submitted = true;
        state.must_validate = true;
        state.clear_errors();
        self.prepare_form(&form_id, form_obj, &mut form, state)
            .await?;
        self.process_form(&form_id, form_obj, &mut form, state)
            .await?;
        Ok(())
    }

    /// `retrieveForm()`.
    async fn retrieve_form(
        &self,
        form_id: &str,
        form_obj: &dyn FormInterface,
        state: &mut FormState,
    ) -> Result<PhpArray> {
        set(&mut state.build_info, "form_id", Value::str(form_id));
        let mut form = PhpArray::new();
        let mut attrs = PhpArray::new();
        let mut class = PhpArray::new();
        class.push(Value::str(&html::get_class(form_id)));
        if let Some(base) = get(&state.build_info, "base_form_id") {
            class.push(Value::str(&html::get_class(&to_str(base))));
        }
        attrs.insert("class", Value::Array(class));
        form.insert("#attributes", Value::Array(attrs));
        let mut form = form_obj.build_form(form, state, &self.ctx).await?;
        set(&mut form, "#form_id", Value::str(form_id));
        Ok(form)
    }

    /// `prepareForm()`.
    pub async fn prepare_form(
        &mut self,
        form_id: &str,
        form_obj: &dyn FormInterface,
        form: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<()> {
        set(form, "#type", Value::str("form"));
        if !isset(form, "#action") {
            let mut lb = PhpArray::new();
            lb.push(Value::str(RENDER_FORM_ACTION));
            lb.push(Value::Array(PhpArray::new()));
            let mut ph = PhpArray::new();
            ph.insert("#lazy_builder", Value::Array(lb));
            let attached = php::arr_mut(form, "#attached");
            php::arr_mut(attached, "placeholders")
                .insert(FORM_ACTION_PLACEHOLDER, Value::Array(ph));
            set(form, "#action", Value::str(FORM_ACTION_PLACEHOLDER));
        }
        if state.is_method_type("get") && !isset(form, "#method") {
            set(form, "#method", Value::str("get"));
        }
        if get(form, "#method").is_some_and(|m| to_str(m) == "get") {
            php::set_default(form, "#token", Value::Bool(false));
        }
        if !isset(form, "#build_id") {
            set(
                form,
                "#build_id",
                Value::str(&format!("form-{}", crypt::random_bytes_base64(32))),
            );
        }
        let build_id = get(form, "#build_id").cloned().unwrap_or(Value::Null);
        let mut fbi = PhpArray::new();
        fbi.insert("#type", Value::str("hidden"));
        fbi.insert("#value", build_id.clone());
        fbi.insert("#id", build_id);
        fbi.insert("#name", Value::str("form_build_id"));
        fbi.insert("#parents", php::list(&["form_build_id"]));
        let mut a = PhpArray::new();
        a.insert("autocomplete", Value::str("off"));
        fbi.insert("#attributes", Value::Array(a));
        set(form, "form_build_id", Value::Array(fbi));

        if state.programmed || get(form, "#token") == Some(&Value::Bool(false)) {
            php::unset(form, "#token");
        } else {
            push_cache(form, "contexts", "user.roles:authenticated");
            if self.ctx.authenticated() {
                let placeholder = format!(
                    "form_token_placeholder_{}",
                    crypt::hash_base64(form_id.as_bytes())
                );
                set(form, "#token", Value::str(&placeholder));
                let mut t = PhpArray::new();
                t.insert(
                    "#id",
                    Value::str(
                        &self
                            .build
                            .ids
                            .get_unique_id(&format!("edit-{form_id}-form-token")),
                    ),
                );
                t.insert("#type", Value::str("token"));
                t.insert("#default_value", Value::str(&placeholder));
                t.insert("#parents", php::list(&["form_token"]));
                let mut lb = PhpArray::new();
                lb.push(Value::str(RENDER_FORM_TOKEN));
                lb.push(php::list(&[placeholder.as_str()]));
                let mut ph = PhpArray::new();
                ph.insert("#lazy_builder", Value::Array(lb));
                let mut phs = PhpArray::new();
                phs.insert(ArrayKey::str(&placeholder), Value::Array(ph));
                let mut att = PhpArray::new();
                att.insert("placeholders", Value::Array(phs));
                t.insert("#attached", Value::Array(att));
                let form_max_age = php::arr(form, "#cache").contains_key("max-age");
                if !form_max_age {
                    let mut c = PhpArray::new();
                    c.insert("max-age", Value::Int(0));
                    t.insert("#cache", Value::Array(c));
                }
                set(form, "form_token", Value::Array(t));
            }
        }
        let mut fid = PhpArray::new();
        fid.insert("#type", Value::str("hidden"));
        fid.insert("#value", Value::str(form_id));
        fid.insert(
            "#id",
            Value::str(&self.build.ids.get_unique_id(&format!("edit-{form_id}"))),
        );
        fid.insert("#parents", php::list(&["form_id"]));
        set(form, "form_id", Value::Array(fid));
        if !isset(form, "#id") {
            set(
                form,
                "#id",
                Value::str(&self.build.ids.get_unique_id(form_id)),
            );
            php::arr_mut(form, "#attributes")
                .insert("data-drupal-selector", Value::str(&html::get_id(form_id)));
        }
        let info = self.ctx.element_info.get_info("form");
        add_defaults(form, &info);
        php::set_default(form, "#tree", Value::Bool(false));
        php::set_default(form, "#parents", Value::Array(PhpArray::new()));
        php::push(form, "#validate", Value::str("::validateForm"));
        php::push(form, "#submit", Value::str("::submitForm"));
        if !isset(form, "#theme") {
            let mut themes = vec![form_id.to_owned()];
            if let Some(b) = get(&state.build_info, "base_form_id") {
                themes.push(to_str(b));
            }
            set(form, "#theme", php::list(&themes));
        }
        push_cache(form, "tags", "CACHE_MISS_IF_UNCACHEABLE_HTTP_METHOD:form");
        let mut hooks = vec!["form".to_owned()];
        if let Some(b) = get(&state.build_info, "base_form_id") {
            hooks.push(format!("form_{}", to_str(b)));
        }
        hooks.push(format!("form_{form_id}"));
        // moduleHandler->alter($hooks, ...), then themeManager->alter().
        crate::alter::invoke_form_alters(
            &hooks,
            &mut crate::alter::FormAlterArgs {
                form,
                state,
                form_id,
                form_object: form_obj,
                ctx: &self.ctx,
            },
        );
        form_obj.after_alter(form, state, &self.ctx).await
    }

    /// `processForm()`: returns the response of a submission.
    pub async fn process_form(
        &mut self,
        form_id: &str,
        form_obj: &dyn FormInterface,
        form: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<Option<FormResponse>> {
        state.values = PhpArray::new();
        if state.is_method_type("get") && state.always_process {
            let mut input = state.input.clone().unwrap_or_default();
            php::set_default(
                &mut input,
                "form_build_id",
                get(form, "#build_id").cloned().unwrap_or(Value::Null),
            );
            php::set_default(&mut input, "form_id", Value::str(form_id));
            state.input = Some(input);
        }
        let unprocessed = form.clone();
        *form = self
            .do_build_form(form_id, std::mem::take(form), state)
            .await?;
        if state.process_input {
            if state.programmed && state.triggering_element.is_none() && state.buttons.len() == 1 {
                state.triggering_element = state.buttons.first().cloned();
            }
            self.validate_form(form_id, form_obj, form, state).await?;
            if !state.rebuild && !state.any_errors {
                let response = self.do_submit_form(form_obj, form, state).await?;
                if state.is_cached()
                    && let Some(cache) = &self.ctx.cache
                {
                    cache.delete(&php::str_of(form, "#build_id")).await?;
                }
                if response.is_some() {
                    return Ok(response);
                }
            }
            if state.programmed {
                return Ok(None);
            }
            if (state.rebuild || !state.executed) && !state.any_errors {
                state.rebuild = true;
                *form = self
                    .rebuild_form(form_id, form_obj, state, Some(form))
                    .await?;
                return Ok(None);
            }
        }
        if !state.rebuild
            && state.is_cached()
            && let Some(cache) = &self.ctx.cache
        {
            cache
                .set(
                    &php::str_of(form, "#build_id"),
                    &unprocessed,
                    state,
                    &self.ctx,
                )
                .await?;
        }
        Ok(None)
    }

    /// `rebuildForm()`.
    pub async fn rebuild_form(
        &mut self,
        form_id: &str,
        form_obj: &dyn FormInterface,
        state: &mut FormState,
        old_form: Option<&PhpArray>,
    ) -> Result<PhpArray> {
        let mut form = self.retrieve_form(form_id, form_obj, state).await?;
        if state.is_method_type("POST") {
            state.set_cached(true)?;
        }
        if !state.any_errors {
            self.build.ids.reset_seen_ids();
        }
        let copy_build_id = php::arr(&state.rebuild_info, "copy");
        let old_build_id = old_form.and_then(|f| get(f, "#build_id")).cloned();
        if let (Some(id), true) = (&old_build_id, truthy(&copy_build_id, "#build_id")) {
            set(&mut form, "#build_id", id.clone());
        } else {
            if let Some(id) = &old_build_id {
                set(&mut form, "#build_id_old", id.clone());
            }
            set(
                &mut form,
                "#build_id",
                Value::str(&format!("form-{}", crypt::random_bytes_base64(32))),
            );
        }
        if let Some(action) = old_form.and_then(|f| get(f, "#action"))
            && truthy(&copy_build_id, "#action")
        {
            set(&mut form, "#action", action.clone());
        }
        self.prepare_form(form_id, form_obj, &mut form, state)
            .await?;
        state.groups = PhpArray::new();
        let unprocessed = form.clone();
        let form = self.do_build_form(form_id, form, state).await?;
        if state.is_cached()
            && let Some(cache) = &self.ctx.cache
        {
            cache
                .set(
                    &php::str_of(&form, "#build_id"),
                    &unprocessed,
                    state,
                    &self.ctx,
                )
                .await?;
        }
        Ok(form)
    }

    /// `doBuildForm()` for the whole form, then the `#groups` references.
    pub async fn do_build_form(
        &mut self,
        form_id: &str,
        form: PhpArray,
        state: &mut FormState,
    ) -> Result<PhpArray> {
        self.build.group_refs.clear();
        // The CSRF check of a submitted form (async) happens before the
        // synchronous element walk.
        let mut token_ok = true;
        let input = state.input.clone().unwrap_or_default();
        let submitted_here = state.programmed
            || (!input.is_empty() && get(&input, "form_id").is_some_and(|v| to_str(v) == form_id));
        if submitted_here && let Some(token) = get(&form, "#token") {
            let given = php::str_of(&input, "form_token");
            token_ok = !php_empty(&Value::str(&given))
                && match &self.ctx.csrf {
                    Some(c) => {
                        c.generator
                            .validate(c.session.as_ref(), &given, &to_str(token))
                            .await?
                    }
                    None => false,
                };
        }
        self.build.machine_names.clear();
        self.build.key_value_writes.clear();
        let mut form = self.build_element(form_id, form, state, token_ok)?;
        let writes = std::mem::take(&mut self.build.key_value_writes);
        if let Some(conn) = &self.ctx.key_value_conn {
            for w in writes {
                rupal_keyvalue::set_php_if_missing(conn, &w.collection, &w.name, &w.value).await?;
            }
        }
        for (path, source) in std::mem::take(&mut self.build.machine_names) {
            finish_machine_name(&mut form, &path, &source);
            // MachineName::processMachineName(): the CSRF token of the
            // replace pattern and the drupalSettings of the element.
            let pattern = element_at_mut(&mut form, &path)
                .map(|el| php::str_of(&php::arr(el, "#machine_name"), "replace_pattern"))
                .unwrap_or_default();
            let token = match &self.ctx.csrf {
                Some(c) => Some(c.generator.get(c.session.as_ref(), &pattern).await?),
                None => None,
            };
            let source_id = element_at_mut(&mut form, &source).map(|s| php::str_of(s, "#id"));
            if let (Some(source_id), Some(el)) = (source_id, element_at_mut(&mut form, &path)) {
                machine_name_settings(el, &source_id, token);
            }
        }
        // PHP keeps references to the group members: the copies taken in
        // processGroup() become the final elements (by `#array_parents`).
        let mut groups = state.groups.clone();
        for (_, group) in groups.iter_mut() {
            if let Value::Array(group) = group {
                for (k, member) in group.iter_mut() {
                    if !php::is_child_key(k) {
                        continue;
                    }
                    if let Value::Array(m) = member {
                        let path: Vec<ArrayKey> = php::arr(m, "#array_parents")
                            .iter()
                            .map(|(_, v)| php::value_key(v))
                            .collect();
                        if let Some(el) = element_at_mut(&mut form, &path) {
                            let mut fresh = el.clone();
                            fresh.remove("#groups");
                            *m = fresh;
                        }
                    }
                }
            }
        }
        state.groups = groups;
        let refs = std::mem::take(&mut self.build.group_refs);
        for path in refs {
            if let Some(el) = element_at_mut(&mut form, &path) {
                el.insert("#groups", Value::Array(state.groups.clone()));
            }
        }
        Ok(form)
    }

    fn build_element(
        &mut self,
        form_id: &str,
        mut element: PhpArray,
        state: &mut FormState,
        token_ok: bool,
    ) -> Result<PhpArray> {
        set(&mut element, "#processed", Value::Bool(false));
        if let Some(t) = get(&element, "#type").map(to_str)
            && !truthy(&element, "#defaults_loaded")
        {
            let info = self.ctx.element_info.get_info(&t);
            if info.len() > 1 {
                add_defaults(&mut element, &info);
                set(&mut element, "#defaults_loaded", Value::Bool(true));
            }
        }
        php::set_default(&mut element, "#required", Value::Bool(false));
        php::set_default(&mut element, "#attributes", Value::Array(PhpArray::new()));
        php::set_default(&mut element, "#title_display", Value::str("before"));
        php::set_default(&mut element, "#description_display", Value::str("after"));
        php::set_default(&mut element, "#errors", Value::Null);
        let is_form = php::str_of(&element, "#type") == "form";
        if is_form {
            let input = state.input.clone().unwrap_or_default();
            if state.programmed
                || (!input.is_empty()
                    && get(&input, "form_id").is_some_and(|v| to_str(v) == form_id))
            {
                state.process_input = true;
                if isset(&element, "#token") && !token_ok {
                    self.set_invalid_token_error(state)?;
                    state.invalid_token = true;
                    state.input = Some(PhpArray::new());
                }
            } else {
                state.process_input = false;
            }
            set(
                &mut element,
                "#array_parents",
                Value::Array(PhpArray::new()),
            );
        }
        if !isset(&element, "#id") {
            let unprocessed = format!(
                "edit-{}",
                php::parents(&element)
                    .iter()
                    .map(php::key_str)
                    .collect::<Vec<_>>()
                    .join("-")
            );
            let id = self.build.ids.get_unique_id(&unprocessed);
            set(&mut element, "#id", Value::str(&id));
            let sel = html::get_id(&unprocessed);
            php::arr_mut(&mut element, "#attributes")
                .insert("data-drupal-selector", Value::str(&sel));
            php::arr_mut(&mut element, "#wrapper_attributes")
                .insert("data-drupal-wrapper-selector", Value::str(&sel));
        } else {
            let sel = html::get_id(&php::str_of(&element, "#id"));
            php::arr_mut(&mut element, "#attributes")
                .insert("data-drupal-selector", Value::str(&sel));
            php::arr_mut(&mut element, "#wrapper_attributes")
                .insert("data-drupal-wrapper-selector", Value::str(&sel));
        }
        if truthy(&element, "#description") {
            let id = php::str_of(&element, "#id");
            php::arr_mut(&mut element, "#attributes").insert(
                "aria-describedby",
                Value::str(&format!("{id}--description")),
            );
        }
        if truthy(&element, "#input") {
            self.handle_input_element(&mut element, state)?;
        }
        if isset(&element, "#process") && !truthy(&element, "#processed") {
            let callbacks: Vec<Value> = php::arr(&element, "#process")
                .iter()
                .map(|(_, v)| v.clone())
                .collect();
            for cb in callbacks {
                let name = callback_name(&cb)
                    .ok_or_else(|| FormError::UnknownCallback(format!("{cb:?}")))?;
                let f = self.ctx.callbacks.get_process(&name)?;
                element = f(element, state, &mut self.build)?;
            }
            set(&mut element, "#processed", Value::Bool(true));
        }
        // FormHelper::processStates() (PHP: in the renderer).
        if isset(&element, "#states") {
            // Renderer::doRender() runs FormHelper::processStates() after the
            // #pre_render callbacks: the attribute comes after theirs.
            let name = crate::entity_elements::PROCESS_STATES;
            let has = php::arr(&element, "#pre_render")
                .iter()
                .any(|(_, v)| to_str(v) == name);
            if !has {
                php::push(&mut element, "#pre_render", Value::str(name));
            }
        }
        set(&mut element, "#sorted", Value::Bool(true));
        let mut inherited_access: Option<Value> = None;
        if let Some(access) = get(&element, "#access") {
            let denied = match access {
                Value::Bool(false) => true,
                other => {
                    rupal_render::AccessResult::from_value(other).is_some_and(|r| !r.is_allowed())
                }
            };
            if denied {
                inherited_access = Some(access.clone());
            }
        }
        let tree = get(&element, "#tree")
            .cloned()
            .unwrap_or(Value::Bool(false));
        let my_parents = php::arr(&element, "#parents");
        let array_parents = php::arr(&element, "#array_parents");
        let mut count: i64 = 0;
        for key in children(&element, false) {
            let Some(Value::Array(mut child)) = element.get(key.clone()).cloned() else {
                continue;
            };
            if let Some(t) = get(&child, "#type").map(to_str)
                && !truthy(&child, "#defaults_loaded")
            {
                let info = self.ctx.element_info.get_info(&t);
                if info.len() > 1 {
                    add_defaults(&mut child, &info);
                    set(&mut child, "#defaults_loaded", Value::Bool(true));
                }
            }
            if !isset(&child, "#tree") {
                set(&mut child, "#tree", tree.clone());
            }
            if let Some(a) = &inherited_access {
                set(&mut child, "#access", a.clone());
            }
            for prop in ["#disabled", "#allow_focus"] {
                if isset(&element, prop) && !isset(&child, prop) {
                    set(
                        &mut child,
                        prop,
                        get(&element, prop).cloned().unwrap_or(Value::Null),
                    );
                }
            }
            if !isset(&child, "#parents") {
                let p = if truthy(&child, "#tree") && !php_empty(&tree) {
                    let mut p = my_parents.clone();
                    p.push(php::key_value(&key));
                    p
                } else {
                    let mut p = PhpArray::new();
                    p.push(php::key_value(&key));
                    p
                };
                set(&mut child, "#parents", Value::Array(p));
            }
            let mut ap = array_parents.clone();
            ap.push(php::key_value(&key));
            set(&mut child, "#array_parents", Value::Array(ap));
            if !isset(&child, "#weight") {
                set(&mut child, "#weight", php::weight_value(count));
            } else {
                php::unset(&mut element, "#sorted");
            }
            let child = self.build_element(form_id, child, state, token_ok)?;
            element.insert(key, Value::Array(child));
            count += 1;
        }
        if isset(&element, "#after_build") && !isset(&element, "#after_build_done") {
            let callbacks: Vec<Value> = php::arr(&element, "#after_build")
                .iter()
                .map(|(_, v)| v.clone())
                .collect();
            for cb in callbacks {
                let name = callback_name(&cb)
                    .ok_or_else(|| FormError::UnknownCallback(format!("{cb:?}")))?;
                let f = self.ctx.callbacks.get_process(&name)?;
                element = f(element, state, &mut self.build)?;
            }
            set(&mut element, "#after_build_done", Value::Bool(true));
        }
        if php::str_of(&element, "#type") == "file" {
            state.has_file_element = true;
        }
        if is_form {
            if state.has_file_element {
                php::arr_mut(&mut element, "#attributes")
                    .insert("enctype", Value::str("multipart/form-data"));
            }
            let action = php::str_of(&element, "#action");
            let attached = php::arr_mut(&mut element, "#attached");
            let settings = php::arr_mut(attached, "drupalSettings");
            php::arr_mut(settings, "ajaxTrustedUrl")
                .insert(ArrayKey::php(action.as_bytes()), Value::Bool(true));
            if !state.programmed && state.triggering_element.is_none() && !state.buttons.is_empty()
            {
                state.triggering_element = state.buttons.first().cloned();
            }
            if let Some(te) = state.triggering_element.clone() {
                if isset(&te, "#validate") {
                    state.validate_handlers = php::arr(&te, "#validate")
                        .iter()
                        .map(|(_, v)| v.clone())
                        .collect();
                }
                if isset(&te, "#submit") {
                    state.submit_handlers = php::arr(&te, "#submit")
                        .iter()
                        .map(|(_, v)| v.clone())
                        .collect();
                }
                if truthy(&te, "#executes_submit_callback") {
                    state.submitted = true;
                }
                if truthy(&te, "#is_button") {
                    let name = php::str_of(&te, "#name");
                    state.set_value(&name, get(&te, "#value").cloned().unwrap_or(Value::Null));
                }
            }
        }
        Ok(element)
    }

    fn handle_input_element(
        &mut self,
        element: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<()> {
        if !isset(element, "#name") {
            let mut p = php::parents(element);
            let first = if p.is_empty() {
                ArrayKey::Int(0)
            } else {
                p.remove(0)
            };
            let mut name = php::key_str(&first);
            if php::str_of(element, "#type") == "file" {
                name = format!("files[{name}]");
            } else if !p.is_empty() {
                name.push_str(&format!("[{}]", implode_parents(&p)));
            }
            set(element, "#name", Value::str(&name));
        }
        if truthy(element, "#disabled") {
            let (k, v) = if truthy(element, "#allow_focus") {
                ("readonly", "readonly")
            } else {
                ("disabled", "disabled")
            };
            php::arr_mut(element, "#attributes").insert(k, Value::str(v));
        }
        let t = php::str_of(element, "#type");
        let accessible = match get(element, "#access") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(other) => {
                rupal_render::AccessResult::from_value(other).is_some_and(|r| r.is_allowed())
            }
        };
        let process_input = !truthy(element, "#disabled")
            && t != "item"
            && t != "value"
            && ((state.programmed && state.programmed_bypass_access_check)
                || (state.process_input && accessible));
        let has_value = element.contains_key("#value");
        if !has_value {
            let cb_name = get(element, "#value_callback")
                .and_then(callback_name)
                .unwrap_or_else(|| {
                    "Drupal\\Core\\Render\\Element\\FormElementBase::valueCallback".into()
                });
            let cb = self.ctx.callbacks.get_value(&cb_name)?;
            if process_input {
                let parents = php::parents(element);
                let mut input = state.input_at(&parents);
                if input.is_none() && !state.rebuild && !state.programmed {
                    state.set_input_at(&parents, Value::Null);
                    input = Some(Value::Null);
                }
                if let Some(input) = input {
                    let safe = elements::is_safe_value_callback(&cb_name);
                    let mut input = Some(input);
                    if !state.invalid_token || safe {
                        if let Some(v) = cb(
                            element,
                            &Input::Value(input.clone().unwrap_or(Value::Null)),
                            state,
                        ) {
                            set(element, "#value", v);
                        }
                    } else {
                        input = None;
                    }
                    if !isset(element, "#value")
                        && let Some(i) = input
                        && !matches!(i, Value::Null)
                    {
                        set(element, "#value", i);
                    }
                }
                if isset(element, "#value") || truthy(element, "#required") {
                    set(element, "#needs_validation", Value::Bool(true));
                }
            }
            if !isset(element, "#value") {
                match cb(element, &Input::None, state) {
                    Some(v) if !matches!(v, Value::Null) => set(element, "#value", v),
                    _ => {
                        if !truthy(element, "#has_garbage_value") {
                            let d = get(element, "#default_value")
                                .filter(|v| !matches!(v, Value::Null))
                                .cloned()
                                .unwrap_or(Value::str(""));
                            set(element, "#value", d);
                        }
                    }
                }
            }
        }
        if process_input {
            let input = state.input.clone().unwrap_or_default();
            let name = php::str_of(element, "#name");
            let value = get(element, "#value").cloned().unwrap_or(Value::Null);
            let scripted = php::truthy(&input, "_triggering_element_name")
                && php::str_of(&input, "_triggering_element_name") == name
                && (!php::truthy(&input, "_triggering_element_value")
                    || php::loose_eq(
                        get(&input, "_triggering_element_value").unwrap_or(&Value::Null),
                        &value,
                    ));
            if scripted {
                state.triggering_element = Some(element.clone());
            }
            if truthy(element, "#is_button") {
                state.buttons.push(element.clone());
                let clicked = match get(&input, &name) {
                    // ViewUI::formButtonWasClicked(): a button with
                    // `#values` matches any of its labels (strict).
                    Some(v)
                        if matches!(get(element, "#values"), Some(Value::Array(values))
                            if values.iter().any(|(_, l)| to_str(l) == to_str(v))) =>
                    {
                        true
                    }
                    Some(v) if !matches!(v, Value::Null) => {
                        php::loose_eq(v, &Value::str(&html::decode_entities(&to_str(&value))))
                    }
                    _ => {
                        truthy(element, "#has_garbage_value")
                            && !matches!(value, Value::Null)
                            && !to_str(&value).is_empty()
                    }
                };
                if clicked && state.triggering_element.is_none() {
                    state.triggering_element = Some(element.clone());
                }
            }
        }
        let parents = php::parents(element);
        if !state.value_key_exists(&parents) {
            let v = get(element, "#value").cloned().unwrap_or(Value::Null);
            state.set_value_for_element(element, v);
        }
        Ok(())
    }

    fn set_invalid_token_error(&self, state: &mut FormState) -> Result<()> {
        state.set_error_by_name(
            "form_token",
            php::t("The form has become outdated. Press the back button, copy any unsaved work in the form, and then reload the page.", &[]),
        )
    }

    // -----------------------------------------------------------------------
    // FormValidator
    // -----------------------------------------------------------------------

    /// `FormValidator::validateForm()`.
    pub async fn validate_form(
        &mut self,
        form_id: &str,
        form_obj: &dyn FormInterface,
        form: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<()> {
        if state.must_validate {
            state.validation_complete = false;
        }
        if state.validation_complete {
            return Ok(());
        }
        if let Some(token) = get(form, "#token").cloned() {
            let given = state
                .get_value("form_token")
                .map(to_str)
                .unwrap_or_default();
            let ok = match &self.ctx.csrf {
                Some(c) => {
                    c.generator
                        .validate(c.session.as_ref(), &given, &to_str(&token))
                        .await?
                }
                None => false,
            };
            if !ok || state.invalid_token {
                self.set_invalid_token_error(state)?;
                self.finalize_validation(form, state);
                return Ok(());
            }
        }
        self.do_validate_form(form, state, Some(form_id), form_obj)
            .await?;
        self.finalize_validation(form, state);
        self.handle_errors_with_limited_validation(state);
        Ok(())
    }

    fn handle_errors_with_limited_validation(&self, state: &mut FormState) {
        let Some(te) = state.triggering_element.clone() else {
            return;
        };
        let Some(Value::Array(sections)) = get(&te, "#limit_validation_errors").cloned() else {
            return;
        };
        let mut values = Value::Array(PhpArray::new());
        let current = Value::Array(state.values.clone());
        for (_, section) in sections.iter() {
            let keys: Vec<ArrayKey> = match section {
                Value::Array(s) => s.iter().map(|(_, v)| php::value_key(v)).collect(),
                _ => continue,
            };
            if rupal_component::nested_array::key_exists(&current, &keys) {
                let v = rupal_component::nested_array::get_value(&current, &keys)
                    .cloned()
                    .unwrap_or(Value::Null);
                let _ = rupal_component::nested_array::set_value(&mut values, &keys, v, false);
            }
        }
        if truthy(&te, "#is_button") {
            let button_value = get(&te, "#value").cloned().unwrap_or(Value::Null);
            let parents = php::parents(&te);
            if !rupal_component::nested_array::key_exists(&values, &parents)
                && rupal_component::nested_array::get_value(&current, &parents)
                    == Some(&button_value)
            {
                let _ = rupal_component::nested_array::set_value(
                    &mut values,
                    &parents,
                    button_value.clone(),
                    false,
                );
            }
            let name = php::str_of(&te, "#name");
            if let Value::Array(v) = &mut values
                && !isset(v, &name)
                && state.get_value(&name) == Some(&button_value)
            {
                set(v, &name, button_value);
            }
        }
        if let Value::Array(v) = values {
            state.values = v;
        }
    }

    fn finalize_validation(&self, form: &mut PhpArray, state: &mut FormState) {
        if !state.errors.is_empty() {
            // FormErrorHandler::handleFormErrors(): displayErrorMessages()
            // of the request's `form_error_handler` (inline_form_errors
            // replaces it), then the errors on the elements.
            crate::error_handler::handle(form, state, &self.ctx);
            set_element_errors(form, state);
        }
        state.validation_complete = true;
    }

    fn determine_limit_validation_errors(state: &FormState) -> Option<Vec<Vec<ArrayKey>>> {
        let te = state.triggering_element.as_ref()?;
        match get(te, "#limit_validation_errors") {
            Some(Value::Array(sections)) if !(state.submitted && !isset(te, "#submit")) => Some(
                sections
                    .iter()
                    .map(|(_, s)| match s {
                        Value::Array(s) => s.iter().map(|(_, v)| php::value_key(v)).collect(),
                        _ => Vec::new(),
                    })
                    .collect(),
            ),
            None if !state.submitted => Some(Vec::new()),
            _ => None,
        }
    }

    fn do_validate_form<'a>(
        &'a mut self,
        elements: &'a mut PhpArray,
        state: &'a mut FormState,
        form_id: Option<&'a str>,
        form_obj: &'a dyn FormInterface,
    ) -> futures_boxed::BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            for key in children(elements, true) {
                if let Some(Value::Array(child)) = elements.get_mut(key.clone())
                    && !child.is_empty()
                {
                    let mut c = std::mem::take(child);
                    let parent_title = state
                        .validation_parent_title
                        .replace(get(elements, "#title").cloned().unwrap_or(Value::Null));
                    let r = self.do_validate_form(&mut c, state, None, form_obj).await;
                    state.validation_parent_title = parent_title;
                    r?;
                    elements.insert(key, Value::Array(c));
                }
            }
            if !truthy(elements, "#validated") {
                if isset(elements, "#needs_validation") {
                    self.perform_required_validation(elements, state)?;
                }
                state.limit_validation_errors = Self::determine_limit_validation_errors(state);
                let mut empty = None;
                if isset(elements, "#needs_validation") && truthy(elements, "#required") {
                    let v = get(elements, "#value").cloned().unwrap_or(Value::Null);
                    let is_empty = match &v {
                        Value::Array(a) => a.is_empty(),
                        Value::String(s) => String::from_utf8_lossy(s)
                            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                            .is_empty(),
                        Value::Int(0) | Value::Null => true,
                        Value::Object(_) => to_str(&v).trim().is_empty(),
                        _ => false,
                    };
                    if is_empty {
                        set(elements, "#required_but_empty", Value::Bool(true));
                    }
                    empty = Some(is_empty);
                }
                if form_id.is_some() {
                    self.execute_validate_handlers(elements, state, form_obj)
                        .await?;
                } else if isset(elements, "#element_validate") {
                    let callbacks: Vec<Value> = php::arr(elements, "#element_validate")
                        .iter()
                        .map(|(_, v)| v.clone())
                        .collect();
                    for cb in callbacks {
                        let name = callback_name(&cb)
                            .ok_or_else(|| FormError::UnknownCallback(format!("{cb:?}")))?;
                        let f = self.ctx.callbacks.get_element_validate(&name)?;
                        f(elements, state, &self.ctx)?;
                    }
                }
                if empty == Some(true) {
                    let msg = if let Some(m) = get(elements, "#required_error") {
                        m.clone()
                    } else if let Some(title) = get(elements, "#title") {
                        php::t("@name field is required.", &[("@name", title.clone())])
                    } else {
                        Value::str("")
                    };
                    state.set_error(elements, msg)?;
                }
                set(elements, "#validated", Value::Bool(true));
            }
            state.limit_validation_errors = None;
            Ok(())
        })
    }

    fn perform_required_validation(
        &self,
        elements: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<()> {
        let value = get(elements, "#value").cloned().unwrap_or(Value::Null);
        let first_parent = || {
            php::parents(elements)
                .first()
                .map(php::key_value)
                .unwrap_or(Value::Null)
        };
        let name = if truthy(elements, "#title") {
            get(elements, "#title").cloned().unwrap_or(Value::Null)
        } else {
            first_parent()
        };
        if let Some(max) = get(elements, "#maxlength").filter(|v| !matches!(v, Value::Null)) {
            let len = to_str(&value).chars().count() as i64;
            let max_n = rupal_render::markup::php_number(max) as i64;
            if len > max_n {
                state.set_error(
                    elements,
                    php::t(
                        "@name cannot be longer than %max characters but is currently %length characters long.",
                        &[("@name", name.clone()), ("%max", max.clone()), ("%length", Value::Int(len))],
                    ),
                )?;
            }
        }
        if isset(elements, "#options") && !matches!(value, Value::Null) {
            let t = php::str_of(elements, "#type");
            let options = if t == "select" {
                flatten_options(&php::arr(elements, "#options"))
            } else {
                php::arr(elements, "#options")
            };
            let not_allowed = |state: &mut FormState, el: &PhpArray, choice: Value| {
                state.set_error(
                    el,
                    php::t(
                        "The submitted value %choice in the %name element is not allowed.",
                        &[("%choice", choice), ("%name", name.clone())],
                    ),
                )
            };
            if let Value::Array(a) = &value {
                let vals: Vec<Value> = if t == "checkboxes" || t == "tableselect" {
                    a.iter().map(|(k, _)| php::key_value(k)).collect()
                } else {
                    a.iter().map(|(_, v)| v.clone()).collect()
                };
                for v in vals {
                    if matches!(v, Value::Array(_) | Value::Null) {
                        state.set_error(
                            elements,
                            php::t(
                                "The submitted value type %type in the %name element is not allowed.",
                                &[("%type", Value::str(if matches!(v, Value::Null) { "NULL" } else { "array" })), ("%name", name.clone())],
                            ),
                        )?;
                        continue;
                    }
                    if !options.contains_key(php::value_key(&v)) {
                        not_allowed(state, elements, v)?;
                    }
                }
            } else if t == "select"
                && !truthy(elements, "#multiple")
                && truthy(elements, "#required")
                && !isset(elements, "#default_value")
                && get(elements, "#empty_value") == Some(&value)
            {
                set(elements, "#value", Value::Null);
                state.set_value_for_element(elements, Value::Null);
            } else if !options
                .get(php::value_key(&value))
                .is_some_and(|v| !matches!(v, Value::Null))
            {
                not_allowed(state, elements, value)?;
            }
        }
        Ok(())
    }

    async fn execute_validate_handlers(
        &mut self,
        form: &mut PhpArray,
        state: &mut FormState,
        form_obj: &dyn FormInterface,
    ) -> Result<()> {
        let mut handlers = state.validate_handlers.clone();
        if handlers.is_empty() && isset(form, "#validate") {
            handlers = php::arr(form, "#validate")
                .iter()
                .map(|(_, v)| v.clone())
                .collect();
        }
        self.run_handlers(&handlers, form, state, form_obj).await
    }

    async fn run_handlers(
        &mut self,
        handlers: &[Value],
        form: &mut PhpArray,
        state: &mut FormState,
        form_obj: &dyn FormInterface,
    ) -> Result<()> {
        for h in handlers {
            let name =
                callback_name(h).ok_or_else(|| FormError::UnknownCallback(format!("{h:?}")))?;
            if let Some(method) = name.strip_prefix("::") {
                form_obj.call_method(method, form, state, &self.ctx).await?;
            } else if let Some(f) = self.ctx.callbacks.async_handlers.get(&name).cloned() {
                f(form, state, &self.ctx).await?;
            } else {
                let f = self.ctx.callbacks.get_handler(&name)?;
                f(form, state)?;
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // FormSubmitter
    // -----------------------------------------------------------------------

    async fn do_submit_form(
        &mut self,
        form_obj: &dyn FormInterface,
        form: &mut PhpArray,
        state: &mut FormState,
    ) -> Result<Option<FormResponse>> {
        if !state.submitted {
            return Ok(None);
        }
        let mut handlers = state.submit_handlers.clone();
        if handlers.is_empty() && truthy(form, "#submit") {
            handlers = php::arr(form, "#submit")
                .iter()
                .map(|(_, v)| v.clone())
                .collect();
        }
        self.run_handlers(&handlers, form, state, form_obj).await?;
        state.executed = true;
        if state.response.is_none()
            && let Some(redirect) = self.redirect_form(state)
        {
            state.response = Some(redirect);
        }
        Ok(state.response.clone())
    }

    /// `redirectForm()`: a 303 to the redirect URL (`None` URL: the current
    /// page with its query).
    pub fn redirect_form(&self, state: &FormState) -> Option<FormResponse> {
        let redirect = state.get_redirect()?;
        let url = match redirect {
            Some(url) => self.ctx.url.as_ref().and_then(|f| {
                let mut u = url.clone();
                u.options.insert("absolute", Value::Bool(true));
                f(&u)
            })?,
            // `Url::fromRoute('<current>', [], ['query' => $request->query->all(),
            // 'absolute' => TRUE])`: the scheme and host of `<front>`.
            None => {
                let front = self.ctx.url.as_ref().and_then(|f| {
                    let mut options = PhpArray::new();
                    options.insert("absolute", Value::Bool(true));
                    f(&rupal_routing::Url::from_route(
                        "<front>",
                        PhpArray::new(),
                        options,
                    ))
                });
                match front {
                    Some(front) => current_redirect(&front, &self.ctx.request.request_uri),
                    None => self.ctx.request.request_uri.clone(),
                }
            }
        };
        // RedirectResponseSubscriber::checkRedirectUrl(): the `destination`
        // query replaces the target unless the form ignores it.
        let url = match state.ignore_destination {
            true => url,
            false => {
                let destination = state.destination.clone().or_else(|| {
                    php::get(&self.ctx.request.query, "destination")
                        .filter(|v| !matches!(v, Value::Array(_)))
                        .map(php::to_str)
                });
                match destination {
                    Some(d) if !d.is_empty() && d != "0" => {
                        destination_target(&d, &url).unwrap_or(url)
                    }
                    _ => url,
                }
            }
        };
        Some(FormResponse {
            status: 303,
            content: redirect_body(&url),
            location: Some(url),
            ..Default::default()
        })
    }

    /// `buildFormAction()`: the request URI (`ajax_form` and `_wrapper_format`
    /// removed).
    pub fn build_form_action(&self) -> String {
        let parsed = rupal_component::url_helper::parse(&self.ctx.request.request_uri);
        let mut query = parsed.query.clone();
        query.remove("ajax_form");
        query.remove("_wrapper_format");
        let action = if query.is_empty() {
            parsed.path.clone().unwrap_or_default()
        } else {
            format!(
                "{}?{}",
                parsed.path.clone().unwrap_or_default(),
                rupal_component::url_helper::build_query(&query)
            )
        };
        rupal_component::url_helper::filter_bad_protocol(
            &action,
            &rupal_render::default_filter_protocols(),
        )
    }
}

/// `RedirectResponseSubscriber::getDestinationAsAbsoluteUrl()` with the
/// scheme and host of the form's `target`: a path (`/node/2`) or a legacy
/// internal path (`node/2`) on the site. `None` for an external
/// destination: PHP answers that with a 400 (a `LocalRedirectResponse`
/// refuses it); the form's own target is kept.
fn destination_target(destination: &str, target: &str) -> Option<String> {
    if rupal_component::url_helper::is_external(
        destination,
        &rupal_render::default_filter_protocols(),
    ) {
        return None;
    }
    let start = target.find("://").map_or(0, |i| i + 3);
    let origin = match target[start..].find('/') {
        Some(i) => &target[..start + i],
        None => target,
    };
    Some(match destination.starts_with('/') {
        true => format!("{origin}{destination}"),
        false => format!("{origin}/{destination}"),
    })
}

/// The redirect to the current page after a submit without a redirect: the
/// absolute `<front>` (`http://host`, or `http://host/en` with the language
/// prefix of the outbound processing) joined with the request URI. A request
/// URI that already starts with the prefix (`/en/admin/...`) keeps it once.
fn current_redirect(front: &str, uri: &str) -> String {
    let start = front.find("://").map_or(0, |i| i + 3);
    let origin = match front[start..].find('/') {
        Some(i) => &front[..start + i],
        None => front,
    };
    let prefix = front[origin.len()..].trim_end_matches('/');
    let prefixed = !prefix.is_empty()
        && uri
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?']));
    if prefixed {
        format!("{origin}{uri}")
    } else {
        format!("{origin}{prefix}{uri}")
    }
}

/// Symfony `RedirectResponse` content.
pub fn redirect_body(url: &str) -> String {
    let u = rupal_component::html::escape(url);
    format!(
        "<!DOCTYPE html>\n<html>\n    <head>\n        <meta charset=\"UTF-8\" />\n        <meta http-equiv=\"refresh\" content=\"0;url='{u}'\" />\n\n        <title>Redirecting to {u}</title>\n    </head>\n    <body>\n        Redirecting to <a href=\"{u}\">{u}</a>.\n    </body>\n</html>"
    )
}

mod futures_boxed {
    pub type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;
}

/// `OptGroup::flattenOptions()`.
pub fn flatten_options(options: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in options.iter() {
        match v {
            Value::Array(group) => {
                for (gk, gv) in flatten_options(group).iter() {
                    out.insert(gk.clone(), gv.clone());
                }
            }
            other => out.insert(k.clone(), other.clone()),
        }
    }
    out
}

/// `$element += $info` (keys of `info` that the element does not have).
pub fn add_defaults(element: &mut PhpArray, info: &PhpArray) {
    for (k, v) in info.iter() {
        if !element.contains_key(k.clone()) {
            element.insert(k.clone(), v.clone());
        }
    }
}

fn push_cache(form: &mut PhpArray, key: &str, value: &str) {
    let cache = php::arr_mut(form, "#cache");
    php::push(cache, key, Value::str(value));
}

fn element_at_mut<'a>(form: &'a mut PhpArray, path: &[ArrayKey]) -> Option<&'a mut PhpArray> {
    let mut cur = form;
    for k in path {
        match cur.get_mut(k.clone()) {
            Some(Value::Array(a)) => cur = a,
            _ => return None,
        }
    }
    Some(cur)
}

/// `FormErrorHandler::setElementErrorsFromFormState()`.
fn set_element_errors(form: &mut PhpArray, state: &FormState) {
    fn walk(elements: &mut PhpArray, state: &FormState, groups: &mut Vec<(String, PhpArray)>) {
        for key in children(elements, false) {
            let Some(Value::Array(child)) = elements.get_mut(key.clone()) else {
                continue;
            };
            if child.is_empty() {
                continue;
            }
            walk(child, state, groups);
            let mut children_errors = php::arr(child, "#children_errors");
            if truthy(child, "#errors") {
                let p = implode_parents(
                    &php::arr(child, "#array_parents")
                        .iter()
                        .map(|(_, v)| php::value_key(v))
                        .collect::<Vec<_>>(),
                );
                children_errors.insert(
                    ArrayKey::php(p.as_bytes()),
                    get(child, "#errors").cloned().unwrap_or(Value::Null),
                );
            }
            if let Some(g) = get(child, "#group").map(to_str).filter(|g| !g.is_empty()) {
                groups.push((g, children_errors.clone()));
            }
            if truthy(elements, "#children_errors") {
                let mine = php::arr_mut(elements, "#children_errors");
                add_defaults(mine, &children_errors);
            } else {
                set(elements, "#children_errors", Value::Array(children_errors));
            }
        }
        let err = state.get_error(elements).cloned().unwrap_or(Value::Null);
        set(elements, "#errors", err);
    }
    let mut groups = Vec::new();
    walk(form, state, &mut groups);
    for (g, errs) in groups {
        let path: Vec<ArrayKey> = g.split("][").map(|s| ArrayKey::php(s.as_bytes())).collect();
        if let Some(el) = element_at_mut(form, &path) {
            let ce = php::arr_mut(el, "#children_errors");
            add_defaults(ce, &errs);
        }
    }
}

/// The part of `MachineName::processMachineName()` that needs the complete
/// form: when the source element exists, the live preview suffix
/// (`<source id>-machine-name-suffix`) goes into the source's
/// `#field_suffix` (or the element's `#suffix` when standalone), and the
/// element gets `#machine_name.suffix` and the library.
/// The `drupalSettings` of a machine name element (`machineName`, `langcode`,
/// `transliteration_language_overrides`; Rupal has only English, which has
/// no transliteration overrides).
fn machine_name_settings(el: &mut PhpArray, source_id: &str, token: Option<String>) {
    const OPTIONS: [&str; 9] = [
        "replace_pattern",
        "replace_token",
        "replace",
        "maxlength",
        "target",
        "label",
        "field_prefix",
        "field_suffix",
        "suffix",
    ];
    let machine = php::arr_mut(el, "#machine_name");
    if let Some(token) = token {
        machine.insert("replace_token", Value::str(&token));
    }
    let mut js = PhpArray::new();
    for (k, v) in machine.iter() {
        if OPTIONS.iter().any(|o| k.to_php_string() == o.as_bytes()) {
            js.insert(k.clone(), v.clone());
        }
    }
    let settings = php::arr_mut(php::arr_mut(el, "#attached"), "drupalSettings");
    php::arr_mut(settings, "machineName")
        .insert(format!("#{source_id}").as_str(), Value::Array(js));
    settings.insert("langcode", Value::str("en"));
    let mut overrides = PhpArray::new();
    overrides.insert("en", Value::Array(PhpArray::new()));
    settings.insert(
        "transliteration_language_overrides",
        Value::Array(overrides),
    );
}

fn finish_machine_name(form: &mut PhpArray, path: &[ArrayKey], source: &[ArrayKey]) {
    let Some(source_id) = element_at_mut(form, source).map(|s| php::str_of(s, "#id")) else {
        return;
    };
    let suffix_id = format!("{source_id}-machine-name-suffix");
    let small = format!(" <small id=\"{suffix_id}\">&nbsp;</small>");
    let standalone = element_at_mut(form, path)
        .is_some_and(|el| php::truthy(&php::arr(el, "#machine_name"), "standalone"));
    if !standalone && let Some(src) = element_at_mut(form, source) {
        let old = src.get("#field_suffix").map(to_str).unwrap_or_default();
        src.insert("#field_suffix", Value::str(&format!("{old}{small}")));
    }
    if let Some(el) = element_at_mut(form, path) {
        php::arr_mut(el, "#machine_name").insert("suffix", Value::str(&format!("#{suffix_id}")));
        if standalone {
            let old = php::str_of(el, "#suffix");
            el.insert("#suffix", Value::str(&format!("{old}{small}")));
        }
        php::push(
            php::arr_mut(el, "#attached"),
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_MACHINE_NAME),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{current_redirect, destination_target};

    #[test]
    fn the_destination_query_replaces_the_redirect_target() {
        // getDestinationAsAbsoluteUrl(): a path on the target's host.
        assert_eq!(
            destination_target("/node/2", "http://h:1/user/1").as_deref(),
            Some("http://h:1/node/2")
        );
        assert_eq!(
            destination_target("/admin/content?a=1", "http://h/en/node/3").as_deref(),
            Some("http://h/admin/content?a=1")
        );
        // A legacy internal path is relative to the base URL.
        assert_eq!(
            destination_target("node/2", "http://h/user/1").as_deref(),
            Some("http://h/node/2")
        );
        // An external destination keeps the form's target.
        assert_eq!(
            destination_target("http://evil.example/", "http://h/x"),
            None
        );
        assert_eq!(destination_target("//evil.example/", "http://h/x"), None);
    }

    #[test]
    fn the_current_page_redirect_keeps_one_language_prefix() {
        // No prefix (`<front>` is the site root).
        assert_eq!(
            current_redirect("http://h:1/", "/admin/x?a=1"),
            "http://h:1/admin/x?a=1"
        );
        // A request without the prefix gets it from `<front>`.
        assert_eq!(
            current_redirect("http://h:1/en", "/admin/x"),
            "http://h:1/en/admin/x"
        );
        // A prefixed request keeps it once (it was `/en/en/admin/x`).
        assert_eq!(
            current_redirect("http://h:1/en", "/en/admin/x"),
            "http://h:1/en/admin/x"
        );
        assert_eq!(
            current_redirect("http://h:1/en", "/en?q=1"),
            "http://h:1/en?q=1"
        );
        // A path that only starts with the same letters is not prefixed.
        assert_eq!(
            current_redirect("http://h:1/en", "/entity/x"),
            "http://h:1/en/entity/x"
        );
    }
}
