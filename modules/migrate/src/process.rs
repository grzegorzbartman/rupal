//! The process plugins of core's migrate module (29 plugin IDs in
//! 12.0.0-rc1). `download`, `route`, `link_uri`, `menu_link_parent` and
//! `timezone` are not ported: they answer [`MigrateError::NotPorted`]
//! naming the plugin. `callback` calls the PHP functions of
//! [`crate::php::call_function`] only.

use rupal_component::nested_array;
use rupal_database::Value as DbValue;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definition::normalize_process;
use crate::error::{MESSAGE_ERROR, MigrateError, Result};
use crate::executable::Executable;
use crate::php;
use crate::row::Row;

/// A process plugin instance of a pipeline.
#[derive(Debug, Clone)]
pub struct Plugin {
    /// The plugin ID.
    pub id: String,
    /// Its configuration.
    pub conf: PhpArray,
    /// `handle_multiples` of the plugin definition.
    pub handle_multiples: bool,
}

/// The state of one `transform()` call: `isPipelineStopped()` and
/// `multiple()`.
#[derive(Debug, Default, Clone, Copy)]
pub struct State {
    /// `stopPipeline()` was called.
    pub stop: bool,
    /// `multiple()`.
    pub multiple: bool,
}

/// The process plugin IDs that Rupal has.
pub const PORTED: &[&str] = &[
    "array_build",
    "callback",
    "concat",
    "default_value",
    "entity_exists",
    "explode",
    "extract",
    "file_copy",
    "flatten",
    "format_date",
    "get",
    "link_options",
    "log",
    "machine_name",
    "make_unique_entity_field",
    "migration_lookup",
    "null_coalesce",
    "skip_on_empty",
    "skip_row_if_not_set",
    "static_map",
    "sub_process",
    "substr",
    "urlencode",
    "user_langcode",
];

/// The process plugin IDs of core's migrate module that Rupal does not
/// have (they need the router, the menu link manager, an HTTP download or
/// PHP's time zone abbreviation table).
pub const NOT_PORTED: &[&str] = &[
    "download",
    "link_uri",
    "menu_link_parent",
    "route",
    "timezone",
];

const HANDLE_MULTIPLES: &[&str] = &[
    "array_build",
    "concat",
    "default_value",
    "extract",
    "flatten",
    "get",
    "link_options",
    "skip_row_if_not_set",
    "sub_process",
];

fn conf_str(conf: &PhpArray, key: &str) -> Option<String> {
    conf.get(key)
        .filter(|v| !matches!(v, Value::Null))
        .map(php::strval)
}

fn instance(id: &str, conf: &PhpArray) -> Result<Plugin> {
    if NOT_PORTED.contains(&id) {
        return Err(MigrateError::not_ported(format!(
            "The process plugin '{id}'"
        )));
    }
    if !PORTED.contains(&id) {
        return Err(MigrateError::not_ported(format!(
            "The process plugin '{id}' (not a plugin of core's migrate module, or of a module Rupal does not have)"
        )));
    }
    match id {
        "callback" => match conf.get("callable") {
            None | Some(Value::Null) => {
                return Err(MigrateError::Other("The \"callable\" must be set.".into()));
            }
            Some(Value::String(name)) => {
                let name = String::from_utf8_lossy(name).into_owned();
                if php::call_function(&name, &[Value::Null]).is_none() {
                    return Err(MigrateError::not_ported(format!(
                        "The callable '{name}' of the callback process plugin"
                    )));
                }
            }
            Some(other) => {
                return Err(MigrateError::not_ported(format!(
                    "The callable {} of the callback process plugin",
                    php::var_export(other)
                )));
            }
        },
        "machine_name" => {
            if let Some(p) = conf.get("replace_pattern")
                && !matches!(p, Value::String(_))
            {
                return Err(MigrateError::migrate(
                    "The replace pattern should be a string",
                ));
            }
        }
        "make_unique_entity_field" if !php::empty(conf.get("migrated")) => {
            return Err(MigrateError::not_ported(
                "The 'migrated' option of the make_unique_entity_field process plugin",
            ));
        }
        _ => {}
    }
    Ok(Plugin {
        id: id.to_owned(),
        conf: conf.clone(),
        handle_multiples: HANDLE_MULTIPLES.contains(&id),
    })
}

