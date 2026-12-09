//! `EntityResource` (GET) and `EntryPoint`: loading, access checks
//! (`EntityAccessChecker`), the resource object normalization
//! (`ResourceObjectNormalizer`, `FieldNormalizer`, `FieldItemNormalizer`,
//! `EntityReferenceFieldNormalizer`), includes (`IncludeResolver`), sparse
//! fieldsets, collections with filters, sorts and pages.

use std::collections::BTreeMap;

use rupal_access::Account;
use rupal_cache::CacheableMetadata;
use rupal_database::{Connection, Value as DbValue};
use rupal_entity::access::EntityAccessContext;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_page::api::{ApiRequest, ApiResponse};
use rupal_php_compat::{PhpArray, Value};

use crate::document::{self, JsonApiError, href};
use crate::query;
use crate::resource_type::{Field, Kind, Repository, ResourceType};

/// One request's services and data.
#[allow(missing_debug_implementations)]
pub struct Env<'a> {
    pub conn: &'a Connection,
    pub account: Account,
    pub repo: Repository,
    pub base: String,
    pub filter_config: rupal_page::PageConfig,
    pub anonymous_name: String,
    pub public_files_url: String,
    pub cacheability: CacheableMetadata,
    /// The registry snapshot of the request (`hook_node_grants()` for
    /// entity access and the `node_access` query alter).
    pub snapshot: Option<std::sync::Arc<rupal_kernel::RegistrySnapshot>>,
}

/// A loaded entity of a resource type.
#[derive(Clone)]
#[allow(missing_debug_implementations)]
pub enum Entity {
    /// A content entity.
    Content(Box<ContentEntity>),
    /// A config entity: its config data.
    Config(PhpArray),
}

/// A primary data or included item.
#[allow(missing_debug_implementations)]
pub enum Item {
    /// A normalized resource object (with the entity, for includes).
    Object(Value, Box<ResourceType>, Option<Entity>),
    /// An entity the user may not see.
    Denied(JsonApiError, String),
}

/// The fields of a content entity in definition order: its values, with
/// content_moderation's computed `moderation_state` where the resource type
/// has it (before `path`, else before the first configurable field).
#[must_use]
pub fn field_names(
    rt: &ResourceType,
    t: &rupal_entity::entity_type::EntityTypeDefinition,
    e: &ContentEntity,
) -> Vec<String> {
    let mut names: Vec<String> = e.values().iter().map(|(n, _)| n.clone()).collect();
    if rt.field(rupal_entity::save::MODERATION_STATE).is_some() {
        let at = names
            .iter()
            .position(|n| n == "path" || t.base_field(n).is_none())
            .unwrap_or(names.len());
        names.insert(at, rupal_entity::save::MODERATION_STATE.to_owned());
    }
    names
}

fn text(v: &DbValue) -> String {
    match v {
        DbValue::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => other.to_php_string().unwrap_or_default(),
    }
}

fn int(v: Option<&DbValue>) -> Option<i64> {
    match v? {
        DbValue::Int(i) => Some(*i),
        other => text(other).trim().parse().ok(),
    }
}

