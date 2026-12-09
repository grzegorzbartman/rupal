//! The render tree: [`Element`] is a render array with typed known
//! properties, a property map for the other `#` properties and ordered
//! children.
//!
//! [`Element::from_php`] and [`Element::to_php`] convert from and to the PHP
//! array shape. The PHP shape is used at the boundaries: element info
//! defaults, `#attached` placeholders, the render cache data and fixtures.

use crate::markup::{RenderString, php_empty, php_number, scalar_to_string, string_list};
use crate::{CallbackId, RenderError};
use rupal_cache::{CacheableMetadata, MaxAge};
use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use serde_json::{Map, Value as Json};

/// `AccessResultInterface` kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessKind {
    /// `AccessResultAllowed`
    Allowed,
    /// `AccessResultNeutral`
    Neutral,
    /// `AccessResultForbidden`
    Forbidden,
}

/// An access result with cacheability (`AccessResult`).
#[derive(Debug, Clone, PartialEq)]
pub struct AccessResult {
    /// The result.
    pub kind: AccessKind,
    /// The cacheability.
    pub cacheability: CacheableMetadata,
}

const ACCESS_CLASSES: [(&str, AccessKind); 3] = [
    (
        "Drupal\\Core\\Access\\AccessResultAllowed",
        AccessKind::Allowed,
    ),
    (
        "Drupal\\Core\\Access\\AccessResultNeutral",
        AccessKind::Neutral,
    ),
    (
        "Drupal\\Core\\Access\\AccessResultForbidden",
        AccessKind::Forbidden,
    ),
];

impl AccessResult {
    /// `AccessResult::allowed()`.
    pub fn allowed() -> Self {
        Self {
            kind: AccessKind::Allowed,
            cacheability: CacheableMetadata::new(),
        }
    }

    /// `AccessResult::forbidden()`.
    pub fn forbidden() -> Self {
        Self {
            kind: AccessKind::Forbidden,
            cacheability: CacheableMetadata::new(),
        }
    }

    /// `isAllowed()`.
    pub fn is_allowed(&self) -> bool {
        self.kind == AccessKind::Allowed
    }

    /// The PHP object value (class `AccessResult<Kind>`).
    pub fn to_value(&self) -> Value {
        let class = ACCESS_CLASSES
            .iter()
            .find(|(_, k)| *k == self.kind)
            .map_or("", |(c, _)| c);
        let mut props = PhpArray::new();
        props.insert(
            ArrayKey::Str(b"\0*\0cacheContexts".to_vec()),
            crate::markup::list_value(&self.cacheability.contexts),
        );
        props.insert(
            ArrayKey::Str(b"\0*\0cacheTags".to_vec()),
            crate::markup::list_value(&self.cacheability.tags),
        );
        props.insert(
            ArrayKey::Str(b"\0*\0cacheMaxAge".to_vec()),
            Value::Int(self.cacheability.max_age.to_php()),
        );
        Value::Object(PhpObject {
            class: ClassName::new(class),
            props,
        })
    }

    /// Reads an `AccessResult` object value.
    pub fn from_value(v: &Value) -> Option<Self> {
        let Value::Object(o) = v else { return None };
        let kind = ACCESS_CLASSES
            .iter()
            .find(|(c, _)| *c == o.class.as_str())?
            .1;
        Some(Self {
            kind,
            cacheability: CacheableMetadata {
                contexts: o
                    .prop("cacheContexts")
                    .and_then(string_list)
                    .unwrap_or_default(),
                tags: o
                    .prop("cacheTags")
                    .and_then(string_list)
                    .unwrap_or_default(),
                max_age: o
                    .prop("cacheMaxAge")
                    .and_then(Value::as_int)
                    .and_then(MaxAge::from_php)
                    .unwrap_or_default(),
            },
        })
    }

