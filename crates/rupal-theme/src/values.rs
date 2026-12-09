//! Template variables: PHP values to template values and back.
//!
//! - `Markup` objects become safe strings, `Attribute` objects become
//!   [`rupal_twig::Attribute`], `Url` objects become [`rupal_twig::Url`].
//! - PHP arrays (render arrays too) stay arrays: a `PhpArrayValue` is a
//!   map (or a list) for the template, so `|without`, loops, `is empty`
//!   and filters work on it like on any array. Printing an array calls the
//!   render callback of rupal-twig (`TwigEngine::set_render_callback`);
//!   the theme manager turns the value back into a PHP array
//!   (`Converter::to_php`) and renders it with the renderer (PHP
//!   `render_var()`: only printed arrays render and bubble, in print order).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use rupal_render::markup::{markup_value, value_as_markup};
use rupal_twig::{Enumerator, Object, ObjectRepr, Value as JValue, ValueKind};

/// The class name used for `Drupal\Core\Template\Attribute` values.
pub const ATTRIBUTE_CLASS: &str = "Drupal\\Core\\Template\\Attribute";
/// The class name used for `Drupal\Core\Url` values.
pub const URL_CLASS: &str = "Drupal\\Core\\Url";

/// An `Attribute` object in a PHP value tree (variables of preprocess).
pub fn attribute_value(attributes: PhpArray) -> Value {
    let mut props = PhpArray::new();
    props.insert("storage", Value::Array(attributes));
    Value::Object(PhpObject {
        class: ClassName::new(ATTRIBUTE_CLASS),
        props,
    })
}

/// The attribute array of an `Attribute` object value, or of a plain array.
pub fn attribute_array(v: &Value) -> Option<PhpArray> {
    match v {
        Value::Object(o) if o.class.as_str() == ATTRIBUTE_CLASS => match o.prop("storage") {
            Some(Value::Array(a)) => Some(a.clone()),
            _ => Some(PhpArray::new()),
        },
        Value::Array(a) => Some(a.clone()),
        _ => None,
    }
}

/// Whether a value is an `Attribute` object.
pub fn is_attribute(v: &Value) -> bool {
    matches!(v, Value::Object(o) if o.class.as_str() == ATTRIBUTE_CLASS)
}

/// A `Url` object in a PHP value tree.
pub fn url_value(url: &rupal_routing::Url) -> Value {
    let mut props = PhpArray::new();
    match &url.target {
        rupal_routing::UrlTarget::Route { name, parameters } => {
            props.insert("routeName", Value::str(name));
            props.insert("routeParameters", Value::Array(parameters.clone()));
        }
        rupal_routing::UrlTarget::Unrouted { uri, external } => {
            props.insert("uri", Value::str(uri));
            props.insert("external", Value::Bool(*external));
        }
    }
    props.insert("options", Value::Array(url.options.clone()));
    Value::Object(PhpObject {
        class: ClassName::new(URL_CLASS),
        props,
    })
}

/// The `Url` of a `Url` object value.
pub fn url_from_value(v: &Value) -> Option<rupal_routing::Url> {
    let Value::Object(o) = v else {
        return None;
    };
    if o.class.as_str() != URL_CLASS {
        return None;
    }
    let options = match o.prop("options") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    if let Some(name) = o.prop("routeName").and_then(Value::as_str) {
        let parameters = match o.prop("routeParameters") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        return Some(rupal_routing::Url::from_route(name, parameters, options));
    }
    let uri = o.prop("uri").and_then(Value::as_str)?.to_owned();
    let external = matches!(o.prop("external"), Some(Value::Bool(true)));
    Some(rupal_routing::Url {
        target: rupal_routing::UrlTarget::Unrouted { uri, external },
        options,
    })
}

/// The property of a PHP object value that holds recorded method results
/// (`['bundle' => 'article', 'isPromoted' => FALSE, ...]`): entity objects
/// in template variables (`node.bundle`, `node.isPromoted()`) are
/// represented by the results of the methods that templates call.
pub const TWIG_METHODS: &str = "__twig_methods";