impl Env<'_> {
    pub fn ctx(&self) -> EntityAccessContext<'_> {
        EntityAccessContext {
            conn: self.conn,
            hooks: self
                .snapshot
                .as_deref()
                .map(rupal_kernel::RegistrySnapshot::hooks),
            multilingual: false,
            content_moderation: self.repo.content_moderation,
        }
    }

    /// `$entity->get($field)->access('view')` for a content entity of `rt`
    /// (the field part of `RelationshipRouteAccessCheck`); the result's
    /// cacheability is merged. Config entities: TRUE (no field access).
    pub async fn field_view_access(
        &mut self,
        rt: &ResourceType,
        entity: &Entity,
        internal: &str,
    ) -> Result<bool, String> {
        let (Kind::Content(t), Entity::Content(e)) = (&rt.kind, entity) else {
            return Ok(true);
        };
        let access = {
            let ctx = self.ctx();
            rupal_entity::access::field_access(&ctx, t, "view", internal, &self.account, Some(e))
                .await
                .map_err(|e| e.to_string())?
        };
        self.cacheability = self.cacheability.merge(access.cacheability());
        Ok(access.is_allowed())
    }

    /// `EntityAccessChecker::checkEntityAccess()` of `view` for the entity
    /// part of `RelationshipRouteAccessCheck`: entity access only (no `view
    /// label` fallback); the result's cacheability is merged. Config
    /// entities: `None` (no entity part).
    pub async fn entity_view_access(
        &mut self,
        entity: &Entity,
    ) -> Result<Option<rupal_access::AccessResult>, String> {
        let Entity::Content(e) = entity else {
            return Ok(None);
        };
        let access = {
            let ctx = self.ctx();
            rupal_entity::access::access(&ctx, e, "view", &self.account)
                .await
                .map_err(|e| e.to_string())?
        };
        self.cacheability = self.cacheability.merge(access.cacheability());
        Ok(Some(access))
    }

    /// Loads a content entity by UUID (`EntityUuidConverter`).
    pub async fn load_by_uuid(
        &self,
        entity_type: &str,
        uuid: &str,
    ) -> Result<Option<Entity>, String> {
        if let Some(t) = rupal_entity::entity_type::entity_type(entity_type) {
            let id_key = t.key("id").unwrap_or("id");
            let uuid_key = t.key("uuid").unwrap_or("uuid");
            let id = self
                .conn
                .fetch_field(
                    &format!(
                        "SELECT [{id_key}] FROM {{{}}} WHERE [{uuid_key}] = :uuid",
                        t.base_table
                    ),
                    &rupal_database::args![":uuid" => uuid.to_owned()],
                )
                .await
                .map_err(|e| e.to_string())?;
            let Some(id) = id.as_ref().and_then(DbValue::as_i64) else {
                return Ok(None);
            };
            return self.load_content(t.id, id).await;
        }
        let Some(c) = rupal_config::entity::core_config_entity_type(entity_type) else {
            return Ok(None);
        };
        for data in self.config_entities(&c).await? {
            if data.get("uuid").and_then(Value::as_str) == Some(uuid) {
                return Ok(Some(Entity::Config(data)));
            }
        }
        Ok(None)
    }

    pub async fn load_content(&self, entity_type: &str, id: i64) -> Result<Option<Entity>, String> {
        let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
            return Ok(None);
        };
        let storage = SqlContentEntityStorage::new(self.conn, t)
            .await
            .map_err(|e| e.to_string())?;
        Ok(storage
            .load_entity(id)
            .await
            .map_err(|e| e.to_string())?
            .map(|e| Entity::Content(Box::new(e))))
    }

    /// All config entities of a type, sorted by config name.
    async fn config_entities(
        &self,
        c: &rupal_config::entity::ConfigEntityType,
    ) -> Result<Vec<PhpArray>, String> {
        let prefix = c.config_prefix().map_err(|e| e.to_string())?;
        let storage = rupal_config::DatabaseStorage::cached(self.conn);
        let mut names = storage
            .list_all("", &format!("{prefix}."))
            .await
            .map_err(|e| e.to_string())?;
        names.sort();
        let mut out = Vec::new();
        for (_, data) in storage
            .read_multiple("", &names)
            .await
            .map_err(|e| e.to_string())?
        {
            if let Value::Array(a) = data {
                out.push(a);
            }
        }
        Ok(out)
    }

    fn resource_type_of(&self, entity_type: &str, entity: &Entity) -> Option<ResourceType> {
        let bundle = match entity {
            Entity::Content(e) => e.bundle(),
            Entity::Config(_) => entity_type.to_owned(),
        };
        self.repo.get_by(entity_type, &bundle).cloned()
    }

    pub fn uuid(entity: &Entity) -> String {
        match entity {
            Entity::Content(e) => e.get_value("uuid", "value").map(text).unwrap_or_default(),
            Entity::Config(c) => c
                .get("uuid")
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default(),
        }
    }

    fn self_url(&self, rt: &ResourceType, uuid: &str) -> String {
        format!("{}/jsonapi/{}/{uuid}", self.base, rt.path)
    }

    /// `EntityAccessChecker::getAccessCheckedResourceObject()`.
    pub async fn access_checked(
        &mut self,
        rt: &ResourceType,
        entity: Entity,
        fields: &BTreeMap<String, Vec<String>>,
    ) -> Result<Item, String> {
        let uuid = Self::uuid(&entity);
        let via = self.self_url(rt, &uuid);
        let denied = |reason: Option<&str>| {
            let mut detail =
                "The current user is not allowed to GET the selected resource.".to_owned();
            if let Some(r) = reason.filter(|r| !r.is_empty()) {
                detail.push(' ');
                detail.push_str(r);
            }
            JsonApiError {
                status: 403,
                detail,
                pointer: Some("/data".into()),
                ..JsonApiError::new(403, "")
            }
        };
        match &entity {
            Entity::Content(e) => {
                let access = {
                    let ctx = self.ctx();
                    rupal_entity::access::access(&ctx, e, "view", &self.account)
                        .await
                        .map_err(|e| e.to_string())?
                };
                self.cacheability = self.cacheability.merge(access.cacheability());
                if access.is_allowed() {
                    let v = self.normalize_content(rt, e, fields).await?;
                    return Ok(Item::Object(v, Box::new(rt.clone()), Some(entity)));
                }
                if rt.entity_type_id == "user" {
                    let label = {
                        let ctx = self.ctx();
                        rupal_entity::access::access(&ctx, e, "view label", &self.account)
                            .await
                            .map_err(|e| e.to_string())?
                    };
                    self.cacheability = self.cacheability.merge(label.cacheability());
                    if label.is_allowed() {
                        let v = self.label_only(rt, e, fields);
                        return Ok(Item::Object(v, Box::new(rt.clone()), Some(entity)));
                    }
                }
                Ok(Item::Denied(denied(access.reason()), via))
            }
            Entity::Config(data) => {
                if config_view_access(&rt.entity_type_id, &self.account) {
                    let v = self.normalize_config(rt, data, fields);
                    return Ok(Item::Object(v, Box::new(rt.clone()), Some(entity)));
                }
                Ok(Item::Denied(denied(None), via))
            }
        }
    }

    fn display_name(&self, e: &ContentEntity) -> String {
        if int(e.get_value("uid", "value")) == Some(0) {
            return self.anonymous_name.clone();
        }
        e.get_value("name", "value").map(text).unwrap_or_default()
    }

    fn object_head(&self, rt: &ResourceType, uuid: &str, version: Option<i64>) -> PhpArray {
        let mut o = PhpArray::new();
        o.insert("type", Value::str(&rt.type_name));
        o.insert("id", Value::str(uuid));
        let self_url = self.self_url(rt, uuid);
        let mut links = PhpArray::new();
        match version {
            Some(v) => {
                links.insert(
                    "self",
                    href(&format!("{self_url}?resourceVersion=id%3A{v}")),
                );
                links.insert(
                    "working-copy",
                    href(&format!("{self_url}?resourceVersion=rel%3Aworking-copy")),
                );
            }
            None => {
                links.insert("self", href(&self_url));
            }
        }
        o.insert("links", Value::Array(links));
        o
    }

    /// `LabelOnlyResourceObject`: the label field only, then the sparse
    /// fieldset (`fields[user--user]=name` leaves no attributes).
    fn label_only(
        &self,
        rt: &ResourceType,
        e: &ContentEntity,
        fieldsets: &BTreeMap<String, Vec<String>>,
    ) -> Value {
        let uuid = e.get_value("uuid", "value").map(text).unwrap_or_default();
        let mut o = self.object_head(rt, &uuid, None);
        if fieldsets
            .get(&rt.type_name)
            .is_none_or(|s| s.iter().any(|f| f == "display_name"))
        {
            let mut attributes = PhpArray::new();
            attributes.insert("display_name", Value::str(&self.display_name(e)));
            o.insert("attributes", Value::Array(attributes));
        }
        Value::Array(o)
    }

    fn version(rt: &ResourceType, e: &ContentEntity) -> Option<i64> {
        if rt.versionable() {
            e.revision_id()
        } else {
            None
        }
    }

    pub async fn normalize_content(
        &mut self,
        rt: &ResourceType,
        e: &ContentEntity,
        fieldsets: &BTreeMap<String, Vec<String>>,
    ) -> Result<Value, String> {
        let Kind::Content(t) = &rt.kind else {
            return Ok(Value::Null);
        };
        let uuid = e.get_value("uuid", "value").map(text).unwrap_or_default();
        let version = Self::version(rt, e);
        let mut o = self.object_head(rt, &uuid, version);
        let sparse = fieldsets.get(&rt.type_name);
        let mut attributes = PhpArray::new();
        let mut relationships = PhpArray::new();
        if rt.entity_type_id == "user"
            && sparse.is_none_or(|s| s.iter().any(|f| f == "display_name"))
        {
            attributes.insert("display_name", Value::str(&self.display_name(e)));
        }
        let self_url = self.self_url(rt, &uuid);
        let version_query = version
            .map(|v| format!("?resourceVersion=id%3A{v}"))
            .unwrap_or_default();
        let names = field_names(rt, t, e);
        for name in names {
            let Some(field) = rt.field(&name) else {
                continue;
            };
            if !field.enabled {
                continue;
            }
            if let Some(s) = sparse
                && !s.contains(&field.public)
            {
                continue;
            }
            let access = {
                let ctx = self.ctx();
                rupal_entity::access::field_access(&ctx, t, "view", &name, &self.account, Some(e))
                    .await
                    .map_err(|e| e.to_string())?
            };
            self.cacheability = self.cacheability.merge(access.cacheability());
            if !access.is_allowed() {
                continue;
            }
            if field.relationship {
                let data = self.relationship_data(rt, field, e).await?;
                let mut rel = PhpArray::new();
                rel.insert("data", data);
                let mut links = PhpArray::new();
                links.insert(
                    "related",
                    href(&format!("{self_url}/{}{version_query}", field.public)),
                );
                links.insert(
                    "self",
                    href(&format!(
                        "{self_url}/relationships/{}{version_query}",
                        field.public
                    )),
                );
                rel.insert("links", Value::Array(links));
                relationships.insert(field.public.as_str(), Value::Array(rel));
            } else {
                let v = self.attribute(t, field, e).await?;
                attributes.insert(field.public.as_str(), v);
            }
        }
        if !attributes.is_empty() {
            o.insert("attributes", Value::Array(attributes));
        }
        if !relationships.is_empty() {
            o.insert("relationships", Value::Array(relationships));
        }
        Ok(Value::Array(o))
    }

    fn normalize_config(
        &self,
        rt: &ResourceType,
        data: &PhpArray,
        fieldsets: &BTreeMap<String, Vec<String>>,
    ) -> Value {
        let uuid = data
            .get("uuid")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        let mut o = self.object_head(rt, &uuid, None);
        let sparse = fieldsets.get(&rt.type_name);
        let mut attributes = PhpArray::new();
        // ConfigEntityNormalizer: `toArray()` order; `third_party_settings`
        // only when not empty; `uuid` and `_core` are disabled fields.
        let props: Vec<String> = match &rt.kind {
            Kind::Config(c) => c
                .properties_to_export()
                .map(|p| p.into_iter().map(|(_, n)| n).collect())
                .unwrap_or_default(),
            Kind::Content(_) => Vec::new(),
        };
        for name in props {
            let Some(field) = rt.field(&name) else {
                continue;
            };
            if !field.enabled {
                continue;
            }
            if let Some(s) = sparse
                && !s.contains(&field.public)
            {
                continue;
            }
            let v = data.get(name.as_str()).cloned().unwrap_or(Value::Null);
            let empty = match &v {
                Value::Null => true,
                Value::Array(a) => a.is_empty(),
                _ => false,
            };
            if name == "third_party_settings" && empty {
                continue;
            }
            attributes.insert(field.public.as_str(), v);
        }
        if !attributes.is_empty() {
            o.insert("attributes", Value::Array(attributes));
        }
        Value::Array(o)
    }

    /// The non-internal properties of a field type with their data types.
    pub fn properties(field_type: &str, settings: &PhpArray) -> Vec<(String, String)> {
        let Some(info) = rupal_entity::field_type::field_type_info(field_type) else {
            return vec![("value".into(), "string".into())];
        };
        (info.properties)(rupal_entity::field_type::FieldTypeContext {
            settings,
            label: None,
        })
        .into_iter()
        .filter(|(n, d)| {
            !d.internal
                && !matches!(n.as_str(), "entity" | "language")
                && !d.data_type.starts_with("entity")
                && d.data_type != "language"
        })
        .map(|(n, d)| (n, d.data_type))
        .collect()
    }

    async fn attribute(
        &self,
        t: &rupal_entity::entity_type::EntityTypeDefinition,
        field: &Field,
        e: &ContentEntity,
    ) -> Result<Value, String> {
        let settings = t
            .base_field(&field.internal)
            .map(|b| b.settings())
            .unwrap_or_default();
        let props = Self::properties(&field.field_type, &settings);
        let main = rupal_entity::field_type::field_type_info(&field.field_type)
            .and_then(|i| i.main_property)
            .unwrap_or("value");
        let mut items: Vec<Value> = Vec::new();
        if field.field_type == "path" {
            items.push(self.path_item(t, e).await?);
        } else if field.internal == rupal_entity::save::MODERATION_STATE {
            if let Some(state) = rupal_entity::moderation::computed_state(self.conn, e)
                .await
                .map_err(|e| e.to_string())?
            {
                items.push(Value::str(&state));
            }
        } else {
            for item in e.get(&field.internal) {
                let get = |p: &str| item.iter().find(|(k, _)| k == p).map(|(_, v)| v);
                // Empty items (`isEmpty()`): no main value.
                match get(main) {
                    None | Some(DbValue::Null) => continue,
                    Some(v) if text(v).is_empty() && field.field_type != "boolean" => continue,
                    _ => {}
                }
                let mut out = PhpArray::new();
                for (p, data_type) in &props {
                    let v = match (field.field_type.as_str(), p.as_str()) {
                        (_, "processed") => {
                            let value = get("value").map(text).unwrap_or_default();
                            let format = get("format").map(text);
                            match rupal_module_filter::process_text(
                                &self.filter_config,
                                format.as_deref(),
                                &value,
                                &[],
                            ) {
                                Ok(Some((html, _))) => Value::str(&html),
                                Ok(None) => Value::str(""),
                                Err(e) => return Err(format!("not implemented: {e}")),
                            }
                        }
                        ("file_uri", "url") | (_, "url") if field.internal == "uri" => {
                            let uri = get("value").map(text).unwrap_or_default();
                            Value::str(&self.file_url(&uri))
                        }
                        _ => get(p).map_or(Value::Null, |v| {
                            rupal_module_serialization::normalize_primitive(data_type, v)
                        }),
                    };
                    out.insert(p.as_str(), v);
                }
                if props.len() == 1 {
                    items.push(out.get(props[0].0.as_str()).cloned().unwrap_or(Value::Null));
                } else {
                    items.push(Value::Array(out));
                }
            }
        }
        Ok(if field.has_one {
            items.into_iter().next().unwrap_or(Value::Null)
        } else {
            let mut list = PhpArray::new();
            for i in items {
                list.push(i);
            }
            Value::Array(list)
        })
    }

    pub fn file_url(&self, uri: &str) -> String {
        match uri.split_once("://") {
            // PublicStream::getExternalUrl(): `UrlHelper::encodePath()` of the
            // target (`a b.png` is `a%20b.png`).
            Some(("public", rest)) => format!(
                "{}/{}",
                self.public_files_url,
                rupal_component::url_helper::encode_path(rest)
            ),
            _ => uri.to_owned(),
        }
    }

    /// `PathItem::computeValue()`.
    pub async fn path_item(
        &self,
        t: &rupal_entity::entity_type::EntityTypeDefinition,
        e: &ContentEntity,
    ) -> Result<Value, String> {
        let langcode = e.langcode();
        let path = match (t.id, e.id()) {
            ("node", Some(id)) => format!("/node/{id}"),
            ("taxonomy_term", Some(id)) => format!("/taxonomy/term/{id}"),
            (other, Some(id)) => format!("/{other}/{id}"),
            _ => String::new(),
        };
        let row = self
            .conn
            .fetch_all(
                "SELECT [id], [alias], [langcode] FROM {path_alias} WHERE [path] = :path AND [langcode] IN (:l1, 'und') AND [status] = 1 ORDER BY [id] DESC",
                &rupal_database::args![":path" => path, ":l1" => langcode.clone()],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut out = PhpArray::new();
        match row.first() {
            Some(r) => {
                out.insert(
                    "alias",
                    Value::str(&r.get("alias").map(text).unwrap_or_default()),
                );
                out.insert("pid", int(r.get("id")).map_or(Value::Null, Value::Int));
                out.insert(
                    "langcode",
                    Value::str(&r.get("langcode").map(text).unwrap_or_default()),
                );
            }
            None => {
                out.insert("alias", Value::Null);
                out.insert("pid", Value::Null);
                out.insert("langcode", Value::str(&langcode));
            }
        }
        Ok(Value::Array(out))
    }

    /// The resource identifiers of a relationship field.
    async fn relationship_data(
        &self,
        rt: &ResourceType,
        field: &Field,
        e: &ContentEntity,
    ) -> Result<Value, String> {
        let target_type = field.target_type.clone().unwrap_or_default();
        let props = Self::properties(&field.field_type, &PhpArray::new());
        let mut list = PhpArray::new();
        for item in e.get(&field.internal) {
            let get = |p: &str| item.iter().find(|(k, _)| k == p).map(|(_, v)| v);
            let Some(target) = get("target_id").filter(|v| !matches!(v, DbValue::Null)) else {
                continue;
            };
            let mut meta = PhpArray::new();
            for (p, data_type) in &props {
                if p == "target_id" {
                    continue;
                }
                meta.insert(
                    p.as_str(),
                    get(p).map_or(Value::Null, |v| {
                        rupal_module_serialization::normalize_primitive(data_type, v)
                    }),
                );
            }
            let ident = self.identifier(rt, &target_type, target, meta).await?;
            list.push(ident);
        }
        if field.has_one {
            return Ok(list.iter().next().map_or(Value::Null, |(_, v)| v.clone()));
        }
        Ok(Value::Array(list))
    }

    /// One `ResourceIdentifier` (with `virtual` and `missing`).
    async fn identifier(
        &self,
        host: &ResourceType,
        target_type: &str,
        target: &DbValue,
        mut meta: PhpArray,
    ) -> Result<Value, String> {
        let mut o = PhpArray::new();
        let content = rupal_entity::entity_type::entity_type(target_type).is_some();
        if content && int(Some(target)) == Some(0) && target_type == host.entity_type_id {
            o.insert("type", Value::str(&host.type_name));
            o.insert("id", Value::str("virtual"));
            let mut about = PhpArray::new();
            about.insert(
                "about",
                Value::str("Usage and meaning of the 'virtual' resource identifier."),
            );
            let mut help = PhpArray::new();
            help.insert(
                "href",
                Value::str("https://www.drupal.org/docs/8/modules/json-api/core-concepts#virtual"),
            );
            help.insert("meta", Value::Array(about));
            let mut links = PhpArray::new();
            links.insert("help", Value::Array(help));
            let mut m = PhpArray::new();
            m.insert("links", Value::Array(links));
            o.insert("meta", Value::Array(m));
            return Ok(Value::Array(o));
        }
        let entity = if content {
            match int(Some(target)) {
                Some(id) => self.load_content(target_type, id).await?,
                None => None,
            }
        } else {
            self.load_config(target_type, &text(target)).await?
        };
        let (type_name, uuid) = match &entity {
            Some(en) => (
                self.resource_type_of(target_type, en)
                    .map(|r| r.type_name)
                    .unwrap_or_default(),
                Self::uuid(en),
            ),
            None => (
                format!("{target_type}--{target_type}"),
                "missing".to_owned(),
            ),
        };
        o.insert("type", Value::str(&type_name));
        o.insert("id", Value::str(&uuid));
        let target_value = if content {
            int(Some(target)).map_or(Value::Null, Value::Int)
        } else {
            Value::str(&text(target))
        };
        meta.insert("drupal_internal__target_id", target_value);
        o.insert("meta", Value::Array(meta));
        Ok(Value::Array(o))
    }

    pub async fn load_config(&self, entity_type: &str, id: &str) -> Result<Option<Entity>, String> {
        let Some(c) = rupal_config::entity::core_config_entity_type(entity_type) else {
            return Ok(None);
        };
        let prefix = c.config_prefix().map_err(|e| e.to_string())?;
        let storage = rupal_config::DatabaseStorage::cached(self.conn);
        Ok(
            match storage
                .read("", &format!("{prefix}.{id}"))
                .await
                .map_err(|e| e.to_string())?
            {
                Some(Value::Array(a)) => Some(Entity::Config(a)),
                _ => None,
            },
        )
    }

    /// The target entities of a relationship field of `entity`.
    pub async fn targets(
        &self,
        rt: &ResourceType,
        field: &Field,
        entity: &Entity,
    ) -> Result<Vec<(String, Entity)>, String> {
        let Entity::Content(e) = entity else {
            return Ok(Vec::new());
        };
        let target_type = field.target_type.clone().unwrap_or_default();
        let content = rupal_entity::entity_type::entity_type(&target_type).is_some();
        let mut out = Vec::new();
        for item in e.get(&field.internal) {
            let Some((_, target)) = item.iter().find(|(k, _)| k == "target_id") else {
                continue;
            };
            let loaded = if content {
                match int(Some(target)) {
                    Some(0) if target_type == rt.entity_type_id => None,
                    Some(id) => self.load_content(&target_type, id).await?,
                    None => None,
                }
            } else {
                self.load_config(&target_type, &text(target)).await?
            };
            if let Some(l) = loaded {
                out.push((target_type.clone(), l));
            }
        }
        Ok(out)
    }

    /// The resource type of a loaded target.
    pub fn target_resource_type(&self, entity_type: &str, entity: &Entity) -> Option<ResourceType> {
        self.resource_type_of(entity_type, entity)
    }

    /// Collection IDs of a resource type (`getCollectionQuery()`).
    pub async fn collection(
        &mut self,
        rt: &ResourceType,
        params: &query::Params,
    ) -> Result<Vec<Entity>, JsonApiError> {
        let ierr = |e: String| JsonApiError::new(500, e);
        match &rt.kind {
            Kind::Content(t) => {
                let storage = SqlContentEntityStorage::new(self.conn, t)
                    .await
                    .map_err(|e| ierr(e.to_string()))?;
                let mut q = rupal_entity::query::EntityQuery::new();
                q.access_check(true);
                let mut cache = CacheableMetadata::new();
                let applied = query::apply(self, rt, params, &mut q, &mut cache).await;
                self.cacheability = self.cacheability.merge(&cache);
                applied?;
                q.range(params.offset, params.limit + 1);
                if let Some(bundle_key) = t.key("bundle") {
                    q.condition(
                        bundle_key,
                        rupal_entity::query::QueryValue::One(DbValue::Str(rt.bundle.clone())),
                        "=",
                    );
                }
                let ctx = self.ctx();
                let ids = match q
                    .execute_for(&storage, &ctx, &self.account)
                    .await
                    .map_err(|e| ierr(e.to_string()))?
                {
                    rupal_entity::query::QueryResult::Ids(ids) => ids,
                    rupal_entity::query::QueryResult::Count(_) => Vec::new(),
                };
                let mut out = Vec::new();
                for id in ids {
                    if let Some(e) = storage
                        .load_entity(id)
                        .await
                        .map_err(|e| ierr(e.to_string()))?
                    {
                        out.push(Entity::Content(Box::new(e)));
                    }
                }
                Ok(out)
            }
            Kind::Config(c) => {
                if !params.filters.is_empty() || !params.sorts.is_empty() {
                    return Err(JsonApiError::new(
                        501,
                        "not implemented: filters and sorts on config entities",
                    ));
                }
                let all = self.config_entities(c).await.map_err(ierr)?;
                Ok(all
                    .into_iter()
                    .skip(usize::try_from(params.offset).unwrap_or(0))
                    .take(usize::try_from(params.limit + 1).unwrap_or(usize::MAX))
                    .map(Entity::Config)
                    .collect())
            }
        }
    }
}

