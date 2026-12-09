//! The source plugins: `embedded_data`, `empty`, `config_entity`,
//! `content_entity:*` and the SQL sources (`SqlBase`) that module crates
//! register with [`SqlSourceRegistration`].

use rupal_database::{Condition, Connection, Select, Value as DbValue};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definition::Migration;
use crate::error::{MigrateError, Result};
use crate::id_map::{SqlIdMap, assoc};
use crate::php;
use crate::row::Row;
use crate::site::{MigrateSite, kv};

/// A source plugin on `SqlBase`: the plugin's `query()`, `getIds()` and
/// `prepareRow()`. `SqlBase` adds the map join, the high water condition
/// and the count.
pub trait SqlSource: Sync {
    /// The plugin ID.
    fn id(&self) -> &'static str;

    /// `query()` on the source database.
    ///
    /// # Errors
    ///
    /// An invalid configuration.
    fn query(&self, conn: &Connection, config: &PhpArray) -> Result<Select>;

    /// `getIds()`.
    fn ids(&self, config: &PhpArray) -> PhpArray;

    /// The plugin's `prepareRow()` (before `SourcePluginBase::prepareRow()`).
    ///
    /// # Errors
    ///
    /// The plugin's exceptions.
    fn prepare_row(&self, _row: &mut Row) -> Result<()> {
        Ok(())
    }
}

/// Registers a [`SqlSource`] (`inventory::submit!`).
pub struct SqlSourceRegistration(pub &'static dyn SqlSource);

impl std::fmt::Debug for SqlSourceRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SqlSourceRegistration")
            .field(&self.0.id())
            .finish()
    }
}

inventory::collect!(SqlSourceRegistration);

/// The SQL source with the plugin ID `id`.
pub fn sql_source(id: &str) -> Option<&'static dyn SqlSource> {
    inventory::iter::<SqlSourceRegistration>
        .into_iter()
        .map(|r| r.0)
        .find(|s| s.id() == id)
}

/// `config_entity`.
struct ConfigEntitySource;

impl SqlSource for ConfigEntitySource {
    fn id(&self) -> &'static str {
        "config_entity"
    }

    fn query(&self, conn: &Connection, config: &PhpArray) -> Result<Select> {
        let mut q = conn.select("config", Some("c"));
        q.fields("c", &["collection", "name", "data"]);
        for key in ["collections", "names"] {
            if !php::empty(config.get(key)) {
                let list: Vec<DbValue> = match config.get(key) {
                    Some(Value::Array(a)) => a.iter().map(|(_, v)| crate::id_map::db(v)).collect(),
                    Some(v) => vec![crate::id_map::db(v)],
                    None => Vec::new(),
                };
                let field = if key == "collections" {
                    "collection"
                } else {
                    "name"
                };
                q.condition(field, rupal_database::CondValue::list(list), "IN");
            }
        }
        Ok(q)
    }

    fn ids(&self, _config: &PhpArray) -> PhpArray {
        let mut ids = PhpArray::new();
        for k in ["collection", "name"] {
            let mut t = PhpArray::new();
            t.insert("type", Value::str("string"));
            ids.insert(k, Value::Array(t));
        }
        ids
    }

    fn prepare_row(&self, row: &mut Row) -> Result<()> {
        let data = row
            .source_property("data")
            .map(php::strval_bytes)
            .unwrap_or_default();
        let v = rupal_php_compat::unserialize(&data).unwrap_or(Value::Bool(false));
        row.set_source_property("data", v)
    }
}

inventory::submit! { SqlSourceRegistration(&ConfigEntitySource) }

/// The kind of a source plugin.
#[derive(Clone, Copy)]
enum Kind {
    Embedded,
    Empty,
    Sql(&'static dyn SqlSource),
    ContentEntity(&'static rupal_entity::entity_type::EntityTypeDefinition),
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::Embedded => f.write_str("embedded_data"),
            Kind::Empty => f.write_str("empty"),
            Kind::Sql(s) => f.write_str(s.id()),
            Kind::ContentEntity(t) => write!(f, "content_entity:{}", t.id),
        }
    }
}

