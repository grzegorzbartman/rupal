//! The MiniJinja environment with Twig and Drupal semantics.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use minijinja::value::{Kwargs, Object, Rest, Value, ValueKind};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, State, UndefinedBehavior};

use crate::attribute::Attribute;
use crate::component::{self, ComponentLoader, ComponentSlot};
use crate::php;
use crate::sandbox::{HostObject, SandboxPolicy, TwigObject};
use crate::translate::translate;

/// A function that returns the Twig source of a template name, or `None`.
pub type SourceLoader = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Renders an array that a template prints (Drupal `render_var()` /
/// `Renderer::render()`): `Ok(Some(html))` is the output (safe markup),
/// `Ok(None)` uses rupal-twig's built-in renderer (render arrays without
/// `#theme`/`#type`), `Err(message)` fails the render.
pub type RenderCallback = dyn Fn(&Value) -> Result<Option<String>, String> + Send + Sync;

/// `attach_library(name)`: records the library (bubbling) and returns the
/// output (normally `""`).
pub type AttachLibraryCallback = dyn Fn(&str) -> Result<String, String> + Send + Sync;

/// `path(route, parameters, options)` (`absolute = false`) and
/// `url(route, parameters, options)` (`absolute = true`): the generated URL.
pub type UrlCallback = dyn Fn(&str, &Value, &Value, bool) -> Result<String, String> + Send + Sync;

/// `|format_date(type, format, timezone, langcode)`: `DateFormatter::format()`
/// of a timestamp with the type, the custom format and the time zone (empty:
/// the default). The langcode is not used (no interface translation).
pub type FormatDateCallback = dyn Fn(i64, &str, &str, &str) -> Result<String, String> + Send + Sync;

thread_local! {
    /// The render callbacks of the engines that are rendering on this thread
    /// (innermost last); printing code reads the last one.
    static RENDER_HOOKS: std::cell::RefCell<Vec<Arc<RenderCallback>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Removes the render callback of a `TwigEngine::render()` call when it ends.
struct RenderHookGuard(bool);

impl Drop for RenderHookGuard {
    fn drop(&mut self) {
        if self.0 {
            RENDER_HOOKS.with(|h| {
                h.borrow_mut().pop();
            });
        }
    }
}

/// The most template renders that may be nested on one thread: `include`,
/// `block(name, template)`, `TwigEngine::render()` and the renders of
/// printed render arrays each start a new MiniJinja state, so MiniJinja's own
/// recursion limit does not see the nesting. A template that includes itself
/// overflowed the stack and aborted the process (found by the `twig_render`
/// fuzz target); PHP ends that request with a memory
/// error. Drupal pages nest far fewer templates (about 30).
pub const MAX_NESTED_RENDERS: usize = 100;

thread_local! {
    static NESTED_RENDERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The nesting limit of this thread ([`MAX_NESTED_RENDERS`] unless an
    /// embedder lowers it, [`NestingLimit::lower`]).
    static NESTING_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_NESTED_RENDERS) };
    /// Whether a render on this thread hit a lowered limit.
    static NESTING_LIMIT_HIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A lower nesting limit for the renders on this thread while the guard
/// lives: an embedder that renders a template on a thread with a small stack
/// (rupal-theme renders leaf templates on the async worker) stops deep templates early and renders them again on a
/// thread with a large stack. Nested renders below the outer depth count
/// from the depth when the guard starts.
#[derive(Debug)]
pub struct NestingLimit {
    previous: usize,
}

impl NestingLimit {
    /// Allows `depth` more nested renders on this thread.
    #[must_use]
    pub fn lower(depth: usize) -> Self {
        let current = NESTED_RENDERS.with(std::cell::Cell::get);
        let limit = current.saturating_add(depth).min(MAX_NESTED_RENDERS);
        NESTING_LIMIT_HIT.with(|h| h.set(false));
        NestingLimit {
            previous: NESTING_LIMIT.with(|l| l.replace(limit)),
        }
    }

    /// Whether a render hit the lowered limit (an error that the default
    /// limit would not have raised).
    pub fn hit(&self) -> bool {
        NESTING_LIMIT_HIT.with(std::cell::Cell::get)
    }

    /// Whether a render on this thread hit the lowered limit of the guard
    /// that lives now (an inner attempt that keeps an outer guard's limit).
    pub fn limit_hit() -> bool {
        NESTING_LIMIT_HIT.with(std::cell::Cell::get)
    }
}

impl Drop for NestingLimit {
    fn drop(&mut self) {
        NESTING_LIMIT.with(|l| l.set(self.previous));
        NESTING_LIMIT_HIT.with(|h| h.set(false));
    }
}

/// Counts one nested render while it lives.
struct NestingGuard;

impl NestingGuard {
    fn enter() -> Result<NestingGuard, Error> {
        let depth = NESTED_RENDERS.with(|d| {
            let n = d.get() + 1;
            d.set(n);
            n
        });
        // The guard exists from here, so the count goes down on every path.
        let guard = NestingGuard;
        let limit = NESTING_LIMIT.with(std::cell::Cell::get);
        if depth > limit && limit < MAX_NESTED_RENDERS {
            NESTING_LIMIT_HIT.with(|h| h.set(true));
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!("Template nesting level of {limit} reached on this thread"),
            ));
        }
        if depth > MAX_NESTED_RENDERS {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!("Maximum template nesting level of {MAX_NESTED_RENDERS} reached"),
            ));
        }
        Ok(guard)
    }
}

impl Drop for NestingGuard {
    fn drop(&mut self) {
        NESTED_RENDERS.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

fn render_hook(v: &Value) -> Option<Result<String, Error>> {
    let hook = RENDER_HOOKS.with(|h| h.borrow().last().cloned())?;
    match hook(v) {
        Ok(Some(html)) => Some(Ok(html)),
        Ok(None) => None,
        Err(e) => Some(Err(Error::new(ErrorKind::InvalidOperation, e))),
    }
}

fn callback_error(e: String) -> Error {
    Error::new(ErrorKind::InvalidOperation, e)
}

/// Twig engine for Drupal templates.
pub struct TwigEngine {
    env: Environment<'static>,
    policy: Arc<SandboxPolicy>,
    render_callback: Option<Arc<RenderCallback>>,
    components: ComponentSlot,
    /// The `{% embed %}` templates of translated sources (name => MiniJinja
    /// source), shared with the loader.
    embeds: Arc<Mutex<HashMap<String, String>>>,
    /// The loader of Rupal's own templates (plain Jinja2 syntax, names that
    /// end in [`JINJA_SUFFIX`]).
    jinja: JinjaSlot,
}

/// The file name suffix of Rupal's own templates: plain Jinja2 syntax, not
/// translated from Twig.
pub const JINJA_SUFFIX: &str = ".jinja";

/// Loads the source of a Rupal template by name (`page.html.jinja`).
pub type JinjaLoader = dyn Fn(&str) -> Option<String> + Send + Sync;

type JinjaSlot = Arc<std::sync::RwLock<Option<Arc<JinjaLoader>>>>;

impl std::fmt::Debug for TwigEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TwigEngine")
            .field("env", &self.env)
            .field("policy", &self.policy)
            .field("render_callback", &self.render_callback.is_some())
            .finish()
    }
}

fn unsupported(what: &str) -> Error {
    Error::new(
        ErrorKind::InvalidOperation,
        format!("rupal-twig: unsupported {what}"),
    )
}

impl TwigEngine {
    /// Makes an engine that loads Twig sources with `loader`.
    pub fn new(loader: Box<SourceLoader>) -> TwigEngine {
        let mut env = base_environment();
        let loader: Arc<SourceLoader> = Arc::from(loader);
        let source_loader = loader.clone();
        // source(name, ignore_missing): the Twig source, not rendered.
        env.add_function(
            "__source",
            move |name: String, ignore_missing: Option<bool>| -> Result<Value, Error> {
                match source_loader(&name) {
                    Some(src) => Ok(Value::from_safe_string(src)),
                    None if ignore_missing.unwrap_or(false) => {
                        Ok(Value::from_safe_string(String::new()))
                    }
                    None => Err(Error::new(
                        ErrorKind::TemplateNotFound,
                        format!("Template \"{name}\" is not defined."),
                    )),
                }
            },
        );
        let embeds: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let inline_embeds = embeds.clone();
        let components: ComponentSlot = Arc::default();
        let component_loader = components.clone();
        // componentMetadata of the components loaded so far.
        let metadata: Arc<Mutex<HashMap<String, Value>>> = Arc::default();
        let metadata_store = metadata.clone();
        let jinja: JinjaSlot = Arc::default();
        let jinja_loader = jinja.clone();
        env.set_loader(move |name| {
            // Rupal's own templates: plain Jinja2, no Twig translation.
            if name.ends_with(JINJA_SUFFIX) {
                let loader = jinja_loader.read().ok().and_then(|l| l.as_ref().cloned());
                return Ok(loader.and_then(|l| l(name)));
            }
            if let Ok(map) = embeds.lock()
                && let Some(src) = map.get(name)
            {
                return Ok(Some(src.clone()));
            }
            // ComponentLoader: `provider:name` (before the other loaders,
            // which do not know such names).
            let component = if component::is_component_id(name) {
                let found = component_loader
                    .read()
                    .ok()
                    .and_then(|l| l.as_ref().cloned())
                    .and_then(|l| l(name));
                if let Some(c) = &found
                    && let Ok(mut m) = metadata_store.lock()
                {
                    m.insert(c.id.clone(), c.metadata.clone());
                }
                found
            } else {
                None
            };
            let (twig, prologue) = match component {
                Some(c) => {
                    let prologue = component::prologue(&c);
                    (c.source, Some(prologue))
                }
                None => match loader(name) {
                    Some(twig) => (twig, None),
                    None => return Ok(None),
                },
            };
            let t = translate(name, &twig)
                .map_err(|e| Error::new(ErrorKind::SyntaxError, format!("{name}: {e}")))?;
            if let Ok(mut map) = embeds.lock() {
                for (n, s) in t.embeds {
                    map.insert(n, s);
                }
            }
            Ok(Some(match prologue {
                Some(p) => format!("{p}{}", t.source),
                None => t.source,
            }))
        });
        env.add_function("__component_metadata", move |id: String| -> Value {
            metadata
                .lock()
                .ok()
                .and_then(|m| m.get(&id).cloned())
                .unwrap_or_default()
        });
        TwigEngine {
            env,
            policy: Arc::new(SandboxPolicy::drupal_default()),
            render_callback: None,
            components,
            embeds: inline_embeds,
            jinja,
        }
    }

    /// Sets the loader of Rupal's own templates: a template name that ends
    /// in [`JINJA_SUFFIX`] (`form-element.html.jinja`) is loaded with it and
    /// compiled as plain Jinja2 (MiniJinja syntax), without the Twig
    /// translator. Such templates share this engine's filters, functions,
    /// printing of render arrays and `Attribute` objects. Twig templates and Jinja templates can include each other by
    /// name.
    pub fn set_jinja_loader(&self, loader: Arc<JinjaLoader>) {
        if let Ok(mut slot) = self.jinja.write() {
            *slot = Some(loader);
        }
    }

