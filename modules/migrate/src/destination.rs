//! The destination plugins: `entity:<content entity type>` (with the
//! `EntityUser` and `EntityFile` variants), `entity_revision:*`,
//! `entity:taxonomy_vocabulary`, `entity:user_role`, `entity:node_type`,
//! `entity:field_storage_config` and `entity:field_config` (config entities,
//! the last three in [`crate::structure`]), `config` and `null`. The others
//! answer [`MigrateError::NotPorted`].

use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, ConfigEntityType};
use rupal_database::Value as DbValue;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definition::Migration;
use crate::error::{MigrateError, ROLLBACK_DELETE, ROLLBACK_PRESERVE, Result};
use crate::executable::Executable;
use crate::php;
use crate::row::Row;
use crate::site::MigrateSite;

/// What `import()` returned.
#[derive(Debug, Clone)]
pub enum ImportResult {
    /// `TRUE`: no map row.
    True,
    /// The destination IDs (empty: `FALSE`/`NULL`, the row failed).
    Ids(Vec<Value>),
}

/// The config entity types whose destination Rupal has (their class
/// property defaults are known).
pub const CONFIG_ENTITY_TYPES: &[&str] = &[
    "taxonomy_vocabulary",
    "user_role",
    "node_type",
    "field_storage_config",
    "field_config",
];

/// The destination plugin IDs of core modules that Rupal does not have.
pub const NOT_PORTED: &[&str] = &[
    "entity:block",
    "entity:comment",
    "entity:comment_type",
    "entity:image_style",
    "entity:date_format",
    "entity:base_field_override",
    "entity:entity_view_mode",
    "entity_complete",
    "component_entity_display",
    "component_entity_form_display",
    "default_langcode",
    "user_data",
    "url_alias",
    "d7_field_option_translation",
];

#[derive(Debug, Clone)]
enum Kind {
    Content {
        t: &'static EntityTypeDefinition,
        revision: bool,
    },
    ConfigEntity(ConfigEntityType),
    Config(String),
    Null,
}

/// The destination plugin of a migration.
#[derive(Debug, Clone)]
pub struct Destination {
    /// The plugin ID.
    pub plugin_id: String,
    /// The plugin configuration.
    pub config: PhpArray,
    /// `rollbackAction()`.
    pub rollback_action: i64,
    kind: Kind,
}

fn not_ported(plugin_id: &str, what: &str) -> MigrateError {
    MigrateError::not_ported(format!("{what} of the destination plugin '{plugin_id}'"))
}

impl Destination {
    /// The destination plugin of `migration`.
    ///
    /// # Errors
    ///
    /// An unknown or unported plugin or option.
    pub fn new(migration: &Migration) -> Result<Self> {
        let config = migration.destination.clone();
        let plugin_id = config.get("plugin").map(php::strval).unwrap_or_default();
        let unported = |what: &str| not_ported(&plugin_id, what);
        if NOT_PORTED
            .iter()
            .any(|p| plugin_id == *p || plugin_id.starts_with(&format!("{p}:")))
        {
            return Err(MigrateError::not_ported(format!(
                "The destination plugin '{plugin_id}'"
            )));
        }
        if !php::empty(config.get("translations")) {
            return Err(unported("The 'translations' option"));
        }
        let kind = if plugin_id == "config" {
            let name = config
                .get("config_name")
                .map(php::strval)
                .unwrap_or_default();
            Kind::Config(name)
        } else if plugin_id == "null" {
            Kind::Null
        } else if let Some((base, entity_type)) = plugin_id.split_once(':')
            && (base == "entity" || base == "entity_revision")
        {
            if let Some(t) = rupal_entity::entity_type::entity_type(entity_type) {
                if base == "entity_revision" && t.key("revision").is_none() {
                    return Err(MigrateError::migrate(format!(
                        "The \"{entity_type}\" entity type does not support revisions."
                    )));
                }
                if !php::empty(config.get("validate")) {
                    return Err(unported("The 'validate' option (entity validation)"));
                }
                if entity_type == "user" && config.contains_key("md5_passwords") {
                    return Err(unported("The 'md5_passwords' option"));
                }
                Kind::Content {
                    t,
                    revision: base == "entity_revision",
                }
            } else if let Some(t) = rupal_config::entity::core_config_entity_type(entity_type) {
                if base == "entity_revision" || !CONFIG_ENTITY_TYPES.contains(&entity_type) {
                    return Err(MigrateError::not_ported(format!(
                        "The destination plugin '{plugin_id}'"
                    )));
                }
                Kind::ConfigEntity(t)
            } else {
                return Err(MigrateError::PluginNotFound(format!(
                    "The \"{plugin_id}\" plugin does not exist."
                )));
            }
        } else {
            return Err(MigrateError::not_ported(format!(
                "The destination plugin '{plugin_id}'"
            )));
        };
        Ok(Self {
            plugin_id,
            config,
            rollback_action: ROLLBACK_DELETE,
            kind,
        })
    }

