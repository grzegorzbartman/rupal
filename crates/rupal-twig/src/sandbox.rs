//! Host objects and the Drupal Twig sandbox policy (`TwigSandboxPolicy`).
//!
//! Drupal enables Twig's sandbox for every template
//! (`new SandboxExtension(new TwigSandboxPolicy(), TRUE)` in
//! `TwigEnvironment`). The policy allows all tags, filters, functions and
//! properties; it only restricts **method calls on objects**: a method is
//! allowed when the object is an instance of an allowed class, the method
//! name is in the allowed list, it starts with an allowed prefix, or the
//! method has the `#[TwigAllowed]` attribute. Settings:
//! `twig_sandbox_allowed_classes`, `twig_sandbox_allowed_methods`,
//! `twig_sandbox_allowed_prefixes`.
//!
//! Rupal's object model: a Rust type that templates may see as a PHP object
//! implements [`TwigObject`] and is exposed through [`HostObject`], which
//! always carries a [`SandboxPolicy`]. `HostObject` resolves `obj.name` and
//! `obj.name()` like Twig's `CoreExtension::getAttribute()` (property first,
//! then the methods `name`, `getName`, `isName`, `hasName`, case-insensitive),
//! checks the resolved method against the policy and wraps returned objects
//! with the same policy. Template code cannot reach a method that the policy
//! forbids, whatever path leads to the object. This is "safe by design" for
//! `inline_template` strings from config and the UI.

use std::fmt;
use std::sync::Arc;

use minijinja::value::{Object, ObjectRepr, Value};
use minijinja::{Error, ErrorKind, State};

/// `Twig\Sandbox\SecurityError` for a forbidden method call.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Calling \"{method}\" method on a \"{class}\" object is not allowed.")]
pub struct SecurityError {
    /// The method name as Twig resolved it (declared case).
    pub method: String,
    /// The PHP class of the object.
    pub class: String,
}

/// Marker at the start of the MiniJinja error detail of a [`SecurityError`].
const SECURITY_PREFIX: &str = "SecurityError: ";

impl SecurityError {
    fn into_error(self) -> Error {
        Error::new(
            ErrorKind::InvalidOperation,
            format!("{SECURITY_PREFIX}{self}"),
        )
        .with_source(self)
    }
}

/// Returns the sandbox message (`Calling "x" method on a "Y" object is not
/// allowed.`) if `err` (or an error it wraps) is a [`SecurityError`].
pub fn security_error_message(err: &Error) -> Option<String> {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(err);
    while let Some(e) = cur {
        if let Some(s) = e.downcast_ref::<SecurityError>() {
            return Some(s.to_string());
        }
        let text = e.to_string();
        if let Some(i) = text.find(SECURITY_PREFIX) {
            let rest = &text[i + SECURITY_PREFIX.len()..];
            let end = rest.find("not allowed.").map_or(rest.len(), |n| n + 12);
            return Some(rest[..end].to_string());
        }
        cur = e.source();
    }
    None
}

/// Port of `Drupal\Core\Template\TwigSandboxPolicy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPolicy {
    allowed_classes: Vec<String>,
    allowed_methods: Vec<String>,
    allowed_prefixes: Vec<String>,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        SandboxPolicy::drupal_default()
    }
}

impl SandboxPolicy {
    /// Default of `twig_sandbox_allowed_classes`.
    pub const DEFAULT_CLASSES: &[&str] = &[
        "Drupal\\Core\\Template\\Attribute",
        "Twig\\Extra\\Html\\Cva",
    ];
    /// Default of `twig_sandbox_allowed_methods`
    /// (`TwigSandboxPolicy::getMethodsAllowedOnAllObjects()`).
    pub const DEFAULT_METHODS: &[&str] =
        &["id", "label", "bundle", "get", "__toString", "toString"];
    /// Default of `twig_sandbox_allowed_prefixes`.
    pub const DEFAULT_PREFIXES: &[&str] = &["get", "has", "is"];

    /// The policy of a site without `twig_sandbox_*` settings.
    pub fn drupal_default() -> SandboxPolicy {
        SandboxPolicy::from_settings(None, None, None)
    }

    /// The policy with the values of the settings `twig_sandbox_allowed_classes`,
    /// `twig_sandbox_allowed_methods` and `twig_sandbox_allowed_prefixes`
    /// (`None`: setting not set, use the default).
    pub fn from_settings(
        classes: Option<Vec<String>>,
        methods: Option<Vec<String>>,
        prefixes: Option<Vec<String>>,
    ) -> SandboxPolicy {
        let owned = |d: &[&str]| d.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        SandboxPolicy {
            allowed_classes: classes.unwrap_or_else(|| owned(Self::DEFAULT_CLASSES)),
            allowed_methods: methods.unwrap_or_else(|| owned(Self::DEFAULT_METHODS)),
            allowed_prefixes: prefixes.unwrap_or_else(|| owned(Self::DEFAULT_PREFIXES)),
        }
    }

    /// `TwigSandboxPolicy::checkMethodAllowed()`. `method` is the name that
    /// Twig resolved (declared case); comparisons are case-sensitive like PHP
    /// `isset()`/`str_starts_with()`; the `#[TwigAllowed]` lookup is not (PHP
    /// reflection).
    pub fn check_method_allowed(
        &self,
        obj: &dyn TwigObject,
        method: &str,
    ) -> Result<(), SecurityError> {
        if self.allowed_classes.iter().any(|c| obj.instance_of(c)) {
            return Ok(());
        }
        if self.allowed_methods.iter().any(|m| m == method) {
            return Ok(());
        }
        if self
            .allowed_prefixes
            .iter()
            .any(|p| method.starts_with(p.as_str()))
        {
            return Ok(());
        }
        if obj.twig_allowed(method) {
            return Ok(());
        }
        Err(SecurityError {
            method: method.to_string(),
            class: obj.php_class().to_string(),
        })
    }
}

