//! `Drupal\Core\Template\Attribute` as a MiniJinja object.
//!
//! PHP objects are handles, so `attributes.addClass('x')` changes the object
//! that the template prints later. The storage is behind a mutex to keep that
//! sharing semantics (MiniJinja objects are `Arc`s).

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use minijinja::value::{Enumerator, Object, ObjectRepr, Value, ValueKind};
use minijinja::{Error, ErrorKind, State};

use crate::php;

/// One attribute value (`AttributeString`, `AttributeArray`, `AttributeBoolean`).
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    /// `AttributeString`; `None` is a PHP null (not rendered).
    Str(Option<String>),
    /// `AttributeArray` (for example `class`).
    Array(Vec<String>),
    /// `AttributeBoolean`.
    Bool(bool),
}

impl AttrValue {
    fn from_value(name: &str, v: &Value) -> AttrValue {
        if let Some(a) = v.downcast_object_ref::<AttrValueObject>() {
            return a.0.clone();
        }
        match v.kind() {
            ValueKind::Seq | ValueKind::Iterable => AttrValue::Array(
                v.try_iter()
                    .map(|it| it.map(|x| php::to_string(&x)).collect())
                    .unwrap_or_default(),
            ),
            _ if name == "class" => AttrValue::Array(vec![php::to_string(v)]),
            ValueKind::Bool => AttrValue::Bool(v.is_true()),
            ValueKind::None | ValueKind::Undefined => AttrValue::Str(None),
            _ => AttrValue::Str(Some(php::to_string(v))),
        }
    }

    fn to_value(&self) -> Value {
        match self {
            AttrValue::Str(None) => Value::from(()),
            AttrValue::Str(Some(s)) => Value::from(s.clone()),
            AttrValue::Array(a) => {
                Value::from(a.iter().cloned().map(Value::from).collect::<Vec<_>>())
            }
            AttrValue::Bool(b) => Value::from(*b),
        }
    }

    /// `AttributeValueBase::render()` for the attribute `name`.
    fn render(&mut self, name: &str) -> Option<String> {
        match self {
            AttrValue::Bool(true) => Some(php::html_escape(name)),
            AttrValue::Bool(false) | AttrValue::Str(None) => None,
            AttrValue::Str(Some(s)) => Some(format!(
                "{}=\"{}\"",
                php::html_escape(name),
                php::html_escape(s)
            )),
            AttrValue::Array(items) => {
                // array_unique(array_filter($this->value)).
                let mut seen: Vec<String> = Vec::new();
                for i in items.iter() {
                    if php::string_is_truthy(i) && !seen.contains(i) {
                        seen.push(i.clone());
                    }
                }
                *items = seen;
                let joined = items.join(" ");
                if joined.is_empty() {
                    None
                } else {
                    Some(format!(
                        "{}=\"{}\"",
                        php::html_escape(name),
                        php::html_escape(&joined)
                    ))
                }
            }
        }
    }
}

/// A single attribute value returned by `attributes['name']`.
#[derive(Debug, Clone)]
struct AttrValueObject(AttrValue);

impl Object for AttrValueObject {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        match self.0 {
            AttrValue::Array(_) => ObjectRepr::Seq,
            _ => ObjectRepr::Plain,
        }
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        match &self.0 {
            AttrValue::Array(a) => key
                .as_usize()
                .and_then(|i| a.get(i))
                .map(|s| Value::from(s.clone())),
            _ => None,
        }
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        match &self.0 {
            AttrValue::Array(a) => Enumerator::Values(a.iter().cloned().map(Value::from).collect()),
            _ => Enumerator::NonEnumerable,
        }
    }

    fn is_true(self: &Arc<Self>) -> bool {
        true
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result
    where
        Self: Sized + 'static,
    {
        match &self.0 {
            AttrValue::Str(Some(s)) => f.write_str(&php::html_escape(s)),
            AttrValue::Str(None) | AttrValue::Bool(false) => Ok(()),
            AttrValue::Bool(true) => f.write_str("1"),
            AttrValue::Array(a) => {
                // AttributeArray::__toString(): array_unique(array_filter()).
                let mut seen: Vec<&str> = Vec::new();
                for c in a {
                    if !c.is_empty() && c != "0" && !seen.contains(&c.as_str()) {
                        seen.push(c);
                    }
                }
                f.write_str(&php::html_escape(&seen.join(" ")))
            }
        }
    }
}