    /// Sets Twig's `autoescape` option: `"html"` (the default), `"js"`, `"css"`,
    /// `"url"`, `"html_attr"`, `"html_attr_relaxed"`, `"name"` (by the template
    /// file extension: `.js` js, `.css` css, `.txt` none, else html) or
    /// `"false"` (off). Unknown strategies fail when a template prints.
    pub fn set_auto_escape_strategy(&mut self, strategy: &str) {
        // Twig's file name strategy: Drupal template files only.
        #[cfg(feature = "drupal-themes")]
        if strategy == "name" {
            self.env.set_auto_escape_callback(|name| {
                // Twig\FileExtensionEscapingStrategy::guess(): `.twig` is dropped first.
                let n = name.strip_suffix(".twig").unwrap_or(name);
                match n.rsplit_once('.').map(|(_, ext)| ext) {
                    Some("js") => AutoEscape::Custom("js".into()),
                    Some("css") => AutoEscape::Custom("css".into()),
                    Some("txt") => AutoEscape::None,
                    _ => AutoEscape::Html,
                }
            });
            return;
        }
        let mode = match strategy {
            "html" => AutoEscape::Html,
            "false" | "none" | "" => AutoEscape::None,
            other => AutoEscape::Custom(other.to_string().into()),
        };
        self.env.set_auto_escape_callback(move |_| mode.clone());
    }

    /// Adds a global variable (Twig `Environment::addGlobal()`): visible in all
    /// templates, also with `only`, unless the context has the same name.
    pub fn add_global(&mut self, name: &str, value: Value) {
        self.env.add_global(name.to_string(), value);
    }

    /// Turns HTML autoescaping on (the default) or off for all templates,
    /// like Twig's `autoescape` option (`false` or `'html'`).
    pub fn set_auto_escape(&mut self, enabled: bool) {
        if enabled {
            self.env.set_auto_escape_callback(|_| AutoEscape::Html);
        } else {
            self.env.set_auto_escape_callback(|_| AutoEscape::None);
        }
    }

    /// Limits the work of one render (MiniJinja fuel: about one unit per
    /// instruction). `None` (the default) is no limit, as in PHP Twig. The
    /// fuzz targets set it so that a template with large loops ends with an
    /// error instead of running for minutes.
    pub fn set_fuel(&mut self, fuel: Option<u64>) {
        self.env.set_fuel(fuel);
    }

    /// Sets the sandbox policy for host objects made by [`TwigEngine::host_object`]
    /// (default: [`SandboxPolicy::drupal_default`]; Drupal sandboxes all templates).
    pub fn set_sandbox_policy(&mut self, policy: SandboxPolicy) {
        self.policy = Arc::new(policy);
    }

    /// The sandbox policy of this engine.
    pub fn sandbox_policy(&self) -> Arc<SandboxPolicy> {
        self.policy.clone()
    }

    /// Exposes a host object to templates under this engine's sandbox policy.
    pub fn host_object(&self, obj: Arc<dyn TwigObject>) -> Value {
        HostObject::value(obj, self.policy.clone())
    }

    /// Renders the template `name` with the context `ctx`.
    pub fn render(&self, name: &str, ctx: Value) -> Result<String, Error> {
        let _nesting = NestingGuard::enter()?;
        let _guard = match &self.render_callback {
            Some(cb) => {
                RENDER_HOOKS.with(|h| h.borrow_mut().push(cb.clone()));
                RenderHookGuard(true)
            }
            None => RenderHookGuard(false),
        };
        self.env.get_template(name)?.render(ctx)
    }

    /// `Environment::renderInline()`: renders the Twig source `twig` (an
    /// `inline_template` element) with the context `ctx`.
    ///
    /// # Errors
    ///
    /// Syntax and render errors.
    pub fn render_inline(&self, twig: &str, ctx: Value) -> Result<String, Error> {
        // Twig names inline templates by a hash of their source
        // (`__string_template__<hash>`); the embeds of the template are named
        // after it, so two inline templates never share an embed.
        let name = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            twig.hash(&mut h);
            format!("__string_template__{:016x}", h.finish())
        };
        let t = translate(&name, twig)
            .map_err(|e| Error::new(ErrorKind::SyntaxError, format!("inline template: {e}")))?;
        if !t.embeds.is_empty()
            && let Ok(mut map) = self.embeds.lock()
        {
            for (n, s) in &t.embeds {
                map.insert(n.clone(), s.clone());
            }
        }
        let _nesting = NestingGuard::enter()?;
        let _guard = match &self.render_callback {
            Some(cb) => {
                RENDER_HOOKS.with(|h| h.borrow_mut().push(cb.clone()));
                RenderHookGuard(true)
            }
            None => RenderHookGuard(false),
        };
        self.env.render_str(&t.source, ctx)
    }

    /// Sets the component loader (`ComponentLoader`): templates named
    /// `provider:name` are single-directory components; each one attaches its
    /// library and gets `data-component-id` on `attributes` when it starts.
    pub fn set_component_loader(&self, loader: Arc<ComponentLoader>) {
        if let Ok(mut slot) = self.components.write() {
            *slot = Some(loader);
        }
    }

    /// Sets the renderer for arrays that templates print (`{{ content }}`,
    /// `render_var()`, `|render`, render arrays in `|t` arguments, ...).
    /// Arrays stay plain template values (maps and lists), so filters like
    /// `|without`, loops and `is empty` work on them before they print.
    pub fn set_render_callback(&mut self, callback: Arc<RenderCallback>) {
        self.render_callback = Some(callback);
    }

    /// Sets `attach_library()` (default: no output, nothing recorded).
    pub fn set_attach_library_callback(&mut self, callback: Arc<AttachLibraryCallback>) {
        self.env.add_function(
            "attach_library",
            move |name: String| -> Result<Value, Error> {
                Ok(Value::from_safe_string(
                    callback(&name).map_err(callback_error)?,
                ))
            },
        );
    }

    /// Sets the `format_date` filter (default: an unsupported error).
    pub fn set_format_date_callback(&mut self, callback: Arc<FormatDateCallback>) {
        let date_callback = Arc::clone(&callback);
        self.env.add_filter(
            "format_date",
            move |date: Value, rest: Rest<Value>| -> Result<Value, Error> {
                // TwigExtension::formatDate(): timestamps (DrupalDateTime and
                // \DateTimeInterface objects are not ported).
                let timestamp = match date.as_i64() {
                    Some(t) => t,
                    None => php::to_string(&date).trim().parse::<i64>().map_err(|_| {
                        unsupported("filter 'format_date' of a value that is not a timestamp")
                    })?,
                };
                let arg = |i: usize, default: &str| {
                    rest.get(i)
                        .filter(|v| !v.is_none() && !v.is_undefined())
                        .map_or_else(|| default.to_owned(), php::to_string)
                };
                Ok(Value::from(
                    callback(timestamp, &arg(0, "medium"), &arg(1, ""), &arg(2, ""))
                        .map_err(callback_error)?,
                ))
            },
        );
        // Twig's `|date(format, timezone)` (CoreExtension::formatDate()) of a
        // timestamp: `DateTime::format()` in the default time zone, which
        // Drupal sets to the user's time zone (update-version.html.twig).
        // Other values (`now`, date strings, DateTime objects) are not ported.
        self.env.add_filter(
            "date",
            move |date: Value,
                  format: Option<Value>,
                  timezone: Option<Value>|
                  -> Result<Value, Error> {
                let timestamp = match date.as_i64() {
                    Some(t) => t,
                    None => php::to_string(&date).trim().parse::<i64>().map_err(|_| {
                        unsupported("filter 'date' of a value that is not a timestamp")
                    })?,
                };
                let format = format
                    .filter(|v| !v.is_none() && !v.is_undefined())
                    .map_or_else(|| "F j, Y H:i".to_owned(), |v| php::to_string(&v));
                let timezone = timezone
                    .filter(|v| !v.is_none() && !v.is_undefined())
                    .map(|v| php::to_string(&v))
                    .unwrap_or_default();
                Ok(Value::from(
                    date_callback(timestamp, "custom", &format, &timezone)
                        .map_err(callback_error)?,
                ))
            },
        );
    }

    /// Sets `active_theme()` and `active_theme_path()` (default: `stark`,
    /// `core/themes/stark`).
    pub fn set_active_theme(&mut self, name: &str, path: &str) {
        let (name, path) = (name.to_string(), path.to_string());
        self.env
            .add_function("active_theme", move || Value::from(name.clone()));
        self.env
            .add_function("active_theme_path", move || Value::from(path.clone()));
    }

    /// Sets `path()` and `url()` (default: only `<front>` and `<none>`).
    /// `url()` with `{'absolute': false}` options is relative, like Drupal.
    pub fn set_url_callback(&mut self, callback: Arc<UrlCallback>) {
        for (name, rupal_name, absolute) in [("__path", "path", false), ("__url", "url", true)] {
            let cb = callback.clone();
            let function = Value::from_function(
                move |route: String,
                      params: Option<Value>,
                      options: Option<Value>|
                      -> Result<Value, Error> {
                    let params =
                        params.unwrap_or_else(|| Value::from_pairs(Vec::<(String, Value)>::new()));
                    let options =
                        options.unwrap_or_else(|| Value::from_pairs(Vec::<(String, Value)>::new()));
                    let s = cb(&route, &params, &options, absolute).map_err(callback_error)?;
                    Ok(Value::from_safe_string(s))
                },
            );
            self.env.add_global(name, function.clone());
            // Rupal templates (plain Jinja2) call them as `path()`/`url()`.
            self.env.add_global(rupal_name, rupal_function(function));
        }
    }

    /// Compiles a Rupal template (plain Jinja2) without rendering it: the
    /// syntax and the filters and tests it names.
    ///
    /// # Errors
    ///
    /// The MiniJinja syntax error.
    pub fn compile_jinja(name: &str, source: &str) -> Result<(), String> {
        let env = base_environment();
        env.template_from_named_str(name, source)
            .map(|_| ())
            .map_err(|e| format!("{e:#}"))
    }

    /// Translates and compiles a Twig source without rendering it.
    pub fn compile_check(name: &str, twig: &str) -> Result<(), String> {
        let t = translate(name, twig).map_err(|e| format!("translate: {e}"))?;
        let env = base_environment();
        env.template_from_named_str(name, &t.source)
            .map_err(|e| format!("compile: {e}"))?;
        for (n, s) in &t.embeds {
            env.template_from_named_str(n, s)
                .map_err(|e| format!("compile embed: {e}"))?;
        }
        Ok(())
    }
}

/// A function of Rupal templates under a name that Twig
/// templates use as a variable (`url`, `path`, `link`, `t`). Rupal templates
/// call it; in a Twig template that reads an undefined variable of the same
/// name the global stays like an undefined variable: falsy, printing
/// nothing (the SDC `navigation:message` tests `{% if url %}`).
#[derive(Debug)]
struct RupalFunction(Value);

impl Object for RupalFunction {
    fn call(self: &Arc<Self>, state: &mut State<'_, '_>, args: &[Value]) -> Result<Value, Error> {
        self.0.call(state, args)
    }

    fn is_true(self: &Arc<Self>) -> bool {
        false
    }

    fn render(self: &Arc<Self>, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

fn rupal_function(function: Value) -> Value {
    Value::from_object(RupalFunction(function))
}

fn base_environment() -> Environment<'static> {
    let mut env = Environment::new();
    env.set_syntax(
        minijinja::syntax::SyntaxConfig::builder()
            .keep_trailing_newline(true)
            .build()
            .unwrap_or_default(),
    );
    env.set_undefined_behavior(UndefinedBehavior::Chainable);
    env.set_auto_escape_callback(|_| AutoEscape::Html);
    env.set_formatter(|out, state, value| {
        // `{% autoescape false %}` (and the `autoescape: false` option): Drupal's
        // render_var() still renders the value, but nothing escapes it.
        let s = match state.auto_escape() {
            AutoEscape::None => print_raw(value)?,
            // `autoescape: 'js'` (or another strategy) for a whole template.
            AutoEscape::Custom(strategy) => {
                let v = autoescape_value(value, strategy, false)?;
                v.as_str().unwrap_or_default().to_string()
            }
            _ => print_value(value)?,
        };
        out.write_str(&s).map_err(Error::from)
    });
    register_helpers(&mut env);
    register_twig_filters(&mut env);
    register_drupal(&mut env);
    env
}

// ---------------------------------------------------------------------------
// Printing and render arrays
// ---------------------------------------------------------------------------

/// What `{{ value }}` prints in Drupal: `render_var()` plus `drupal_escape`.
pub fn print_value(v: &Value) -> Result<String, Error> {
    if v.is_safe() {
        return Ok(v.as_str().unwrap_or_default().to_string());
    }
    if let Some(a) = v.downcast_object_ref::<Attribute>() {
        return Ok(a.render_html());
    }
    if let Some(h) = v.downcast_object_ref::<HostObject>() {
        return Ok(php::html_escape(&h.to_php_string()?));
    }
    // An `AttributeValueBase` (`attributes.class`): an object with
    // `__toString()`, escaped once more by `escapeFilter()`.
    if let Some(s) = crate::attribute::attr_value_string(v) {
        return Ok(php::html_escape(&s));
    }
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => Ok(String::new()),
        ValueKind::Bool | ValueKind::Number | ValueKind::String => {
            Ok(php::html_escape(&php::to_string(v)))
        }
        ValueKind::Map | ValueKind::Seq => render_element(v),
        _ => Ok(php::html_escape(&v.to_string())),
    }
}

