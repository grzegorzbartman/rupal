//! serialization's `ContentEntityNormalizer` for the `json` format and its
//! denormalizer (`EntityNormalizer::denormalize()`,
//! `FieldableEntityNormalizerTrait`).
//!
//! Normalization: every field the user may view (`revision_default` is
//! internal), in field definition order, as a list of items; an item holds
//! the field type's non-internal properties (`processed` of text fields
//! included); references add `target_type`, `target_uuid` and `url`
//! (`EntityReferenceFieldItemNormalizer`: the entity's URL, relative, or
//! the absolute file URL); timestamps are RFC 3339 with their `format`
//! (`TimestampItemNormalizer`); `path` is the alias item.

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_module_jsonapi::resource::{Entity, Env};
use rupal_module_jsonapi::resource_type::{Field, ResourceType};
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as Json;

/// `TimestampItemNormalizer`'s `format` (`\DateTime::RFC3339`).
pub const TIMESTAMP_FORMAT: &str = "Y-m-d\\TH:i:sP";

fn text(v: &DbValue) -> String {
    match v {
        DbValue::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => other.to_php_string().unwrap_or_default(),
    }
}

fn is_time(field_type: &str) -> bool {
    matches!(field_type, "created" | "changed" | "timestamp")
}

/// The URL of a referenced entity (`$entity->toUrl()->toString()`; files:
/// the absolute file URL).
async fn reference_url(
    env: &Env<'_>,
    target_type: &str,
    id: i64,
    entity: &Entity,
) -> Result<Option<String>, String> {
    let path = match target_type {
        "node" => format!("/node/{id}"),
        "user" => format!("/user/{id}"),
        "taxonomy_term" => format!("/taxonomy/term/{id}"),
        "comment" => format!("/comment/{id}"),
        "file" => {
            let Entity::Content(f) = entity else {
                return Ok(None);
            };
            let uri = f.get_value("uri", "value").map(text).unwrap_or_default();
            return Ok(Some(format!("{}{}", env.base, env.file_url(&uri))));
        }
        _ => return Ok(None),
    };
    // The outbound alias processor.
    let alias = env
        .conn
        .fetch_field(
            "SELECT [alias] FROM {path_alias} WHERE [path] = :path AND [langcode] IN ('en', 'und') AND [status] = 1 ORDER BY [id] DESC",
            &rupal_database::args![":path" => path.clone()],
        )
        .await
        .map_err(|e| e.to_string())?
        .as_ref()
        .map(text);
    Ok(Some(alias.unwrap_or(path)))
}

/// One field's items.
async fn field_items(
    env: &Env<'_>,
    t: &rupal_entity::entity_type::EntityTypeDefinition,
    field: &Field,
    e: &ContentEntity,
) -> Result<Value, String> {
    let mut list = PhpArray::new();
    if field.field_type == "path" {
        list.push(env.path_item(t, e).await?);
        return Ok(Value::Array(list));
    }
    // content_moderation's computed field.
    if field.internal == rupal_entity::save::MODERATION_STATE {
        if let Some(state) = rupal_entity::moderation::computed_state(env.conn, e)
            .await
            .map_err(|e| e.to_string())?
        {
            let mut item = PhpArray::new();
            item.insert("value", Value::str(&state));
            list.push(Value::Array(item));
        }
        return Ok(Value::Array(list));
    }
    let settings = t
        .base_field(&field.internal)
        .map(|b| b.settings())
        .unwrap_or_default();
    let props = Env::properties(&field.field_type, &settings);
    let main = rupal_entity::field_type::field_type_info(&field.field_type)
        .and_then(|i| i.main_property)
        .unwrap_or("value");
    for item in e.get(&field.internal) {
        let get = |p: &str| item.iter().find(|(k, _)| k == p).map(|(_, v)| v);
        match get(main) {
            None | Some(DbValue::Null) => continue,
            Some(v) if text(v).is_empty() && field.field_type != "boolean" => continue,
            _ => {}
        }
        let mut out = PhpArray::new();
        for (p, data_type) in &props {
            let v = match p.as_str() {
                "processed" => {
                    let value = get("value").map(text).unwrap_or_default();
                    let format = get("format").map(text);
                    match rupal_module_filter::process_text(
                        &env.filter_config,
                        format.as_deref(),
                        &value,
                        &[],
                    ) {
                        Ok(Some((html, _))) => Value::str(&html),
                        Ok(None) => Value::str(""),
                        Err(e) => return Err(format!("not implemented: {e}")),
                    }
                }
                "value" if is_time(&field.field_type) => match get("value") {
                    Some(DbValue::Null) | None => Value::Null,
                    Some(v) => Value::str(&rupal_module_serialization::timestamp_rfc3339(
                        text(v).parse().unwrap_or(0),
                    )),
                },
                // A reference to a content entity: an integer ID.
                "target_id"
                    if field
                        .target_type
                        .as_deref()
                        .and_then(rupal_entity::entity_type::entity_type)
                        .is_some() =>
                {
                    get(p).map_or(Value::Null, |v| {
                        text(v)
                            .parse()
                            .map_or_else(|_| Value::str(&text(v)), Value::Int)
                    })
                }
                _ => get(p).map_or(Value::Null, |v| {
                    rupal_module_serialization::normalize_primitive(data_type, v)
                }),
            };
            out.insert(p.as_str(), v);
        }
        if is_time(&field.field_type) {
            out.insert("format", Value::str(TIMESTAMP_FORMAT));
        }
        if field.relationship
            && let Some(target_type) = &field.target_type
            && let Some(target) = get("target_id")
        {
            let content = rupal_entity::entity_type::entity_type(target_type).is_some();
            let id = text(target);
            let loaded = if content {
                match id.parse::<i64>() {
                    Ok(i) => env.load_content(target_type, i).await?,
                    Err(_) => None,
                }
            } else {
                env.load_config(target_type, &id).await?
            };
            out.insert("target_type", Value::str(target_type));
            if let Some(entity) = &loaded {
                out.insert("target_uuid", Value::str(&Env::uuid(entity)));
                if content
                    && let Some(url) =
                        reference_url(env, target_type, id.parse().unwrap_or(0), entity).await?
                {
                    out.insert("url", Value::str(&url));
                }
            }
        }
        list.push(Value::Array(out));
    }
    Ok(Value::Array(list))
}

