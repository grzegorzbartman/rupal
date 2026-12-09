//! The argument default plugins and validators: `getDefaultArgument()` of `fixed`, `raw`,
//! `query_parameter`, `current_user`, `user`, `node`, `node_created`,
//! `node_changed` and `date`, and `validateArgument()` of `none` and
//! `numeric`. The `taxonomy_tid` default needs the database: the block
//! computes it (`block::block_arguments()`).

use rupal_php_compat::Value;

use crate::ViewsError;
use crate::executable::ViewContext;
use crate::handlers::{Argument, date_argument_format, php_is_numeric};

fn options(a: &Argument) -> rupal_php_compat::PhpArray {
    match a.item.options.get("default_argument_options") {
        Some(Value::Array(o)) => o.clone(),
        _ => rupal_php_compat::PhpArray::new(),
    }
}

fn text(o: &rupal_php_compat::PhpArray, key: &str) -> String {
    o.get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// `ArgumentPluginBase::getDefaultArgument()` (with `Date::
/// getDefaultArgument()` of the date arguments): `None` is PHP's `NULL`.
///
/// # Errors
///
/// A default argument plugin that is not ported.
pub fn default_argument(a: &Argument, ctx: &ViewContext) -> Result<Option<String>, ViewsError> {
    let request = &ctx.env.request;
    let o = options(a);
    let kind = a.item.text("default_argument_type");
    let tz = if request.timezone.is_empty() {
        "UTC"
    } else {
        request.timezone.as_str()
    };
    // Date::getDefaultArgument(): `date($argFormat, ...)`.
    if let Some(format) = date_argument_format(&a.item.plugin_id) {
        match kind.as_str() {
            "date" => return Ok(Some(crate::date_sql::php_date(format, request.now, tz))),
            "node_created" | "node_changed" => {
                return Ok(request.node.map(|n| {
                    let t = if kind == "node_created" {
                        n.created
                    } else {
                        n.changed
                    };
                    crate::date_sql::php_date(format, t, tz)
                }));
            }
            _ => {}
        }
    }
    Ok(match kind.as_str() {
        // Fixed::getArgument().
        "fixed" => Some(text(&o, "argument")),
        // Raw::getArgument(): a component of the current path.
        "raw" => {
            if o.get("use_alias")
                .is_some_and(rupal_typed_data::php::to_bool)
            {
                return Err(ViewsError::NotPorted(
                    "raw default argument with use_alias".into(),
                ));
            }
            let index = o.get("index").map_or(0, rupal_typed_data::php::to_int);
            let path = request.path.trim_end_matches('/');
            let parts: Vec<&str> = path.split('/').skip(1).collect();
            usize::try_from(index)
                .ok()
                .and_then(|i| parts.get(i))
                .map(|s| (*s).to_owned())
        }
        // QueryParameter::getArgument(): the query value, else the
        // fallback.
        "query_parameter" => {
            let param = text(&o, "query_param");
            if param.contains('[') {
                return Err(ViewsError::NotPorted(
                    "query_parameter default argument with a nested key".into(),
                ));
            }
            Some(
                ctx.query
                    .iter()
                    .find(|(k, _)| *k == param)
                    .map_or_else(|| text(&o, "fallback"), |(_, v)| v.clone()),
            )
        }
        // CurrentUser::getArgument().
        "current_user" => Some(request.uid.to_string()),
        // User::getArgument(): the route's user, else (`user` option) the
        // owner of the route's node.
        "user" => request.user.map(|u| u.to_string()).or_else(|| {
            o.get("user")
                .is_some_and(rupal_typed_data::php::to_bool)
                .then_some(())
                .and(request.node)
                .map(|n| n.uid.to_string())
        }),
        // Node::getArgument().
        "node" => request.node.map(|n| n.nid.to_string()),
        // NodeDateArgumentDefaultPluginBase / Date on other arguments.
        "node_created" => request.node.map(|n| n.created.to_string()),
        "node_changed" => request.node.map(|n| n.changed.to_string()),
        "date" => Some(crate::date_sql::php_date("Y-m-d", request.now, tz)),
        other => {
            return Err(ViewsError::NotPorted(format!(
                "argument default plugin {other}"
            )));
        }
    })
}

/// `validateArgument()` of the argument's validator plugin (`None`,
/// `NumericArgumentValidator`); `None` for a validator that needs the
/// database (`entity:*`, checked by the executable).
///
/// # Errors
///
/// A validator that is not ported.
pub fn validate(a: &Argument, value: Option<&str>) -> Result<Option<bool>, ViewsError> {
    Ok(match a.validator().as_str() {
        // None::validateArgument(): set and not empty (`must_not_be`: not
        // set).
        "none" | "" => {
            if a.null_fails() {
                Some(value.is_none())
            } else {
                Some(value.is_some_and(|v| !v.is_empty()))
            }
        }
        "numeric" => Some(value.is_some_and(php_is_numeric)),
        v if v.starts_with("entity:") => None,
        other => {
            return Err(ViewsError::NotPorted(format!("argument validator {other}")));
        }
    })
}