/// The property of a recorded object (one with [`TWIG_METHODS`]) that holds
/// the values of its magic properties (`node.type` → the field item list,
/// `node.type.entity` → the node type): Twig reads properties before
/// methods.
pub const TWIG_PROPERTIES: &str = "__twig_properties";

/// The method names a recorded object can answer (Twig needs `'static`
/// names; the sandbox policy still checks each call).
const RECORDED_METHODS: &[&str] = &[
    "id",
    "uuid",
    "label",
    "bundle",
    "getEntityTypeId",
    "isNew",
    "isPromoted",
    "isSticky",
    "isPublished",
    "getOwnerId",
    "getCreatedTime",
    "getChangedTime",
    "getTitle",
    "getType",
    "getDisplayName",
    "getAccountName",
    "isAnonymous",
    "isAuthenticated",
    "getName",
    "getDescription",
    "getWeight",
    "__toString",
];

/// An object whose method results were recorded by the code that made the
/// variables ([`TWIG_METHODS`]).
#[derive(Debug)]
struct RecordedObject {
    class: String,
    methods: Vec<(&'static str, JValue)>,
    properties: Vec<(String, JValue)>,
}

impl rupal_twig::sandbox::TwigObject for RecordedObject {
    fn php_class(&self) -> &str {
        &self.class
    }

    fn property(&self, name: &str) -> Option<JValue> {
        self.properties
            .iter()
            .find(|(p, _)| p == name)
            .map(|(_, v)| v.clone())
    }

    fn methods(&self) -> &[&'static str] {
        RECORDED_METHODS
    }

    fn call(
        &self,
        method: &str,
        _args: &[JValue],
    ) -> Result<rupal_twig::sandbox::TwigReturn, rupal_twig::Error> {
        Ok(rupal_twig::sandbox::TwigReturn::Value(
            self.methods
                .iter()
                .find(|(m, _)| *m == method)
                .map_or_else(|| JValue::from(()), |(_, v)| v.clone()),
        ))
    }
}

/// Turns a `Url` object into its string (for templates).
pub type UrlStringifier = dyn Fn(&rupal_routing::Url) -> Option<String> + Send + Sync;

/// The PHP values of the host objects that one template render made
/// (`Url` and recorded objects), by the address of the template object: a
/// printed array that holds one gets the PHP object back.
#[derive(Debug, Default)]
pub(crate) struct HostValues {
    // The template value keeps the object (and so its address) alive.
    items: Mutex<HashMap<usize, (JValue, Value)>>,
}

impl HostValues {
    fn add(&self, j: &JValue, php: &Value) {
        if let Some(addr) = host_address(j) {
            self.items
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(addr, (j.clone(), php.clone()));
        }
    }

    fn get(&self, j: &JValue) -> Option<Value> {
        let addr = host_address(j)?;
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&addr)
            .map(|(_, v)| v.clone())
    }
}

fn host_address(j: &JValue) -> Option<usize> {
    if let Some(u) = j.downcast_object_ref::<rupal_twig::Url>() {
        return Some(std::ptr::from_ref(u) as usize);
    }
    if let Some(u) = j.downcast_object_ref::<rupal_twig::LinkUrl>() {
        return Some(std::ptr::from_ref(u) as usize);
    }
    j.downcast_object_ref::<rupal_twig::HostObject>()
        .map(|h| std::ptr::from_ref(h) as usize)
}