/// `ContentEntityNormalizer::normalize()`.
///
/// # Errors
///
/// A database error, or text processing that Rupal does not have.
pub async fn normalize(
    env: &mut Env<'_>,
    rt: &ResourceType,
    e: &ContentEntity,
) -> Result<Value, String> {
    let rupal_module_jsonapi::resource_type::Kind::Content(t) = &rt.kind else {
        return Ok(Value::Null);
    };
    let mut out = PhpArray::new();
    let names = rupal_module_jsonapi::resource::field_names(rt, t, e);
    for name in names {
        let Some(field) = rt.field(&name) else {
            continue;
        };
        // Internal fields are not normalized.
        if name == "revision_default" {
            continue;
        }
        let access = {
            let ctx = env.ctx();
            rupal_entity::access::field_access(&ctx, t, "view", &name, &env.account, Some(e))
                .await
                .map_err(|e| e.to_string())?
        };
        env.cacheability = env.cacheability.merge(access.cacheability());
        if !access.is_allowed() {
            continue;
        }
        out.insert(name.as_str(), field_items(env, t, field, e).await?);
    }
    Ok(Value::Array(out))
}

/// A denormalization error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenormalizeError {
    /// Serializer's `UnexpectedValueException` or `InvalidArgumentException`
    /// (RequestHandler: 422).
    Unprocessable(String),
    /// Another exception (PHP's `\InvalidArgumentException` of
    /// `$entity->get()` for an unknown field): not caught, a 500.
    Fatal(String),
}

/// The values of a denormalized entity: `(field, PHP value)` for
/// `create()`, the bundle and the submitted fields (`_restSubmittedFields`).
#[derive(Debug, Clone)]
pub struct Denormalized {
    /// `create()` values, the bundle key first.
    pub values: Vec<(String, Value)>,
    /// The submitted fields (the bundle key removed).
    pub submitted: Vec<String>,
}

/// `json_decode($body, TRUE)`: objects are arrays with string keys
/// (numeric ones become integers), booleans stay booleans.
#[must_use]
pub fn json_to_php(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => n
            .as_i64()
            .map(Value::Int)
            .unwrap_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0))),
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(json_to_php(v));
            }
            Value::Array(out)
        }
        Json::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(k.as_str(), json_to_php(v));
            }
            Value::Array(out)
        }
    }
}

/// PHP's truthiness (`if ($field_data)`).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s.as_slice() == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// A stored property value: booleans as integers (the storage's casts).
fn stored(v: &Value) -> Value {
    match v {
        Value::Bool(b) => Value::Int(i64::from(*b)),
        Value::Array(a) => {
            let mut out = PhpArray::new();
            for (k, x) in a.iter() {
                out.insert(k.clone(), stored(x));
            }
            Value::Array(out)
        }
        other => other.clone(),
    }
}

/// The main property of a field type (`getMainPropertyName()`).
fn main_property(field_type: &str) -> &'static str {
    rupal_entity::field_type::field_type_info(field_type)
        .and_then(|i| i.main_property)
        .unwrap_or("value")
}