    pub(crate) fn from_json(kind: &str, o: &Map<String, Json>) -> Self {
        let list = |k: &str| -> Vec<String> {
            o.get(k)
                .and_then(Json::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        Self {
            kind: match kind {
                "allowed" => AccessKind::Allowed,
                "forbidden" => AccessKind::Forbidden,
                _ => AccessKind::Neutral,
            },
            cacheability: CacheableMetadata {
                contexts: list("contexts"),
                tags: list("tags"),
                max_age: o
                    .get("max-age")
                    .and_then(Json::as_i64)
                    .and_then(MaxAge::from_php)
                    .unwrap_or_default(),
            },
        }
    }

    pub(crate) fn to_json(&self) -> Json {
        let kind = match self.kind {
            AccessKind::Allowed => "allowed",
            AccessKind::Neutral => "neutral",
            AccessKind::Forbidden => "forbidden",
        };
        serde_json::json!({
            "__access": kind,
            "contexts": self.cacheability.contexts,
            "tags": self.cacheability.tags,
            "max-age": self.cacheability.max_age.to_php(),
        })
    }
}

/// `#access`.
#[derive(Debug, Clone, PartialEq)]
pub enum Access {
    /// A boolean.
    Bool(bool),
    /// An `AccessResultInterface` object.
    Result(AccessResult),
    /// Any other value (deprecated in Drupal 11.4; has no effect).
    Other(Value),
}

/// `#cache`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheProps {
    /// `keys`
    pub keys: Option<Vec<String>>,
    /// `contexts`
    pub contexts: Option<Vec<String>>,
    /// `tags`
    pub tags: Option<Vec<String>>,
    /// `max-age`
    pub max_age: Option<MaxAge>,
    /// `bin`
    pub bin: Option<String>,
    /// Other keys (`#cache` is an open array in PHP).
    pub other: PhpArray,
    /// The PHP key order (for `serialize()` of placeholder render arrays).
    pub(crate) order: Vec<String>,
}

const CACHE_KEYS: [&str; 5] = ["keys", "contexts", "tags", "max-age", "bin"];

impl CacheProps {
    fn from_php(a: &PhpArray) -> Result<Self, RenderError> {
        let mut c = Self::default();
        for (k, v) in a.iter() {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let bad = |r: &str| RenderError::InvalidProperty {
                property: format!("#cache.{name}"),
                reason: r.to_owned(),
            };
            match name.as_str() {
                "keys" | "contexts" | "tags" if matches!(v, Value::Null) => {}
                "keys" => c.keys = Some(string_list(v).ok_or_else(|| bad("not an array"))?),
                "contexts" => c.contexts = Some(string_list(v).ok_or_else(|| bad("not an array"))?),
                "tags" => c.tags = Some(string_list(v).ok_or_else(|| bad("not an array"))?),
                "max-age" if matches!(v, Value::Null) => {}
                "max-age" => {
                    let n = match v {
                        Value::Int(i) => *i,
                        other => php_number(other) as i64,
                    };
                    c.max_age = Some(MaxAge::from_php(n).ok_or_else(|| bad("negative"))?);
                }
                "bin" => c.bin = scalar_to_string(v),
                _ => c.other.insert(k.clone(), v.clone()),
            }
            c.order.push(name);
        }
        Ok(c)
    }

    /// The PHP array, in the original key order (new keys at the end).
    pub fn to_php(&self) -> PhpArray {
        let mut a = PhpArray::new();
        let names = self
            .order
            .iter()
            .map(String::as_str)
            .chain(CACHE_KEYS)
            .chain(self.other.iter().filter_map(|(k, _)| match k {
                ArrayKey::Str(s) => std::str::from_utf8(s).ok(),
                ArrayKey::Int(_) => None,
            }));
        for name in names {
            if a.contains_key(name) {
                continue;
            }
            let v = match name {
                "keys" => self.keys.as_deref().map(crate::markup::list_value),
                "contexts" => self.contexts.as_deref().map(crate::markup::list_value),
                "tags" => self.tags.as_deref().map(crate::markup::list_value),
                "max-age" => self.max_age.map(|m| Value::Int(m.to_php())),
                "bin" => self.bin.as_deref().map(Value::str),
                other => self.other.get(other).cloned(),
            };
            if let Some(v) = v {
                a.insert(name, v);
            }
        }
        for (k, v) in self.other.iter() {
            if !a.contains_key(k.clone()) {
                a.insert(k.clone(), v.clone());
            }
        }
        a
    }

    /// Sorts contexts and tags (PHP `sort()`, used for placeholders).
    pub fn sort_contexts_and_tags(&mut self) {
        if let Some(c) = &mut self.contexts {
            c.sort();
        }
        if let Some(t) = &mut self.tags {
            t.sort();
        }
    }
}

/// `#lazy_builder`: `[callback, arguments]`.
#[derive(Debug, Clone, PartialEq)]
pub struct LazyBuilder {
    /// The callback.
    pub callback: CallbackId,
    /// The arguments: scalars or null.
    pub args: Vec<Value>,
}

/// One `#theme_wrappers` entry: a hook name, or `hook => [property overrides]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeWrapper {
    /// The theme hook.
    pub hook: String,
    /// Properties that replace the element's properties for this wrapper.
    pub overrides: Option<PhpArray>,
}