/// `Migration::getProcessPlugins()`: a `get` plugin for each `source` key,
/// then the plugin itself (unless it is `get`).
///
/// # Errors
///
/// A plugin that does not exist or is not ported; an invalid
/// configuration.
pub fn process_plugins(
    migration_id: &str,
    process: &PhpArray,
) -> Result<Vec<(String, Vec<Plugin>)>> {
    let mut out = Vec::new();
    for (dest, confs) in normalize_process(migration_id, process)? {
        let mut list = Vec::new();
        for conf in confs {
            if conf
                .get("source")
                .is_some_and(|v| !matches!(v, Value::Null))
            {
                list.push(instance("get", &conf)?);
            }
            let id = conf.get("plugin").map(php::strval).unwrap_or_default();
            if id != "get" {
                list.push(instance(&id, &conf)?);
            }
            if list.is_empty() {
                return Err(MigrateError::migrate(format!(
                    "Invalid process configuration for {dest}"
                )));
            }
        }
        out.push((dest, list));
    }
    Ok(out)
}

fn is_array(v: &Value) -> bool {
    matches!(v, Value::Array(_))
}

fn int_conf(
    conf: &PhpArray,
    key: &str,
    default: Option<i64>,
) -> std::result::Result<Option<i64>, ()> {
    match conf.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Int(i)) => Ok(Some(*i)),
        Some(_) => Err(()),
    }
}

/// PHP `explode($delimiter, $string, $limit)`.
fn explode(delimiter: &[u8], s: &[u8], limit: i64) -> Vec<Value> {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let mut rest = s;
    loop {
        match rest.windows(delimiter.len()).position(|w| w == delimiter) {
            Some(p) => {
                parts.push(rest[..p].to_vec());
                rest = &rest[p + delimiter.len()..];
            }
            None => {
                parts.push(rest.to_vec());
                break;
            }
        }
    }
    let limit = if limit == 0 { 1 } else { limit };
    if limit > 0 {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        if parts.len() > limit {
            // The last part keeps the rest with its delimiters.
            let head = parts[..limit - 1].to_vec();
            let tail = parts[limit - 1..].join(delimiter);
            parts = head;
            parts.push(tail);
        }
    } else {
        let cut = usize::try_from(-limit).unwrap_or(usize::MAX);
        let keep = parts.len().saturating_sub(cut);
        parts.truncate(keep);
    }
    parts.into_iter().map(Value::String).collect()
}

fn flatten_into(v: &Value, out: &mut PhpArray) {
    match v {
        Value::Array(a) => {
            for (_, v) in a.iter() {
                flatten_into(v, out);
            }
        }
        other => {
            out.push(other.clone());
        }
    }
}

/// A PCRE pattern (`/.../flags`) as a Rust regex.
fn pcre(pattern: &str) -> Result<regex::Regex> {
    let bad = || MigrateError::Other(format!("preg_replace(): invalid pattern {pattern}"));
    let delim = pattern.chars().next().ok_or_else(bad)?;
    let end = pattern.rfind(delim).filter(|e| *e > 0).ok_or_else(bad)?;
    let body = &pattern[delim.len_utf8()..end];
    let flags: String = pattern[end + delim.len_utf8()..]
        .chars()
        .filter(|c| matches!(c, 'i' | 's' | 'm' | 'x'))
        .collect();
    let re = if flags.is_empty() {
        body.to_owned()
    } else {
        format!("(?{flags}){body}")
    };
    regex::Regex::new(&re).map_err(|_| bad())
}

/// `UrlEncode::transform()` of a URL with a scheme.
fn urlencode(value: &str) -> Result<String> {
    let Some(p) = rupal_component::php::parse_url(value.as_bytes()) else {
        return Err(MigrateError::migrate(format!(
            "Value '{value}' is not a valid URL"
        )));
    };
    let enc = |b: &[u8]| rupal_component::php::rawurlencode(b);
    let text = |b: &Option<Vec<u8>>| {
        b.as_deref()
            .map(|b| String::from_utf8_lossy(b).into_owned())
    };
    let path = p.path.as_deref().map(|b| enc(b).replace("%2F", "/"));
    let query = p.query.as_deref().map(|b| enc(b).replace("%26", "&"));
    let fragment = p.fragment.as_deref().map(enc);
    // Guzzle's Uri::fromParts() + __toString().
    let mut out = String::new();
    if let Some(s) = text(&p.scheme) {
        out.push_str(&s.to_lowercase());
        out.push(':');
    }
    let mut authority = String::new();
    if let Some(host) = text(&p.host) {
        if let Some(u) = text(&p.user) {
            authority.push_str(&u);
            if let Some(pw) = text(&p.pass) {
                authority.push(':');
                authority.push_str(&pw);
            }
            authority.push('@');
        }
        authority.push_str(&host.to_lowercase());
        let scheme = text(&p.scheme).unwrap_or_default().to_lowercase();
        if let Some(port) = p.port {
            let default = matches!((scheme.as_str(), port), ("http", 80) | ("https", 443));
            if !default {
                authority.push_str(&format!(":{port}"));
            }
        }
    }
    if !authority.is_empty() || text(&p.scheme).is_some_and(|s| s.eq_ignore_ascii_case("file")) {
        out.push_str("//");
        out.push_str(&authority);
    }
    let mut path = path.unwrap_or_default();
    if !authority.is_empty() && !path.is_empty() && !path.starts_with('/') {
        path.insert(0, '/');
    }
    out.push_str(&path);
    if let Some(q) = query {
        out.push('?');
        out.push_str(&q);
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(&f);
    }
    Ok(out)
}

