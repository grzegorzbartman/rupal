//! The persistent entity cache (`cache.entity`, bin `entity`):
//! `ContentEntityStorageBase::getFromPersistentCache()` /
//! `setPersistentCache()` for Rupal.
//!
//! PHP keeps each loaded content entity in `cache_entity` under
//! `values:<entity type>:<id>` with the tag `entity_field_info`, and
//! deletes the item on `resetCache([$id])` (save, delete, direct updates
//! such as the last login time). Rupal does the same with its own rows:
//!
//! - **Cache ID**: PHP's cache ID after [`rupal_cache::RUPAL_CID_PREFIX`]
//!   (`rupal:values:node:27`), as in the render and dynamic page cache bins.
//!   PHP reads a row of this bin that it cannot
//!   unserialize as `FALSE` and fails (probe), so
//!   Rupal never writes PHP's cache ID and never reads PHP's rows.
//! - **Format**: Rust format (JSON, `serialized = 2`): the stored values of
//!   the default revision's default translation ([`EntityValues`]) and the
//!   langcodes of its other translations. A value keeps its database type:
//!   `null`, an integer, a string, `{"f": <float>}`, `{"b": "<hex>"}`.
//! - **Tags**: PHP's `entity_field_info` and the entity's own cache tag
//!   (`node:27`). PHP's save and delete delete only PHP's item, but they
//!   invalidate the entity's cache tag (`invalidateTagsOnSave()`, a comment
//!   save invalidates its host's tag): that invalidates Rupal's item too.
//! - **Invalidation by Rupal**: [`crate::memory_cache::reset_cache`] (every
//!   save and delete) deletes Rupal's and PHP's item with one statement.
//!
//! The persistent cache is used only inside a request scope that has one
//! ([`crate::memory_cache::EntityMemoryCache::with_persistent_cache`]) and
//! never in a workspace (the tracked revision is not
//! the default revision).

use std::collections::HashMap;
use std::fmt::Write as _;

use rupal_cache::{CACHE_PERMANENT, CacheSet, RUPAL_CID_PREFIX};
use rupal_database::Value as DbValue;
use serde_json::{Map, Value as Json};

use crate::sql::{EntityValues, Item};

/// The `data` format version of Rupal's items (a row of another version
/// is a miss).
const FORMAT: i64 = 1;

/// PHP's cache ID of an entity's item (`EntityStorageBase::buildCacheId()`);
/// Rupal's backend stores it after [`RUPAL_CID_PREFIX`].
#[must_use]
pub fn cid(entity_type: &str, id: i64) -> String {
    format!("values:{entity_type}:{id}")
}

/// One cached entity: the default translation's values and the langcodes
/// of the other translations of the default revision.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedEntity {
    /// The stored values.
    pub values: EntityValues,
    /// The other translations' langcodes, sorted.
    pub langcodes: Vec<String>,
}

fn usable() -> Option<std::sync::Arc<dyn rupal_cache::CacheBackend>> {
    if crate::workspaces::active().is_some() {
        return None;
    }
    crate::memory_cache::persistent()
}

/// Whether the current scope has a persistent entity cache and `conn` is
/// outside a transaction (inside one, a missing bin table aborts a
/// PostgreSQL transaction and MySQL commits it to create the table; the
/// tables are the truth anyway).
pub async fn enabled(conn: &rupal_database::Connection) -> bool {
    usable().is_some() && !conn.in_transaction().await
}

/// `getFromPersistentCache($ids)`: the valid items of `ids`.
pub async fn get_multiple(entity_type: &str, ids: &[i64]) -> HashMap<i64, CachedEntity> {
    let mut out = HashMap::new();
    let Some(backend) = usable() else {
        return out;
    };
    if ids.is_empty() {
        return out;
    }
    let mut cids: Vec<String> = Vec::with_capacity(ids.len());
    for id in ids {
        let c = cid(entity_type, *id);
        match crate::memory_cache::take_prefetched(&c) {
            Some(data) => {
                if let Some(entity) = decode(&data) {
                    out.insert(*id, entity);
                }
            }
            None => cids.push(c),
        }
    }
    if cids.is_empty() {
        return out;
    }
    let Ok(items) = backend.get_multiple(&mut cids, false).await else {
        return out;
    };
    for item in items {
        let Some(id) = item
            .cid
            .rsplit(':')
            .next()
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        if let Some(entity) = decode(&item.data) {
            out.insert(id, entity);
        }
    }
    out
}