/// A render array.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Element {
    /// `#type`
    pub type_: Option<String>,
    /// `#theme` (for a list of candidate hooks: the last candidate).
    pub theme: Option<String>,
    /// `#theme` as a list of candidate hooks (`['hook__a', 'hook']`): the
    /// first hook in the theme registry wins, else the last
    /// (`ThemeManager::render()` with an array `$hook`).
    pub theme_candidates: Option<Vec<String>>,
    /// `#markup`
    pub markup: Option<RenderString>,
    /// `#plain_text`
    pub plain_text: Option<RenderString>,
    /// `#prefix`
    pub prefix: Option<RenderString>,
    /// `#suffix`
    pub suffix: Option<RenderString>,
    /// `#weight` (a PHP number or numeric string)
    pub weight: Option<Value>,
    /// `#access`
    pub access: Option<Access>,
    /// `#printed` (`!empty()`)
    pub printed: Option<bool>,
    /// `#cache`
    pub cache: Option<CacheProps>,
    /// `#attached`: PHP shape (`library`, `drupalSettings`, `placeholders`, ...).
    pub attached: Option<PhpArray>,
    /// `#pre_render`
    pub pre_render: Option<Vec<CallbackId>>,
    /// `#post_render`
    pub post_render: Option<Vec<CallbackId>>,
    /// `#theme_wrappers`
    pub theme_wrappers: Option<Vec<ThemeWrapper>>,
    /// `#lazy_builder`
    pub lazy_builder: Option<LazyBuilder>,
    /// `#create_placeholder`
    pub create_placeholder: Option<bool>,
    /// `#attributes`
    pub attributes: Option<PhpArray>,
    /// `#sorted`
    pub sorted: Option<bool>,
    /// `#children`
    pub children_markup: Option<RenderString>,
    /// Other `#` properties (keys with `#`).
    pub props: PhpArray,
    /// The children, in order.
    pub children: Vec<(ArrayKey, Element)>,
    /// PHP order of the property names (for `to_php()`).
    pub(crate) order: Vec<String>,
}

const KNOWN: [&str; 19] = [
    "#type",
    "#theme",
    "#markup",
    "#plain_text",
    "#prefix",
    "#suffix",
    "#weight",
    "#access",
    "#printed",
    "#cache",
    "#attached",
    "#pre_render",
    "#post_render",
    "#theme_wrappers",
    "#lazy_builder",
    "#create_placeholder",
    "#attributes",
    "#sorted",
    "#children",
];

fn is_property(key: &ArrayKey) -> bool {
    matches!(key, ArrayKey::Str(s) if s.first() == Some(&b'#'))
}

fn callback_list(name: &str, v: &Value) -> Result<Vec<CallbackId>, RenderError> {
    let a = v.as_array().ok_or_else(|| RenderError::InvalidProperty {
        property: name.to_owned(),
        reason: "not an array".into(),
    })?;
    a.iter()
        .map(|(_, c)| {
            CallbackId::from_value(c).ok_or_else(|| RenderError::InvalidProperty {
                property: name.to_owned(),
                reason: "not a callback name".into(),
            })
        })
        .collect()
}

fn callback_list_value(list: &[CallbackId]) -> Value {
    crate::markup::list_value(&list.iter().map(CallbackId::as_str).collect::<Vec<_>>())
}

impl Element {
    /// An empty render array.
    pub fn new() -> Self {
        Self::default()
    }

    /// `['#markup' => Markup::create($s)]`.
    pub fn markup(s: impl Into<String>) -> Self {
        Self {
            markup: Some(RenderString::markup(s)),
            ..Self::default()
        }
    }

    /// PHP `empty($elements)`.
    pub fn is_empty(&self) -> bool {
        self.to_php_shallow_is_empty()
    }

    fn to_php_shallow_is_empty(&self) -> bool {
        self.children.is_empty()
            && self.props.is_empty()
            && KNOWN.iter().all(|k| !self.is_prop_set(k))
    }