/// `$plugin->transform($value, $executable, $row, $destination)`.
///
/// # Errors
///
/// The plugin's exceptions.
pub async fn transform(
    exec: &mut Executable<'_>,
    plugin: &Plugin,
    value: Value,
    row: &mut Row,
    dest: &str,
    st: &mut State,
) -> Result<Value> {
    let conf = &plugin.conf;
    match plugin.id.as_str() {
        "get" => {
            let source = conf.get("source").cloned().unwrap_or(Value::Null);
            let props: Vec<Value> = match &source {
                Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
                other => vec![other.clone()],
            };
            let mut ret = Vec::new();
            for p in props {
                if php::truthy(&p) || php::strval(&p) == "0" {
                    ret.push(row.get(&php::strval(&p)));
                } else {
                    ret.push(value.clone());
                }
            }
            if matches!(source, Value::String(_)) {
                let first = ret.into_iter().next().unwrap_or(Value::Null);
                st.multiple = is_array(&first);
                Ok(first)
            } else {
                Ok(Value::Array(php::list(ret)))
            }
        }
        "default_value" => {
            let default = conf.get("default_value").cloned().unwrap_or(Value::Null);
            if !php::empty(conf.get("strict")) {
                Ok(if matches!(value, Value::Null) {
                    default
                } else {
                    value
                })
            } else if php::truthy(&value) {
                Ok(value)
            } else {
                Ok(default)
            }
        }
        "concat" => match &value {
            Value::Array(a) => {
                let delimiter = conf
                    .get("delimiter")
                    .map(php::strval_bytes)
                    .unwrap_or_default();
                let parts: Vec<Vec<u8>> = a.iter().map(|(_, v)| php::strval_bytes(v)).collect();
                Ok(Value::String(parts.join(delimiter.as_slice())))
            }
            other => Err(MigrateError::migrate(format!(
                "{} is not an array",
                php::var_export(other)
            ))),
        },
        "explode" => {
            if php::empty(conf.get("delimiter")) {
                return Err(MigrateError::migrate("delimiter is empty"));
            }
            let strict = conf.get("strict").is_none_or(php::truthy);
            let s = match &value {
                Value::String(b) => b.clone(),
                other if strict => {
                    return Err(MigrateError::migrate(format!(
                        "{} is not a string",
                        php::var_export(other)
                    )));
                }
                other => {
                    if is_array(other) {
                        return Err(MigrateError::migrate(format!(
                            "{} cannot be casted to a string",
                            php::var_export(other)
                        )));
                    }
                    let s = php::strval_bytes(other);
                    if s.is_empty() {
                        st.multiple = true;
                        return Ok(Value::Array(PhpArray::new()));
                    }
                    s
                }
            };
            let delimiter = conf
                .get("delimiter")
                .map(php::strval_bytes)
                .unwrap_or_default();
            let limit = conf.get("limit").map_or(i64::MAX, php::intval);
            st.multiple = true;
            Ok(Value::Array(php::list(explode(&delimiter, &s, limit))))
        }
        "extract" => {
            if !is_array(&value) {
                return Err(MigrateError::migrate(format!(
                    "Input should be an array, instead it was of type '{}'",
                    php::gettype(&value)
                )));
            }
            let keys: Vec<ArrayKey> = match conf.get("index") {
                Some(Value::Array(a)) => a.iter().map(|(_, v)| php::key_of(v)).collect(),
                Some(v) => vec![php::key_of(v)],
                None => Vec::new(),
            };
            match nested_array::get_value(&value, &keys) {
                Some(v) if nested_array::key_exists(&value, &keys) => Ok(v.clone()),
                _ => match conf.get("default") {
                    Some(d) if conf.contains_key("default") => Ok(d.clone()),
                    _ => Err(MigrateError::migrate(format!(
                        "Array index missing, extraction failed for '{}'. Consider adding a `default` key to the configuration.",
                        php::variable_export(&value, "")
                    ))),
                },
            }
        }
        "flatten" => {
            if !is_array(&value) {
                return Err(MigrateError::migrate(format!(
                    "Input should be an array or an object, instead it was of type '{}'",
                    php::gettype(&value)
                )));
            }
            let mut out = PhpArray::new();
            flatten_into(&value, &mut out);
            Ok(Value::Array(out))
        }
        "format_date" => format_date(exec, conf, value),
        "skip_on_empty" => match conf_str(conf, "method").as_deref() {
            Some("row") => {
                if php::truthy(&value) {
                    Ok(value)
                } else {
                    Err(MigrateError::skip(
                        conf_str(conf, "message").unwrap_or_default(),
                    ))
                }
            }
            Some("process") => {
                if php::truthy(&value) {
                    Ok(value)
                } else {
                    st.stop = true;
                    Ok(Value::Null)
                }
            }
            Some(m) => Err(MigrateError::Other(format!(
                "The {m} method does not exist in the skip_on_empty plugin."
            ))),
            None => Err(MigrateError::Other(
                "The \"transform\" method of the skip_on_empty plugin must be implemented.".into(),
            )),
        },
        "skip_row_if_not_set" => {
            let index = conf
                .get("index")
                .map(php::key_of)
                .unwrap_or(ArrayKey::Int(0));
            match &value {
                Value::Array(a)
                    if a.get(index.clone())
                        .is_some_and(|v| !matches!(v, Value::Null)) =>
                {
                    Ok(a.get(index).cloned().unwrap_or(Value::Null))
                }
                _ => Err(MigrateError::skip(
                    conf_str(conf, "message").unwrap_or_default(),
                )),
            }
        }
        "static_map" => static_map(conf, value, dest),
        "sub_process" => {
            st.multiple = true;
            sub_process(exec, conf, value, row).await
        }
        "substr" => {
            let start = int_conf(conf, "start", Some(0)).map_err(|()| {
                MigrateError::migrate("The start position configuration value should be an integer. Omit this key to capture from the beginning of the string.")
            })?;
            let length = int_conf(conf, "length", None).map_err(|()| {
                MigrateError::migrate("The character length configuration value should be an integer. Omit this key to capture from the start position to the end of the string.")
            })?;
            let Value::String(b) = &value else {
                return Err(MigrateError::migrate("The input value must be a string."));
            };
            Ok(Value::str(&php::mb_substr(
                &String::from_utf8_lossy(b),
                start.unwrap_or(0),
                length,
            )))
        }
        "machine_name" => {
            let pattern =
                conf_str(conf, "replace_pattern").unwrap_or_else(|| "/[^a-z0-9_]+/".into());
            let t = rupal_component::transliteration::transliterate(
                &php::strval(&value),
                "x-default",
                "_",
                None,
            );
            let lower = String::from_utf8_lossy(&php::ascii_case(t.as_bytes(), false)).into_owned();
            let replaced = pcre(&pattern)?.replace_all(&lower, "_").into_owned();
            let collapsed = pcre("/_+/")?.replace_all(&replaced, "_").into_owned();
            Ok(Value::str(&collapsed))
        }
        "make_unique_entity_field" => make_unique(exec, conf, value).await,
        "migration_lookup" => migration_lookup(exec, conf, value, row, dest, st).await,
        "null_coalesce" => {
            let Value::Array(a) = &value else {
                return Err(MigrateError::migrate("The input value should be an array."));
            };
            if let Some((_, v)) = a.iter().find(|(_, v)| !matches!(v, Value::Null)) {
                return Ok(v.clone());
            }
            Ok(conf.get("default_value").cloned().unwrap_or(Value::Null))
        }
        "log" => {
            let export = match &value {
                Value::Null | Value::Bool(_) => php::var_export(&value),
                Value::Float(f) => format!("{f:.6}"),
                other => php::print_r(other),
            };
            exec.save_message(&format!("'{dest}' value is '{export}'"), MESSAGE_ERROR)
                .await?;
            Ok(value)
        }
        "urlencode" => match &value {
            Value::String(b)
                if b.windows(3)
                    .position(|w| w == b"://")
                    .is_some_and(|p| p > 0) =>
            {
                Ok(Value::str(&urlencode(&String::from_utf8_lossy(b))?))
            }
            _ => Ok(value),
        },
        "callback" => {
            let name = conf_str(conf, "callable").unwrap_or_default();
            let args: Vec<Value> = if php::empty(conf.get("unpack_source")) {
                vec![value]
            } else {
                match &value {
                    Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
                    other => {
                        return Err(MigrateError::migrate(format!(
                            "When 'unpack_source' is set, the source must be an array. Instead it was of type '{}'",
                            php::gettype(other)
                        )));
                    }
                }
            };
            match php::call_function(&name, &args) {
                Some(Ok(v)) => Ok(v),
                Some(Err(e)) => Err(MigrateError::Other(e)),
                None => Err(MigrateError::not_ported(format!(
                    "The callable '{name}' of the callback process plugin"
                ))),
            }
        }
        "array_build" => {
            let key = conf
                .get("key")
                .map(php::key_of)
                .unwrap_or(ArrayKey::php(b""));
            let val = conf
                .get("value")
                .map(php::key_of)
                .unwrap_or(ArrayKey::php(b""));
            let items: Vec<Value> = match &value {
                Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
                Value::Null => Vec::new(),
                other => vec![other.clone()],
            };
            let mut out = PhpArray::new();
            for old in items {
                let Value::Array(old) = old else {
                    return Err(MigrateError::migrate(
                        "The input should be an array of arrays",
                    ));
                };
                for k in [&key, &val] {
                    if !old.contains_key(k.clone()) {
                        return Err(MigrateError::migrate(format!(
                            "The key '{}' does not exist",
                            php::key_text(k)
                        )));
                    }
                }
                let k = old
                    .get(key.clone())
                    .map(php::key_of)
                    .unwrap_or(ArrayKey::php(b""));
                out.insert(k, old.get(val.clone()).cloned().unwrap_or(Value::Null));
            }
            Ok(Value::Array(out))
        }
        "file_copy" => file_copy(exec, conf, value, row),
        "entity_exists" => {
            let v = match &value {
                Value::Array(a) => a
                    .iter()
                    .next()
                    .map(|(_, v)| v.clone())
                    .unwrap_or(Value::Null),
                other => other.clone(),
            };
            let entity_type = conf_str(conf, "entity_type").unwrap_or_default();
            Ok(
                match crate::destination::entity_exists(exec.site, &entity_type, &v).await? {
                    Some(id) => id,
                    None => Value::Bool(false),
                },
            )
        }
        "link_options" => {
            let mut value = value;
            if let Value::Array(a) = &mut value
                && let Some(Value::String(q)) = a.get("query").cloned()
            {
                a.insert("query", Value::Array(rupal_component::php::parse_str(&q)));
            }
            Ok(value)
        }
        "user_langcode" => {
            let fallback = conf.get("fallback_to_site_default").is_none_or(php::truthy);
            let site = exec.site;
            if !php::truthy(&value) {
                return Ok(Value::str(if fallback {
                    &site.default_langcode
                } else {
                    "en"
                }));
            }
            let lc = php::strval(&value);
            let known = lc == site.default_langcode
                || lc == "und"
                || lc == "zxx"
                || rupal_config::DatabaseStorage::without_caches(site.conn)
                    .read("", &format!("language.entity.{lc}"))
                    .await?
                    .is_some();
            Ok(if known {
                value
            } else {
                Value::str(&site.default_langcode)
            })
        }
        other => Err(MigrateError::not_ported(format!(
            "The process plugin '{other}'"
        ))),
    }
}