fn text_of(php: &PhpArray, key: &str) -> Option<String> {
    php.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// `EntityNormalizer::denormalize()` of a decoded body (`json` or `xml`:
/// PHP arrays) for `rt`'s entity type.
///
/// # Errors
///
/// PHP's denormalization messages; a database error as a message too.
pub async fn denormalize(
    env: &Env<'_>,
    rt_of_bundle: impl Fn(&str) -> Option<ResourceType>,
    entity_type: &rupal_entity::entity_type::EntityTypeDefinition,
    data: &Value,
) -> Result<(ResourceType, Denormalized), DenormalizeError> {
    let err = |m: String| DenormalizeError::Unprocessable(m);
    let Value::Array(data) = data else {
        return Err(err("Expected an array of fields.".into()));
    };
    let bundle_key = entity_type.key("bundle").unwrap_or("type");
    // extractBundleData(): `$data[$bundle_key][0][$key_id] ?? $data[$bundle_key]`.
    let key_id = entity_type
        .base_field(bundle_key)
        .map_or("value", |f| main_property(f.field_type));
    let given = data.get(bundle_key).filter(|v| !matches!(v, Value::Null));
    let first = given
        .and_then(Value::as_array)
        .and_then(|a| a.get(0))
        .and_then(Value::as_array)
        .and_then(|i| i.get(key_id))
        .filter(|v| !matches!(v, Value::Null));
    let bundle = first.or(given).and_then(Value::as_str).map(str::to_owned);
    let Some(bundle) = bundle else {
        return Err(err(format!(
            "Could not determine entity type bundle: \"{bundle_key}\" field is missing."
        )));
    };
    let Some(rt) = rt_of_bundle(&bundle) else {
        return Err(err(format!(
            "\"{bundle}\" is not a valid bundle type for denormalization."
        )));
    };
    let mut out = Denormalized {
        values: vec![(bundle_key.to_owned(), Value::str(&bundle))],
        submitted: Vec::new(),
    };
    // denormalizeFieldData().
    for (key, field_data) in data.iter() {
        let name = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        if name == bundle_key {
            continue;
        }
        let Some(field) = rt.field(&name) else {
            return Err(DenormalizeError::Fatal(format!("Field {name} is unknown.")));
        };
        out.submitted.push(name.clone());
        let mut items = PhpArray::new();
        // An empty value empties the field; FieldNormalizer wants an array
        // and denormalizes each of its values as an item.
        let list: Vec<Value> = match field_data {
            v if !truthy(v) => Vec::new(),
            Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
            _ => {
                return Err(err(format!(
                    "Field values for \"{name}\" must use an array structure"
                )));
            }
        };
        for item in list {
            // A scalar item is the main property's value
            // (FieldItemNormalizer::constructValue()).
            let mut php = match item {
                Value::Array(a) => a,
                scalar => {
                    let mut a = PhpArray::new();
                    a.insert(main_property(&field.field_type), scalar);
                    a
                }
            };
            // TimestampItemNormalizer::constructValue().
            if is_time(&field.field_type)
                && let Some(s) = text_of(&php, "value")
            {
                php.insert(
                    "value",
                    rupal_module_jsonapi::write::rfc3339(&s)
                        .map_or_else(|| Value::str(&s), Value::Int),
                );
            }
            if is_time(&field.field_type) {
                php.remove("format");
            }
            // EntityReferenceFieldItemNormalizer::constructValue().
            if field.relationship
                && let Some(uuid) = text_of(&php, "target_uuid")
            {
                let target_type = field.target_type.clone().unwrap_or_default();
                if let Some(given) = text_of(&php, "target_type")
                    && given != target_type
                {
                    return Err(err(format!(
                        "The field \"{name}\" property \"target_type\" must be set to \"{target_type}\" or omitted."
                    )));
                }
                let ids = rupal_module_jsonapi::write::ids_by_uuid(
                    env,
                    &target_type,
                    std::slice::from_ref(&uuid),
                )
                .await
                .map_err(|e| err(e.detail))?;
                let Some((_, id)) = ids.first() else {
                    return Err(err(format!(
                        "No \"{target_type}\" entity found with UUID \"{uuid}\" for field \"{name}\"."
                    )));
                };
                php.insert("target_id", Value::Int(*id));
            }
            // Only the item's properties are set: the computed keys and keys
            // that are no property (the xml decoder's `@key`) are dropped.
            php.retain(|k, _| {
                let k = k.to_php_string();
                !matches!(
                    k.as_slice(),
                    b"target_type" | b"target_uuid" | b"url" | b"processed"
                ) && !k.starts_with(b"@")
                    && !k.starts_with(b"#")
            });
            items.push(stored(&Value::Array(php)));
        }
        out.values.push((name.clone(), Value::Array(items)));
    }
    Ok((rt, out))
}