    /// `#cache` (created when missing).
    pub fn cache_mut(&mut self) -> &mut CacheProps {
        self.cache.get_or_insert_with(CacheProps::default)
    }

    /// `#cache` keys, when set.
    pub fn cache_keys(&self) -> Option<&[String]> {
        self.cache.as_ref()?.keys.as_deref()
    }

    /// A child by key.
    pub fn child(&self, key: impl Into<ArrayKey>) -> Option<&Element> {
        let key = key.into();
        self.children
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, e)| e)
    }

    /// A child by key.
    pub fn child_mut(&mut self, key: impl Into<ArrayKey>) -> Option<&mut Element> {
        let key = key.into();
        self.children
            .iter_mut()
            .find(|(k, _)| *k == key)
            .map(|(_, e)| e)
    }

    /// `$elements[$key] = $child`: replaces a child in place or appends it.
    pub fn set_child(&mut self, key: impl Into<ArrayKey>, child: Element) {
        let key = key.into();
        if let Some(slot) = self.children.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = child;
        } else {
            self.children.push((key, child));
        }
    }

    /// `$elements[] = $child`.
    pub fn push_child(&mut self, child: Element) {
        let next = self
            .children
            .iter()
            .filter_map(|(k, _)| match k {
                ArrayKey::Int(i) => Some(*i + 1),
                ArrayKey::Str(_) => None,
            })
            .max()
            .unwrap_or(0)
            .max(0);
        self.children.push((ArrayKey::Int(next), child));
    }

    /// Reads a PHP render array.
    pub fn from_php(a: &PhpArray) -> Result<Self, RenderError> {
        let mut el = Self::default();
        for (k, v) in a.iter() {
            if is_property(k) {
                let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                el.set_prop(&name, v)?;
            } else {
                match v {
                    Value::Array(child) => el.children.push((k.clone(), Self::from_php(child)?)),
                    Value::Null => {}
                    _ => {
                        return Err(RenderError::InvalidChild(
                            String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        ));
                    }
                }
            }
        }
        Ok(el)
    }

    /// Reads a PHP value that must be a render array.
    pub fn from_value(v: &Value) -> Result<Self, RenderError> {
        match v {
            Value::Array(a) => Self::from_php(a),
            Value::Null => Ok(Self::default()),
            _ => Err(RenderError::InvalidChild("(value)".into())),
        }
    }

    /// `isset($elements[$name])` for a property.
    pub fn has_prop(&self, name: &str) -> bool {
        self.get_prop(name)
            .is_some_and(|v| !matches!(v, Value::Null))
    }

    /// The PHP value of a property (`None` when not set).
    pub fn get_prop(&self, name: &str) -> Option<Value> {
        let rs = |s: &Option<RenderString>| s.as_ref().map(RenderString::to_value);
        match name {
            "#type" => self.type_.as_deref().map(Value::str),
            "#theme" => match &self.theme_candidates {
                Some(list) => Some(crate::markup::list_value(list)),
                None => self.theme.as_deref().map(Value::str),
            },
            "#markup" => rs(&self.markup),
            "#plain_text" => rs(&self.plain_text),
            "#prefix" => rs(&self.prefix),
            "#suffix" => rs(&self.suffix),
            "#children" => rs(&self.children_markup),
            "#weight" => self.weight.clone(),
            "#access" => self.access.as_ref().map(|a| match a {
                Access::Bool(b) => Value::Bool(*b),
                Access::Result(r) => r.to_value(),
                Access::Other(v) => v.clone(),
            }),
            "#printed" => self.printed.map(Value::Bool),
            "#cache" => self.cache.as_ref().map(|c| Value::Array(c.to_php())),
            "#attached" => self.attached.clone().map(Value::Array),
            "#pre_render" => self.pre_render.as_deref().map(callback_list_value),
            "#post_render" => self.post_render.as_deref().map(callback_list_value),
            "#theme_wrappers" => self.theme_wrappers.as_ref().map(|list| {
                let mut a = PhpArray::new();
                for w in list {
                    match &w.overrides {
                        Some(o) => a.insert(w.hook.as_str(), Value::Array(o.clone())),
                        None => {
                            a.push(Value::str(&w.hook));
                        }
                    }
                }
                Value::Array(a)
            }),
            "#lazy_builder" => self.lazy_builder.as_ref().map(|lb| {
                let mut args = PhpArray::new();
                for x in &lb.args {
                    args.push(x.clone());
                }
                let mut a = PhpArray::new();
                a.push(Value::str(lb.callback.as_str()));
                a.push(Value::Array(args));
                Value::Array(a)
            }),
            "#create_placeholder" => self.create_placeholder.map(Value::Bool),
            "#attributes" => self.attributes.clone().map(Value::Array),
            "#sorted" => self.sorted.map(Value::Bool),
            other => self.props.get(other).cloned(),
        }
    }

    /// `$elements[$name] = $value` for a property (`#...`).
    pub fn set_prop(&mut self, name: &str, v: &Value) -> Result<(), RenderError> {
        let bad = |r: &str| RenderError::InvalidProperty {
            property: name.to_owned(),
            reason: r.to_owned(),
        };
        let null = matches!(v, Value::Null);
        let rs = || RenderString::from_value(v).ok_or_else(|| bad("not a string"));
        match name {
            "#type" => self.type_ = if null { None } else { scalar_to_string(v) },
            "#theme" => {
                if let Value::Array(list) = v {
                    let candidates: Vec<String> = list
                        .iter()
                        .map(|(_, h)| scalar_to_string(h).ok_or_else(|| bad("not a hook name")))
                        .collect::<Result<_, _>>()?;
                    self.theme = candidates.last().cloned();
                    self.theme_candidates = Some(candidates);
                } else {
                    self.theme = if null { None } else { scalar_to_string(v) };
                    self.theme_candidates = None;
                }
            }
            "#markup" => self.markup = if null { None } else { Some(rs()?) },
            "#plain_text" => self.plain_text = if null { None } else { Some(rs()?) },
            "#prefix" => self.prefix = if null { None } else { Some(rs()?) },
            "#suffix" => self.suffix = if null { None } else { Some(rs()?) },
            "#children" => self.children_markup = if null { None } else { Some(rs()?) },
            "#weight" => self.weight = if null { None } else { Some(v.clone()) },
            "#access" => {
                self.access = match v {
                    Value::Null => None,
                    Value::Bool(b) => Some(Access::Bool(*b)),
                    other => Some(match AccessResult::from_value(other) {
                        Some(r) => Access::Result(r),
                        None => Access::Other(other.clone()),
                    }),
                }
            }
            "#printed" => self.printed = if null { None } else { Some(!php_empty(v)) },
            "#cache" => {
                self.cache = match v {
                    Value::Null => None,
                    Value::Array(a) => Some(CacheProps::from_php(a)?),
                    _ => return Err(bad("not an array")),
                }
            }
            "#attached" => {
                self.attached = match v {
                    Value::Null => None,
                    Value::Array(a) => Some(a.clone()),
                    _ => return Err(bad("not an array")),
                }
            }
            "#pre_render" => {
                self.pre_render = if null {
                    None
                } else {
                    Some(callback_list(name, v)?)
                }
            }
            "#post_render" => {
                self.post_render = if null {
                    None
                } else {
                    Some(callback_list(name, v)?)
                }
            }
            "#theme_wrappers" => {
                self.theme_wrappers = match v {
                    Value::Null => None,
                    Value::Array(a) => Some(
                        a.iter()
                            .map(|(k, w)| match (k, w) {
                                (ArrayKey::Str(hook), Value::Array(o)) => Ok(ThemeWrapper {
                                    hook: String::from_utf8_lossy(hook).into_owned(),
                                    overrides: Some(o.clone()),
                                }),
                                (_, w) => scalar_to_string(w)
                                    .map(|hook| ThemeWrapper {
                                        hook,
                                        overrides: None,
                                    })
                                    .ok_or_else(|| bad("bad theme wrapper")),
                            })
                            .collect::<Result<_, _>>()?,
                    ),
                    _ => return Err(bad("not an array")),
                }
            }
            "#lazy_builder" => {
                self.lazy_builder = match v {
                    Value::Null => None,
                    Value::Array(a) => {
                        let callback = a
                            .get(0)
                            .and_then(CallbackId::from_value)
                            .ok_or_else(|| bad("no callback"))?;
                        let args = a
                            .get(1)
                            .and_then(Value::as_array)
                            .ok_or_else(|| bad("arguments must be an array"))?
                            .iter()
                            .map(|(_, x)| x.clone())
                            .collect();
                        Some(LazyBuilder { callback, args })
                    }
                    _ => return Err(bad("not an array")),
                }
            }
            "#create_placeholder" => {
                self.create_placeholder = match v {
                    Value::Null => None,
                    Value::Bool(b) => Some(*b),
                    // PHP compares with `=== TRUE` / `!== FALSE`: other
                    // values are neither.
                    _ => {
                        self.props.insert(name, v.clone());
                        None
                    }
                }
            }
            "#attributes" => {
                self.attributes = match v {
                    Value::Null => None,
                    Value::Array(a) => Some(a.clone()),
                    _ => return Err(bad("not an array")),
                }
            }
            "#sorted" => self.sorted = if null { None } else { Some(!php_empty(v)) },
            other => {
                if null {
                    // `$a['#x'] = NULL` keeps the key (isset() is false).
                    self.props.insert(other, Value::Null);
                } else {
                    self.props.insert(other, v.clone());
                }
            }
        }
        if !self.order.iter().any(|o| o == name) {
            self.order.push(name.to_owned());
        }
        Ok(())
    }

    /// `unset($elements[$name])` for a property.
    pub fn remove_prop(&mut self, name: &str) {
        match name {
            "#type" => self.type_ = None,
            "#theme" => {
                self.theme = None;
                self.theme_candidates = None;
            }
            "#markup" => self.markup = None,
            "#plain_text" => self.plain_text = None,
            "#prefix" => self.prefix = None,
            "#suffix" => self.suffix = None,
            "#children" => self.children_markup = None,
            "#weight" => self.weight = None,
            "#access" => self.access = None,
            "#printed" => self.printed = None,
            "#cache" => self.cache = None,
            "#attached" => self.attached = None,
            "#pre_render" => self.pre_render = None,
            "#post_render" => self.post_render = None,
            "#theme_wrappers" => self.theme_wrappers = None,
            "#lazy_builder" => self.lazy_builder = None,
            "#create_placeholder" => self.create_placeholder = None,
            "#attributes" => self.attributes = None,
            "#sorted" => self.sorted = None,
            other => {
                self.props.remove(other);
            }
        }
        self.order.retain(|o| o != name);
    }

    /// Whether the property is set: `get_prop(name).is_some()` without
    /// building the value (a NULL property is set, unlike [`Self::has_prop`]).
    pub fn is_prop_set(&self, name: &str) -> bool {
        match name {
            "#type" => self.type_.is_some(),
            "#theme" => self.theme_candidates.is_some() || self.theme.is_some(),
            "#markup" => self.markup.is_some(),
            "#plain_text" => self.plain_text.is_some(),
            "#prefix" => self.prefix.is_some(),
            "#suffix" => self.suffix.is_some(),
            "#children" => self.children_markup.is_some(),
            "#weight" => self.weight.is_some(),
            "#access" => self.access.is_some(),
            "#printed" => self.printed.is_some(),
            "#cache" => self.cache.is_some(),
            "#attached" => self.attached.is_some(),
            "#pre_render" => self.pre_render.is_some(),
            "#post_render" => self.post_render.is_some(),
            "#theme_wrappers" => self.theme_wrappers.is_some(),
            "#lazy_builder" => self.lazy_builder.is_some(),
            "#create_placeholder" => self.create_placeholder.is_some(),
            "#attributes" => self.attributes.is_some(),
            "#sorted" => self.sorted.is_some(),
            other => self.props.get(other).is_some(),
        }
    }

    /// The names of the set properties, in PHP order.
    pub fn property_names(&self) -> Vec<String> {
        // Every render builds this list (`pre_bubbling_subset()`,
        // `child_keys()`): no value is built and no known name is copied
        // unless it is set.
        let mut names: Vec<String> = Vec::with_capacity(self.order.len() + self.props.len());
        for name in &self.order {
            if !names.contains(name) && self.is_prop_set(name) {
                names.push(name.clone());
            }
        }
        for name in KNOWN {
            if !names.iter().any(|n| n == name) && self.is_prop_set(name) {
                names.push(name.to_owned());
            }
        }
        for (k, _) in self.props.iter() {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            if !names.contains(&name) && self.is_prop_set(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The PHP render array (properties first, then children).
    pub fn to_php(&self) -> PhpArray {
        let mut a = PhpArray::new();
        for name in self.property_names() {
            if let Some(v) = self.get_prop(&name) {
                a.insert(name.as_str(), v);
            }
        }
        for (k, child) in &self.children {
            a.insert(k.clone(), Value::Array(child.to_php()));
        }
        a
    }

    /// `$element += $defaults` (element info defaults).
    pub fn add_defaults(&mut self, defaults: &PhpArray) -> Result<(), RenderError> {
        for (k, v) in defaults.iter() {
            if is_property(k) {
                let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                if !self.is_prop_set(&name) {
                    self.set_prop(&name, v)?;
                }
            } else if !self.children.iter().any(|(c, _)| c == k)
                && let Value::Array(child) = v
            {
                self.children.push((k.clone(), Self::from_php(child)?));
            }
        }
        Ok(())
    }

    /// `Element::children($elements, $sort)`: the child keys; sorts the
    /// children by `#weight` when asked (stable, with PHP's
    /// `floor($weight * 1000) + $i / $count` sort key) and sets `#sorted`.
    pub fn child_keys(&mut self, sort: bool) -> Vec<ArrayKey> {
        let sort = match self.sorted {
            Some(s) => !s,
            None => sort,
        };
        // $i counts all keys; properties come first in the Rust shape.
        let props = self.property_names().len();
        let count = (props + self.children.len()) as f64;
        let mut sortable = false;
        let mut weights: Vec<(usize, f64)> = Vec::with_capacity(self.children.len());
        for (i, (_, child)) in self.children.iter().enumerate() {
            let w = match child.weight.as_ref() {
                Some(w) if !matches!(w, Value::Null) => {
                    sortable = true;
                    php_number(w)
                }
                _ => 0.0,
            };
            weights.push((i, (w * 1000.0).floor() + (props + i) as f64 / count));
        }
        if sort && sortable {
            weights.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            let mut old: Vec<Option<(ArrayKey, Element)>> = std::mem::take(&mut self.children)
                .into_iter()
                .map(Some)
                .collect();
            for (i, _) in &weights {
                if let Some(c) = old.get_mut(*i).and_then(Option::take) {
                    self.children.push(c);
                }
            }
            self.set_sorted();
        }
        self.children.iter().map(|(k, _)| k.clone()).collect()
    }

    fn set_sorted(&mut self) {
        self.sorted = Some(true);
        if !self.order.iter().any(|o| o == "#sorted") {
            self.order.push("#sorted".into());
        }
    }

    /// `Element::isVisibleElement()`.
    pub fn is_visible(&self) -> bool {
        let hidden_type = matches!(self.type_.as_deref(), Some("value" | "hidden" | "token"));
        let access = match &self.access {
            None => true,
            Some(Access::Bool(b)) => *b,
            Some(Access::Result(r)) => r.is_allowed(),
            Some(Access::Other(_)) => false,
        };
        !hidden_type && access
    }

    /// `Element::getVisibleChildren()`.
    pub fn visible_children(&self) -> Vec<ArrayKey> {
        self.children
            .iter()
            .filter(|(_, c)| c.is_visible())
            .map(|(k, _)| k.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Element, KNOWN};
    use rupal_php_compat::{PhpArray, Value};

    /// `is_prop_set()` answers like `get_prop().is_some()`; the property
    /// names keep PHP order (set order, then known names, then the others).
    #[test]
    fn is_prop_set_is_get_prop_is_some() {
        let mut a = PhpArray::new();
        a.insert("#theme", Value::str("item_list"));
        a.insert("#custom", Value::Null);
        a.insert("#markup", Value::str("x"));
        a.insert("#printed", Value::Bool(false));
        let mut cache = PhpArray::new();
        cache.insert("max-age", Value::Int(0));
        a.insert("#cache", Value::Array(cache));
        a.insert("#weight", Value::Int(3));
        a.insert("child", Value::Array(PhpArray::new()));
        let mut el = Element::from_php(&a).unwrap();
        el.set_prop("#zzz", &Value::str("z")).unwrap();
        el.sorted = Some(true);
        for name in KNOWN.iter().copied().chain(["#custom", "#zzz", "#none"]) {
            assert_eq!(el.is_prop_set(name), el.get_prop(name).is_some(), "{name}");
        }
        assert_eq!(
            el.property_names(),
            [
                "#theme", "#custom", "#markup", "#printed", "#cache", "#weight", "#zzz", "#sorted"
            ]
        );
        assert!(!el.is_empty());
        assert!(Element::new().is_empty());
        assert!(Element::new().property_names().is_empty());
    }
}