/// Reads the persistent entity cache items of an entity type's field
/// definitions and of the entities `ids` with one `getMultiple()` (one
/// statement and one cache tag read instead of two each); the next
/// [`field_inputs`] and [`get_multiple`] take them. A request that is about
/// to build the storage of `entity_type` and load `ids` (the parameter
/// conversion of an entity route) calls it.
pub async fn prefetch(conn: &rupal_database::Connection, entity_type: &str, ids: &[i64]) {
    if !enabled(conn).await {
        return;
    }
    let Some(backend) = usable() else {
        return;
    };
    let mut cids: Vec<String> = Vec::new();
    if crate::memory_cache::field_inputs(entity_type).is_none()
        && crate::memory_cache::storages(entity_type).is_none()
    {
        cids.push(field_cid(entity_type));
    }
    for id in ids {
        if crate::memory_cache::get(entity_type, *id).is_none() {
            cids.push(cid(entity_type, *id));
        }
    }
    if cids.len() < 2 {
        return;
    }
    if let Ok(items) = backend.get_multiple(&mut cids, false).await {
        // A miss is remembered as `null`: the next read does not ask again.
        let mut found: Vec<(String, Json)> = items.into_iter().map(|i| (i.cid, i.data)).collect();
        found.extend(cids.into_iter().map(|c| (c, Json::Null)));
        crate::memory_cache::set_prefetched(found);
    }
}

/// `setPersistentCache($entities)`.
pub async fn set_multiple(entity_type: &str, entities: &[(i64, CachedEntity)]) {
    let Some(backend) = usable() else {
        return;
    };
    let items: Vec<(String, CacheSet)> = entities
        .iter()
        .filter_map(|(id, entity)| {
            Some((
                cid(entity_type, *id),
                CacheSet {
                    data: encode(entity)?,
                    expire: CACHE_PERMANENT,
                    tags: vec![
                        "entity_field_info".to_owned(),
                        format!("{entity_type}:{id}"),
                    ],
                },
            ))
        })
        .collect();
    if !items.is_empty() {
        let _ = backend.set_multiple(items).await;
    }
}

/// Deletes Rupal's and PHP's items of the entities (`resetCache($ids)`),
/// with one statement. A missing bin is not an error.
pub async fn delete(conn: &rupal_database::Connection, entity_type: &str, ids: &[i64]) {
    if ids.is_empty() {
        return;
    }
    let mut args = rupal_database::Args::new();
    let mut list = String::new();
    let mut n = 0;
    for id in ids {
        let php = cid(entity_type, *id);
        for c in [format!("{RUPAL_CID_PREFIX}{php}"), php] {
            if n > 0 {
                list.push_str(", ");
            }
            let p = format!(":cids__{n}");
            list.push_str(&p);
            args.add(p, c);
            n += 1;
        }
    }
    let _ = conn
        .query(
            &format!("DELETE FROM {{cache_entity}} WHERE [cid] IN ({list})"),
            &args,
        )
        .await;
}

/// Deletes Rupal's items of all entities of a type (`resetCache()`
/// without IDs).
pub async fn delete_all(conn: &rupal_database::Connection, entity_type: &str) {
    let mut args = rupal_database::Args::new();
    args.add(
        ":cid",
        rupal_database::like_prefix(&format!("{RUPAL_CID_PREFIX}values:{entity_type}:")),
    );
    let _ = conn
        .query(
            &format!(
                "DELETE FROM {{cache_entity}} WHERE [cid] LIKE :cid{}",
                conn.driver().like_escape()
            ),
            &args,
        )
        .await;
}

/// The cache ID of the field definition inputs of an entity type (a
/// Rupal-only item of the bin, after the prefix like the others).
fn field_cid(entity_type: &str) -> String {
    format!("field_definitions:{entity_type}")
}