/// The source plugin of a migration.
#[derive(Debug, Clone)]
pub struct Source {
    /// The plugin ID.
    pub plugin_id: String,
    /// The plugin configuration (added to every row: `current() +
    /// $this->configuration`).
    pub config: PhpArray,
    /// `getIds()`.
    pub ids: PhpArray,
    /// `track_changes`.
    pub track_changes: bool,
    /// `skip_count`.
    pub skip_count: bool,
    kind: Kind,
    high_water_property: Option<PhpArray>,
    original_high_water: Value,
}

/// PHP's `$a > $b` for scalars (numeric strings compare as numbers).
fn php_gt(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (_, Value::Null) => php::truthy(a),
        (Value::Null, _) => false,
        _ => {
            let (sa, sb) = (php::strval_bytes(a), php::strval_bytes(b));
            let num = |v: &Value, s: &[u8]| match v {
                Value::Int(i) => Some(*i as f64),
                Value::Float(f) => Some(*f),
                Value::Bool(x) => Some(f64::from(u8::from(*x))),
                _ => php::numeric(s),
            };
            match (num(a, &sa), num(b, &sb)) {
                (Some(x), Some(y)) => x > y,
                _ => sa > sb,
            }
        }
    }
}

impl Source {
    /// The source plugin of `migration`.
    ///
    /// # Errors
    ///
    /// An unknown or unported plugin, an invalid configuration.
    pub async fn new(site: &MigrateSite<'_>, migration: &Migration) -> Result<Self> {
        let mut config = migration.source.clone();
        let plugin_id = config.get("plugin").map(php::strval).unwrap_or_default();
        let kind = if plugin_id == "embedded_data" {
            Kind::Embedded
        } else if plugin_id == "empty" {
            Kind::Empty
        } else if let Some(t) = plugin_id.strip_prefix("content_entity:") {
            let def = rupal_entity::entity_type::entity_type(t).ok_or_else(|| {
                MigrateError::PluginNotFound(format!("The \"{plugin_id}\" plugin does not exist."))
            })?;
            if !php::empty(config.get("bundle")) && def.key("bundle").is_none() {
                return Err(MigrateError::Other(format!(
                    "A bundle was provided but the entity type ({t}) is not bundleable."
                )));
            }
            for (k, v) in [("include_translations", true), ("add_revision_id", true)] {
                if !config.contains_key(k) {
                    config.insert(k, Value::Bool(v));
                }
            }
            Kind::ContentEntity(def)
        } else if let Some(s) = sql_source(&plugin_id) {
            Kind::Sql(s)
        } else {
            return Err(MigrateError::not_ported(format!(
                "The source plugin '{plugin_id}' of the migration {}",
                migration.id
            )));
        };
        let ids = match kind {
            Kind::Embedded => config
                .get("ids")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            Kind::Empty => {
                let mut t = PhpArray::new();
                t.insert("type", Value::str("string"));
                let mut ids = PhpArray::new();
                ids.insert("id", Value::Array(t));
                ids
            }
            Kind::Sql(s) => s.ids(&config),
            Kind::ContentEntity(def) => content_entity_ids(def, &config),
        };
        let track_changes = config.get("track_changes").is_some_and(php::truthy);
        let skip_count = config.get("skip_count").is_some_and(php::truthy);
        let high_water_property = if php::empty(config.get("high_water_property")) {
            None
        } else {
            Some(
                config
                    .get("high_water_property")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            )
        };
        if high_water_property.is_some() && track_changes {
            return Err(MigrateError::migrate(
                "You should either use a high-water mark or track changes not both. They are both designed to solve the same problem",
            ));
        }
        let original_high_water = if high_water_property.is_some() {
            site.kv_get(kv::HIGH_WATER, &migration.id)
                .await?
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        Ok(Self {
            plugin_id,
            config,
            ids,
            track_changes,
            skip_count,
            kind,
            high_water_property,
            original_high_water,
        })
    }

    /// The source property of the high water mark.
    pub fn high_water_name(&self) -> Option<String> {
        self.high_water_property
            .as_ref()
            .and_then(|h| h.get("name"))
            .map(php::strval)
            .filter(|s| !s.is_empty())
    }

    /// `getHighWaterField()`.
    fn high_water_field(&self) -> Option<String> {
        let name = self.high_water_name()?;
        let alias = self
            .high_water_property
            .as_ref()
            .and_then(|h| h.get("alias"))
            .map(php::strval)
            .filter(|s| !s.is_empty());
        Some(match alias {
            Some(a) => format!("{a}.{name}"),
            None => name,
        })
    }

    /// `aboveHighWater()`.
    pub fn above_high_water(&self, row: &Row) -> bool {
        let Some(name) = self.high_water_name() else {
            return false;
        };
        let v = row.source_property(&name).cloned().unwrap_or(Value::Null);
        php_gt(&v, &self.original_high_water)
    }

    /// `SqlBase::getDatabase()`: the site's connection for the key
    /// `default` (or another key of the same database).
    fn database<'c>(&self, site: &MigrateSite<'c>) -> Result<&'c Connection> {
        if self.config.contains_key("database_state_key") || self.config.contains_key("database") {
            return Err(MigrateError::not_ported(format!(
                "The 'database_state_key'/'database' option of the source plugin '{}'",
                self.plugin_id
            )));
        }
        let key = self
            .config
            .get("key")
            .map(php::strval)
            .unwrap_or_else(|| "migrate".into());
        let target = self
            .config
            .get("target")
            .map(php::strval)
            .unwrap_or_else(|| "default".into());
        if key == "default" && target == "default" {
            return Ok(site.conn);
        }
        if !site.database_keys.contains(&key) {
            if key == "migrate" {
                return Err(MigrateError::Requirements(format!(
                    "No database connection configured for source plugin {}",
                    self.plugin_id
                )));
            }
            return Err(MigrateError::Other(format!(
                "The specified database connection is not defined: {key}"
            )));
        }
        Err(MigrateError::not_ported(format!(
            "A source database other than the site's (key '{key}') of the source plugin '{}'",
            self.plugin_id
        )))
    }

    /// `checkRequirements()`.
    ///
    /// # Errors
    ///
    /// [`MigrateError::Requirements`].
    pub fn check_requirements(&self, site: &MigrateSite<'_>) -> Result<()> {
        if let Kind::Sql(_) = self.kind {
            match self.database(site) {
                Ok(_) | Err(MigrateError::NotPorted(_)) => {}
                Err(e @ MigrateError::Requirements(_)) => return Err(e),
                Err(e) => return Err(MigrateError::Requirements(e.to_string())),
            }
        }
        Ok(())
    }

    /// `count()`: -1 for `MigrateSourceInterface::NOT_COUNTABLE`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn count(&self, site: &MigrateSite<'_>, migration: &Migration) -> Result<i64> {
        if self.skip_count {
            return Ok(-1);
        }
        match self.kind {
            Kind::Embedded => Ok(self
                .config
                .get("data_rows")
                .and_then(Value::as_array)
                .map_or(0, |a| i64::try_from(a.len()).unwrap_or(0))),
            Kind::Empty => Ok(1),
            Kind::Sql(s) => {
                let conn = self.database(site)?;
                let mut q = s.query(conn, &self.config)?;
                q.add_tag("migrate");
                q.add_tag(&format!("migrate_{}", migration.id));
                let rows = conn.execute_select(&q.count_query()).await?;
                Ok(rows
                    .first()
                    .and_then(|r| assoc(r).iter().next().map(|(_, v)| php::intval(v)))
                    .unwrap_or(0))
            }
            Kind::ContentEntity(def) => {
                if self
                    .config
                    .get("include_translations")
                    .is_some_and(php::truthy)
                {
                    return Ok(-1);
                }
                let storage =
                    rupal_entity::sql::SqlContentEntityStorage::new(site.conn, def).await?;
                let mut q = self.entity_query(def);
                q.count();
                match q.execute(&storage).await? {
                    rupal_entity::query::QueryResult::Count(n) => Ok(n),
                    rupal_entity::query::QueryResult::Ids(ids) => {
                        Ok(i64::try_from(ids.len()).unwrap_or(0))
                    }
                }
            }
        }
    }

    fn entity_query(
        &self,
        def: &rupal_entity::entity_type::EntityTypeDefinition,
    ) -> rupal_entity::query::EntityQuery {
        use rupal_entity::query::{EntityQuery, QueryValue};
        let mut q = EntityQuery::new();
        q.access_check(false);
        if !php::empty(self.config.get("bundle"))
            && let Some(k) = def.key("bundle")
        {
            let b = self
                .config
                .get("bundle")
                .map(php::strval)
                .unwrap_or_default();
            q.condition(k, QueryValue::One(DbValue::Str(b)), "=");
        }
        if def.id == "user"
            && let Some(k) = def.key("id")
        {
            q.condition(k, QueryValue::One(DbValue::Int(0)), ">");
        }
        q
    }

    /// `rewind()`: the rows of the source (`initializeIterator()`).
    ///
    /// # Errors
    ///
    /// A source error (shown as "Migration failed with source plugin
    /// exception").
    pub async fn rewind(
        &self,
        site: &MigrateSite<'_>,
        map: &SqlIdMap,
        migration: &Migration,
    ) -> Result<Vec<PhpArray>> {
        match self.kind {
            Kind::Embedded => Ok(self
                .config
                .get("data_rows")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|(_, v)| v.as_array().cloned().unwrap_or_default())
                        .collect()
                })
                .unwrap_or_default()),
            Kind::Empty => {
                let mut r = PhpArray::new();
                r.insert("id", Value::str(""));
                Ok(vec![r])
            }
            Kind::Sql(s) => self.sql_rows(site, s, map, migration).await,
            Kind::ContentEntity(def) => self.entity_rows(site, def).await,
        }
    }

    async fn sql_rows(
        &self,
        site: &MigrateSite<'_>,
        s: &'static dyn SqlSource,
        map: &SqlIdMap,
        migration: &Migration,
    ) -> Result<Vec<PhpArray>> {
        let batch_size = match self.config.get("batch_size") {
            None | Some(Value::Null) => 0,
            Some(Value::Int(n)) if *n >= 0 => *n,
            Some(_) => {
                return Err(MigrateError::migrate(
                    "batch_size must be greater than or equal to zero",
                ));
            }
        };
        let conn = self.database(site)?;
        let mut q = s.query(conn, &self.config)?;
        q.add_tag("migrate");
        q.add_tag(&format!("migrate_{}", migration.id));
        let high_water = if self.high_water_name().is_some() {
            site.kv_get(kv::HIGH_WATER, &migration.id)
                .await?
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let joinable = !self.config.get("ignore_map").is_some_and(php::truthy)
            && !(self.high_water_name().is_some() && matches!(high_water, Value::Null))
            && !self.track_changes
            && !self.ids.is_empty()
            && batch_size == 0;
        let mut conditions = Condition::or();
        let mut added = false;
        if joinable {
            map.ensure_tables(site).await?;
            let mut on = Vec::new();
            for (n, (field, schema)) in self.ids.iter().enumerate() {
                let field = php::key_text(field);
                let alias = schema
                    .as_array()
                    .and_then(|a| a.get("alias"))
                    .map(php::strval)
                    .filter(|a| !a.is_empty());
                let name = match alias {
                    Some(a) => format!("{a}.{field}"),
                    None => field,
                };
                on.push(format!("{name} = map.sourceid{}", n + 1));
            }
            let alias = q.left_join(
                &map.map_table,
                Some("map"),
                &on.join(" AND "),
                rupal_database::args![],
            );
            conditions.is_null(format!("{alias}.sourceid1"));
            conditions.condition(
                format!("{alias}.source_row_status"),
                DbValue::Int(crate::error::STATUS_NEEDS_UPDATE),
                "=",
            );
            added = true;
            for n in 1..=self.ids.len() {
                q.add_field(
                    &alias,
                    &format!("sourceid{n}"),
                    Some(&format!("migrate_map_sourceid{n}")),
                );
            }
            // PHP increments the counter twice per destination ID.
            let dest_count = map.dest_ids.len();
            let mut count = 1;
            while count <= dest_count {
                q.add_field(
                    &alias,
                    &format!("destid{count}"),
                    Some(&format!("migrate_map_destid{count}")),
                );
                count += 2;
            }
            q.add_field(
                &alias,
                "source_row_status",
                Some("migrate_map_source_row_status"),
            );
        }
        if let Some(field) = self.high_water_field() {
            if !matches!(high_water, Value::Null) {
                conditions.condition(field.clone(), crate::id_map::db(&high_water), ">");
                added = true;
            }
            q.order_by(&field, "ASC");
        }
        if added {
            q.condition_group(conditions);
        }
        let mut out = Vec::new();
        let mut batch: u64 = 0;
        loop {
            let mut query = q.clone();
            if batch_size > 0 {
                let size = u64::try_from(batch_size).unwrap_or(0);
                query.range(batch * size, size);
            }
            let rows = conn.execute_select(&query).await?;
            let n = rows.len();
            out.extend(rows.iter().map(assoc));
            if batch_size == 0 || n == 0 {
                break;
            }
            batch += 1;
        }
        Ok(out)
    }

    async fn entity_rows(
        &self,
        site: &MigrateSite<'_>,
        def: &'static rupal_entity::entity_type::EntityTypeDefinition,
    ) -> Result<Vec<PhpArray>> {
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(site.conn, def).await?;
        let ids = match self.entity_query(def).execute(&storage).await? {
            rupal_entity::query::QueryResult::Ids(ids) => ids,
            rupal_entity::query::QueryResult::Count(_) => Vec::new(),
        };
        let translations = self
            .config
            .get("include_translations")
            .is_some_and(php::truthy);
        let mut out = Vec::new();
        for id in ids {
            let Some(mut entity) = storage.load_entity(id).await? else {
                continue;
            };
            out.push(self.entity_array(&entity));
            if translations {
                let default = entity.default_translation_langcode();
                for lc in entity.translation_langcodes() {
                    if lc != default && entity.switch_translation(&lc) {
                        out.push(self.entity_array(&entity));
                    }
                }
                entity.switch_to_default();
            }
        }
        Ok(out)
    }

    /// `ContentEntity::toArray()`: field name => items, the ID fields as
    /// strings.
    fn entity_array(&self, entity: &rupal_entity::save::ContentEntity) -> PhpArray {
        let mut out = PhpArray::new();
        for (name, items) in entity.values() {
            let list = php::list(items.iter().map(|item| {
                let mut a = PhpArray::new();
                for (k, v) in item {
                    a.insert(ArrayKey::php(k.as_bytes()), crate::process::php_value(v));
                }
                Value::Array(a)
            }));
            out.insert(ArrayKey::php(name.as_bytes()), Value::Array(list));
        }
        for (id, _) in self.ids.iter() {
            let name = php::key_text(id);
            let v = entity
                .get(&name)
                .first()
                .and_then(|i| i.first())
                .map(|(_, v)| v.to_php_string().unwrap_or_default())
                .unwrap_or_default();
            out.insert(id.clone(), Value::str(&v));
        }
        out
    }

    /// The source plugin's own `prepareRow()`.
    ///
    /// # Errors
    ///
    /// The plugin's exceptions.
    pub fn plugin_prepare_row(&self, row: &mut Row) -> Result<()> {
        if let Kind::Sql(s) = self.kind {
            s.prepare_row(row)?;
        }
        Ok(())
    }
}

/// `ContentEntity::getIds()`.
fn content_entity_ids(
    def: &rupal_entity::entity_type::EntityTypeDefinition,
    config: &PhpArray,
) -> PhpArray {
    let mut ids = PhpArray::new();
    let mut add = |key: &str| {
        if let Some(field) = def.key(key) {
            let ty = def
                .base_field(field)
                .map_or_else(|| "string".to_owned(), |f| f.field_type.to_string());
            let mut t = PhpArray::new();
            t.insert("type", Value::str(&ty));
            ids.insert(ArrayKey::php(field.as_bytes()), Value::Array(t));
        }
    };
    add("id");
    if config.get("add_revision_id").is_some_and(php::truthy) && def.revisionable {
        add("revision");
    }
    if def.translatable {
        add("langcode");
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_greater_than() {
        assert!(php_gt(&Value::str("1700000400"), &Value::str("1700000300")));
        assert!(!php_gt(&Value::str("99"), &Value::str("100")));
        assert!(php_gt(&Value::str("1"), &Value::Null));
        assert!(sql_source("config_entity").is_some());
    }
}