fn format_date(exec: &Executable<'_>, conf: &PhpArray, value: Value) -> Result<Value> {
    let is_zero =
        matches!(&value, Value::Int(0)) || matches!(&value, Value::String(s) if s == b"0");
    if !php::truthy(&value) && !is_zero {
        return Ok(Value::str(""));
    }
    let from = conf_str(conf, "from_format").filter(|s| !s.is_empty() && s != "0");
    let Some(from) = from else {
        return Err(MigrateError::migrate(
            "Format date plugin is missing from_format configuration.",
        ));
    };
    let to = conf_str(conf, "to_format").filter(|s| !s.is_empty() && s != "0");
    let Some(to) = to else {
        return Err(MigrateError::migrate(
            "Format date plugin is missing to_format configuration.",
        ));
    };
    let default_tz = exec.site.default_timezone.clone();
    let from_tz = conf_str(conf, "from_timezone").unwrap_or_else(|| default_tz.clone());
    let to_tz = conf_str(conf, "to_timezone").unwrap_or(default_tz);
    let mut settings = rupal_component::datetime::Settings::default();
    if let Some(Value::Array(s)) = conf.get("settings") {
        settings.langcode = s.get("langcode").map(php::strval);
        settings.validate_format = s.get("validate_format").map(php::truthy);
    }
    let mut v = php::strval(&value);
    if from == "Y-m-d\\TH:i:s" {
        v = v.replace("-00-00T", "-01-01T").replace("-00T", "-01T");
    }
    let err = |e: String| {
        MigrateError::migrate(format!(
            "Format date plugin could not transform '{v}' using the format '{from}'. Error: {e}"
        ))
    };
    let date = rupal_component::datetime::DateTimePlus::create_from_format(
        &from,
        &v,
        Some(&from_tz),
        &settings,
    )
    .map_err(|e| err(e.to_string()))?;
    let zone = rupal_component::datetime::Zone::parse(&to_tz)
        .ok_or_else(|| err(format!("Unknown or bad timezone ({to_tz})")))?;
    let out = date
        .format_in(&to, Some(zone))
        .ok_or_else(|| err("The date cannot be formatted.".into()))?;
    Ok(Value::str(&out))
}