/// The field definition inputs of an entity type
/// ([`crate::sql::FieldInputs`]): from the persistent entity cache (item
/// `rupal:field_definitions:<type>`, tag `entity_field_info`: PHP's
/// `EntityFieldManager` cache items in `cache_discovery` carry the same
/// tag), else read from the database and cached.
///
/// # Errors
///
/// A database error.
pub async fn field_inputs(
    conn: &rupal_database::Connection,
    entity_type: &crate::entity_type::EntityTypeDefinition,
) -> Result<crate::sql::FieldInputs, crate::sql::SqlStorageError> {
    let backend = usable();
    let cid = field_cid(entity_type.id);
    let prefetched = match backend {
        Some(_) => crate::memory_cache::take_prefetched(&cid),
        None => None,
    };
    if let Some(inputs) = prefetched.as_ref().and_then(decode_field_inputs) {
        return Ok(inputs);
    }
    if prefetched.is_none()
        && let Some(backend) = &backend
        && let Ok(Some(item)) = backend.get(&cid, false).await
        && let Some(inputs) = decode_field_inputs(&item.data)
    {
        return Ok(inputs);
    }
    let inputs = crate::sql::FieldInputs::read(conn, entity_type).await?;
    if let Some(backend) = backend {
        let _ = backend
            .set(
                &cid,
                encode_field_inputs(&inputs),
                CACHE_PERMANENT,
                &["entity_field_info".to_owned()],
            )
            .await;
    }
    Ok(inputs)
}

fn encode_rows(rows: &[(String, Vec<u8>)]) -> Json {
    Json::Array(
        rows.iter()
            .map(|(name, bytes)| {
                let data = match String::from_utf8(bytes.clone()) {
                    Ok(s) => Json::String(s),
                    Err(_) => encode_value(&DbValue::Bytes(bytes.clone())).unwrap_or(Json::Null),
                };
                Json::Array(vec![Json::String(name.clone()), data])
            })
            .collect(),
    )
}

fn decode_rows(v: &Json) -> Option<Vec<(String, Vec<u8>)>> {
    v.as_array()?
        .iter()
        .map(|row| {
            let [name, data] = row.as_array()?.as_slice() else {
                return None;
            };
            let bytes = match decode_value(data)? {
                DbValue::Str(s) => s.into_bytes(),
                DbValue::Bytes(b) => b,
                _ => return None,
            };
            Some((name.as_str()?.to_owned(), bytes))
        })
        .collect()
}

/// The JSON `data` of the field definition inputs.
#[must_use]
pub fn encode_field_inputs(inputs: &crate::sql::FieldInputs) -> Json {
    let mut m = Map::new();
    m.insert("format".to_owned(), Json::from(FORMAT));
    m.insert(
        "metadata".to_owned(),
        Json::Array(
            inputs
                .metadata
                .iter()
                .map(|n| Json::String(n.clone()))
                .collect(),
        ),
    );
    m.insert("workspace".to_owned(), Json::Bool(inputs.workspace));
    m.insert("storages".to_owned(), encode_rows(&inputs.storages));
    m.insert("fields".to_owned(), encode_rows(&inputs.fields));
    Json::Object(m)
}