    /// `getIds()`.
    ///
    /// # Errors
    ///
    /// None so far (the signature follows PHP's exceptions).
    pub fn ids(&self) -> Result<PhpArray> {
        let mut ids = PhpArray::new();
        let string = || {
            let mut t = PhpArray::new();
            t.insert("type", Value::str("string"));
            Value::Array(t)
        };
        match &self.kind {
            Kind::Content { t, revision } => {
                let key = if *revision {
                    t.key("revision")
                } else {
                    t.key("id")
                };
                if let Some(key) = key {
                    let mut def = PhpArray::new();
                    if let Some(f) = t.base_field(key) {
                        def.insert("type", Value::str(f.field_type));
                        for (k, v) in f.settings().iter() {
                            def.insert(k.clone(), v.clone());
                        }
                    }
                    ids.insert(ArrayKey::php(key.as_bytes()), Value::Array(def));
                }
            }
            Kind::ConfigEntity(t) => {
                // EntityFieldStorageConfig::getIds(), EntityFieldInstance::getIds().
                let keys: Vec<&str> = match t.id() {
                    "field_storage_config" => vec!["entity_type", "field_name"],
                    "field_config" => vec!["entity_type", "bundle", "field_name"],
                    _ => vec![t.key("id").unwrap_or("id")],
                };
                for key in keys {
                    ids.insert(ArrayKey::php(key.as_bytes()), string());
                }
            }
            Kind::Config(_) => {
                ids.insert("config_name", string());
            }
            Kind::Null => {}
        }
        Ok(ids)
    }

    /// `import($row, $old_destination_id_values)`.
    ///
    /// # Errors
    ///
    /// The plugin's exceptions.
    pub async fn import(
        &mut self,
        exec: &Executable<'_>,
        row: &mut Row,
        old: &[Value],
        _stub: bool,
    ) -> Result<ImportResult> {
        let site = exec.site;
        match self.kind.clone() {
            Kind::Content { t, revision } => self.import_content(site, t, revision, row, old).await,
            Kind::ConfigEntity(t) => self.import_config_entity(site, &t, row, old).await,
            Kind::Config(name) => {
                let storage = rupal_config::DatabaseStorage::new(site.conn);
                let recipe_site = rupal_recipe::entity::Site::new(site.conn)?;
                let inst = recipe_site.installed().await?;
                let registry = recipe_site.registry(&inst)?;
                let factory = rupal_config::ConfigFactory::new(&storage).with_schema(&registry);
                let mut config = factory.get_editable(&name).await?;
                let store_null = !php::empty(self.config.get("store null"));
                for (key, value) in row.raw_destination().iter() {
                    if !matches!(value, Value::Null) || store_null {
                        config.set(&php::key_text(key).replace('/', "."), value.clone())?;
                    }
                }
                config.save().await?;
                Ok(ImportResult::Ids(vec![Value::str(&name)]))
            }
            // NullDestination::import() returns NULL: the row fails.
            Kind::Null => Ok(ImportResult::Ids(Vec::new())),
        }
    }

    /// `setRollbackAction()`.
    fn set_rollback_action(&mut self, id_map: &PhpArray, update_action: i64) {
        self.rollback_action = if id_map
            .get("sourceid1")
            .is_some_and(|v| !matches!(v, Value::Null))
        {
            id_map
                .get("rollback_action")
                .map_or(ROLLBACK_DELETE, php::intval)
        } else {
            update_action
        };
    }

    async fn import_content(
        &mut self,
        site: &MigrateSite<'_>,
        t: &'static EntityTypeDefinition,
        revision: bool,
        row: &mut Row,
        old: &[Value],
    ) -> Result<ImportResult> {
        self.rollback_action = ROLLBACK_DELETE;
        if t.id == "user"
            && row
                .destination_property("uid")
                .is_some_and(|v| php::loose_eq(v, &Value::Int(1)))
        {
            row.remove_destination_property("pass");
        }
        let storage = SqlContentEntityStorage::new(site.conn, t).await?;
        let ctx = SaveContext {
            time: &*site.time,
            current_user: 0,
            default_langcode: &site.default_langcode,
        };
        let entity = if revision {
            self.revision_entity(&storage, t, row, old).await?
        } else if t.id == "file" && !row.is_stub() {
            let uri = row
                .destination_property("uri")
                .cloned()
                .unwrap_or(Value::Null);
            if !php::truthy(&uri) {
                return Err(MigrateError::migrate(
                    "Destination property uri not provided",
                ));
            }
            match load_by_property(&storage, "uri", &uri).await? {
                // EntityFile::getEntity(): an existing file is not updated.
                Some(e) => Some(e),
                None => Some(self.entity(site, &storage, t, row, old, &ctx).await?),
            }
        } else {
            Some(self.entity(site, &storage, t, row, old, &ctx).await?)
        };
        let Some(mut entity) = entity else {
            return Err(MigrateError::migrate("Unable to get entity"));
        };
        if t.id == "file" {
            file_pre_save(site, &storage, &mut entity);
        }
        entity.set_syncing(true);
        let id = storage.save(&mut entity, &ctx).await?;
        if revision {
            return Ok(ImportResult::Ids(vec![
                entity.revision_id().map_or(Value::Null, Value::Int),
            ]));
        }
        Ok(ImportResult::Ids(vec![Value::Int(id)]))
    }