fn static_map(conf: &PhpArray, value: Value, dest: &str) -> Result<Value> {
    let bypass = !php::empty(conf.get("bypass"));
    if matches!(value, Value::Null) {
        if conf.contains_key("default_value") {
            return Ok(conf.get("default_value").cloned().unwrap_or(Value::Null));
        }
        if bypass {
            return Ok(Value::Null);
        }
        return Err(MigrateError::skip(format!(
            "No static mapping possible for NULL and no default value provided for destination '{dest}'."
        )));
    }
    let keys: Vec<ArrayKey> = match &value {
        Value::Array(a) => {
            if a.is_empty() {
                return Err(MigrateError::migrate("Can not lookup without a value."));
            }
            a.iter().map(|(_, v)| php::key_of(v)).collect()
        }
        other => vec![php::key_of(other)],
    };
    let map = Value::Array(
        conf.get("map")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    );
    if nested_array::key_exists(&map, &keys) {
        return Ok(nested_array::get_value(&map, &keys)
            .cloned()
            .unwrap_or(Value::Null));
    }
    if conf.contains_key("default_value") {
        if bypass {
            return Err(MigrateError::migrate(
                "Setting both default_value and bypass is invalid.",
            ));
        }
        return Ok(conf.get("default_value").cloned().unwrap_or(Value::Null));
    }
    if bypass {
        return Ok(value);
    }
    Err(MigrateError::skip(format!(
        "No static mapping found for '{}' and no default value provided for destination '{dest}'.",
        php::variable_export(&value, "")
    )))
}

