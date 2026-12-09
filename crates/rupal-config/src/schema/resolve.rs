//! Dynamic type names (`TypeResolver::resolveDynamicTypeName()`).
//!
//! `[%parent.plugin]`, `[%key]`, `[%parent.%type]`, `[foo.bar]` are resolved
//! against an element's value and its ancestors in the typed config tree.

use std::sync::LazyLock;

use regex::Regex;
use rupal_php_compat::{PhpArray, Value, format_php_float};

use super::SchemaError;
use super::registry::php_key;
use super::typed::{NodeId, TypedConfig};

/// The data for a dynamic type expression.
///
/// PHP builds an array: the element's own value (if it is an array) plus the
/// special keys `%parent` (a typed data object), `%key` and `%type`.
#[derive(Debug, Clone, Copy)]
pub struct ResolveContext<'a> {
    /// The typed config tree that holds the parents.
    pub tree: &'a TypedConfig,
    /// The value array (keys other than `%parent`, `%key`, `%type`).
    pub value: Option<&'a PhpArray>,
    /// `%parent`.
    pub parent: Option<NodeId>,
    /// `%key`.
    pub key: Option<&'a str>,
    /// `%type`.
    pub type_name: Option<&'a str>,
}

impl<'a> ResolveContext<'a> {
    /// The context of a typed data object (`resolveExpression()` with a
    /// `TypedDataInterface`): `%parent`, `%key` and `%type` of `node`.
    pub fn for_node(tree: &'a TypedConfig, node: NodeId) -> Self {
        let n = tree.node(node);
        Self {
            tree,
            value: None,
            parent: n.parent,
            key: n.name.as_deref(),
            type_name: Some(n.data_type()),
        }
    }
}

static BRACKETS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[(.*?)\]").ok());

/// `TypeResolver::resolveDynamicTypeName()`.
pub fn resolve_dynamic_type_name(
    name: &str,
    ctx: &ResolveContext<'_>,
) -> Result<String, SchemaError> {
    let Some(re) = BRACKETS.as_ref() else {
        return Ok(name.to_string());
    };
    // strtr() with all `[expr]` => replacement pairs (longest match first;
    // the pairs never overlap in practice).
    let mut replacements: Vec<(String, String)> = Vec::new();
    for caps in re.captures_iter(name) {
        let whole = caps.get(0).map(|m| m.as_str()).unwrap_or_default();
        let expr = caps.get(1).map(|m| m.as_str()).unwrap_or_default();
        if replacements.iter().any(|(k, _)| k == whole) {
            continue;
        }
        replacements.push((whole.to_string(), resolve_expression(expr, ctx)?));
    }
    if replacements.is_empty() {
        return Ok(name.to_string());
    }
    Ok(php_strtr(name, &replacements))
}

/// PHP `strtr($string, $pairs)`: at each position, the longest key wins.
pub(crate) fn php_strtr(input: &str, pairs: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        let mut best: Option<&(String, String)> = None;
        for pair in pairs {
            if !pair.0.is_empty()
                && input[i..].starts_with(pair.0.as_str())
                && best.is_none_or(|b| pair.0.len() > b.0.len())
            {
                best = Some(pair);
            }
        }
        match best {
            Some((k, v)) => {
                out.push_str(v);
                i += k.len();
            }
            None => {
                let ch = input[i..].chars().next().unwrap_or_default();
                out.push(ch);
                i += ch.len_utf8().max(1);
            }
        }
    }
    out
}

/// One level of data in `resolveExpression()`.
enum Data<'a> {
    /// The array with the special keys.
    Context(ResolveContext<'a>),
    /// A plain value reached through a normal key.
    Plain(&'a Value),
}

/// An item looked up in the data.
enum Item<'a> {
    Value(&'a Value),
    Node(NodeId),
    Text(String),
}

/// `TypeResolver::resolveExpression()`.
pub fn resolve_expression(
    expression: &str,
    ctx: &ResolveContext<'_>,
) -> Result<String, SchemaError> {
    let parts: Vec<&str> = expression.split('.').collect();
    let mut data = Data::Context(*ctx);
    let mut previous: Option<&str> = None;
    let tree = ctx.tree;
    for (i, name) in parts.iter().enumerate() {
        // `while ($name = array_shift($parts))`: "" and "0" end the loop.
        if name.is_empty() || *name == "0" {
            break;
        }
        if name.starts_with('%') && !matches!(*name, "%parent" | "%key" | "%type") {
            return Err(SchemaError::Logic(format!(
                "`{expression}` is not a valid dynamic type expression. Dynamic type expressions must contain at least `%parent`, `%key`, or `%type`.`"
            )));
        }
        if *name == "%type" && previous != Some("%parent") {
            return Err(SchemaError::Logic(format!(
                "`%type` can only used when immediately preceded by `%parent` in `{expression}`"
            )));
        }
        previous = Some(name);
        let item = match &data {
            Data::Plain(Value::Array(a)) => a.get(php_key(name)).map(Item::Value),
            Data::Plain(_) => None,
            Data::Context(c) => match *name {
                "%parent" if c.parent.is_some() => c.parent.map(Item::Node),
                "%key" if c.key.is_some() => c.key.map(|k| Item::Text(k.to_string())),
                "%type" if c.type_name.is_some() => c.type_name.map(|t| Item::Text(t.to_string())),
                _ => c.value.and_then(|a| a.get(php_key(name))).map(Item::Value),
            },
        };
        // `!isset($data[$name])`: missing or NULL.
        let item = match item {
            None | Some(Item::Value(Value::Null)) => return Ok(expression.to_string()),
            Some(item) => item,
        };
        let last = i + 1 == parts.len();
        if last {
            return match item {
                Item::Value(v) => php_string(v).ok_or_else(|| {
                    SchemaError::Logic(format!(
                        "cannot convert the value of `{expression}` to a string"
                    ))
                }),
                Item::Text(t) => Ok(t),
                Item::Node(_) => Err(SchemaError::Logic(format!(
                    "`{expression}`: object of class Mapping could not be converted to string"
                ))),
            };
        }
        data = match item {
            Item::Node(id) => {
                let parent = tree.node(id);
                let grand = parent.parent;
                Data::Context(ResolveContext {
                    tree,
                    value: parent.value.as_array(),
                    parent: grand,
                    key: grand.and_then(|g| tree.node(g).name.as_deref()),
                    type_name: Some(parent.data_type()),
                })
            }
            Item::Value(v) => Data::Plain(v),
            Item::Text(_) => Data::Plain(&Value::Null),
        };
    }
    Ok(expression.to_string())
}

/// `(string) $value` after `is_bool()` => `(int)`. Arrays give `"Array"`
/// (PHP warns "Array to string conversion").
pub(crate) fn php_string(v: &Value) -> Option<String> {
    Some(match v {
        Value::Null => String::new(),
        // `TypedConfigManager::replaceVariable()` casts booleans to int
        // (`[status]` of `false` is `0`); the string cast of a config save
        // is `cast::cast_string()`.
        Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => php_float_string(*f),
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Array(_) => "Array".to_string(),
        _ => return None,
    })
}

/// `(string) $float` in PHP 8 (precision 17 shortest round trip, `-0`, `INF`).
pub(crate) fn php_float_string(f: f64) -> String {
    let s = format_php_float(f);
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}