/// What a [`TwigObject`] method returns.
#[derive(Debug, Clone)]
pub enum TwigReturn {
    /// A plain value (string, number, list, map, Attribute, ...).
    Value(Value),
    /// Another host object; it is exposed with the caller's policy.
    Object(Arc<dyn TwigObject>),
}

impl From<Value> for TwigReturn {
    fn from(v: Value) -> Self {
        TwigReturn::Value(v)
    }
}

/// A Rust value that templates see as a PHP object (an entity, a field item
/// list, a URL, ...). Expose it with [`HostObject::new`].
pub trait TwigObject: fmt::Debug + Send + Sync + 'static {
    /// The PHP class name (sandbox class list and error messages).
    fn php_class(&self) -> &str;

    /// PHP `instanceof`: the class, its parents and its interfaces.
    /// The default compares the class name only (case-insensitive like PHP).
    fn instance_of(&self, class: &str) -> bool {
        self.php_class()
            .eq_ignore_ascii_case(class.trim_start_matches('\\'))
    }

    /// A public property or magic `__get()`/`__isset()` property. Twig reads
    /// properties before methods, and the Drupal policy allows all properties.
    fn property(&self, _name: &str) -> Option<Value> {
        None
    }

    /// The public method names in declared case (`__toString` included when
    /// the object can be printed).
    fn methods(&self) -> &[&'static str];

    /// Whether `method` has the `#[TwigAllowed]` attribute.
    fn twig_allowed(&self, _method: &str) -> bool {
        false
    }

    /// Calls the method `method` (one of [`TwigObject::methods`]).
    fn call(&self, method: &str, args: &[Value]) -> Result<TwigReturn, Error>;
}

/// The MiniJinja object for a [`TwigObject`] under a [`SandboxPolicy`].
#[derive(Debug, Clone)]
pub struct HostObject {
    inner: Arc<dyn TwigObject>,
    policy: Arc<SandboxPolicy>,
}

impl HostObject {
    /// Wraps `inner`; every method call is checked with `policy`.
    pub fn new(inner: Arc<dyn TwigObject>, policy: Arc<SandboxPolicy>) -> HostObject {
        HostObject { inner, policy }
    }

    /// Wraps `inner` as a template value.
    pub fn value(inner: Arc<dyn TwigObject>, policy: Arc<SandboxPolicy>) -> Value {
        Value::from_object(HostObject::new(inner, policy))
    }

    /// The wrapped object.
    pub fn inner(&self) -> &Arc<dyn TwigObject> {
        &self.inner
    }

    /// Twig's method lookup: `name`, `getName`, `isName`, `hasName`
    /// (case-insensitive, `CoreExtension::getAttribute()`).
    fn resolve_method(&self, name: &str) -> Option<&'static str> {
        let methods = self.inner.methods();
        for prefix in ["", "get", "is", "has"] {
            let wanted = format!("{prefix}{name}");
            if let Some(m) = methods.iter().find(|m| m.eq_ignore_ascii_case(&wanted)) {
                return Some(m);
            }
        }
        None
    }

    fn invoke(&self, method: &str, args: &[Value]) -> Result<Value, Error> {
        self.policy
            .check_method_allowed(self.inner.as_ref(), method)
            .map_err(SecurityError::into_error)?;
        Ok(match self.inner.call(method, args)? {
            TwigReturn::Value(v) => v,
            TwigReturn::Object(o) => HostObject::value(o, self.policy.clone()),
        })
    }

    /// `{{ obj.name }}`: a property, else the resolved method, else undefined.
    pub fn attribute(&self, name: &str) -> Result<Value, Error> {
        if let Some(v) = self.inner.property(name) {
            return Ok(v);
        }
        match self.resolve_method(name) {
            Some(m) => self.invoke(m, &[]),
            None => Ok(Value::UNDEFINED),
        }
    }

    /// `(string) $obj` in a sandboxed template: `__toString` is checked.
    pub fn to_php_string(&self) -> Result<String, Error> {
        if !self.inner.methods().contains(&"__toString") {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!(
                    "Object of class {} could not be converted to string",
                    self.inner.php_class()
                ),
            ));
        }
        Ok(crate::php::to_string(&self.invoke("__toString", &[])?))
    }
}

impl Object for HostObject {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let name = key.as_str()?;
        // Lookups cannot fail in MiniJinja: an error becomes an invalid value
        // that fails when the template uses it.
        Some(self.attribute(name).unwrap_or_else(Value::from))
    }

    fn call_method(
        self: &Arc<Self>,
        _state: &mut State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        match self.resolve_method(method) {
            Some(m) => self.invoke(m, args),
            None => Err(Error::new(
                ErrorKind::UnknownMethod,
                format!(
                    "Neither the property \"{method}\" nor one of the methods \"{method}()\", \"get{method}()\"/\"is{method}()\"/\"has{method}()\" exist on class \"{}\"",
                    self.inner.php_class()
                ),
            )),
        }
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Display cannot fail without a panic in `to_string()`: a forbidden or
        // missing `__toString` renders as "" here. Print nodes use
        // `to_php_string()` and report the error.
        f.write_str(&self.to_php_string().unwrap_or_default())
    }
}