/// The field definition inputs of an item's `data`; `None` for anything
/// else (a miss).
#[must_use]
pub fn decode_field_inputs(data: &Json) -> Option<crate::sql::FieldInputs> {
    let m = data.as_object()?;
    if m.get("format")?.as_i64()? != FORMAT {
        return None;
    }
    Some(crate::sql::FieldInputs {
        metadata: m
            .get("metadata")?
            .as_array()?
            .iter()
            .map(|n| n.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?,
        workspace: m.get("workspace")?.as_bool()?,
        storages: decode_rows(m.get("storages")?)?,
        fields: decode_rows(m.get("fields")?)?,
    })
}

fn encode_value(v: &DbValue) -> Option<Json> {
    Some(match v {
        DbValue::Null => Json::Null,
        DbValue::Int(i) => Json::from(*i),
        DbValue::Str(s) => Json::String(s.clone()),
        DbValue::Float(f) => {
            let mut m = Map::new();
            m.insert(
                "f".to_owned(),
                Json::from(serde_json::Number::from_f64(*f)?),
            );
            Json::Object(m)
        }
        DbValue::Bytes(b) => {
            let mut hex = String::with_capacity(b.len() * 2);
            for byte in b {
                let _ = write!(hex, "{byte:02x}");
            }
            let mut m = Map::new();
            m.insert("b".to_owned(), Json::String(hex));
            Json::Object(m)
        }
    })
}

fn decode_value(v: &Json) -> Option<DbValue> {
    Some(match v {
        Json::Null => DbValue::Null,
        Json::Number(n) => DbValue::Int(n.as_i64()?),
        Json::String(s) => DbValue::Str(s.clone()),
        Json::Object(m) => match (m.get("f"), m.get("b")) {
            (Some(f), None) => DbValue::Float(f.as_f64()?),
            (None, Some(Json::String(hex))) => {
                if hex.len() % 2 != 0 {
                    return None;
                }
                let mut out = Vec::with_capacity(hex.len() / 2);
                for i in (0..hex.len()).step_by(2) {
                    out.push(u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()?);
                }
                DbValue::Bytes(out)
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// The JSON `data` of an item; `None` for a value that JSON cannot hold
/// (a float that is not finite): the entity is not cached.
#[must_use]
pub fn encode(entity: &CachedEntity) -> Option<Json> {
    let mut fields = Vec::with_capacity(entity.values.len());
    for (name, items) in &entity.values {
        let mut list = Vec::with_capacity(items.len());
        for item in items {
            let mut props = Vec::with_capacity(item.len());
            for (prop, v) in item {
                props.push(Json::Array(vec![
                    Json::String(prop.clone()),
                    encode_value(v)?,
                ]));
            }
            list.push(Json::Array(props));
        }
        fields.push(Json::Array(vec![
            Json::String(name.clone()),
            Json::Array(list),
        ]));
    }
    let mut m = Map::new();
    m.insert("format".to_owned(), Json::from(FORMAT));
    m.insert("values".to_owned(), Json::Array(fields));
    m.insert(
        "langcodes".to_owned(),
        Json::Array(
            entity
                .langcodes
                .iter()
                .map(|l| Json::String(l.clone()))
                .collect(),
        ),
    );
    Some(Json::Object(m))
}

/// The entity of an item's `data`; `None` for anything else (a miss).
#[must_use]
pub fn decode(data: &Json) -> Option<CachedEntity> {
    let m = data.as_object()?;
    if m.get("format")?.as_i64()? != FORMAT {
        return None;
    }
    let mut values: EntityValues = Vec::new();
    for field in m.get("values")?.as_array()? {
        let [name, list] = field.as_array()?.as_slice() else {
            return None;
        };
        let mut items = Vec::new();
        for item in list.as_array()? {
            let mut props: Item = Vec::new();
            for prop in item.as_array()? {
                let [k, v] = prop.as_array()?.as_slice() else {
                    return None;
                };
                props.push((k.as_str()?.to_owned(), decode_value(v)?));
            }
            items.push(props);
        }
        values.push((name.as_str()?.to_owned(), items));
    }
    let langcodes = m
        .get("langcodes")?
        .as_array()?
        .iter()
        .map(|l| l.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some(CachedEntity { values, langcodes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_the_database_types() {
        let entity = CachedEntity {
            values: vec![
                (
                    "nid".to_owned(),
                    vec![vec![("value".to_owned(), DbValue::Int(27))]],
                ),
                (
                    "title".to_owned(),
                    vec![vec![("value".to_owned(), DbValue::Str("27".to_owned()))]],
                ),
                (
                    "field_x".to_owned(),
                    vec![
                        vec![
                            ("a".to_owned(), DbValue::Null),
                            ("b".to_owned(), DbValue::Float(1.0)),
                            ("c".to_owned(), DbValue::Bytes(vec![0, 255, 16])),
                        ],
                        vec![],
                    ],
                ),
                ("empty".to_owned(), vec![]),
            ],
            langcodes: vec!["de".to_owned(), "es".to_owned()],
        };
        let json = encode(&entity).unwrap();
        assert_eq!(decode(&json), Some(entity));
        // Another format version is a miss.
        let mut other = json.clone();
        other["format"] = Json::from(2);
        assert_eq!(decode(&other), None);
        // A float that JSON cannot hold is not cached.
        let nan = CachedEntity {
            values: vec![(
                "x".to_owned(),
                vec![vec![("v".to_owned(), DbValue::Float(f64::NAN))]],
            )],
            langcodes: Vec::new(),
        };
        assert_eq!(encode(&nan), None);
    }

    #[test]
    fn field_inputs_round_trip() {
        let inputs = crate::sql::FieldInputs {
            metadata: vec!["content_translation_source".to_owned()],
            workspace: true,
            storages: vec![(
                "field.storage.node.body".to_owned(),
                b"a:1:{s:4:\"type\";s:4:\"text\";}".to_vec(),
            )],
            fields: vec![("field.field.node.article.x".to_owned(), vec![0xff, 0x00])],
        };
        let json = encode_field_inputs(&inputs);
        assert_eq!(decode_field_inputs(&json), Some(inputs));
    }

    #[test]
    fn cache_ids_are_php_s() {
        assert_eq!(cid("node", 27), "values:node:27");
    }
}