async fn sub_process(
    exec: &mut Executable<'_>,
    conf: &PhpArray,
    value: Value,
    row: &Row,
) -> Result<Value> {
    let mut extra = PhpArray::new();
    if !php::empty(conf.get("include_source")) {
        let key = conf_str(conf, "source_key").unwrap_or_else(|| "source".into());
        extra.insert(ArrayKey::php(key.as_bytes()), Value::Array(row.source()));
    }
    let process = conf
        .get("process")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = PhpArray::new();
    let Value::Array(items) = value else {
        return Ok(Value::Array(out));
    };
    for (key, item) in items.iter() {
        let Value::Array(item) = item else {
            return Err(MigrateError::migrate(format!(
                "Input array should hold elements of type array, instead element was of type '{}'",
                php::gettype(item)
            )));
        };
        let mut data = item.clone();
        for (k, v) in extra.iter() {
            if !data.contains_key(k.clone()) {
                data.insert(k.clone(), v.clone());
            }
        }
        let mut new_row = Row::new(data, PhpArray::new(), false)?;
        match exec
            .process_row(&mut new_row, Some(&process), Value::Null)
            .await
        {
            Ok(()) => {}
            Err(MigrateError::SkipRow { .. }) => continue,
            Err(e) => return Err(e),
        }
        let destination = new_row.destination();
        let mut key = php::key_value(key);
        if conf.contains_key("key") {
            let mut p = PhpArray::new();
            p.insert("key", conf.get("key").cloned().unwrap_or(Value::Null));
            exec.process_row(&mut new_row, Some(&p), key).await?;
            key = new_row
                .destination_property("key")
                .cloned()
                .unwrap_or(Value::Null);
        }
        if !matches!(key, Value::Null) {
            out.insert(php::key_of(&key), Value::Array(destination));
        }
    }
    Ok(Value::Array(out))
}