/// `(string) $value` of an attribute value (`attributes.class`,
/// `attributes['id']`): `None` for any other value.
pub(crate) fn attr_value_string(v: &Value) -> Option<String> {
    v.downcast_object_ref::<AttrValueObject>()
        .map(|_| v.to_string())
}

/// `Drupal\Core\Template\Attribute`.
#[derive(Debug, Default)]
pub struct Attribute {
    storage: Mutex<Vec<(String, AttrValue)>>,
}

impl Attribute {
    /// Makes an attribute object from a map value (like `new Attribute($array)`).
    pub fn from_value(v: &Value) -> Attribute {
        let attr = Attribute::default();
        if let Some(other) = v.downcast_object_ref::<Attribute>() {
            let copy = other.lock().clone();
            if let Ok(mut g) = attr.storage.lock() {
                *g = copy;
            }
            return attr;
        }
        if v.kind() == ValueKind::Map
            && let Ok(keys) = v.try_iter()
        {
            for k in keys {
                let name = php::to_string(&k);
                let val = v.get_item(&k).unwrap_or_default();
                attr.set(&name, &val);
            }
        }
        attr
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(String, AttrValue)>> {
        // A poisoned lock only means a panic in another render; the data is still usable.
        self.storage.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `offsetSet()`.
    pub fn set(&self, name: &str, value: &Value) {
        let v = AttrValue::from_value(name, value);
        let mut g = self.lock();
        if let Some(slot) = g.iter_mut().find(|(n, _)| n == name) {
            slot.1 = v;
        } else {
            g.push((name.to_string(), v));
        }
    }

    fn remove(&self, name: &str) {
        self.lock().retain(|(n, _)| n != name);
    }

    fn flatten_args(args: &[Value]) -> Vec<String> {
        let mut out = Vec::new();
        for a in args {
            match a.kind() {
                ValueKind::Seq | ValueKind::Iterable | ValueKind::Map => {
                    if let Ok(it) = a.try_iter() {
                        for x in it {
                            let x = if a.kind() == ValueKind::Map {
                                a.get_item(&x).unwrap_or_default()
                            } else {
                                x
                            };
                            out.push(php::to_string(&x));
                        }
                    }
                }
                _ => out.push(php::to_string(a)),
            }
        }
        out
    }

    /// `addClass()`.
    pub fn add_class(&self, args: &[Value]) {
        if args.is_empty() {
            return;
        }
        let classes = Self::flatten_args(args);
        let mut g = self.lock();
        if let Some((_, AttrValue::Array(existing))) = g.iter_mut().find(|(n, _)| n == "class") {
            existing.extend(classes);
        } else if let Some(slot) = g.iter_mut().find(|(n, _)| n == "class") {
            slot.1 = AttrValue::Array(classes);
        } else {
            g.push(("class".into(), AttrValue::Array(classes)));
        }
    }

    /// `removeClass()`.
    pub fn remove_class(&self, args: &[Value]) {
        let remove = Self::flatten_args(args);
        let mut g = self.lock();
        if let Some((_, AttrValue::Array(existing))) = g.iter_mut().find(|(n, _)| n == "class") {
            existing.retain(|c| !remove.contains(c));
        }
    }

    /// `__toString()`.
    pub fn render_html(&self) -> String {
        let mut out = String::new();
        let mut g = self.lock();
        for (name, value) in g.iter_mut() {
            if let Some(r) = value.render(name)
                && !r.is_empty()
            {
                out.push(' ');
                out.push_str(&r);
            }
        }
        out
    }

    /// The attributes in order (embedders turn template values back into
    /// their own attribute arrays, for example when a template prints a
    /// render array that holds an `Attribute` object).
    pub fn pairs(&self) -> Vec<(String, AttrValue)> {
        self.lock().clone()
    }

    /// `merge()`: `NestedArray::mergeDeep()` of the two attribute arrays
    /// (array values such as `class` are appended, other values replaced;
    /// new names come last).
    pub fn merge(&self, other: &Attribute) {
        let incoming = other.lock().clone();
        let mut g = self.lock();
        for (name, value) in incoming {
            match g.iter().position(|(n, _)| *n == name) {
                Some(pos) => match (&mut g[pos].1, value) {
                    (AttrValue::Array(existing), AttrValue::Array(add)) => existing.extend(add),
                    (slot, value) => *slot = value,
                },
                None => g.push((name, value)),
            }
        }
    }

    /// `toArray()`: the attributes as a map (class as a list).
    pub fn to_map(&self) -> Value {
        Value::from_pairs(self.lock().iter().map(|(n, v)| (n.clone(), v.to_value())))
    }

    /// A copy without the given attribute names (`|without`).
    pub fn without(&self, names: &[String]) -> Attribute {
        let copy: Vec<_> = self
            .lock()
            .iter()
            .filter(|(n, _)| !names.contains(n))
            .cloned()
            .collect();
        Attribute {
            storage: Mutex::new(copy),
        }
    }
}

impl Object for Attribute {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Map
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let name = key.as_str()?;
        let mut g = self.lock();
        if let Some((_, v)) = g.iter().find(|(n, _)| n == name) {
            return Some(Value::from_object(AttrValueObject(v.clone())));
        }
        if name == "class" {
            // offsetGet('class') creates an empty class array.
            g.push(("class".into(), AttrValue::Array(Vec::new())));
            return Some(Value::from_object(AttrValueObject(AttrValue::Array(
                Vec::new(),
            ))));
        }
        None
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Values(
            self.lock()
                .iter()
                .map(|(n, _)| Value::from(n.clone()))
                .collect(),
        )
    }

    fn is_true(self: &Arc<Self>) -> bool {
        // PHP objects are always true.
        true
    }

    fn call_method(
        self: &Arc<Self>,
        _state: &mut State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        let this = Value::from_dyn_object(self.clone());
        match method {
            "addClass" => {
                self.add_class(args);
                Ok(this)
            }
            "removeClass" => {
                self.remove_class(args);
                Ok(this)
            }
            "setAttribute" => {
                let (Some(name), Some(value)) = (args.first(), args.get(1)) else {
                    return Err(Error::new(
                        ErrorKind::MissingArgument,
                        "setAttribute needs 2 arguments",
                    ));
                };
                self.set(&php::to_string(name), value);
                Ok(this)
            }
            "removeAttribute" => {
                for n in Self::flatten_args(args) {
                    self.remove(&n);
                }
                Ok(this)
            }
            "hasAttribute" => {
                let name = args.first().map(php::to_string).unwrap_or_default();
                Ok(Value::from(self.lock().iter().any(|(n, _)| *n == name)))
            }
            "hasClass" => {
                let class = args.first().map(php::to_string).unwrap_or_default();
                let g = self.lock();
                Ok(Value::from(g.iter().any(|(n, v)| {
                    n == "class" && matches!(v, AttrValue::Array(a) if a.contains(&class))
                })))
            }
            "getClass" => Ok(self.get_value(&Value::from("class")).unwrap_or_default()),
            "merge" => {
                if let Some(other) = args
                    .first()
                    .and_then(|a| a.downcast_object_ref::<Attribute>())
                {
                    self.merge(other);
                }
                Ok(this)
            }
            "toArray" => Ok(Value::from_pairs(
                self.lock().iter().map(|(n, v)| (n.clone(), v.to_value())),
            )),
            _ => Err(Error::new(
                ErrorKind::UnknownMethod,
                format!("Attribute has no method {method}"),
            )),
        }
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result
    where
        Self: Sized + 'static,
    {
        f.write_str(&self.render_html())
    }
}