    /// `Entity::getEntity()`.
    async fn entity(
        &mut self,
        site: &MigrateSite<'_>,
        storage: &SqlContentEntityStorage<'_>,
        t: &'static EntityTypeDefinition,
        row: &mut Row,
        old: &[Value],
        ctx: &SaveContext<'_>,
    ) -> Result<ContentEntity> {
        let id_key = t.key("id").unwrap_or("id");
        let entity_id = old
            .first()
            .filter(|v| php::truthy(v))
            .cloned()
            .or_else(|| row.destination_property(id_key).cloned())
            .unwrap_or(Value::Null);
        if php::truthy(&entity_id)
            && let Some(id) = entity_int(&entity_id)
            && let Some(mut e) = storage.load_entity(id).await?
        {
            self.update_entity(storage, &mut e, row);
            return Ok(e);
        }
        if let Some(bundle_key) = t.key("bundle") {
            let bundle = row
                .destination_property(bundle_key)
                .filter(|v| php::truthy(v))
                .cloned()
                .unwrap_or_else(|| {
                    self.config
                        .get("default_bundle")
                        .cloned()
                        .unwrap_or(Value::str(""))
                });
            if php::truthy(&bundle) {
                row.set_destination_property(bundle_key, bundle);
            }
        }
        if row.is_stub() {
            self.process_stub_row(t, row)?;
        }
        let destination = row.destination();
        let mut values: Vec<(String, Value)> = destination
            .iter()
            .map(|(k, v)| (php::key_text(k), v.clone()))
            .collect();
        // The default values of the bundle (base field overrides, field
        // configs) that `create()` applies to the fields not given.
        let bundle = t
            .key("bundle")
            .and_then(|k| row.destination_property(k))
            .map_or_else(|| t.id.to_owned(), php::strval);
        for (field, default) in bundle_defaults(site, t.id, &bundle).await? {
            if !values.iter().any(|(n, _)| *n == field) {
                values.push((field, default));
            }
        }
        Ok(storage.create(&values, ctx).await?)
    }

    /// `EntityRevision::getEntity()`.
    async fn revision_entity(
        &mut self,
        storage: &SqlContentEntityStorage<'_>,
        t: &'static EntityTypeDefinition,
        row: &mut Row,
        old: &[Value],
    ) -> Result<Option<ContentEntity>> {
        let revision_key = t.key("revision").unwrap_or("vid");
        let revision_id = match old.first() {
            Some(v) => v.clone(),
            None => row
                .destination_property(revision_key)
                .cloned()
                .unwrap_or(Value::Null),
        };
        let mut entity = None;
        if php::truthy(&revision_id)
            && let Some(rid) = entity_int(&revision_id)
            && let Some(mut e) = storage.load_revision_entity(rid).await?
        {
            e.set_new_revision(false);
            entity = Some(e);
        }
        let mut entity = match entity {
            Some(e) => e,
            None => {
                let id_key = t.key("id").unwrap_or("id");
                let id = row.destination_property(id_key).and_then(entity_int);
                let Some(id) = id else { return Ok(None) };
                let Some(mut e) = storage.load_entity(id).await? else {
                    return Ok(None);
                };
                e.set_new_revision(true);
                e.set_default_revision(false);
                e
            }
        };
        self.update_entity(storage, &mut entity, row);
        Ok(Some(entity))
    }