/// `view` access of config entities (`EntityAccessControlHandler::checkAccess()`
/// with the admin permission, `NodeTypeAccessControlHandler`,
/// `VocabularyAccessControlHandler`).
fn config_view_access(entity_type: &str, account: &Account) -> bool {
    let p = |perm: &str| account.permissions.has_permission(perm);
    match entity_type {
        "node_type" => p("access content") || p("administer content types"),
        "taxonomy_vocabulary" => p("access taxonomy overview") || p("administer taxonomy"),
        "user_role" => p("administer permissions"),
        "date_format" | "design_token" => true,
        _ => false,
    }
}

/// The 200 response of a document.
#[must_use]
pub fn json_response(status: u16, doc: &Value, cacheability: CacheableMetadata) -> ApiResponse {
    ApiResponse {
        status,
        headers: vec![(
            "content-type".to_owned(),
            "application/vnd.api+json".to_owned(),
        )],
        body: rupal_page::json::encode(doc),
        cacheability,
        routing_exception: false,
        cacheable_response: true,
    }
}

/// The error response of `error` for the request.
#[must_use]
pub fn error_response(req: &ApiRequest, error: &JsonApiError) -> ApiResponse {
    let via = document::request_uri(&req.scheme_and_http_host, &req.path, &req.raw_query);
    // Rupal's own 501 (an unported feature); PHP's 501 errors (versioning
    // of a non-versionable resource type) are JSON:API documents.
    if error.status == 501 && error.detail.starts_with("not implemented") {
        return ApiResponse {
            status: 501,
            headers: vec![
                ("content-type".to_owned(), "text/plain".to_owned()),
                ("x-rupal-not-implemented".to_owned(), req.route_name.clone()),
            ],
            body: error.detail.clone(),
            cacheability: CacheableMetadata {
                max_age: rupal_cache::MaxAge::UNCACHEABLE,
                ..CacheableMetadata::new()
            },
            routing_exception: false,
            cacheable_response: true,
        };
    }
    // A server error is not cacheable (PHP: `UNCACHEABLE (poor
    // cacheability)` for the SQL error of `page[offset]=-1`).
    let cacheability = if error.status >= 500 {
        CacheableMetadata {
            max_age: rupal_cache::MaxAge::UNCACHEABLE,
            ..CacheableMetadata::new()
        }
    } else {
        let mut c = CacheableMetadata::new();
        c.add_contexts(&error.contexts);
        c.add_tags(&error.extra.tags);
        c
    };
    let mut response = json_response(
        error.status,
        &document::error_document(error, &via),
        cacheability,
    );
    if let Some(link) = &error.link {
        response.headers.push(("link".to_owned(), link.clone()));
    }
    response.headers.extend(error.extra.headers.iter().cloned());
    ApiResponse {
        routing_exception: error.routing,
        cacheable_response: true,
        ..response
    }
}