/// The attributes that `LinkGenerator::generate()` puts on the link of a
/// URL (Twig `link(text, url)`): the `attributes` option, and with
/// `set_active_class` on a routed URL `data-drupal-link-query` (a non-empty
/// query) and `data-drupal-link-system-path` (`<front>` or the internal
/// path).
fn link_attributes(url: &rupal_routing::Url, paths: &UrlStringifier) -> PhpArray {
    let mut attributes = match url.options.get("attributes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let active = url
        .options
        .get("set_active_class")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    if let rupal_routing::UrlTarget::Route { name, .. } = &url.target
        && active
    {
        if let Some(Value::Array(q)) = url.options.get("query")
            && !q.is_empty()
        {
            attributes.insert(
                "data-drupal-link-query",
                Value::str(&crate::preprocess::json_encode_sorted(q)),
            );
        }
        if !attributes.contains_key("data-drupal-link-system-path") {
            let system_path = if name == "<front>" {
                "<front>".to_owned()
            } else {
                paths(url).unwrap_or_default()
            };
            if !system_path.is_empty() {
                attributes.insert("data-drupal-link-system-path", Value::str(&system_path));
            }
        }
    }
    attributes
}

/// The host map of a converter. The converter of the render owns it; the
/// template arrays it makes refer to it weakly: the map holds template
/// objects whose attributes and options are template arrays, so a strong
/// reference from an array would be a cycle that never frees the render
/// (and the URL generator and route table its callbacks hold).
#[derive(Clone)]
enum Hosts {
    Owner(Arc<HostValues>),
    Weak(std::sync::Weak<HostValues>),
}

impl Hosts {
    fn get(&self) -> Option<Arc<HostValues>> {
        match self {
            Hosts::Owner(h) => Some(Arc::clone(h)),
            Hosts::Weak(h) => h.upgrade(),
        }
    }

    fn weak(&self) -> Hosts {
        match self {
            Hosts::Owner(h) => Hosts::Weak(Arc::downgrade(h)),
            Hosts::Weak(h) => Hosts::Weak(h.clone()),
        }
    }
}

/// The converter of one template render.
#[derive(Clone)]
pub(crate) struct Converter {
    hosts: Hosts,
    urls: Arc<UrlStringifier>,
    /// `Url::getInternalPath()` (`data-drupal-link-system-path`).
    paths: Arc<UrlStringifier>,
}

impl std::fmt::Debug for Converter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Converter").finish_non_exhaustive()
    }
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64))
}

fn key_value(k: &ArrayKey) -> JValue {
    match k {
        ArrayKey::Int(i) => JValue::from(*i),
        ArrayKey::Str(s) => JValue::from(String::from_utf8_lossy(s).into_owned()),
    }
}

/// A template key as a PHP array key (`'1'` is the integer key 1).
fn array_key(key: &JValue) -> Option<ArrayKey> {
    if key.kind() == ValueKind::Number {
        return key.as_i64().map(ArrayKey::Int);
    }
    key.as_str().map(|s| ArrayKey::php(s.as_bytes()))
}

impl Converter {
    pub(crate) fn new(urls: Arc<UrlStringifier>) -> Self {
        Self {
            hosts: Hosts::Owner(Arc::default()),
            urls,
            paths: Arc::new(|_| None),
        }
    }

    /// The converter that a template array keeps: the host map is weak
    /// (see [`Hosts`]).
    fn for_value(&self) -> Self {
        Self {
            hosts: self.hosts.weak(),
            urls: Arc::clone(&self.urls),
            paths: Arc::clone(&self.paths),
        }
    }

    /// Sets the internal path function of `link()`'s `set_active_class`.
    pub(crate) fn with_paths(mut self, paths: Arc<UrlStringifier>) -> Self {
        self.paths = paths;
        self
    }