    /// `EntityContentBase::updateEntity()`.
    fn update_entity(
        &mut self,
        storage: &SqlContentEntityStorage<'_>,
        entity: &mut ContentEntity,
        row: &Row,
    ) {
        let mut empty: Vec<String> = row.empty_destination_properties().to_vec();
        let mut destination = row.destination();
        if let Some(Value::Array(props)) = self.config.get("overwrite_properties") {
            let props: Vec<String> = props.iter().map(|(_, v)| php::strval(v)).collect();
            empty.retain(|e| props.contains(e));
            let mut clone = row.clone_without_destination();
            for p in &props {
                let v = row.destination_property(p).cloned().unwrap_or(Value::Null);
                clone.set_destination_property(p, v);
            }
            destination = clone.destination();
        }
        let has = |e: &ContentEntity, f: &str| e.values().iter().any(|(n, _)| n == f);
        for (field, value) in destination.iter() {
            let field = php::key_text(field);
            if has(entity, &field) {
                storage.set_php(entity, &field, value);
            }
        }
        for field in empty {
            if has(entity, &field) {
                storage.set_php(entity, &field, &Value::Null);
            }
        }
        self.set_rollback_action(row.id_map(), ROLLBACK_PRESERVE);
    }

    /// `EntityContentBase::processStubRow()`: the required fields without
    /// a value get their default value.
    fn process_stub_row(&self, t: &'static EntityTypeDefinition, row: &mut Row) -> Result<()> {
        if matches!(t.id, "user" | "file") {
            return Err(not_ported(
                &self.plugin_id,
                "Stubs (random sample values of the name, mail and uri fields)",
            ));
        }
        if let Some(bundle_key) = t.key("bundle")
            && php::empty(row.destination_property(bundle_key))
        {
            return Err(not_ported(
                &self.plugin_id,
                "A stub without a bundle (the first bundle)",
            ));
        }
        for f in t.base_field_definitions() {
            if f.required
                && row
                    .destination_property(&f.name)
                    .is_none_or(|v| matches!(v, Value::Null))
            {
                if f.default_value.is_empty() {
                    return Err(not_ported(
                        &self.plugin_id,
                        &format!(
                            "generateSampleValue() of the required field '{}' of a stub",
                            f.name
                        ),
                    ));
                }
                row.set_destination_property(&f.name, Value::Array(f.default_value.clone()));
            }
        }
        Ok(())
    }

    async fn import_config_entity(
        &mut self,
        site: &MigrateSite<'_>,
        t: &ConfigEntityType,
        row: &mut Row,
        old: &[Value],
    ) -> Result<ImportResult> {
        if row.is_stub() {
            return Err(MigrateError::migrate("Config entities can not be stubbed."));
        }
        self.rollback_action = ROLLBACK_DELETE;
        let storage = rupal_config::DatabaseStorage::new(site.conn);
        let recipe_site = rupal_recipe::entity::Site::new(site.conn)?;
        let inst = recipe_site.installed().await?;
        let registry = recipe_site.registry(&inst)?;
        let factory = rupal_config::ConfigFactory::new(&storage).with_schema(&registry);
        let entities = ConfigEntityStorage::new(t.clone(), &factory);
        let id_key = t.key("id").unwrap_or("id").to_owned();
        let ids = self.ids()?;
        let id_keys: Vec<String> = ids.iter().map(|(k, _)| php::key_text(k)).collect();
        if id_keys.len() > 1 && php::empty(row.destination_property(&id_key)) {
            // generateId(): "val1.val2.val3".
            let generated: Vec<String> = id_keys
                .iter()
                .map(|k| {
                    row.destination_property(k)
                        .map(php::strval)
                        .unwrap_or_default()
                })
                .collect();
            row.set_destination_property(&id_key, Value::str(&generated.join(".")));
        }
        let entity_id = old
            .first()
            .filter(|v| php::truthy(v))
            .cloned()
            .or_else(|| row.destination_property(&id_key).cloned())
            .unwrap_or(Value::Null);
        let loaded = if php::truthy(&entity_id) {
            entities
                .load_override_free(&php::strval(&entity_id))
                .await?
        } else {
            None
        };
        let original = loaded.as_ref().map(|e| e.values().clone());
        let mut entity = match loaded {
            Some(mut e) => {
                for (property, value) in row.raw_destination().iter() {
                    let property = php::key_text(property);
                    let mut parents = property.split('/');
                    let top = parents.next().unwrap_or_default().to_owned();
                    let rest: Vec<ArrayKey> =
                        parents.map(|p| ArrayKey::php(p.as_bytes())).collect();
                    let new = match e.get(&top).cloned() {
                        Some(Value::Array(a)) => {
                            let mut v = Value::Array(a);
                            let _ = rupal_component::nested_array::set_value(
                                &mut v,
                                &rest,
                                value.clone(),
                                false,
                            );
                            v
                        }
                        _ => value.clone(),
                    };
                    e.set(&top, new);
                }
                self.set_rollback_action(row.id_map(), ROLLBACK_PRESERVE);
                e
            }
            None => {
                let mut values = class_defaults(t.id());
                for (k, v) in row.destination().iter() {
                    values.insert(k.clone(), v.clone());
                }
                match t.id() {
                    "field_storage_config" => {
                        crate::structure::field_storage_post_create(&mut values)?;
                    }
                    "field_config" => crate::structure::field_post_create(site, &values).await?,
                    _ => {}
                }
                ConfigEntity::create(t, values, &site.default_langcode)
            }
        };
        match t.id() {
            // EntityTaxonomyVocabulary::getEntity().
            "taxonomy_vocabulary"
                if php::strval(entity.get("description").unwrap_or(&Value::Null))
                    .trim()
                    .is_empty() =>
            {
                entity.set("description", Value::Null);
            }
            // EntityNodeType::getEntity(): "Config schema does not allow
            // description or help text to be empty."
            "node_type" => {
                for key in ["description", "help"] {
                    if matches!(entity.get(key), Some(Value::String(s)) if s.is_empty()) {
                        entity.set(key, Value::Null);
                    }
                }
            }
            _ => {}
        }
        let is_new = entity.is_new();
        // EntityStorageBase::doPreSave(), before preSave(): a new entity
        // must not exist. A destination with several IDs loads
        // `reset($old_destination_id_values)` (the entity type of a field)
        // on `--update`, finds nothing and creates the entity again: PHP's
        // row fails here.
        if is_new {
            let id = entity.id(t).unwrap_or_default();
            if !id.is_empty() && entities.load_override_free(&id).await?.is_some() {
                return Err(MigrateError::Other(format!(
                    "'{}' entity with ID '{id}' already exists.",
                    t.id()
                )));
            }
        }
        let plan = if t.id() == "field_storage_config" {
            Some(
                crate::structure::field_storage_pre_save(site, &mut entity, original.as_ref())
                    .await?,
            )
        } else {
            None
        };
        rupal_recipe::entity::save(&recipe_site, &inst, &factory, t, &mut entity).await?;
        if let Some(plan) = plan {
            crate::structure::field_storage_post_save(site, entity.values(), &plan).await?;
        }
        crate::structure::post_save_tags(site, t.id(), is_new).await?;
        if id_keys.len() > 1 {
            return Ok(ImportResult::Ids(
                id_keys
                    .iter()
                    .map(|k| entity.get(k).cloned().unwrap_or(Value::Null))
                    .collect(),
            ));
        }
        Ok(ImportResult::Ids(vec![Value::str(
            &entity.id(t).unwrap_or_default(),
        )]))
    }