/// What `{{ value }}` prints when autoescape is off.
fn print_raw(v: &Value) -> Result<String, Error> {
    if v.is_safe() {
        return Ok(v.as_str().unwrap_or_default().to_string());
    }
    if let Some(a) = v.downcast_object_ref::<Attribute>() {
        return Ok(a.render_html());
    }
    if let Some(h) = v.downcast_object_ref::<HostObject>() {
        return h.to_php_string();
    }
    if let Some(s) = crate::attribute::attr_value_string(v) {
        return Ok(s);
    }
    match v.kind() {
        ValueKind::Map | ValueKind::Seq => render_element(v),
        _ => Ok(php::to_string(v)),
    }
}

fn is_markup(v: &Value) -> bool {
    v.is_safe() || v.downcast_object_ref::<Attribute>().is_some()
}

fn map_get(v: &Value, key: &str) -> Option<Value> {
    v.get_item(&Value::from(key))
        .ok()
        .filter(|x| !x.is_undefined())
}

/// `Renderer::render()`: the embedder's render callback
/// (`TwigEngine::set_render_callback`), else the built-in renderer for the
/// subset of render arrays without `#theme`/`#type`.
fn render_element(v: &Value) -> Result<String, Error> {
    if v.kind() != ValueKind::Map && v.kind() != ValueKind::Seq {
        return print_value(v);
    }
    if v.downcast_object_ref::<Attribute>().is_some() {
        return print_value(v);
    }
    // TwigExtension::renderVar(): an element that was rendered already
    // (`#printed` with a non-empty `#markup`: a region child that the
    // region template prints by key, umami's `region--header.html.twig`)
    // prints its markup.
    if v.kind() == ValueKind::Map
        && map_get(v, "#printed").is_some_and(|a| php::truthy(&a))
        && let Some(m) = map_get(v, "#markup")
    {
        let markup = php::to_string(&m);
        if !markup.is_empty() {
            return Ok(markup);
        }
    }
    if let Some(out) = render_hook(v) {
        return out;
    }
    if v.kind() == ValueKind::Map {
        if map_get(v, "#access").is_some_and(|a| !php::truthy(&a)) {
            return Ok(String::new());
        }
        if map_get(v, "#printed").is_some_and(|a| php::truthy(&a)) {
            return Ok(String::new());
        }
        if map_get(v, "#theme").is_some() || map_get(v, "#type").is_some() {
            return Err(unsupported("render array with #theme or #type"));
        }
    }
    let mut children: Vec<(f64, String)> = Vec::new();
    let mut markup = String::new();
    for key in v.try_iter()? {
        let k = php::to_string(&key);
        let child = v.get_item(&key)?;
        if k.starts_with('#') {
            match k.as_str() {
                // Gap: PHP filters #markup with Xss::filterAdmin().
                "#markup" => markup = php::to_string(&child),
                "#plain_text" => markup = php::html_escape(&php::to_string(&child)),
                _ => {}
            }
            continue;
        }
        let weight = if child.kind() == ValueKind::Map {
            map_get(&child, "#weight")
                .and_then(|w| f64::try_from(w).ok())
                .unwrap_or(0.0)
        } else {
            0.0
        };
        children.push((weight, render_element(&child)?));
    }
    children.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = String::new();
    if v.kind() == ValueKind::Map
        && let Some(p) = map_get(v, "#prefix")
    {
        out.push_str(&php::to_string(&p));
    }
    out.push_str(&markup);
    for (_, c) in children {
        out.push_str(&c);
    }
    if v.kind() == ValueKind::Map
        && let Some(s) = map_get(v, "#suffix")
    {
        out.push_str(&php::to_string(&s));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Helpers called by translated templates
// ---------------------------------------------------------------------------

fn values_of(v: &Value) -> Result<Vec<Value>, Error> {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => Ok(Vec::new()),
        ValueKind::Map => {
            if v.downcast_object_ref::<Attribute>().is_some() {
                return Ok(v.try_iter()?.collect());
            }
            let mut out = Vec::new();
            for k in v.try_iter()? {
                out.push(v.get_item(&k)?);
            }
            Ok(out)
        }
        ValueKind::Seq | ValueKind::Iterable => Ok(v.try_iter()?.collect()),
        _ => Ok(Vec::new()),
    }
}

fn pairs_of(v: &Value) -> Result<Vec<Value>, Error> {
    match v.kind() {
        ValueKind::Map => {
            let mut out = Vec::new();
            for k in v.try_iter()? {
                let item = v.get_item(&k)?;
                out.push(Value::from(vec![php_key(&k), item]));
            }
            Ok(out)
        }
        ValueKind::Seq | ValueKind::Iterable => Ok(v
            .try_iter()?
            .enumerate()
            .map(|(i, x)| Value::from(vec![Value::from(i), x]))
            .collect()),
        _ => Ok(Vec::new()),
    }
}

/// PHP array keys: numeric strings become integers.
fn php_key(k: &Value) -> Value {
    if let Some(s) = k.as_str()
        && let Ok(i) = s.parse::<i64>()
        && i.to_string() == s
    {
        return Value::from(i);
    }
    k.clone()
}

/// `$array[$key]` / `$object->key` with PHP key coercion.
fn item(base: &Value, key: &Value) -> Result<Value, Error> {
    if base.is_undefined() || base.is_none() {
        return Ok(Value::UNDEFINED);
    }
    let direct = base.get_item(key).unwrap_or(Value::UNDEFINED);
    if !direct.is_undefined() {
        return Ok(direct);
    }
    // Retry with the other key type ("1" <-> 1).
    let alt = if let Some(i) = key.as_i64() {
        Value::from(i.to_string())
    } else {
        php_key(key)
    };
    Ok(base.get_item(&alt).unwrap_or(Value::UNDEFINED))
}

/// `foreach ($v as $k => $x)`: (key, value) pairs with PHP keys.
fn key_values(v: &Value) -> Result<Vec<(Value, Value)>, Error> {
    let mut out = Vec::new();
    for p in pairs_of(v)? {
        out.push((p.get_item_by_index(0)?, p.get_item_by_index(1)?));
    }
    Ok(out)
}

/// A PHP array from (key, value) pairs: a list when the keys are 0..n.
fn php_array(pairs: Vec<(Value, Value)>) -> Value {
    let is_list = pairs
        .iter()
        .enumerate()
        .all(|(i, (k, _))| k.as_i64() == Some(i as i64));
    if is_list {
        Value::from(pairs.into_iter().map(|(_, v)| v).collect::<Vec<_>>())
    } else {
        Value::from_pairs(pairs)
    }
}

/// Calls an arrow function. Arrow functions are macros
/// `__arrowN(a=none, b=none, c=none, __r=none)` that store their value in the
/// namespace `__r` (translate.rs); other callables are called directly.
pub(crate) fn call_arrow(state: &mut State, f: &Value, args: &[Value]) -> Result<Value, Error> {
    let is_arrow = f
        .get_attr("name")
        .ok()
        .and_then(|n| n.as_str().map(|s| s.starts_with("__arrow")))
        .unwrap_or(false);
    if !is_arrow {
        return f.call(state, args);
    }
    let ns = minijinja::functions::namespace(None)?;
    let mut a: Vec<Value> = args.iter().take(3).cloned().collect();
    a.resize(3, Value::from(()));
    a.push(ns.clone());
    f.call(state, &a)?;
    ns.get_attr("v")
}

fn num(v: &Value) -> Result<php::Num, Error> {
    php::to_num(v).map_err(|e| Error::new(ErrorKind::InvalidOperation, e))
}

/// PHP `+`, `-`, `*` on two numbers (int overflow gives a float).
fn arith(
    a: &Value,
    b: &Value,
    int_op: fn(i64, i64) -> Option<i64>,
    float_op: fn(f64, f64) -> f64,
) -> Result<Value, Error> {
    Ok(match (num(a)?, num(b)?) {
        (php::Num::Int(x), php::Num::Int(y)) => match int_op(x, y) {
            Some(r) => Value::from(r),
            None => Value::from(float_op(x as f64, y as f64)),
        },
        (x, y) => Value::from(float_op(x.as_f64(), y.as_f64())),
    })
}

/// PHP `$a + $b`: array union for two arrays, numbers otherwise.
fn php_add(a: &Value, b: &Value) -> Result<Value, Error> {
    let is_arr = |v: &Value| {
        matches!(v.kind(), ValueKind::Seq | ValueKind::Map)
            && v.downcast_object_ref::<Attribute>().is_none()
    };
    if is_arr(a) && is_arr(b) {
        let mut pairs: Vec<(Value, Value)> = Vec::new();
        for v in [a, b] {
            for p in pairs_of(v)? {
                let (k, x) = (p.get_item_by_index(0)?, p.get_item_by_index(1)?);
                if !pairs.iter().any(|(pk, _)| pk == &k) {
                    pairs.push((k, x));
                }
            }
        }
        let is_list = pairs
            .iter()
            .enumerate()
            .all(|(i, (k, _))| k.as_i64() == Some(i as i64));
        if is_list {
            return Ok(Value::from(
                pairs.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
            ));
        }
        return Ok(Value::from_pairs(pairs));
    }
    arith(a, b, i64::checked_add, |x, y| x + y)
}

fn php_div(a: &Value, b: &Value) -> Result<Value, Error> {
    let (x, y) = (num(a)?, num(b)?);
    if y.as_f64() == 0.0 {
        return Err(Error::new(ErrorKind::InvalidOperation, "Division by zero"));
    }
    if let (php::Num::Int(x), php::Num::Int(y)) = (x, y)
        && let Some(0) = x.checked_rem(y)
        && let Some(q) = x.checked_div(y)
    {
        return Ok(Value::from(q));
    }
    Ok(Value::from(x.as_f64() / y.as_f64()))
}

fn php_int(n: php::Num) -> i64 {
    match n {
        php::Num::Int(i) => i,
        php::Num::Float(f) if f.is_finite() => f.trunc() as i64,
        php::Num::Float(_) => 0,
    }
}

fn php_mod(a: &Value, b: &Value) -> Result<Value, Error> {
    let (x, y) = (php_int(num(a)?), php_int(num(b)?));
    if y == 0 {
        return Err(Error::new(ErrorKind::InvalidOperation, "Modulo by zero"));
    }
    Ok(Value::from(x.checked_rem(y).unwrap_or(0)))
}

fn php_pow(a: &Value, b: &Value) -> Result<Value, Error> {
    Ok(match (num(a)?, num(b)?) {
        (php::Num::Int(x), php::Num::Int(y)) if y >= 0 => {
            match u32::try_from(y).ok().and_then(|y| x.checked_pow(y)) {
                Some(r) => Value::from(r),
                None => Value::from((x as f64).powf(y as f64)),
            }
        }
        (x, y) => Value::from(x.as_f64().powf(y.as_f64())),
    })
}

fn register_helpers(env: &mut Environment<'static>) {
    // `[a, ...b]` and `f(...b)`.
    env.add_function(
        "__spread_list",
        |segs: Rest<Value>| -> Result<Value, Error> {
            let mut out = Vec::new();
            for s in segs.iter() {
                out.extend(values_of(s)?);
            }
            Ok(Value::from(out))
        },
    );
    // `{a: 1, ...b}`: PHP array spread (string keys overwrite in place, integer
    // keys are renumbered).
    env.add_function(
        "__spread_map",
        |segs: Rest<Value>| -> Result<Value, Error> {
            let mut pairs: Vec<(Value, Value)> = Vec::new();
            let mut next = 0i64;
            for s in segs.iter() {
                for p in pairs_of(s)? {
                    let (k, v) = (p.get_item_by_index(0)?, p.get_item_by_index(1)?);
                    if k.as_i64().is_some() {
                        pairs.push((Value::from(next), v));
                        next += 1;
                    } else if let Some(slot) = pairs.iter_mut().find(|(pk, _)| pk == &k) {
                        slot.1 = v;
                    } else {
                        pairs.push((k, v));
                    }
                }
            }
            Ok(Value::from_pairs(pairs))
        },
    );
    env.add_function(
        "__has_some",
        |state: &mut State, v: Value, f: Value| -> Result<bool, Error> {
            for (k, x) in key_values(&v)? {
                if php::truthy(&call_arrow(state, &f, &[x, k])?) {
                    return Ok(true);
                }
            }
            Ok(false)
        },
    );
    env.add_function(
        "__has_every",
        |state: &mut State, v: Value, f: Value| -> Result<bool, Error> {
            for (k, x) in key_values(&v)? {
                if !php::truthy(&call_arrow(state, &f, &[x, k])?) {
                    return Ok(false);
                }
            }
            Ok(true)
        },
    );
    // `obj.method(args)`: a method call on null is null (strict_variables off).
    env.add_function(
        "__method",
        |state: &mut State, base: Value, name: String, args: Rest<Value>| -> Result<Value, Error> {
            if base.is_undefined() || base.is_none() {
                return Ok(Value::from(()));
            }
            base.call_method(state, &name, &args)
        },
    );
    // `{% include ... with vars %}`: the variables must be iterable.
    env.add_function("__include_vars", |v: Value| -> Result<Value, Error> {
        match v.kind() {
            ValueKind::Map | ValueKind::Seq | ValueKind::Iterable => Ok(v),
            _ => Err(Error::new(
                ErrorKind::InvalidOperation,
                format!(
                    "Variables passed to the \"include\" function or tag must be iterable, got \"{}\".",
                    if v.is_none() || v.is_undefined() {
                        "null".to_string()
                    } else {
                        v.kind().to_string()
                    }
                ),
            )),
        }
    });
    // `{% with vars %}`: the variables must be a mapping (any PHP array).
    env.add_function("__with_vars", |v: Value| -> Result<Value, Error> {
        match v.kind() {
            ValueKind::Map | ValueKind::Seq | ValueKind::Iterable => {
                Ok(Value::from_pairs(key_values(&v)?))
            }
            _ => Err(Error::new(
                ErrorKind::InvalidOperation,
                "Variables passed to the \"with\" tag must be a mapping.",
            )),
        }
    });
    // Binds the arguments of a variadic macro: (positional list, named map,
    // parameter names, defaults) -> {param: value, __rest: extra arguments}.
    // Extra positional arguments get keys 0.., extra named ones keep their name.
    env.add_function(
        "__macro_args",
        |args: Value, kw: Value, names: Value, defaults: Value| -> Result<Value, Error> {
            let args = values_of(&args)?;
            let kw = key_values(&kw)?;
            let names: Vec<String> = values_of(&names)?.iter().map(php::to_string).collect();
            let defaults = values_of(&defaults)?;
            let mut out: Vec<(Value, Value)> = Vec::new();
            for (i, n) in names.iter().enumerate() {
                let v = if let Some(a) = args.get(i) {
                    a.clone()
                } else if let Some((_, v)) = kw.iter().find(|(k, _)| php::to_string(k) == *n) {
                    v.clone()
                } else {
                    defaults.get(i).cloned().unwrap_or_default()
                };
                out.push((Value::from(n.as_str()), v));
            }
            let mut rest: Vec<(Value, Value)> = Vec::new();
            for (i, a) in args.iter().enumerate().skip(names.len()) {
                rest.push((Value::from((i - names.len()) as i64), a.clone()));
            }
            for (k, v) in kw {
                if !names.contains(&php::to_string(&k)) {
                    rest.push((k, v));
                }
            }
            out.push((Value::from("__rest"), php_array(rest)));
            Ok(Value::from_pairs(out))
        },
    );
    // `_self.(name)`: the macro called `name` (a macro variable), or undefined.
    env.add_function("__macro", |state: &State, name: Value| {
        let name = php::to_string(&name);
        match state.lookup(&name) {
            Some(v) if v.get_attr("arguments").is_ok_and(|a| !a.is_undefined()) => v,
            _ => Value::UNDEFINED,
        }
    });
    // Calls a callable value (a dynamic macro).
    env.add_function(
        "__call",
        |state: &mut State, f: Value, args: Rest<Value>| -> Result<Value, Error> {
            if f.is_undefined() {
                return Err(Error::new(
                    ErrorKind::UnknownFunction,
                    "macro is not defined",
                ));
            }
            f.call(state, &args)
        },
    );
    // The current context as a map (`loop.parent`).
    env.add_function("__context", |state: &State| {
        let mut pairs: Vec<(String, Value)> = Vec::new();
        for n in state.known_variables() {
            if n.starts_with("__") {
                continue;
            }
            if let Some(v) = state.lookup(&n) {
                pairs.push((n.to_string(), v));
            }
        }
        Value::from_pairs(pairs)
    });
    env.add_function("__add", |a: Value, b: Value| php_add(&a, &b));
    env.add_function("__sub", |a: Value, b: Value| {
        arith(&a, &b, i64::checked_sub, |x, y| x - y)
    });
    env.add_function("__mul", |a: Value, b: Value| {
        arith(&a, &b, i64::checked_mul, |x, y| x * y)
    });
    env.add_function("__div", |a: Value, b: Value| php_div(&a, &b));
    env.add_function("__mod", |a: Value, b: Value| php_mod(&a, &b));
    env.add_function("__pow", |a: Value, b: Value| php_pow(&a, &b));
    env.add_function("__floordiv", |a: Value, b: Value| -> Result<Value, Error> {
        let q = php_div(&a, &b)?;
        let f = f64::try_from(q.clone()).unwrap_or(0.0);
        Ok(Value::from(f.floor() as i64))
    });
    env.add_function("__neg", |a: Value| -> Result<Value, Error> {
        Ok(match num(&a)? {
            php::Num::Int(i) => match i.checked_neg() {
                Some(n) => Value::from(n),
                None => Value::from(-(i as f64)),
            },
            php::Num::Float(f) => Value::from(-f),
        })
    });
    let bit = |op: fn(i64, i64) -> i64| {
        move |a: Value, b: Value| -> Result<i64, Error> {
            Ok(op(php_int(num(&a)?), php_int(num(&b)?)))
        }
    };
    env.add_function("__bitand", bit(|x, y| x & y));
    env.add_function("__bitor", bit(|x, y| x | y));
    env.add_function("__bitxor", bit(|x, y| x ^ y));
    env.add_function("__t", |v: Value| php::truthy(&v));
    env.add_function("__eq", |a: Value, b: Value| php::loose_eq(&a, &b));
    env.add_function("__in", |a: Value, b: Value| -> Result<bool, Error> {
        // Twig `inFilter()` compares strings only: a Drupal `Markup` object
        // (what the `render` filter returns for a render array or a Link)
        // is neither a string nor Traversable, so `'<a' in x|render` is
        // FALSE in PHP (default_admin's table.html.twig).
        if b.is_safe() && b.kind() == ValueKind::String {
            return Ok(false);
        }
        // An `Attribute` is Traversable over its value objects, which PHP
        // compares through `__toString()`: `'select-all' in cell.attributes`
        // is TRUE when the class list is exactly `select-all` (default_admin's
        // table.html.twig).
        if b.downcast_object_ref::<Attribute>().is_some() {
            let needle = php::to_string(&a);
            for k in b.try_iter()? {
                if b.get_item(&k)?.to_string() == needle {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        match b.kind() {
            ValueKind::String => {
                let hay = php::to_string(&b);
                Ok(hay.contains(&php::to_string(&a)))
            }
            _ => Ok(values_of(&b)?.iter().any(|x| php::loose_eq(&a, x))),
        }
    });
    env.add_function("__concat", |parts: Rest<Value>| {
        parts.iter().map(php::to_string).collect::<String>()
    });
    env.add_function("__coalesce", |a: Value, b: Value| {
        if a.is_undefined() || a.is_none() {
            b
        } else {
            a
        }
    });
    env.add_function(
        "__elvis",
        |a: Value, b: Value| if php::truthy(&a) { a } else { b },
    );
    env.add_function("__same", |a: Value, b: Value| {
        // PHP ===: same type and same value.
        a.kind() == b.kind() && a == b
    });
    env.add_function("__constant", |name: String| -> Result<Value, Error> {
        // PHP constants used by core templates.
        let name = name.trim_start_matches('\\');
        Ok(match name {
            "MARK_READ" => Value::from(0),
            "MARK_NEW" => Value::from(1),
            "MARK_UPDATED" => Value::from(2),
            "Drupal\\Core\\GeneratedLink::TAG" => Value::from("a"),
            "Drupal\\Core\\GeneratedNoLink::TAG" => Value::from("span"),
            "Drupal\\Core\\GeneratedButton::TAG" => Value::from("button"),
            "Drupal\\update\\UpdateManagerInterface::NOT_SECURE" => Value::from(1),
            "Drupal\\update\\UpdateManagerInterface::REVOKED" => Value::from(2),
            "Drupal\\update\\UpdateManagerInterface::NOT_SUPPORTED" => Value::from(3),
            "Drupal\\update\\UpdateManagerInterface::NOT_CURRENT" => Value::from(4),
            "Drupal\\update\\UpdateManagerInterface::CURRENT" => Value::from(5),
            other => return Err(unsupported(&format!("constant '{other}'"))),
        })
    });
    // Twig `starts with` / `ends with`: both sides must be strings.
    env.add_function("__starts_with", |a: Value, b: Value| {
        match (a.as_str(), b.as_str()) {
            (Some(a), Some(b)) => a.starts_with(b),
            _ => false,
        }
    });
    env.add_function("__ends_with", |a: Value, b: Value| {
        match (a.as_str(), b.as_str()) {
            (Some(a), Some(b)) => a.ends_with(b),
            _ => false,
        }
    });
    env.add_function("__xor", |a: Value, b: Value| {
        php::truthy(&a) != php::truthy(&b)
    });
    env.add_function(
        "__block",
        |state: &mut State, name: String| -> Result<Value, Error> {
            Ok(Value::from_safe_string(state.render_block(&name)?))
        },
    );
    // block('name', 'template'): the block of another template (its hierarchy).
    env.add_function(
        "__block_of",
        |state: &State, name: String, template: Option<Value>| -> Result<Value, Error> {
            let Some(t) = template.filter(|t| !t.is_none()) else {
                return Err(unsupported("block() without a template here"));
            };
            let tpl = state.env().get_template(&php::to_string(&t))?;
            let mut ctx: Vec<(String, Value)> = Vec::new();
            for n in state.known_variables() {
                if let Some(v) = state.lookup(&n) {
                    ctx.push((n.to_string(), v));
                }
            }
            let _nesting = NestingGuard::enter()?;
            let mut captured = tpl.render_captured(Value::from_pairs(ctx))?;
            let out = captured.with_state_mut(|st| st.render_block(&name))?;
            Ok(Value::from_safe_string(out))
        },
    );
    // `extends [a, b]`: the first template that exists (resolveTemplate()).
    env.add_function(
        "__resolve_template",
        |state: &State, names: Value| -> Result<Value, Error> {
            if names.kind() != ValueKind::Seq {
                return Ok(Value::from(php::to_string(&names)));
            }
            let list: Vec<String> = names.try_iter()?.map(|n| php::to_string(&n)).collect();
            for n in &list {
                if n.is_empty() {
                    continue;
                }
                match state.env().get_template(n) {
                    Ok(_) => return Ok(Value::from(n.clone())),
                    Err(e) if e.kind() == ErrorKind::TemplateNotFound => {}
                    Err(e) => return Err(e),
                }
            }
            Err(Error::new(
                ErrorKind::TemplateNotFound,
                format!(
                    "Unable to find one of the following templates: \"{}\".",
                    list.join("\", \"")
                ),
            ))
        },
    );
    env.add_function("__has_block", |state: &mut State, name: String| {
        // MiniJinja has no "block exists" query: render it and look at the error.
        state.render_block(&name).is_ok()
    });
    env.add_function("__values", |v: Value| values_of(&v));
    env.add_function("__pairs", |v: Value| pairs_of(&v));
    env.add_function("__item", |b: Value, k: Value| item(&b, &k));
    env.add_function("__slice", |v: Value, start: i64, len: Option<i64>| {
        slice(&v, start, len)
    });
    env.add_function(
        "__range",
        |a: Value, b: Value, step: Option<i64>| -> Result<Value, Error> {
            let step = step.unwrap_or(1).unsigned_abs().max(1) as usize;
            // PHP range('a', 'z'): one-byte strings that are not numeric.
            let letter = |v: &Value| -> Option<u8> {
                let s = v.as_str()?;
                (php::numeric_string(s).is_none() && !s.is_empty()).then(|| s.as_bytes()[0])
            };
            if let (Some(x), Some(y)) = (letter(&a), letter(&b)) {
                let v: Vec<Value> = if x <= y {
                    (x..=y)
                        .step_by(step)
                        .map(|c| Value::from((c as char).to_string()))
                        .collect()
                } else {
                    (y..=x)
                        .rev()
                        .step_by(step)
                        .map(|c| Value::from((c as char).to_string()))
                        .collect()
                };
                return Ok(Value::from(v));
            }
            let (Ok(php::Num::Int(x)), Ok(php::Num::Int(y))) = (php::to_num(&a), php::to_num(&b))
            else {
                return Err(unsupported("range() over non-integers"));
            };
            let v: Vec<Value> = if x <= y {
                (x..=y).step_by(step).map(Value::from).collect()
            } else {
                (y..=x).rev().step_by(step).map(Value::from).collect()
            };
            Ok(Value::from(v))
        },
    );
    env.add_function("__cmp", |a: Value, b: Value| -> i64 {
        match a.partial_cmp(&b) {
            Some(std::cmp::Ordering::Less) => -1,
            Some(std::cmp::Ordering::Greater) => 1,
            _ => 0,
        }
    });
    env.add_function(
        "__matches",
        // preg_match() returns 1 or 0 (printed as such).
        |a: Value, b: Value| -> Result<i64, Error> {
            let Some(pattern) = b.as_str() else {
                return Err(Error::new(
                    ErrorKind::InvalidOperation,
                    "The \"matches\" operator expects a string as regular expression.",
                ));
            };
            php::preg_match(pattern, &php::to_string(&a))
                .map(i64::from)
                .map_err(|e| Error::new(ErrorKind::InvalidOperation, e))
        },
    );
    env.add_function(
        "__include",
        |state: &State, name: Value, vars: Option<Value>, kwargs: Kwargs| -> Result<Value, Error> {
            let with_context: bool = kwargs.get::<Option<bool>>("with_context")?.unwrap_or(true);
            let ignore_missing: bool = kwargs
                .get::<Option<bool>>("ignore_missing")?
                .unwrap_or(false);
            // Twig's named argument for the variables; `sandboxed` is accepted
            // and has no effect (Drupal sandboxes every template).
            let vars = match kwargs.get::<Option<Value>>("variables")? {
                Some(v) => Some(v),
                None => vars,
            };
            let _: Option<bool> = kwargs.get("sandboxed")?;
            kwargs.assert_all_used()?;
            // A list of names: the first template that exists (Twig resolveTemplate()).
            let names: Vec<String> = if name.kind() == ValueKind::Seq {
                name.try_iter()?.map(|n| php::to_string(&n)).collect()
            } else {
                vec![php::to_string(&name)]
            };
            let mut found = None;
            let mut last_err = None;
            for n in &names {
                match state.env().get_template(n) {
                    Ok(t) => {
                        found = Some(t);
                        break;
                    }
                    Err(e) if e.kind() == ErrorKind::TemplateNotFound => last_err = Some(e),
                    Err(e) => return Err(e),
                }
            }
            let tpl = match (found, last_err) {
                (Some(t), _) => t,
                (None, _) if ignore_missing => {
                    return Ok(Value::from_safe_string(String::new()));
                }
                (None, Some(e)) => return Err(e),
                (None, None) => {
                    return Err(Error::new(
                        ErrorKind::TemplateNotFound,
                        "empty template list",
                    ));
                }
            };
            let mut ctx: Vec<(String, Value)> = Vec::new();
            if with_context {
                for n in state.known_variables() {
                    if let Some(v) = state.lookup(&n) {
                        ctx.push((n.to_string(), v));
                    }
                }
            }
            if let Some(vars) = vars
                && vars.kind() == ValueKind::Map
            {
                for k in vars.try_iter()? {
                    let v = vars.get_item(&k)?;
                    let k = php::to_string(&k);
                    ctx.retain(|(n, _)| *n != k);
                    ctx.push((k, v));
                }
            }
            let _nesting = NestingGuard::enter()?;
            let out = match tpl.render(Value::from_pairs(ctx)) {
                Ok(out) => out,
                // `{% embed missing ignore missing %}`: the parent is missing.
                Err(e)
                    if ignore_missing
                        && e.kind() == ErrorKind::TemplateNotFound
                        && names.iter().any(|n| n.contains("#embed")) =>
                {
                    String::new()
                }
                Err(e) => return Err(e),
            };
            Ok(Value::from_safe_string(out))
        },
    );
    env.add_function(
        "__trans",
        |text: String, args: Value, options: Option<Value>| -> Result<Value, Error> {
            let (context, langcode) = translation_options(options.as_ref());
            let text = rupal_string_translation::translate_in(&text, &context, langcode.as_deref());
            Ok(Value::from_safe_string(format_placeholders(&text, &args)?))
        },
    );
    env.add_function(
        "__format_plural",
        |count: Value,
         singular: String,
         plural: String,
         args: Value,
         options: Option<Value>|
         -> Result<Value, Error> {
            let n = count.as_i64().unwrap_or(0).abs();
            let (context, langcode) = translation_options(options.as_ref());
            #[allow(clippy::cast_precision_loss)]
            let text = rupal_string_translation::format_plural(
                n as f64,
                &singular,
                &plural,
                &context,
                langcode.as_deref(),
            );
            let mut pairs: Vec<(Value, Value)> = Vec::new();
            if args.kind() == ValueKind::Map {
                for k in args.try_iter()? {
                    let v = args.get_item(&k)?;
                    pairs.push((k, v));
                }
            }
            pairs.push((Value::from("@count"), Value::from(n)));
            Ok(Value::from_safe_string(format_placeholders(
                &text,
                &Value::from_pairs(pairs),
            )?))
        },
    );
}

/// `FormattableMarkup::placeholderFormat()` (`@`, `%`, `:` placeholders).
pub fn format_placeholders(text: &str, args: &Value) -> Result<String, Error> {
    if args.kind() != ValueKind::Map {
        return Ok(text.to_string());
    }
    let mut out = text.to_string();
    // strtr() semantics: longer keys first.
    let mut keys: Vec<Value> = args.try_iter()?.collect();
    keys.sort_by_key(|k| std::cmp::Reverse(php::to_string(k).len()));
    let mut replacements: Vec<(String, String)> = Vec::new();
    for k in keys {
        let key = php::to_string(&k);
        let v = args.get_item(&k)?;
        let value = if is_markup(&v) {
            print_value(&v)?
        } else if v.kind() == ValueKind::Map || v.kind() == ValueKind::Seq {
            render_element(&v)?
        } else {
            php::html_escape(&php::to_string(&v))
        };
        let replacement = match key.chars().next() {
            Some('%') => format!("<em class=\"placeholder\">{value}</em>"),
            _ => value,
        };
        replacements.push((key, replacement));
    }
    // Single pass replacement, like strtr().
    let mut result = String::with_capacity(out.len());
    let mut rest = out.as_str();
    'outer: while !rest.is_empty() {
        for (k, r) in &replacements {
            if !k.is_empty() && rest.starts_with(k.as_str()) {
                result.push_str(r);
                rest = &rest[k.len()..];
                continue 'outer;
            }
        }
        let mut chars = rest.chars();
        if let Some(c) = chars.next() {
            result.push(c);
        }
        rest = chars.as_str();
    }
    out = result;
    Ok(out)
}

/// `http_build_query($v, '', '&', PHP_QUERY_RFC3986)`.
fn build_query(v: &Value, prefix: Option<&str>, out: &mut Vec<String>) -> Result<(), Error> {
    for (k, x) in key_values(v)? {
        let key = php::to_string(&k);
        let name = match prefix {
            Some(p) => format!("{p}[{key}]"),
            None => key,
        };
        match x.kind() {
            ValueKind::Undefined | ValueKind::None => {}
            ValueKind::Seq | ValueKind::Map => build_query(&x, Some(&name), out)?,
            ValueKind::Bool => out.push(format!(
                "{}={}",
                crate::escape::raw_url_encode(&name),
                i32::from(x.is_true())
            )),
            _ => out.push(format!(
                "{}={}",
                crate::escape::raw_url_encode(&name),
                crate::escape::raw_url_encode(&php::to_string(&x))
            )),
        }
    }
    Ok(())
}

/// PHP `strip_tags($s, $allowed)` (simplified state machine: tags, comments).
fn strip_tags(s: &str, allowed: &str) -> String {
    let allowed: Vec<String> = allowed
        .split('<')
        .filter_map(|t| t.split('>').next())
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find('>') else {
            rest = "";
            break;
        };
        let tag = &tail[..=end];
        let name: String = tag[1..]
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if !name.is_empty() && allowed.contains(&name) {
            out.push_str(tag);
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// PHP `number_format()`.
fn number_format(x: f64, decimals: i64, point: &str, sep: &str) -> String {
    let d = decimals.max(0) as usize;
    let factor = 10f64.powi(d as i32);
    let r = (x * factor).round() / factor;
    let s = format!("{:.*}", d, r.abs());
    let (int, frac) = s.split_once('.').unwrap_or((s.as_str(), ""));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push_str(sep);
        }
        grouped.push(c);
    }
    let sign = if r < 0.0 { "-" } else { "" };
    if d == 0 {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}{point}{frac}")
    }
}

/// A random index below `n` (Twig's random()/shuffle(); not for security).
fn random_below(n: usize) -> usize {
    use std::hash::{BuildHasher, Hasher};
    if n == 0 {
        return 0;
    }
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_usize(n);
    (h.finish() % n as u64) as usize
}

fn shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        items.swap(i, random_below(i + 1));
    }
}