    /// A PHP value as a template value.
    pub(crate) fn convert(&self, v: &Value) -> JValue {
        match v {
            Value::Null => JValue::from(()),
            Value::Bool(b) => JValue::from(*b),
            Value::Int(i) => JValue::from(*i),
            Value::Float(f) => JValue::from(*f),
            Value::String(s) => JValue::from(String::from_utf8_lossy(s).into_owned()),
            Value::Object(o) => {
                if let Some(m) = value_as_markup(v) {
                    return JValue::from_safe_string(m.to_owned());
                }
                if o.class.as_str() == ATTRIBUTE_CLASS {
                    let map = attribute_array(v).unwrap_or_default();
                    let j = self.convert_plain(&map);
                    return JValue::from_object(rupal_twig::Attribute::from_value(&j));
                }
                if let Some(url) = url_from_value(v) {
                    let s = (self.urls)(&url).unwrap_or_default();
                    let attributes = link_attributes(&url, self.paths.as_ref());
                    let route_name = match &url.target {
                        rupal_routing::UrlTarget::Route { name, .. } => Some(name.clone()),
                        rupal_routing::UrlTarget::Unrouted { .. } => None,
                    };
                    let j = JValue::from_object(rupal_twig::LinkUrl {
                        href: s,
                        attributes: self.convert_plain(&attributes),
                        route_name,
                        options: self.convert_plain(&url.options),
                    });
                    if let Some(hosts) = self.hosts.get() {
                        hosts.add(&j, v);
                    }
                    return j;
                }
                if let Some(Value::Array(methods)) = o.prop(TWIG_METHODS) {
                    let methods = methods
                        .iter()
                        .filter_map(|(k, x)| {
                            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                            RECORDED_METHODS
                                .iter()
                                .find(|m| **m == name)
                                .map(|m| (*m, self.convert(x)))
                        })
                        .collect();
                    let properties = match o.prop(TWIG_PROPERTIES) {
                        Some(Value::Array(p)) => p
                            .iter()
                            .map(|(k, x)| {
                                (
                                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                    self.convert(x),
                                )
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    let j = rupal_twig::sandbox::HostObject::value(
                        Arc::new(RecordedObject {
                            class: o.class.as_str().to_owned(),
                            methods,
                            properties,
                        }),
                        Arc::new(rupal_twig::sandbox::SandboxPolicy::drupal_default()),
                    );
                    if let Some(hosts) = self.hosts.get() {
                        hosts.add(&j, v);
                    }
                    return j;
                }
                JValue::from(())
            }
            Value::Array(a) => JValue::from_object(PhpArrayValue {
                list: is_list(a),
                array: a.clone(),
                converter: self.for_value(),
                items: Mutex::default(),
            }),
            _ => JValue::from(()),
        }
    }

    /// An array converted at once (for values that rupal-twig reads as a
    /// whole, like `Attribute::from_value()`).
    fn convert_plain(&self, a: &PhpArray) -> JValue {
        if is_list(a) {
            JValue::from(a.iter().map(|(_, x)| self.convert(x)).collect::<Vec<_>>())
        } else {
            JValue::from_pairs(a.iter().map(|(k, x)| (key_value(k), self.convert(x))))
        }
    }

    /// The variables as a template context.
    pub(crate) fn context(&self, variables: &PhpArray) -> JValue {
        JValue::from_pairs(variables.iter().map(|(k, x)| {
            (
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                self.convert(x),
            )
        }))
    }

    /// A template value as a PHP value: the inverse of [`Converter::convert`]
    /// (arrays made by the template, like the result of `|without`, are
    /// converted item by item).
    pub(crate) fn to_php(&self, v: &JValue) -> Value {
        if let Some(a) = v.downcast_object_ref::<PhpArrayValue>() {
            return Value::Array(a.to_php());
        }
        if let Some(a) = v.downcast_object_ref::<rupal_twig::Attribute>() {
            let mut map = PhpArray::new();
            for (name, value) in a.pairs() {
                let x = match value {
                    rupal_twig::AttrValue::Str(None) => Value::Null,
                    rupal_twig::AttrValue::Str(Some(s)) => Value::str(&s),
                    rupal_twig::AttrValue::Bool(b) => Value::Bool(b),
                    rupal_twig::AttrValue::Array(items) => {
                        let mut l = PhpArray::new();
                        for i in items {
                            l.push(Value::str(&i));
                        }
                        Value::Array(l)
                    }
                };
                map.insert(ArrayKey::php(name.as_bytes()), x);
            }
            return attribute_value(map);
        }
        if let Some(php) = self.hosts.get().and_then(|h| h.get(v)) {
            return php;
        }
        if v.is_safe() {
            return markup_value(v.as_str().unwrap_or_default());
        }
        match v.kind() {
            ValueKind::Undefined | ValueKind::None => Value::Null,
            ValueKind::Bool => Value::Bool(v.is_true()),
            ValueKind::Number => match v.as_i64() {
                Some(i) if !v.to_string().contains(['.', 'e', 'E', 'N', 'n']) => Value::Int(i),
                _ => f64::try_from(v.clone()).map_or(Value::Null, Value::Float),
            },
            ValueKind::String => Value::str(v.as_str().unwrap_or_default()),
            ValueKind::Map => {
                let mut a = PhpArray::new();
                if let Ok(keys) = v.try_iter() {
                    for k in keys {
                        let item = v.get_item(&k).unwrap_or_default();
                        if let Some(key) = array_key(&k) {
                            a.insert(key, self.to_php(&item));
                        }
                    }
                }
                Value::Array(a)
            }
            ValueKind::Seq | ValueKind::Iterable => {
                let mut a = PhpArray::new();
                if let Ok(items) = v.try_iter() {
                    for item in items {
                        a.push(self.to_php(&item));
                    }
                }
                Value::Array(a)
            }
            _ => Value::str(&v.to_string()),
        }
    }
}

/// A PHP array in template variables: a map (or a list) whose items are
/// converted when the template reads them (once: an `Attribute` item is the
/// same object each time, like a PHP object handle).
pub(crate) struct PhpArrayValue {
    list: bool,
    array: PhpArray,
    converter: Converter,
    items: Mutex<HashMap<ArrayKey, JValue>>,
}

impl std::fmt::Debug for PhpArrayValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhpArrayValue")
            .field("len", &self.array.len())
            .finish_non_exhaustive()
    }
}

impl PhpArrayValue {
    fn item(&self, key: ArrayKey) -> Option<JValue> {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(j) = items.get(&key) {
            return Some(j.clone());
        }
        let j = self.converter.convert(self.array.get(key.clone())?);
        items.insert(key, j.clone());
        Some(j)
    }