    /// `rollback($destination_identifier)`.
    ///
    /// # Errors
    ///
    /// A database or config error.
    pub async fn rollback(&self, site: &MigrateSite<'_>, dest: &PhpArray) -> Result<()> {
        let first = dest
            .iter()
            .next()
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Null);
        match &self.kind {
            // EntityRevision has no rollback(): Entity::rollback() loads the
            // revision ID as an entity ID (PHP's behavior, kept).
            Kind::Content { t, .. } => {
                let Some(id) = entity_int(&first) else {
                    return Ok(());
                };
                let storage = SqlContentEntityStorage::new(site.conn, t).await?;
                if storage.load_entity(id).await?.is_some() {
                    delete_content(site, t.id, id).await?;
                }
                Ok(())
            }
            // EntityConfigBase::rollback(): the IDs joined with ".".
            Kind::ConfigEntity(t) => {
                let id: Vec<String> = dest.iter().map(|(_, v)| php::strval(v)).collect();
                delete_config_entity(site, t, &id.join(".")).await
            }
            Kind::Config(_) | Kind::Null => Ok(()),
        }
    }
}

/// `File::preCreate()` (the MIME type guessed from the URI) and
/// `File::preSave()` (the size of the file, when it exists).
fn file_pre_save(
    site: &MigrateSite<'_>,
    storage: &SqlContentEntityStorage<'_>,
    entity: &mut ContentEntity,
) {
    let uri = entity
        .get_value("uri", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    if entity.is_new() && entity.get_value("filemime", "value").is_none() {
        let mime = rupal_module_file::mime_type(&uri);
        storage.set_php(entity, "filemime", &Value::str(mime));
    }
    let path = match site.fs.as_ref() {
        Some(fs) if uri.contains("://") => fs.local_path(&uri),
        _ => Some(std::path::PathBuf::from(&uri)),
    };
    if let Some(meta) = path.and_then(|p| std::fs::metadata(p).ok()) {
        let size = i64::try_from(meta.len()).unwrap_or(0);
        storage.set_php(entity, "filesize", &Value::Int(size));
    }
}

/// The class property defaults of the config entity types of
/// [`CONFIG_ENTITY_TYPES`].
fn class_defaults(entity_type: &str) -> PhpArray {
    let mut a = PhpArray::new();
    match entity_type {
        "taxonomy_vocabulary" => {
            a.insert("weight", Value::Int(0));
            a.insert("new_revision", Value::Bool(false));
        }
        "user_role" => {
            a.insert("is_admin", Value::Bool(false));
            a.insert("permissions", Value::Array(PhpArray::new()));
        }
        other => crate::structure::class_defaults(other, &mut a),
    }
    a
}

fn entity_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::String(s) => std::str::from_utf8(s).ok()?.trim().parse().ok(),
        Value::Float(f) if f.fract() == 0.0 => Some(*f as i64),
        _ => None,
    }
}