async fn make_unique(exec: &Executable<'_>, conf: &PhpArray, value: Value) -> Result<Value> {
    let postfix = conf_str(conf, "postfix").unwrap_or_default();
    let start = int_conf(conf, "start", Some(0)).map_err(|()| {
        MigrateError::migrate("The start position configuration key should be an integer. Omit this key to capture from the beginning of the string.")
    })?;
    let length = int_conf(conf, "length", None).map_err(|()| {
        MigrateError::migrate("The character length configuration key should be an integer. Omit this key to capture the entire string.")
    })?;
    let base = php::mb_substr(&php::strval(&value), start.unwrap_or(0), length);
    let entity_type = conf_str(conf, "entity_type").unwrap_or_default();
    let field = conf_str(conf, "field").unwrap_or_default();
    let mut candidate = base.clone();
    let mut i = 1;
    while crate::destination::field_value_count(exec.site, &entity_type, &field, &candidate).await?
        > 0
    {
        candidate = format!("{base}{postfix}{i}");
        i += 1;
    }
    Ok(Value::str(&candidate))
}

async fn migration_lookup(
    exec: &mut Executable<'_>,
    conf: &PhpArray,
    value: Value,
    row: &Row,
    dest: &str,
    st: &mut State,
) -> Result<Value> {
    let ids: Vec<String> = match conf.get("migration") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| php::strval(v)).collect(),
        Some(v) => vec![php::strval(v)],
        None => Vec::new(),
    };
    let mut is_self = false;
    let mut found: Option<Vec<Value>> = None;
    let mut source_values: Vec<(String, PhpArray)> = Vec::new();
    for id in &ids {
        if *id == exec.migration.id {
            is_self = true;
        }
        let mut lookup = value.clone();
        if let Some(Value::Array(source_ids)) = conf.get("source_ids")
            && let Some(Value::Array(props)) = source_ids.get(id.as_str())
        {
            lookup = Value::Array(php::list(
                props.iter().map(|(_, p)| row.get(&php::strval(p))),
            ));
        }
        let lookup = match lookup {
            Value::Array(a) => a,
            Value::Null => PhpArray::new(),
            other => php::list([other]),
        };
        let valid = lookup.iter().any(|(_, v)| match v {
            Value::Null | Value::Bool(false) => false,
            Value::Array(a) => !a.is_empty(),
            Value::String(s) => !s.is_empty(),
            _ => true,
        });
        if !valid {
            st.stop = true;
            return Ok(Value::Null);
        }
        source_values.push((id.clone(), lookup.clone()));
        let result = match exec.lookup(std::slice::from_ref(id), &lookup).await {
            Ok(r) => r,
            Err(MigrateError::PluginNotFound(_)) => Vec::new(),
            Err(e @ MigrateError::Migrate { .. }) => return Err(e),
            Err(e @ MigrateError::NotPorted(_)) => return Err(e),
            Err(_) => {
                return Err(MigrateError::migrate(
                    "A object was thrown while processing this migration lookup",
                ));
            }
        };
        if let Some(first) = result.into_iter().next() {
            found = Some(first.iter().map(|(_, v)| v.clone()).collect());
            break;
        }
    }
    if found.as_ref().is_none_or(Vec::is_empty) && !php::empty(conf.get("no_stub")) {
        return Ok(Value::Null);
    }
    if found.as_ref().is_none_or(Vec::is_empty)
        && (is_self || conf.contains_key("stub_id") || ids.len() == 1)
    {
        let stub_migration = if is_self {
            exec.migration.id.clone()
        } else if let Some(s) = conf_str(conf, "stub_id") {
            s
        } else {
            ids.first().cloned().unwrap_or_default()
        };
        let values = source_values
            .iter()
            .find(|(id, _)| *id == stub_migration)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        match exec.create_stub(&stub_migration, values).await {
            Ok(ids) => found = ids,
            Err(e @ (MigrateError::Migrate { .. } | MigrateError::NotPorted(_))) => return Err(e),
            Err(MigrateError::PluginNotFound(_)) => {}
            Err(MigrateError::SkipRow { message, .. }) => {
                let v = php::strval(&value);
                let m = if message.is_empty() {
                    format!(
                        "Migration lookup for value '{v}' and destination '{dest}' attempted to create a stub using migration {stub_migration}, which resulted in a row skip"
                    )
                } else {
                    format!(
                        "Migration lookup for value '{v}' and destination '{dest}' attempted to create a stub using migration {stub_migration}, which resulted in a row skip, with message '{message}'"
                    )
                };
                return Err(MigrateError::SkipRow {
                    message: m,
                    save_to_map: false,
                });
            }
            Err(e) => {
                let class = if e
                    .to_string()
                    .starts_with("Expected and provided source id counts")
                {
                    "InvalidArgumentException"
                } else {
                    "Exception"
                };
                return Err(MigrateError::migrate(format!(
                    "{class} was thrown while attempting to stub: {e}"
                )));
            }
        }
    }
    match found {
        Some(ids) if ids.len() == 1 => Ok(ids.into_iter().next().unwrap_or(Value::Null)),
        Some(ids) if !ids.is_empty() => Ok(Value::Array(php::list(ids))),
        _ => Ok(Value::Null),
    }
}