    /// The PHP array, with the current state of the items that the template
    /// read (an `Attribute` changed by `addClass()`).
    fn to_php(&self) -> PhpArray {
        let items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if items.is_empty() {
            return self.array.clone();
        }
        let mut a = self.array.clone();
        for (k, j) in items.iter() {
            if j.downcast_object_ref::<rupal_twig::Attribute>().is_some()
                || j.downcast_object_ref::<PhpArrayValue>().is_some()
            {
                a.insert(k.clone(), self.converter.to_php(j));
            }
        }
        a
    }
}

impl Object for PhpArrayValue {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        if self.list {
            ObjectRepr::Seq
        } else {
            ObjectRepr::Map
        }
    }

    fn get_value(self: &Arc<Self>, key: &JValue) -> Option<JValue> {
        self.item(array_key(key)?)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        if self.list {
            Enumerator::Seq(self.array.len())
        } else {
            Enumerator::Values(self.array.iter().map(|(k, _)| key_value(k)).collect())
        }
    }

    fn enumerator_len(self: &Arc<Self>) -> Option<usize> {
        Some(self.array.len())
    }

    fn is_true(self: &Arc<Self>) -> bool {
        !self.array.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrays_round_trip() {
        let mut inner = PhpArray::new();
        inner.insert("#markup", markup_value("<b>x</b>"));
        inner.insert("#weight", Value::Int(3));
        inner.insert("#float", Value::Float(1.5));
        let mut url = PhpArray::new();
        url.insert(
            "#url",
            url_value(&rupal_routing::Url::from_route(
                "<front>",
                PhpArray::new(),
                PhpArray::new(),
            )),
        );
        let mut a = PhpArray::new();
        a.insert("a", Value::Array(inner));
        a.insert(7, Value::Array(url));
        a.insert("list", Value::Array(PhpArray::new()));
        let c = Converter::new(Arc::new(|_| Some("/".to_owned())));
        let j = c.convert(&Value::Array(a.clone()));
        assert_eq!(c.to_php(&j), Value::Array(a.clone()));
        // A copy made by the template (|without) converts item by item.
        let copy = JValue::from_pairs(
            j.try_iter()
                .unwrap()
                .map(|k| {
                    let v = j.get_item(&k).unwrap();
                    (k, v)
                })
                .collect::<Vec<_>>(),
        );
        assert_eq!(c.to_php(&copy), Value::Array(a));
    }

    /// A `Url` in the template variables is a host object whose attributes
    /// and options are template arrays. The arrays must not keep the host
    /// map of the render alive: that was a reference cycle (host map →
    /// `LinkUrl` → array → converter → host map) that leaked the converter,
    /// its URL generator and so the route table of every render with such a
    /// link, and every old site after a module install.
    #[test]
    fn host_objects_do_not_keep_the_render_alive() {
        let generator = Arc::new(());
        let held = Arc::clone(&generator);
        let c = Converter::new(Arc::new(move |_| {
            let _ = &held;
            Some("/".to_owned())
        }));
        let mut class = PhpArray::new();
        class.push(Value::str("button"));
        let mut attributes = PhpArray::new();
        attributes.insert("class", Value::Array(class));
        let mut options = PhpArray::new();
        options.insert("attributes", Value::Array(attributes));
        let url = url_value(&rupal_routing::Url::from_route(
            "<front>",
            PhpArray::new(),
            options,
        ));
        let mut variables = PhpArray::new();
        variables.insert("url", url.clone());
        let ctx = c.context(&variables);
        let link = ctx.get_attr("url").unwrap();
        assert!(link.downcast_object_ref::<rupal_twig::LinkUrl>().is_some());
        // While the render runs, the template object is the PHP object.
        assert_eq!(c.to_php(&link), url);
        drop(link);
        drop(ctx);
        drop(c);
        assert_eq!(
            Arc::strong_count(&generator),
            1,
            "the render's converter (and its URL generator) leaked"
        );
    }

    /// The render path copies a render array at each step: the element to
    /// PHP (`ThemeManager::render()` variables), the template variables and
    /// a printed array back to an element. Each copy must share the nested
    /// arrays (PHP's copy-on-write), not copy the subtree: deep copies made
    /// the node form page allocate 4 GB with a 500 MB peak.
    #[test]
    fn render_path_shares_nested_arrays() {
        let mut options = PhpArray::new();
        for i in 0..100 {
            options.insert(i, Value::str(&format!("option {i}")));
        }
        let mut child = PhpArray::new();
        child.insert("#type", Value::str("select"));
        child.insert("#options", Value::Array(options.clone()));
        let mut form = PhpArray::new();
        form.insert("#type", Value::str("container"));
        form.insert("field", Value::Array(child));
        let shared = |a: &PhpArray| match a.get("field") {
            Some(Value::Array(f)) => match f.get("#options") {
                Some(Value::Array(o)) => o.shares_entries_with(&options),
                _ => false,
            },
            _ => false,
        };

        let element = rupal_render::Element::from_php(&form).unwrap();
        let php = element.to_php();
        assert!(shared(&php), "Element::from_php()/to_php() copied #options");

        let c = Converter::new(Arc::new(|_| None));
        let j = c.convert(&Value::Array(php));
        // The template reads the child (converted on access) and prints it.
        let field = j.get_attr("field").unwrap();
        assert!(field.downcast_object_ref::<PhpArrayValue>().is_some());
        let Value::Array(printed) = c.to_php(&j) else {
            panic!("not an array");
        };
        assert!(shared(&printed), "the template variables copied #options");
        let again = rupal_render::Element::from_php(&printed).unwrap().to_php();
        assert!(shared(&again), "the printed array copied #options");
    }
}