fn slice(v: &Value, start: i64, len: Option<i64>) -> Result<Value, Error> {
    let fix = |n: usize| -> (usize, usize) {
        let s = if start < 0 {
            n.saturating_sub(start.unsigned_abs() as usize)
        } else {
            (start as usize).min(n)
        };
        let e = match len {
            None => n,
            Some(l) if l < 0 => n.saturating_sub(l.unsigned_abs() as usize).max(s),
            Some(l) => (s + l as usize).min(n),
        };
        (s, e)
    };
    if let Some(s) = v.as_str() {
        let chars: Vec<char> = s.chars().collect();
        let (a, b) = fix(chars.len());
        return Ok(Value::from(chars[a..b].iter().collect::<String>()));
    }
    let items = values_of(v)?;
    let (a, b) = fix(items.len());
    Ok(Value::from(items[a..b].to_vec()))
}

// ---------------------------------------------------------------------------
// Twig core filters with PHP semantics
// ---------------------------------------------------------------------------

fn register_twig_filters(env: &mut Environment<'static>) {
    // Callable filters: `f` is an arrow function (a macro, see translate.rs)
    // called with (value, key) like Twig's `$arrow($v, $k)`.
    env.add_filter(
        "twig_filter",
        |state: &mut State, v: Value, f: Value| -> Result<Value, Error> {
            let mut pairs = Vec::new();
            for (k, item) in key_values(&v)? {
                if php::truthy(&call_arrow(state, &f, &[item.clone(), k.clone()])?) {
                    pairs.push((k, item));
                }
            }
            Ok(php_array(pairs))
        },
    );
    env.add_filter(
        "twig_map",
        |state: &mut State, v: Value, f: Value| -> Result<Value, Error> {
            let mut pairs = Vec::new();
            for (k, item) in key_values(&v)? {
                let r = call_arrow(state, &f, &[item, k.clone()])?;
                pairs.push((k, r));
            }
            Ok(php_array(pairs))
        },
    );
    env.add_filter(
        "reduce",
        |state: &mut State, v: Value, f: Value, initial: Option<Value>| -> Result<Value, Error> {
            let mut carry = initial.unwrap_or_default();
            for (k, item) in key_values(&v)? {
                carry = call_arrow(state, &f, &[carry, item, k])?;
            }
            Ok(carry)
        },
    );
    env.add_filter(
        "find",
        |state: &mut State, v: Value, f: Value| -> Result<Value, Error> {
            for (k, item) in key_values(&v)? {
                if php::truthy(&call_arrow(state, &f, &[item.clone(), k])?) {
                    return Ok(item);
                }
            }
            Ok(Value::from(()))
        },
    );
    env.add_filter(
        "invoke",
        |state: &mut State, f: Value, args: Rest<Value>| -> Result<Value, Error> {
            call_arrow(state, &f, &args)
        },
    );
    // `|sort(arrow)`: uasort() (keys kept; PHP 8 sorting is stable).
    env.add_filter(
        "twig_sort",
        |state: &mut State, v: Value, f: Value| -> Result<Value, Error> {
            let mut pairs = key_values(&v)?;
            let mut failed = None;
            pairs.sort_by(|a, b| {
                if failed.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                match call_arrow(state, &f, &[a.1.clone(), b.1.clone()]) {
                    Ok(r) => {
                        let n = php::to_num(&r).map(php::Num::as_f64).unwrap_or(0.0);
                        n.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
                    }
                    Err(e) => {
                        failed = Some(e);
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if let Some(e) = failed {
                return Err(e);
            }
            Ok(Value::from_pairs(pairs))
        },
    );
    // array_column($array, $column, $index).
    env.add_filter(
        "column",
        |v: Value, column: Value, index: Option<Value>| -> Result<Value, Error> {
            let mut pairs = Vec::new();
            let mut next = 0i64;
            for row in values_of(&v)? {
                let x = item(&row, &column)?;
                if x.is_undefined() {
                    continue;
                }
                let key = match &index {
                    Some(i) if !i.is_none() => {
                        let k = item(&row, i)?;
                        if k.is_undefined() {
                            None
                        } else {
                            Some(php_key(&Value::from(php::to_string(&k))))
                        }
                    }
                    _ => None,
                };
                let key = key.unwrap_or_else(|| {
                    let k = Value::from(next);
                    next += 1;
                    k
                });
                if let Some(i) = key.as_i64() {
                    next = next.max(i + 1);
                }
                pairs.retain(|(pk, _): &(Value, Value)| pk != &key);
                pairs.push((key, x));
            }
            Ok(php_array(pairs))
        },
    );
    env.add_test("twig_empty", |v: Value| php::is_empty(&v));
    // Rupal templates (plain Jinja2): `x is empty`
    // with PHP's `empty()` (an empty render array, "", "0", 0, none).
    env.add_test("empty", |v: Value| php::is_empty(&v));
    // `is null`: an undefined variable is null (strict_variables off).
    env.add_test("twig_null", |v: Value| v.is_none() || v.is_undefined());
    env.add_test("twig_iterable", |v: Value| {
        matches!(
            v.kind(),
            ValueKind::Seq | ValueKind::Map | ValueKind::Iterable
        )
    });
    env.add_filter("length", |v: Value| -> Result<usize, Error> {
        Ok(match v.kind() {
            ValueKind::Undefined | ValueKind::None => 0,
            ValueKind::Seq | ValueKind::Map | ValueKind::Iterable => values_of(&v)?.len(),
            _ => php::to_string(&v).chars().count(),
        })
    });
    env.add_filter("default", |v: Value, d: Option<Value>| {
        if php::is_empty(&v) {
            d.unwrap_or_else(|| Value::from(""))
        } else {
            v
        }
    });
    env.add_filter("first", |v: Value| -> Result<Value, Error> {
        if let Some(s) = v.as_str() {
            return Ok(Value::from(
                s.chars().next().map(String::from).unwrap_or_default(),
            ));
        }
        Ok(values_of(&v)?.into_iter().next().unwrap_or_default())
    });
    env.add_filter("last", |v: Value| -> Result<Value, Error> {
        if let Some(s) = v.as_str() {
            return Ok(Value::from(
                s.chars().last().map(String::from).unwrap_or_default(),
            ));
        }
        Ok(values_of(&v)?.into_iter().last().unwrap_or_default())
    });
    env.add_filter(
        "join",
        |v: Value, glue: Option<String>, and: Option<String>| -> Result<String, Error> {
            // `(array) $value` for a scalar: one item.
            let items: Vec<String> = if v.kind() == ValueKind::String {
                vec![php::to_string(&v)]
            } else {
                values_of(&v)?.iter().map(php::to_string).collect()
            };
            let glue = glue.unwrap_or_default();
            Ok(match (and, items.len()) {
                (Some(and), n) if n > 1 => {
                    format!("{}{and}{}", items[..n - 1].join(&glue), items[n - 1])
                }
                _ => items.join(&glue),
            })
        },
    );
    env.add_filter("keys", |v: Value| -> Result<Value, Error> {
        match v.kind() {
            ValueKind::Map => Ok(Value::from(
                v.try_iter()?.map(|k| php_key(&k)).collect::<Vec<_>>(),
            )),
            _ => Ok(Value::from(
                (0..values_of(&v)?.len())
                    .map(Value::from)
                    .collect::<Vec<_>>(),
            )),
        }
    });
    env.add_filter("merge", |a: Value, b: Value| -> Result<Value, Error> {
        if a.kind() == ValueKind::Map || b.kind() == ValueKind::Map {
            let mut pairs: Vec<(Value, Value)> = pairs_of(&a)?
                .into_iter()
                .filter_map(|p| Some((p.get_item_by_index(0).ok()?, p.get_item_by_index(1).ok()?)))
                .collect();
            for p in pairs_of(&b)? {
                let (k, v) = (p.get_item_by_index(0)?, p.get_item_by_index(1)?);
                pairs.retain(|(pk, _)| pk != &k);
                pairs.push((k, v));
            }
            return Ok(Value::from_pairs(pairs));
        }
        let mut items = values_of(&a)?;
        items.extend(values_of(&b)?);
        Ok(Value::from(items))
    });
    // Twig casts null to '' (MiniJinja's own filters print "none").
    env.add_filter("lower", |s: Value| php::to_string(&s).to_lowercase());
    env.add_filter("upper", |s: Value| php::to_string(&s).to_uppercase());
    env.add_filter("title", |s: Value| {
        // mb_convert_case(MB_CASE_TITLE): first letter of each word upper.
        let mut out = String::new();
        let mut prev_letter = false;
        for c in php::to_string(&s).chars() {
            if prev_letter {
                out.extend(c.to_lowercase());
            } else {
                out.extend(c.to_uppercase());
            }
            prev_letter = c.is_alphanumeric() || c == '\'';
        }
        out
    });
    env.add_filter("capitalize", |s: Value| {
        let s = php::to_string(&s).to_lowercase();
        let mut c = s.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    });
    env.add_filter(
        "trim",
        |v: Value, chars: Option<String>, side: Option<String>| -> Result<Value, Error> {
            let s = php::to_string(&v);
            // Trimming a safe string with the default mask keeps it safe.
            let keep_safe = v.is_safe() && chars.is_none();
            let set: Vec<char> = chars.map_or_else(
                || vec![' ', '\t', '\n', '\r', '\0', '\x0B'],
                |c| c.chars().collect(),
            );
            let out = match side.as_deref() {
                Some("left") => s.trim_start_matches(|c| set.contains(&c)).to_string(),
                Some("right") => s.trim_end_matches(|c| set.contains(&c)).to_string(),
                None | Some("both") => s.trim_matches(|c| set.contains(&c)).to_string(),
                Some(_) => {
                    return Err(Error::new(
                        ErrorKind::InvalidOperation,
                        "Trimming side must be \"left\", \"right\" or \"both\".",
                    ));
                }
            };
            Ok(if keep_safe {
                Value::from_safe_string(out)
            } else {
                Value::from(out)
            })
        },
    );
    env.add_filter("replace", |s: Value, map: Value| -> Result<String, Error> {
        let mut out = php::to_string(&s);
        for p in pairs_of(&map)? {
            let (k, v) = (p.get_item_by_index(0)?, p.get_item_by_index(1)?);
            out = out.replace(&php::to_string(&k), &php::to_string(&v));
        }
        Ok(out)
    });
    env.add_filter("striptags", |s: Value, allowed: Option<String>| {
        strip_tags(&php::to_string(&s), allowed.as_deref().unwrap_or(""))
    });
    // `pre_escape: html`: the input is escaped first when autoescape is on.
    // The separator argument is the test extension's nl2br (core has none).
    env.add_filter("nl2br", |state: &State, s: Value, sep: Option<Value>| {
        let escaped = pre_escape(state, &s);
        let sep = sep.map_or_else(|| "<br />".to_string(), |v| php::to_string(&v));
        Value::from_safe_string(escaped.replace('\n', &format!("{sep}\n")))
    });
    env.add_filter("spaceless", |state: &State, s: Value| {
        let s = pre_escape(state, &s);
        let mut out = String::new();
        let mut pending = String::new();
        let mut after_gt = false;
        for c in s.trim().chars() {
            if after_gt && c.is_whitespace() {
                pending.push(c);
                continue;
            }
            if c == '<' && after_gt {
                pending.clear();
            }
            out.push_str(&pending);
            pending.clear();
            out.push(c);
            after_gt = c == '>';
        }
        Value::from_safe_string(out)
    });
    env.add_filter("json_encode", |v: Value| -> Result<String, Error> {
        serde_json::to_string(&v)
            .map_err(|e| Error::new(ErrorKind::InvalidOperation, e.to_string()))
    });
    // array_reverse($a, $preserveKeys): string keys are always kept.
    env.add_filter(
        "reverse",
        |v: Value, preserve_keys: Option<bool>| -> Result<Value, Error> {
            if !matches!(
                v.kind(),
                ValueKind::Seq | ValueKind::Map | ValueKind::Iterable
            ) {
                return Ok(Value::from(
                    php::to_string(&v).chars().rev().collect::<String>(),
                ));
            }
            let mut pairs = key_values(&v)?;
            pairs.reverse();
            if !preserve_keys.unwrap_or(false) {
                let mut next = 0i64;
                for (k, _) in &mut pairs {
                    if k.as_i64().is_some() {
                        *k = Value::from(next);
                        next += 1;
                    }
                }
            }
            Ok(php_array(pairs))
        },
    );
    // batch(): array_chunk($items, ceil($size), $preserveKeys) plus the fill.
    env.add_filter(
        "batch",
        |v: Value,
         size: Value,
         fill: Option<Value>,
         preserve_keys: Option<bool>|
         -> Result<Value, Error> {
            let size = f64::try_from(size.clone()).unwrap_or(1.0).ceil().max(1.0) as usize;
            let preserve = preserve_keys.unwrap_or(true);
            let pairs = key_values(&v)?;
            let mut chunks: Vec<Value> = Vec::new();
            let n = pairs.chunks(size).len();
            for (ci, chunk) in pairs.chunks(size).enumerate() {
                let mut c: Vec<(Value, Value)> = if preserve {
                    chunk.to_vec()
                } else {
                    chunk
                        .iter()
                        .enumerate()
                        .map(|(i, (_, x))| (Value::from(i as i64), x.clone()))
                        .collect()
                };
                if ci + 1 == n
                    && let Some(f) = &fill
                    && !f.is_none()
                {
                    let mut next = c
                        .iter()
                        .filter_map(|(k, _)| k.as_i64())
                        .max()
                        .map_or(0, |m| m + 1);
                    while c.len() < size {
                        c.push((Value::from(next), f.clone()));
                        next += 1;
                    }
                }
                chunks.push(php_array(c));
            }
            Ok(Value::from(chunks))
        },
    );
    env.add_filter(
        "round",
        |v: Value, precision: Option<i64>, method: Option<String>| -> Result<Value, Error> {
            let x = php::to_num(&v).map(php::Num::as_f64).unwrap_or(0.0);
            let p = precision.unwrap_or(0);
            let factor = 10f64.powi(p as i32);
            let r = match method.as_deref().unwrap_or("common") {
                "common" => (x * factor).round() / factor,
                "ceil" => (x * factor).ceil() / factor,
                "floor" => (x * factor).floor() / factor,
                _ => {
                    return Err(Error::new(
                        ErrorKind::InvalidOperation,
                        "The \"round\" filter only supports the \"common\", \"ceil\", and \"floor\" methods.",
                    ));
                }
            };
            Ok(Value::from(r))
        },
    );
    env.add_filter(
        "number_format",
        |v: Value, decimals: Option<i64>, point: Option<String>, sep: Option<String>| {
            let x = php::to_num(&v).map(php::Num::as_f64).unwrap_or(0.0);
            number_format(
                x,
                decimals.unwrap_or(0),
                point.as_deref().unwrap_or("."),
                sep.as_deref().unwrap_or(","),
            )
        },
    );
    env.add_filter("shuffle", |v: Value| -> Result<Value, Error> {
        if matches!(
            v.kind(),
            ValueKind::Seq | ValueKind::Map | ValueKind::Iterable
        ) {
            let mut items = values_of(&v)?;
            shuffle(&mut items);
            return Ok(Value::from(items));
        }
        let mut chars: Vec<char> = php::to_string(&v).chars().collect();
        shuffle(&mut chars);
        Ok(Value::from(chars.into_iter().collect::<String>()))
    });
    env.add_function(
        "random",
        |values: Option<Value>, max: Option<Value>| -> Result<Value, Error> {
            let v = values.unwrap_or_default();
            match v.kind() {
                ValueKind::String => {
                    let chars: Vec<char> = php::to_string(&v).chars().collect();
                    if chars.is_empty() {
                        return Ok(Value::from(""));
                    }
                    Ok(Value::from(chars[random_below(chars.len())].to_string()))
                }
                ValueKind::Seq | ValueKind::Map | ValueKind::Iterable => {
                    let items = values_of(&v)?;
                    if items.is_empty() {
                        return Err(Error::new(
                            ErrorKind::InvalidOperation,
                            "The \"random\" function cannot pick from an empty sequence or mapping.",
                        ));
                    }
                    Ok(items[random_below(items.len())].clone())
                }
                _ => {
                    let (lo, hi) = match (php::to_num(&v), max.map(|m| php::to_num(&m))) {
                        (Ok(php::Num::Int(a)), Some(Ok(php::Num::Int(b)))) => (a.min(b), a.max(b)),
                        (Ok(php::Num::Int(a)), None) if !v.is_none() && !v.is_undefined() => {
                            (a.min(0), a.max(0))
                        }
                        _ => (0, i64::from(i32::MAX)),
                    };
                    let span = (hi - lo) as usize + 1;
                    Ok(Value::from(lo + random_below(span) as i64))
                }
            }
        },
    );
    env.add_filter("slice", |v: Value, start: i64, len: Option<i64>| {
        slice(&v, start, len)
    });
    env.add_filter("split", |s: Value, delim: String, limit: Option<i64>| {
        let s = php::to_string(&s);
        let parts: Vec<Value> = if delim.is_empty() {
            // mb_str_split() in chunks of `limit` characters.
            let chars: Vec<char> = s.chars().collect();
            let size = limit.filter(|l| *l > 1).unwrap_or(1) as usize;
            if chars.len() < size {
                vec![Value::from(s)]
            } else {
                chars
                    .chunks(size)
                    .map(|c| Value::from(c.iter().collect::<String>()))
                    .collect()
            }
        } else {
            // explode(): limit > 0 keeps the rest in the last part, limit < 0
            // drops -limit parts from the end, 0 is 1.
            let all: Vec<&str> = s.split(delim.as_str()).collect();
            match limit {
                None => all.into_iter().map(Value::from).collect(),
                Some(l) if l >= 0 => s
                    .splitn(l.max(1) as usize, delim.as_str())
                    .map(Value::from)
                    .collect(),
                Some(l) => {
                    let keep = all.len().saturating_sub(l.unsigned_abs() as usize);
                    all[..keep].iter().map(|x| Value::from(*x)).collect()
                }
            }
        };
        Value::from(parts)
    });
    env.add_filter("format", |fmt: Value, args: Rest<Value>| {
        let fmt = php::to_string(&fmt);
        let mut out = String::new();
        let mut it = args.iter();
        let mut chars = fmt.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '%' {
                match chars.next() {
                    Some('%') => out.push('%'),
                    Some(_) => out.push_str(&it.next().map(php::to_string).unwrap_or_default()),
                    None => out.push('%'),
                }
            } else {
                out.push(c);
            }
        }
        out
    });
    // rawurlencode() for strings, http_build_query(RFC 3986) for arrays.
    env.add_filter("url_encode", |v: Value| -> Result<String, Error> {
        if matches!(v.kind(), ValueKind::Seq | ValueKind::Map) {
            let mut parts = Vec::new();
            build_query(&v, None, &mut parts)?;
            return Ok(parts.join("&"));
        }
        Ok(crate::escape::raw_url_encode(&php::to_string(&v)))
    });
    env.add_filter(
        "date",
        |_v: Value, _f: Option<Value>| -> Result<Value, Error> {
            Err(unsupported("filter 'date'"))
        },
    );
    env.add_function("max", |args: Rest<Value>| -> Result<Value, Error> {
        let items = if args.len() == 1 {
            values_of(&args[0])?
        } else {
            args.0.clone()
        };
        Ok(items
            .into_iter()
            .reduce(|a, b| if b > a { b } else { a })
            .unwrap_or_default())
    });
    env.add_function("min", |args: Rest<Value>| -> Result<Value, Error> {
        let items = if args.len() == 1 {
            values_of(&args[0])?
        } else {
            args.0.clone()
        };
        Ok(items
            .into_iter()
            .reduce(|a, b| if b < a { b } else { a })
            .unwrap_or_default())
    });
    env.add_function("cycle", |v: Value, pos: i64| -> Result<Value, Error> {
        let items = values_of(&v)?;
        if items.is_empty() {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                "The \"cycle\" function expects a non-empty sequence.",
            ));
        }
        Ok(items[pos.rem_euclid(items.len() as i64) as usize].clone())
    });
    env.add_function("dump", |_args: Rest<Value>| {
        Value::from_safe_string(String::new())
    });
}

// ---------------------------------------------------------------------------
// Drupal extension (Drupal\Core\Template\TwigExtension)
// ---------------------------------------------------------------------------

/// A `Drupal\Core\Url` stand-in: an already generated URL string.
#[derive(Debug)]
pub struct Url(pub String);

impl Object for Url {
    fn repr(self: &Arc<Self>) -> minijinja::value::ObjectRepr {
        minijinja::value::ObjectRepr::Plain
    }

    fn call_method(
        self: &Arc<Self>,
        _state: &mut State<'_, '_>,
        method: &str,
        _args: &[Value],
    ) -> Result<Value, Error> {
        match method {
            "toString" => Ok(Value::from(self.0.clone())),
            _ => Err(Error::from(ErrorKind::UnknownMethod)),
        }
    }

    fn render(self: &Arc<Self>, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result
    where
        Self: Sized + 'static,
    {
        f.write_str(&self.0)
    }
}

/// A `Drupal\Core\Url` stand-in with the attributes that
/// `LinkGenerator::generate()` puts on its `<a>`: the URL's `attributes`
/// option and, for `set_active_class`, `data-drupal-link-system-path`
/// (`link(text, url)` prints them after `href`).
#[derive(Debug)]
pub struct LinkUrl {
    /// The generated URL string.
    pub href: String,
    /// The link attributes (a map).
    pub attributes: Value,
    /// `getRouteName()` of a routed URL (`None`: unrouted).
    pub route_name: Option<String>,
    /// `getOptions()` (a map).
    pub options: Value,
}

impl LinkUrl {
    /// Twig `url.name`: `isRouted()`, `getRouteName()`, `getOptions()`
    /// (navigation-menu.html.twig reads them).
    fn attribute(&self, name: &str) -> Option<Value> {
        match name {
            "isRouted" | "routed" => Some(Value::from(self.route_name.is_some())),
            "routeName" | "getRouteName" => Some(
                self.route_name
                    .as_ref()
                    .map_or_else(|| Value::from(()), |n| Value::from(n.clone())),
            ),
            "options" | "getOptions" => Some(self.options.clone()),
            _ => None,
        }
    }
}

impl Object for LinkUrl {
    fn repr(self: &Arc<Self>) -> minijinja::value::ObjectRepr {
        minijinja::value::ObjectRepr::Plain
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        self.attribute(key.as_str()?)
    }

    fn call_method(
        self: &Arc<Self>,
        _state: &mut State<'_, '_>,
        method: &str,
        _args: &[Value],
    ) -> Result<Value, Error> {
        match method {
            "toString" => Ok(Value::from(self.href.clone())),
            // `Url::getOption($name)` (entity-add-list.html.twig of
            // default_admin): NULL for a missing option.
            "getOption" => Ok(_args
                .first()
                .and_then(|name| self.options.get_item(name).ok())
                .filter(|v| !v.is_undefined())
                .unwrap_or_else(|| Value::from(()))),
            other => self
                .attribute(other)
                .ok_or_else(|| Error::from(ErrorKind::UnknownMethod)),
        }
    }

    fn render(self: &Arc<Self>, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result
    where
        Self: Sized + 'static,
    {
        f.write_str(&self.href)
    }
}

fn drupal_escape(v: &Value) -> Result<Value, Error> {
    Ok(Value::from_safe_string(print_value(v)?))
}

/// The input of a `pre_escape: html` filter: HTML-escaped unless it is safe
/// or autoescape is off.
fn pre_escape(state: &State, v: &Value) -> String {
    if v.is_safe() || matches!(state.auto_escape(), AutoEscape::None) {
        php::to_string(v)
    } else {
        php::html_escape(&php::to_string(v))
    }
}

fn escape_error(e: String) -> Error {
    Error::new(ErrorKind::InvalidOperation, e)
}

/// The explicit `|escape(strategy)` filter (Drupal `TwigExtension::escapeFilter()`
/// with `$autoescape = FALSE`): markup is escaped again (only autoescape keeps
/// it), render arrays are rendered, `0` stays `0`, empty values print nothing.
fn escape_filter(v: &Value, strategy: &str) -> Result<Value, Error> {
    if v.is_number() && !php::truthy(v) {
        return Ok(Value::from(0));
    }
    if php::loose_eq(v, &Value::from(())) {
        return Ok(Value::from(()));
    }
    if matches!(v.kind(), ValueKind::Map | ValueKind::Seq)
        && v.downcast_object_ref::<Attribute>().is_none()
    {
        return Ok(Value::from_safe_string(render_element(v)?));
    }
    let s = if let Some(h) = v.downcast_object_ref::<HostObject>() {
        h.to_php_string()?
    } else {
        php::to_string(v)
    };
    Ok(Value::from_safe_string(
        crate::escape::escape(&s, strategy).map_err(escape_error)?,
    ))
}

/// Autoescape with a strategy other than `html` (`{% autoescape 'js' %}`, the
/// translator wraps each print): safe values are kept unless `force` (the
/// expression's own escaping was for another strategy).
fn autoescape_value(v: &Value, strategy: &str, force: bool) -> Result<Value, Error> {
    if v.is_safe() && !force {
        return Ok(v.clone());
    }
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => Ok(Value::from_safe_string(String::new())),
        ValueKind::Map | ValueKind::Seq if v.downcast_object_ref::<Attribute>().is_none() => {
            Ok(Value::from_safe_string(render_element(v)?))
        }
        _ => {
            let s = if let Some(h) = v.downcast_object_ref::<HostObject>() {
                h.to_php_string()?
            } else {
                php::to_string(v)
            };
            Ok(Value::from_safe_string(
                crate::escape::escape(&s, strategy).map_err(escape_error)?,
            ))
        }
    }
}

/// `$options['context']` and `$options['langcode']` of `t()` /
/// `formatPlural()`.
fn translation_options(options: Option<&Value>) -> (String, Option<String>) {
    let Some(o) = options.filter(|o| o.kind() == ValueKind::Map) else {
        return (String::new(), None);
    };
    let get = |k: &str| {
        o.get_attr(k)
            .ok()
            .filter(|v| !v.is_undefined() && !v.is_none())
            .map(|v| php::to_string(&v))
    };
    (get("context").unwrap_or_default(), get("langcode"))
}

fn register_drupal(env: &mut Environment<'static>) {
    let t = |v: Value, args: Option<Value>, options: Option<Value>| -> Result<Value, Error> {
        let text = php::to_string(&v);
        let (context, langcode) = translation_options(options.as_ref());
        let text = rupal_string_translation::translate_in(&text, &context, langcode.as_deref());
        Ok(Value::from_safe_string(format_placeholders(
            &text,
            &args.unwrap_or_default(),
        )?))
    };
    env.add_filter("t", t);
    env.add_filter("trans", t);
    // Rupal templates: `t('Text', {'@x': y})` as a function too.
    env.add_global("t", rupal_function(Value::from_function(t)));
    // Rupal templates: `x|items` yields (key, value) of a PHP array, a list
    // (index, value) as well as a map; `x|values` the values. Twig has no
    // such filters, so Twig templates do not change.
    env.add_filter("items", |v: Value| pairs_of(&v));
    env.add_filter("values", |v: Value| values_of(&v));
    env.add_filter("placeholder", |v: Value| -> Result<Value, Error> {
        let e = print_value(&v)?;
        Ok(Value::from_safe_string(format!(
            "<em class=\"placeholder\">{e}</em>"
        )))
    });
    env.add_filter(
        "drupal_escape",
        |v: Value, strategy: Option<String>, _charset: Option<Value>| {
            escape_filter(&v, strategy.as_deref().unwrap_or("html"))
        },
    );
    env.add_function(
        "__autoescape",
        |v: Value, strategy: String, force: Option<bool>| {
            autoescape_value(&v, &strategy, force.unwrap_or(false))
        },
    );
    env.add_filter(
        "safe_join",
        |v: Value, glue: Option<String>| -> Result<Value, Error> {
            let mut parts = Vec::new();
            for item in values_of(&v)? {
                parts.push(print_value(&item)?);
            }
            Ok(Value::from_safe_string(
                parts.join(&glue.unwrap_or_default()),
            ))
        },
    );
    env.add_filter(
        "without",
        |v: Value, keys: Rest<Value>| -> Result<Value, Error> {
            let mut names = Vec::new();
            for k in keys.iter() {
                if k.kind() == ValueKind::Seq {
                    names.extend(values_of(k)?.iter().map(php::to_string));
                } else {
                    names.push(php::to_string(k));
                }
            }
            if let Some(a) = v.downcast_object_ref::<Attribute>() {
                return Ok(Value::from_object(a.without(&names)));
            }
            if v.kind() == ValueKind::Map {
                let mut pairs = Vec::new();
                for k in v.try_iter()? {
                    if !names.contains(&php::to_string(&k)) {
                        let item = v.get_item(&k)?;
                        pairs.push((k, item));
                    }
                }
                return Ok(Value::from_pairs(pairs));
            }
            Ok(v)
        },
    );
    env.add_filter("clean_class", |v: Value| {
        php::get_class(&php::to_string(&v))
    });
    env.add_filter("clean_id", |v: Value| php::get_id(&php::to_string(&v)));
    env.add_filter("clean_unique_id", |v: Value| {
        php::get_id(&php::to_string(&v))
    });
    env.add_filter("render", |v: Value| -> Result<Value, Error> {
        match v.kind() {
            ValueKind::Map | ValueKind::Seq if !is_markup(&v) => {
                Ok(Value::from_safe_string(render_element(&v)?))
            }
            _ => Ok(v),
        }
    });
    env.add_filter("add_suggestion", |v: Value, _s: Value| v);
    env.add_filter(
        "format_date",
        |_v: Value, _rest: Rest<Value>| -> Result<Value, Error> {
            Err(unsupported("filter 'format_date'"))
        },
    );
    env.add_function("render_var", |v: Value| drupal_escape(&v));
    // TwigExtension::addClass(): the classes added to `#attributes` of a
    // render array, `#printed` removed (top-bar-page-action.html.twig).
    env.add_filter(
        "add_class",
        |v: Value, classes: Rest<Value>| -> Result<Value, Error> {
            if v.kind() != ValueKind::Map {
                return Err(Error::new(
                    ErrorKind::InvalidOperation,
                    "add_class: the value must be a render array",
                ));
            }
            let attributes = Attribute::from_value(&map_get(&v, "#attributes").unwrap_or_default());
            attributes.add_class(&classes);
            let mut pairs: Vec<(Value, Value)> = Vec::new();
            let mut replaced = false;
            for k in v.try_iter()? {
                match k.as_str() {
                    Some("#printed") => {}
                    Some("#attributes") => {
                        pairs.push((k, attributes.to_map()));
                        replaced = true;
                    }
                    _ => {
                        let item = v.get_item(&k)?;
                        pairs.push((k, item));
                    }
                }
            }
            if !replaced {
                pairs.push((Value::from("#attributes"), attributes.to_map()));
            }
            Ok(Value::from_pairs(pairs))
        },
    );
    env.add_function("create_attribute", |v: Option<Value>| {
        Value::from_object(Attribute::from_value(&v.unwrap_or_default()))
    });
    env.add_function("attach_library", |_name: String| {
        Value::from_safe_string(String::new())
    });
    // ComponentsTwigExtension::addAdditionalContext() (`attributes` only;
    // `componentMetadata` is set by `__component_metadata`).
    env.add_function(
        "__component_attributes",
        |attributes: Option<Value>, id: String, variant: Option<Value>| {
            component::component_attributes(
                &attributes.unwrap_or_default(),
                &id,
                &variant.unwrap_or_default(),
            )
        },
    );
    // IconsTwigExtension::getIconRenderable() (`icon()` is translated to
    // `__icon()`: a variable named `icon` must not hide it).
    env.add_function(
        "__icon",
        |pack_id: Option<Value>, icon_id: Option<Value>, settings: Option<Value>| {
            component::icon_renderable(
                &pack_id.unwrap_or_default(),
                &icon_id.unwrap_or_default(),
                settings,
            )
        },
    );
    env.add_function("active_theme", || "stark");
    // The path of the Drupal theme of the standalone engine (stark); a theme
    // manager sets the active theme's own.
    #[cfg(feature = "drupal-themes")]
    env.add_function("active_theme_path", || "core/themes/stark");
    env.add_function(
        "__path",
        |route: String, _params: Option<Value>, _opts: Option<Value>| -> Result<Value, Error> {
            match route.as_str() {
                "<front>" => Ok(Value::from_safe_string("/".into())),
                "<none>" => Ok(Value::from_safe_string(String::new())),
                other => Err(unsupported(&format!(
                    "path() for route '{other}' (needs the router)"
                ))),
            }
        },
    );
    env.add_function(
        "__url",
        |route: String, _params: Option<Value>, _opts: Option<Value>| -> Result<Value, Error> {
            Err(unsupported(&format!(
                "url() for route '{route}' (needs the router)"
            )))
        },
    );
    env.add_function("file_url", |uri: String| {
        if let Some(rest) = uri.strip_prefix("public://") {
            format!("/sites/default/files/{rest}")
        } else {
            uri
        }
    });
    let link = |text: Value, url: Value, attrs: Option<Value>| -> Result<Value, Error> {
        let (href, url_attr) = if let Some(u) = url.downcast_object_ref::<LinkUrl>() {
            (
                u.href.clone(),
                Attribute::from_value(&u.attributes).render_html(),
            )
        } else if let Some(u) = url.downcast_object_ref::<Url>() {
            (u.0.clone(), String::new())
        } else {
            (php::to_string(&url), String::new())
        };
        let attr = match attrs {
            Some(a) => Attribute::from_value(&a).render_html(),
            None => String::new(),
        };
        Ok(Value::from_safe_string(format!(
            "<a href=\"{}\"{url_attr}{attr}>{}</a>",
            php::html_escape(&href),
            print_value(&text)?
        )))
    };
    env.add_function("__link", link);
    // Rupal templates (plain Jinja2): `link(text, url, attributes)`.
    // A `Url` object gives a `#type link` render array, as Drupal's
    // `TwigExtension::getLink()`: printed through the renderer, so the
    // link's metadata bubbles. A route with `_csrf_token` (the logout
    // link) carries a placeholder that the renderer replaces with the
    // token of the viewing session; markup built here would print the
    // placeholder itself (the same string for every session).
    let rupal_link = move |text: Value, url: Value, attrs: Option<Value>| -> Result<Value, Error> {
        if url.downcast_object_ref::<LinkUrl>().is_none()
            && url.downcast_object_ref::<Url>().is_none()
        {
            return link(text, url, attrs);
        }
        let mut map: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
        map.insert("#type".into(), Value::from("link"));
        map.insert("#title".into(), text);
        map.insert("#url".into(), url);
        if let Some(a) = attrs.filter(|a| !a.is_undefined() && !a.is_none()) {
            map.insert("#attributes".into(), a);
        }
        Ok(Value::from(map))
    };
    env.add_global("link", rupal_function(Value::from_function(rupal_link)));
}