fn file_copy(exec: &Executable<'_>, conf: &PhpArray, value: Value, row: &Row) -> Result<Value> {
    use rupal_file::{FileExists, PrepareDirectory};
    if row.is_stub() {
        return Ok(Value::Null);
    }
    let list: Vec<String> = match &value {
        Value::Array(a) => a.iter().map(|(_, v)| php::strval(v)).collect(),
        _ => Vec::new(),
    };
    let (Some(source), Some(destination)) = (list.first().cloned(), list.get(1).cloned()) else {
        return Err(MigrateError::migrate(
            "The file_copy process plugin needs a source and a destination.",
        ));
    };
    let fs = exec
        .site
        .fs
        .as_ref()
        .ok_or_else(|| MigrateError::Other("No file system configured.".into()))?;
    let scheme = source.split_once("://").map(|(s, _)| s.to_owned());
    let local = match scheme.as_deref() {
        None | Some("vfs") => true,
        Some(s) => matches!(s, "public" | "private" | "temporary"),
    };
    if !local {
        return Err(MigrateError::not_ported(format!(
            "The download process plugin (file_copy of the remote file '{source}')"
        )));
    }
    let path = |uri: &str| -> Option<std::path::PathBuf> {
        if uri.contains("://") {
            fs.local_path(uri)
        } else {
            Some(std::path::PathBuf::from(uri))
        }
    };
    if !path(&source).is_some_and(|p| p.exists()) {
        return Err(MigrateError::migrate(format!(
            "File '{source}' does not exist"
        )));
    }
    let real = |uri: &str| path(uri).and_then(|p| std::fs::canonicalize(p).ok());
    if real(&source).is_some() && real(&source) == real(&destination) {
        return Ok(Value::str(&destination));
    }
    let mut dir = fs.dirname(&destination);
    if dir.ends_with("://") {
        dir = fs
            .realpath(&dir)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    let usable = path(&dir).is_some_and(|p| {
        p.is_dir() && std::fs::metadata(&p).is_ok_and(|m| !m.permissions().readonly())
    });
    if !usable
        && !fs.prepare_directory(
            &mut dir.clone(),
            PrepareDirectory::CREATE_DIRECTORY | PrepareDirectory::MODIFY_PERMISSIONS,
        )
    {
        return Err(MigrateError::migrate(format!(
            "Could not create or write to directory '{dir}'"
        )));
    }
    let mode = match conf.get("file_exists").map(php::strval).as_deref() {
        Some("use existing") => FileExists::Error,
        Some("rename") => FileExists::Rename,
        _ => FileExists::Replace,
    };
    match fs.get_destination_filename(&destination, mode) {
        Ok(None) => return Ok(Value::str(&destination)),
        Ok(Some(_)) => {}
        Err(_) => {
            return Err(MigrateError::migrate(format!(
                "File {source} could not be copied to {destination}"
            )));
        }
    }
    let written = if php::truthy(conf.get("move").unwrap_or(&Value::Null)) {
        fs.move_file(&source, &destination, mode)
    } else {
        fs.copy(&source, &destination, mode)
    };
    match written {
        Ok(d) => Ok(Value::str(&d)),
        Err(_) => Err(MigrateError::migrate(format!(
            "File {source} could not be copied to {destination}"
        ))),
    }
}

/// A database value as a PHP value (PDO strings).
pub fn php_value(v: &DbValue) -> Value {
    match v {
        DbValue::Null => Value::Null,
        other => other
            .to_php_string()
            .map_or(Value::Null, |s| Value::str(&s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explode_limits() {
        let s = |v: &[Value]| v.iter().map(php::strval).collect::<Vec<_>>();
        assert_eq!(
            s(&explode(b"|", b"red|green|blue", 2)),
            ["red", "green|blue"]
        );
        assert_eq!(s(&explode(b"|", b"red|green|blue", -1)), ["red", "green"]);
        assert_eq!(s(&explode(b",", b"", i64::MAX)), [""]);
    }

    #[test]
    fn urlencode_like_php() {
        assert_eq!(
            urlencode("http://example.com/a path/ü?x=a b&y=1#frag ment")
                .ok()
                .as_deref(),
            Some("http://example.com/a%20path/%C3%BC?x%3Da%20b&y%3D1#frag%20ment")
        );
    }
}