/// `loadByProperties([$field => $value])`: the first entity.
async fn load_by_property(
    storage: &SqlContentEntityStorage<'_>,
    field: &str,
    value: &Value,
) -> Result<Option<ContentEntity>> {
    use rupal_entity::query::{EntityQuery, QueryResult, QueryValue};
    let mut q = EntityQuery::new();
    q.access_check(false);
    q.condition(field, QueryValue::One(crate::id_map::db(value)), "=");
    let ids = match q.execute(storage).await? {
        QueryResult::Ids(ids) => ids,
        QueryResult::Count(_) => Vec::new(),
    };
    match ids.first() {
        Some(id) => Ok(storage.load_entity(*id).await?),
        None => Ok(None),
    }
}

/// The `default_value` of the base field overrides and field configs of a
/// bundle.
async fn bundle_defaults(
    site: &MigrateSite<'_>,
    entity_type: &str,
    bundle: &str,
) -> Result<Vec<(String, Value)>> {
    let mut out = Vec::new();
    for prefix in ["core.base_field_override", "field.field"] {
        let like = rupal_database::like_prefix(&format!("{prefix}.{entity_type}.{bundle}."));
        let rows = site
            .conn
            .fetch_all(
                &format!(
                    "SELECT [name], [data] FROM {{config}} WHERE [collection] = '' AND [name] LIKE :n{} ORDER BY [name]",
                    site.conn.driver().like_escape()
                ),
                &rupal_database::args![":n" => like],
            )
            .await?;
        for r in rows {
            let data = r
                .get("data")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default();
            let Ok(Value::Array(c)) = rupal_php_compat::unserialize(data.as_bytes()) else {
                continue;
            };
            let field = c.get("field_name").map(php::strval).unwrap_or_default();
            let callback = c
                .get("default_value_callback")
                .map(php::strval)
                .unwrap_or_default();
            match c.get("default_value") {
                Some(Value::Array(d)) if !d.is_empty() && callback.is_empty() => {
                    out.push((field, Value::Array(d.clone())));
                }
                _ if !callback.is_empty() => {
                    return Err(MigrateError::not_ported(format!(
                        "The default value callback '{callback}' of the field {prefix}.{entity_type}.{bundle}.{field}"
                    )));
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

/// `EntityExists::transform()`: the ID if the entity exists.
///
/// # Errors
///
/// A database error.
pub async fn entity_exists(
    site: &MigrateSite<'_>,
    entity_type: &str,
    value: &Value,
) -> Result<Option<Value>> {
    if let Some(t) = rupal_entity::entity_type::entity_type(entity_type) {
        let Some(id) = entity_int(value) else {
            return Ok(None);
        };
        let storage = SqlContentEntityStorage::new(site.conn, t).await?;
        return Ok(storage.load_entity(id).await?.map(|_| value.clone()));
    }
    if let Some(t) = rupal_config::entity::core_config_entity_type(entity_type) {
        let prefix = t.config_prefix()?;
        let name = format!("{prefix}.{}", php::strval(value));
        let found = rupal_config::DatabaseStorage::without_caches(site.conn)
            .read("", &name)
            .await?
            .is_some();
        return Ok(found.then(|| value.clone()));
    }
    Err(MigrateError::PluginNotFound(format!(
        "The \"{entity_type}\" entity type does not exist."
    )))
}

/// The number of entities whose `field` is `value` (an entity query
/// count, `MakeUniqueEntityField::exists()`).
///
/// # Errors
///
/// An unknown entity type, a database error.
pub async fn field_value_count(
    site: &MigrateSite<'_>,
    entity_type: &str,
    field: &str,
    value: &str,
) -> Result<i64> {
    use rupal_entity::query::{EntityQuery, QueryResult, QueryValue};
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Err(MigrateError::not_ported(format!(
            "make_unique_entity_field on the entity type '{entity_type}'"
        )));
    };
    let storage = SqlContentEntityStorage::new(site.conn, t).await?;
    let mut q = EntityQuery::new();
    q.access_check(false);
    q.condition(field, QueryValue::One(DbValue::Str(value.to_owned())), "=");
    q.count();
    Ok(match q.execute(&storage).await? {
        QueryResult::Count(n) => n,
        QueryResult::Ids(ids) => i64::try_from(ids.len()).unwrap_or(0),
    })
}

fn err(e: String) -> MigrateError {
    MigrateError::Other(e)
}

async fn delete_rows(
    site: &MigrateSite<'_>,
    table: &str,
    conditions: &[(&str, DbValue)],
) -> Result<()> {
    if !site.conn.table_exists(table).await? {
        return Ok(());
    }
    let mut q = site.conn.delete(table);
    for (c, v) in conditions {
        q.condition(c, v.clone(), "=");
    }
    site.conn.execute_delete(&q).await?;
    Ok(())
}

async fn ids_where(site: &MigrateSite<'_>, sql: &str, id: i64) -> Result<Vec<i64>> {
    Ok(site
        .conn
        .fetch_all(sql, &rupal_database::args![":id" => id])
        .await?
        .iter()
        .filter_map(|r| {
            r.columns().first().map(|(_, v)| v).and_then(|v| {
                v.as_i64()
                    .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
            })
        })
        .collect())
}

/// `$entity->delete()` of a content entity with the core hooks of the
/// entity types of the standard profile: path aliases, `taxonomy_index`,
/// `node_access`, file usage of file fields, a term's orphaned children,
/// a user's nodes, comments and `users_data`, a file's usage and the
/// file itself.
///
/// # Errors
///
/// A database error.
pub fn delete_content<'a>(
    site: &'a MigrateSite<'a>,
    entity_type: &'a str,
    id: i64,
) -> crate::executable::BoxFuture<'a, Result<()>> {
    Box::pin(async move {
        let conn = site.conn;
        match entity_type {
            "node" => {
                rupal_entity_form::delete_path_aliases(conn, &format!("/node/{id}"))
                    .await
                    .map_err(err)?;
                delete_rows(site, "taxonomy_index", &[("nid", DbValue::Int(id))]).await?;
                delete_rows(site, "node_access", &[("nid", DbValue::Int(id))]).await?;
            }
            "taxonomy_term" => {
                rupal_entity_form::delete_path_aliases(conn, &format!("/taxonomy/term/{id}"))
                    .await
                    .map_err(err)?;
                delete_rows(site, "taxonomy_index", &[("tid", DbValue::Int(id))]).await?;
            }
            "user" => {
                // node_user_predelete(), comment_user_predelete().
                for nid in ids_where(site, "SELECT [nid] FROM {node_field_data} WHERE [uid] = :id AND [default_langcode] = 1 ORDER BY [nid]", id).await? {
                    delete_content(site, "node", nid).await?;
                }
                if conn.table_exists("comment_field_data").await? {
                    for cid in ids_where(site, "SELECT [cid] FROM {comment_field_data} WHERE [uid] = :id AND [default_langcode] = 1 ORDER BY [cid]", id).await? {
                        delete_content(site, "comment", cid).await?;
                    }
                }
                delete_rows(site, "users_data", &[("uid", DbValue::Int(id))]).await?;
            }
            "file" => {
                let uri = conn
                    .fetch_field(
                        "SELECT [uri] FROM {file_managed} WHERE [fid] = :id",
                        &rupal_database::args![":id" => id],
                    )
                    .await?
                    .and_then(|v| v.to_php_string());
                delete_rows(site, "file_usage", &[("fid", DbValue::Int(id))]).await?;
                if let (Some(uri), Some(fs)) = (uri, site.fs.as_ref()) {
                    let _ = fs.delete(&uri);
                }
            }
            _ => {}
        }
        // FileFieldItemList::delete(): the usage of the entity's files.
        delete_rows(
            site,
            "file_usage",
            &[
                ("module", DbValue::Str("file".into())),
                ("type", DbValue::Str(entity_type.to_owned())),
                ("id", DbValue::Str(id.to_string())),
            ],
        )
        .await?;
        let children = if entity_type == "taxonomy_term" {
            ids_where(
                site,
                "SELECT [entity_id] FROM {taxonomy_term__parent} WHERE [parent_target_id] = :id",
                id,
            )
            .await?
        } else {
            Vec::new()
        };
        rupal_entity_form::delete_entity(conn, entity_type, id)
            .await
            .map_err(err)?;
        // Term::postDelete(): children without another parent are deleted.
        for child in children {
            let left = conn
                .fetch_field(
                    "SELECT COUNT(*) FROM {taxonomy_term__parent} WHERE [entity_id] = :c AND [parent_target_id] <> :p",
                    &rupal_database::args![":c" => child, ":p" => id],
                )
                .await?
                .and_then(|v| v.as_i64().or_else(|| v.to_php_string().and_then(|s| s.parse().ok())))
                .unwrap_or(0);
            if left == 0 {
                delete_content(site, "taxonomy_term", child).await?;
            } else {
                for table in ["taxonomy_term__parent", "taxonomy_term_revision__parent"] {
                    delete_rows(
                        site,
                        table,
                        &[
                            ("entity_id", DbValue::Int(child)),
                            ("parent_target_id", DbValue::Int(id)),
                        ],
                    )
                    .await?;
                }
            }
        }
        let tags = [format!("{entity_type}:{id}"), format!("{entity_type}_list")];
        let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
        let _ = rupal_field::crud::invalidate(conn, &tags).await;
        Ok(())
    })
}

/// `$entity->delete()` of a config entity: the config, its key store
/// entries and, for a vocabulary, its terms; for a field, the storage
/// without other fields (`FieldConfig::postDelete()`); for a field storage,
/// its tables (`FieldStorageConfig::postDelete()`). Config that depends on
/// it is not ported (`ConfigManager::uninstall()`), nor is field data
/// (the deleted fields repository and purge).
async fn delete_config_entity(
    site: &MigrateSite<'_>,
    t: &ConfigEntityType,
    id: &str,
) -> Result<()> {
    let storage = rupal_config::DatabaseStorage::new(site.conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let entities = ConfigEntityStorage::new(t.clone(), &factory);
    let Some(entity) = entities.load_override_free(id).await? else {
        return Ok(());
    };
    match t.id() {
        "field_config" => {
            if let Some(field_storage) = crate::structure::storage_of(site, entity.values()).await?
            {
                crate::structure::check_no_field_data(site, &field_storage).await?;
            }
        }
        "field_storage_config" => {
            crate::structure::check_no_field_data(site, entity.values()).await?;
        }
        _ => {}
    }
    let name = format!("{}.{id}", t.config_prefix()?);
    let needle = format!("s:{}:\"{name}\";", name.len());
    let dependents = site
        .conn
        .fetch_all(
            &format!(
                "SELECT [name] FROM {{config}} WHERE [collection] = '' AND [name] <> :n AND [data] LIKE :d{} ORDER BY [name]",
                site.conn.driver().like_escape()
            ),
            &rupal_database::args![":n" => name.clone(), ":d" => format!("%{}%", rupal_database::escape_like(&needle))],
        )
        .await?;
    if let Some(dep) = dependents.first() {
        let dep = dep
            .get("name")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        return Err(MigrateError::not_ported(format!(
            "Deleting {name}: the config that depends on it ({dep}) is not removed"
        )));
    }
    if t.id() == "taxonomy_vocabulary" {
        let tids = site
            .conn
            .fetch_all(
                "SELECT [tid] FROM {taxonomy_term_field_data} WHERE [vid] = :v AND [default_langcode] = 1 ORDER BY [tid]",
                &rupal_database::args![":v" => id.to_owned()],
            )
            .await?;
        for r in tids {
            if let Some(tid) = r.get("tid").and_then(|v| {
                v.as_i64()
                    .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
            }) {
                let exists = site
                    .conn
                    .fetch_field(
                        "SELECT [tid] FROM {taxonomy_term_data} WHERE [tid] = :id",
                        &rupal_database::args![":id" => tid],
                    )
                    .await?
                    .is_some();
                if exists {
                    delete_content(site, "taxonomy_term", tid).await?;
                }
            }
        }
    }
    entities.delete(std::slice::from_ref(&entity)).await?;
    // QueryFactory::onConfigDelete(): the key store entries.
    let kv = site.kv();
    let collection = format!("config.entity.key_store.{}", t.id());
    if let Some(Value::String(uuid)) = entity.get("uuid") {
        let key = format!("uuid:{}", String::from_utf8_lossy(uuid));
        if let Some(Value::Array(list)) = kv.get(&collection, &key).await? {
            let rest: Vec<Value> = list
                .iter()
                .map(|(_, v)| v.clone())
                .filter(|v| php::strval(v) != name)
                .collect();
            if rest.is_empty() {
                kv.delete(&collection, &key).await?;
            } else {
                kv.set(&collection, &key, &Value::Array(php::list(rest)))
                    .await?;
            }
        }
    }
    match t.id() {
        "field_config" => {
            if let Some(field_storage) =
                crate::structure::field_post_delete(site, entity.values()).await?
                && let Some(st) =
                    rupal_config::entity::core_config_entity_type("field_storage_config")
            {
                let id = field_storage.get("id").map(php::strval).unwrap_or_default();
                Box::pin(delete_config_entity(site, &st, &id)).await?;
            }
        }
        "field_storage_config" => {
            crate::structure::field_storage_post_delete(site, entity.values()).await?;
        }
        "node_type" => crate::structure::node_type_post_delete(site).await?,
        _ => {}
    }
    Ok(())
}
