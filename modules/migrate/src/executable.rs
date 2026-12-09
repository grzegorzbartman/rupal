//! `MigrateExecutable`: import and rollback of one migration, the process
//! pipelines, `MigrateLookup` and `MigrateStub`.

use std::future::Future;
use std::pin::Pin;

use indexmap::IndexMap;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definition::{self, Migration};
use crate::destination::{Destination, ImportResult};
use crate::error::{
    MESSAGE_ERROR, MESSAGE_INFORMATIONAL, MigrateError, Result, STATUS_FAILED, STATUS_IGNORED,
    STATUS_IMPORTED, STATUS_NEEDS_UPDATE,
};
use crate::id_map::SqlIdMap;
use crate::php;
use crate::process::{self, Plugin};
use crate::row::Row;
use crate::site::{MigrateSite, kv};
use crate::source::Source;

/// A boxed future (the process pipelines recurse through stubs and
/// `sub_process`).
pub type BoxFuture<'b, T> = Pin<Box<dyn Future<Output = T> + 'b>>;

/// `MigrationInterface::STATUS_*`.
pub mod status {
    /// Idle.
    pub const IDLE: i64 = 0;
    /// Importing.
    pub const IMPORTING: i64 = 1;
    /// Rolling back.
    pub const ROLLING_BACK: i64 = 2;
    /// Stopping.
    pub const STOPPING: i64 = 3;
    /// Disabled.
    pub const DISABLED: i64 = 4;
}

/// `MigrationInterface::RESULT_*`.
pub mod result {
    /// Completed.
    pub const COMPLETED: i64 = 1;
    /// Incomplete.
    pub const INCOMPLETE: i64 = 2;
    /// Stopped.
    pub const STOPPED: i64 = 3;
    /// Failed.
    pub const FAILED: i64 = 4;
    /// Skipped.
    pub const SKIPPED: i64 = 5;
    /// Disabled.
    pub const DISABLED: i64 = 6;
}

/// `getStatusLabel()`.
pub fn status_label(s: i64) -> &'static str {
    match s {
        status::IMPORTING => "Importing",
        status::ROLLING_BACK => "Rolling back",
        status::STOPPING => "Stopping",
        status::DISABLED => "Disabled",
        _ => "Idle",
    }
}

/// `getStatus()`.
///
/// # Errors
///
/// A database error.
pub async fn get_status(site: &MigrateSite<'_>, id: &str) -> Result<i64> {
    Ok(site
        .kv_get(kv::STATUS, id)
        .await?
        .map_or(status::IDLE, |v| php::intval(&v)))
}

/// `setStatus()`.
///
/// # Errors
///
/// A database error.
pub async fn set_status(site: &MigrateSite<'_>, id: &str, s: i64) -> Result<()> {
    site.kv_set(kv::STATUS, id, &Value::Int(s)).await
}

/// `interruptMigration()`.
///
/// # Errors
///
/// A database error.
pub async fn interrupt(site: &MigrateSite<'_>, id: &str, r: i64) -> Result<()> {
    set_status(site, id, status::STOPPING).await?;
    site.kv_set(kv::INTERRUPTION, id, &Value::Int(r)).await
}

/// The console messages (`MigrateMessageInterface::display()`).
pub fn display(message: &str, kind: &str) {
    match kind {
        "error" => eprintln!(" [error]  {message}"),
        "warning" => eprintln!(" [warning] {message}"),
        _ => println!(" [notice] {message}"),
    }
}

/// One migration with its plugins.
pub struct Executable<'a> {
    /// The site.
    pub site: &'a MigrateSite<'a>,
    /// All migration definitions (lookups, stubs).
    pub defs: &'a IndexMap<String, Migration>,
    /// The migration.
    pub migration: Migration,
    /// Its ID map.
    pub map: SqlIdMap,
    /// Its source plugin.
    pub source: Source,
    /// Its destination plugin.
    pub dest: Destination,
    /// `$this->sourceIdValues` (the row being imported).
    pub source_id_values: PhpArray,
    /// drush's `--idlist` filter of a rollback (`MigrateIdMapFilter`).
    pub rollback_filter: Option<Vec<Vec<String>>>,
}

impl std::fmt::Debug for Executable<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Executable")
            .field("migration", &self.migration.id)
            .finish_non_exhaustive()
    }
}

/// `MigrateUtils::parseIdList()`: `1:a,2:b` → `[[1, a], [2, b]]`.
pub fn parse_id_list(list: &str) -> Vec<Vec<String>> {
    list.split(',')
        .filter(|s| !s.is_empty())
        .map(|s| s.split(':').map(|p| p.trim().to_owned()).collect())
        .collect()
}

/// Whether the source ID values are one of the `--idlist` entries
/// (`array_values($sourceId) == $id`).
pub fn in_id_list(values: &PhpArray, list: &[Vec<String>]) -> bool {
    let vals: Vec<&Value> = values.iter().map(|(_, v)| v).collect();
    list.iter().any(|id| {
        id.len() == vals.len()
            && id
                .iter()
                .zip(&vals)
                .all(|(a, b)| php::loose_eq(&Value::str(a), b))
    })
}

impl<'a> Executable<'a> {
    /// The executable of `migration`.
    ///
    /// # Errors
    ///
    /// A source or destination plugin that does not exist or is not
    /// ported.
    pub async fn new(
        site: &'a MigrateSite<'a>,
        defs: &'a IndexMap<String, Migration>,
        migration: Migration,
    ) -> Result<Self> {
        let source = Source::new(site, &migration).await?;
        let dest = Destination::new(&migration)?;
        let id_map_plugin = migration
            .id_map
            .get("plugin")
            .map(php::strval)
            .unwrap_or_else(|| "sql".into());
        if id_map_plugin != "sql" {
            return Err(MigrateError::not_ported(format!(
                "The id_map plugin '{id_map_plugin}'"
            )));
        }
        let map = SqlIdMap::new(&migration.id, source.ids.clone(), dest.ids()?);
        Ok(Self {
            site,
            defs,
            migration,
            map,
            source,
            dest,
            source_id_values: PhpArray::new(),
            rollback_filter: None,
        })
    }

    /// `saveMessage()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn save_message(&self, message: &str, level: i64) -> Result<()> {
        self.map
            .save_message(self.site, &self.source_id_values, message, level)
            .await
    }

    /// `Migration::checkRequirements()`: the source requirements and the
    /// required migrations, all rows processed.
    ///
    /// # Errors
    ///
    /// [`MigrateError::Requirements`].
    pub async fn check_requirements(&self) -> Result<()> {
        self.source.check_requirements(self.site)?;
        if self.migration.requirements.is_empty() {
            return Ok(());
        }
        let mut missing: Vec<String> = Vec::new();
        let found = definition::create_instances(self.defs, &self.migration.requirements);
        for r in &self.migration.requirements {
            if !found.iter().any(|m| &m.id == r) {
                missing.push(r.clone());
            }
        }
        for m in found {
            let e = Box::pin(Executable::new(self.site, self.defs, m.clone())).await?;
            if !e.all_rows_processed().await? {
                missing.push(m.id.clone());
            }
        }
        if !missing.is_empty() {
            return Err(MigrateError::Requirements(format!(
                "Missing migrations {}.",
                missing.join(", ")
            )));
        }
        Ok(())
    }

    /// `allRowsProcessed()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn all_rows_processed(&self) -> Result<bool> {
        let count = self.source.count(self.site, &self.migration).await?;
        if count < 0 {
            return Ok(true);
        }
        Ok(count <= self.map.processed_count(self.site).await?)
    }

    /// `import()`.
    ///
    /// # Errors
    ///
    /// A plugin that is not ported, a database error outside a row.
    pub async fn import(&mut self) -> Result<i64> {
        let id = self.migration.id.clone();
        let st = get_status(self.site, &id).await?;
        if st != status::IDLE {
            display(
                &format!(
                    "Migration {id} is busy with another operation: {}",
                    status_label(st)
                ),
                "error",
            );
            return Ok(result::FAILED);
        }
        // PRE_IMPORT: nothing to do (drush starts its progress bar).
        if let Err(e) = self.check_requirements().await {
            if let MigrateError::Requirements(m) = &e {
                display(
                    &format!("Migration {id} did not meet the requirements. {m}"),
                    "error",
                );
                return Ok(result::FAILED);
            }
            return Err(e);
        }
        set_status(self.site, &id, status::IMPORTING).await?;
        let outcome = self.import_rows().await;
        if outcome.is_err() {
            set_status(self.site, &id, status::IDLE).await?;
        }
        let r = outcome?;
        if r == result::FAILED {
            return Ok(r);
        }
        self.post_import().await?;
        set_status(self.site, &id, status::IDLE).await?;
        Ok(r)
    }

    /// `POST_IMPORT` of drush: the last import time.
    async fn post_import(&self) -> Result<()> {
        if self.site.with_listener(|_| ()).is_some() {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| (d.as_secs_f64() * 1000.0).round());
            self.site
                .kv_set(kv::LAST_IMPORTED, &self.migration.id, &Value::Float(ms))
                .await?;
        }
        Ok(())
    }

    async fn import_rows(&mut self) -> Result<i64> {
        let id = self.migration.id.clone();
        let data = match self
            .source
            .rewind(self.site, &self.map, &self.migration)
            .await
        {
            Ok(d) => d,
            Err(e @ (MigrateError::NotPorted(_) | MigrateError::PluginNotFound(_))) => {
                return Err(e);
            }
            Err(e) => {
                display(
                    &format!("Migration failed with source plugin exception: {e}"),
                    "error",
                );
                set_status(self.site, &id, status::IDLE).await?;
                return Ok(result::FAILED);
            }
        };
        let mut rows = data.into_iter();
        let mut current = match self.next_row(&mut rows).await {
            Ok(r) => r,
            Err(e @ (MigrateError::NotPorted(_) | MigrateError::PluginNotFound(_))) => {
                return Err(e);
            }
            Err(e) => {
                display(
                    &format!("Migration failed with source plugin exception: {e}"),
                    "error",
                );
                set_status(self.site, &id, status::IDLE).await?;
                return Ok(result::FAILED);
            }
        };
        let mut pipeline = None;
        if let Some(row) = &current {
            match process::process_plugins(&self.migration.id, &self.migration.process) {
                Ok(p) => pipeline = Some(p),
                Err(MigrateError::Migrate {
                    message,
                    level,
                    status,
                }) => {
                    self.source_id_values = row.source_id_values();
                    self.map
                        .save_id_mapping(self.site, row, &[], status, 0)
                        .await?;
                    self.save_message(&message, level).await?;
                }
                Err(e) => return Err(e),
            }
        }
        let mut ret = result::COMPLETED;
        let Some(pipeline) = pipeline else {
            return Ok(ret);
        };
        while let Some(mut row) = current.take() {
            self.source_id_values = row.source_id_values();
            let mut save = true;
            let mut last_dest = String::new();
            for (dest, plugins) in &pipeline {
                last_dest.clone_from(dest);
                match self
                    .process_pipeline(&mut row, dest, plugins, Value::Null)
                    .await
                {
                    Ok(()) => {}
                    Err(MigrateError::Migrate {
                        message,
                        level,
                        status,
                    }) => {
                        self.map
                            .save_id_mapping(self.site, &row, &[], status, 0)
                            .await?;
                        let msg = format!("{}:{}:{}", self.migration.id, last_dest, message);
                        self.save_message(&msg, level).await?;
                        save = false;
                        break;
                    }
                    Err(MigrateError::SkipRow {
                        message,
                        save_to_map,
                    }) => {
                        if save_to_map {
                            self.map
                                .save_id_mapping(self.site, &row, &[], STATUS_IGNORED, 0)
                                .await?;
                        }
                        let message = message.trim();
                        if !message.is_empty() {
                            let msg = format!("{}:{}: {}", self.migration.id, last_dest, message);
                            self.save_message(&msg, MESSAGE_INFORMATIONAL).await?;
                        }
                        save = false;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            if save {
                self.save_row(&mut row).await?;
            }
            if get_status(self.site, &id).await? == status::STOPPING {
                ret = self
                    .site
                    .kv_get(kv::INTERRUPTION, &id)
                    .await?
                    .map_or(result::INCOMPLETE, |v| php::intval(&v));
                self.site.kv_delete(kv::INTERRUPTION, &id).await?;
                break;
            }
            current = match self.next_row(&mut rows).await {
                Ok(r) => r,
                Err(e @ (MigrateError::NotPorted(_) | MigrateError::PluginNotFound(_))) => {
                    return Err(e);
                }
                Err(e) => {
                    display(
                        &format!("Migration failed with source plugin exception: {e}"),
                        "error",
                    );
                    set_status(self.site, &id, status::IDLE).await?;
                    return Ok(result::FAILED);
                }
            };
        }
        Ok(ret)
    }

    /// The destination save of a processed row.
    async fn save_row(&mut self, row: &mut Row) -> Result<()> {
        // PRE_ROW_SAVE (drush: was the item imported before?).
        let pre = !php::empty(row.id_map().get("destid1"));
        self.site.with_listener(|l| l.pre_existing = pre);
        let ids = self
            .map
            .lookup_destination_ids(self.site, &self.source_id_values)
            .await;
        let outcome = match ids {
            Ok(ids) => {
                let old = ids.into_iter().next().unwrap_or_default();
                let mut dest = self.dest.clone();
                let r = dest.import(self, row, &old, false).await;
                self.dest = dest;
                r
            }
            Err(e) => Err(e),
        };
        match outcome {
            Ok(ImportResult::True) => {}
            Ok(ImportResult::Ids(ids)) if !ids.is_empty() => {
                let action = self.dest.rollback_action;
                self.map
                    .save_id_mapping(self.site, row, &ids, STATUS_IMPORTED, action)
                    .await?;
            }
            Ok(ImportResult::Ids(_)) => {
                self.map
                    .save_id_mapping(self.site, row, &[], STATUS_FAILED, 0)
                    .await?;
                if self.map.message_count(self.site).await? == 0 {
                    let m = "New object was not saved, no error provided";
                    self.save_message(m, MESSAGE_ERROR).await?;
                    display(m, "status");
                }
            }
            Err(MigrateError::Migrate {
                message,
                level,
                status,
            }) => {
                self.map
                    .save_id_mapping(self.site, row, &[], status, 0)
                    .await?;
                self.save_message(&message, level).await?;
            }
            Err(e @ (MigrateError::NotPorted(_) | MigrateError::PluginNotFound(_))) => {
                return Err(e);
            }
            Err(e) => {
                self.map
                    .save_id_mapping(self.site, row, &[], STATUS_FAILED, 0)
                    .await?;
                let m = e.to_string();
                self.save_message(&m, MESSAGE_ERROR).await?;
                display(&m, "error");
            }
        }
        Ok(())
    }

    /// `SourcePluginBase::next()`.
    async fn next_row(&mut self, rows: &mut std::vec::IntoIter<PhpArray>) -> Result<Option<Row>> {
        for data in rows.by_ref() {
            let mut src = data;
            for (k, v) in self.source.config.iter() {
                if !src.contains_key(k.clone()) {
                    src.insert(k.clone(), v.clone());
                }
            }
            let mut row = Row::new(src, self.source.ids.clone(), false)?;
            let ids = row.source_id_values();
            let map_row = self.map.row_by_source(self.site, &ids).await?;
            if !map_row.is_empty() {
                row.set_id_map(map_row);
            }
            if !ids.is_empty() {
                self.map.delete(self.site, &ids, true).await?;
            }
            if !self.prepare_row(&mut row).await? {
                continue;
            }
            let yielded = row.needs_update()
                || self.source.above_high_water(&row)
                || (self.source.track_changes && row.changed());
            if let Some(name) = self.source.high_water_name() {
                let v = row.source_property(&name).cloned().unwrap_or(Value::Null);
                self.site
                    .kv_set(kv::HIGH_WATER, &self.migration.id, &v)
                    .await?;
            }
            if yielded {
                row.freeze();
                return Ok(Some(row));
            }
        }
        Ok(None)
    }

    /// `prepareRow()` of the source plugin and of `SourcePluginBase` (the
    /// `hook_migrate_prepare_row()` of drush: `--idlist`, `--limit`).
    async fn prepare_row(&mut self, row: &mut Row) -> Result<bool> {
        self.source.plugin_prepare_row(row)?;
        let ids = row.source_id_values();
        let hook = self.site.with_listener(|l| {
            if !l.idlist.is_empty() && !in_id_list(&ids, &l.idlist) {
                return Err(());
            }
            l.counter += 1;
            Ok(l.limit.is_some_and(|limit| limit > 0 && l.counter >= limit))
        });
        match hook {
            // MigrateSkipRowException('', FALSE): no map row, no message.
            Some(Err(())) => return Ok(false),
            Some(Ok(true)) => {
                interrupt(self.site, &self.migration.id, result::COMPLETED).await?;
            }
            _ => {}
        }
        // hook_migrate_prepare_row() of the modules: a FALSE result or a
        // MigrateSkipRowException skips the row.
        let mut args = crate::hooks::MigratePrepareRowArgs {
            row: &mut *row,
            source_plugin: &self.source.plugin_id,
            migration_id: &self.migration.id,
        };
        let mut skip = None;
        for result in self
            .site
            .hooks
            .invoke_all::<crate::hooks::MigratePrepareRow>(&mut args)
        {
            match result {
                Ok(true) => {}
                Ok(false) => skip = skip.or(Some(true)),
                Err(MigrateError::SkipRow {
                    message,
                    save_to_map,
                }) => {
                    let message = message.trim();
                    if !message.is_empty() {
                        let ids = row.source_id_values();
                        self.map
                            .save_message(self.site, &ids, message, MESSAGE_INFORMATIONAL)
                            .await?;
                    }
                    skip = Some(save_to_map);
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        if let Some(save_to_map) = skip {
            if save_to_map {
                self.map
                    .save_id_mapping(self.site, row, &[], STATUS_IGNORED, 0)
                    .await?;
            }
            return Ok(false);
        }
        if self.source.track_changes {
            row.rehash();
        }
        Ok(true)
    }

    /// `processRow()`.
    pub fn process_row<'b>(
        &'b mut self,
        row: &'b mut Row,
        process: Option<&'b PhpArray>,
        value: Value,
    ) -> BoxFuture<'b, Result<()>> {
        Box::pin(async move {
            let process = process.unwrap_or(&self.migration.process).clone();
            let pipeline = process::process_plugins(&self.migration.id, &process)?;
            for (dest, plugins) in &pipeline {
                self.process_pipeline(row, dest, plugins, value.clone())
                    .await?;
            }
            Ok(())
        })
    }

    /// `processPipeline()`.
    pub fn process_pipeline<'b>(
        &'b mut self,
        row: &'b mut Row,
        dest: &'b str,
        plugins: &'b [Plugin],
        value: Value,
    ) -> BoxFuture<'b, Result<()>> {
        Box::pin(async move {
            let mut value = value;
            let mut multiple = false;
            for plugin in plugins {
                if multiple && !plugin.handle_multiples {
                    let Value::Array(list) = &value else {
                        return Err(MigrateError::migrate(format!(
                            "Pipeline failed at {} plugin for destination {}: {} received instead of an array,",
                            plugin.id,
                            dest,
                            php::strval(&value)
                        )));
                    };
                    let mut out = PhpArray::new();
                    let mut stop = false;
                    for (_, scalar) in list.clone().iter() {
                        let mut st = process::State::default();
                        let v =
                            process::transform(self, plugin, scalar.clone(), row, dest, &mut st)
                                .await
                                .map_err(|e| wrap(plugin, e))?;
                        out.push(v);
                        stop |= st.stop;
                    }
                    value = Value::Array(out);
                    if stop {
                        break;
                    }
                } else {
                    let mut st = process::State::default();
                    value = process::transform(self, plugin, value, row, dest, &mut st)
                        .await
                        .map_err(|e| wrap(plugin, e))?;
                    if st.stop {
                        break;
                    }
                    multiple = st.multiple;
                }
            }
            if !plugins.is_empty() {
                if matches!(value, Value::Null) {
                    row.set_empty_destination_property(dest);
                } else {
                    row.set_destination_property(dest, value);
                }
            }
            Ok(())
        })
    }

    /// `rollback()`.
    ///
    /// # Errors
    ///
    /// A destination error, a database error.
    pub async fn rollback(&mut self) -> Result<i64> {
        let id = self.migration.id.clone();
        let st = get_status(self.site, &id).await?;
        if st != status::IDLE {
            display(
                &format!(
                    "Migration {id} is busy with another operation: {}",
                    status_label(st)
                ),
                "error",
            );
            return Ok(result::FAILED);
        }
        // PRE_ROLLBACK: SourcePluginBase::preRollback() resets the high
        // water mark (of every source plugin).
        self.site.kv_set(kv::HIGH_WATER, &id, &Value::Null).await?;
        let mut ret = result::COMPLETED;
        set_status(self.site, &id, status::ROLLING_BACK).await?;
        let mut rows = self.map.rows(self.site).await?;
        if let Some(filter) = &self.rollback_filter {
            rows.retain(|(s, _)| in_id_list(s, filter));
        }
        for (source, dest) in rows {
            if dest.is_empty() {
                self.map.delete(self.site, &source, false).await?;
            } else {
                let map_row = self.map.row_by_destination(self.site, &dest).await?;
                let action = map_row.get("rollback_action");
                if action.is_none_or(|a| php::loose_eq(a, &Value::Int(0))) {
                    self.dest.rollback(self.site, &dest).await?;
                }
                self.map.delete_destination(self.site, &dest).await?;
            }
            if get_status(self.site, &id).await? == status::STOPPING {
                ret = self
                    .site
                    .kv_get(kv::INTERRUPTION, &id)
                    .await?
                    .map_or(result::INCOMPLETE, |v| php::intval(&v));
                self.site.kv_delete(kv::INTERRUPTION, &id).await?;
                break;
            }
        }
        // POST_ROLLBACK of drush.
        if self.site.with_listener(|_| ()).is_some() {
            self.site.kv_delete(kv::LAST_IMPORTED, &id).await?;
            self.site.kv_delete(kv::STATUS, &id).await?;
        }
        set_status(self.site, &id, status::IDLE).await?;
        Ok(ret)
    }

    /// `MigrateLookup::lookup()`: the destination IDs (keyed by destination
    /// ID name) of the source IDs in the migrations.
    ///
    /// # Errors
    ///
    /// No such migration ([`MigrateError::PluginNotFound`]); a database
    /// error.
    pub async fn lookup(&self, ids: &[String], values: &PhpArray) -> Result<Vec<PhpArray>> {
        let migrations = definition::create_instances(self.defs, ids);
        if migrations.is_empty() {
            return Err(MigrateError::PluginNotFound(format!(
                "Plugin ID '{}' was not found.",
                ids.join(", ")
            )));
        }
        let mut out = Vec::new();
        for m in migrations {
            let e = Box::pin(Executable::new(self.site, self.defs, m)).await?;
            let keys: Vec<String> = e
                .map
                .destination_id_fields()
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            for list in e.map.lookup_destination_ids(self.site, values).await? {
                let mut a = PhpArray::new();
                for (k, v) in keys.iter().zip(list) {
                    a.insert(ArrayKey::php(k.as_bytes()), v);
                }
                out.push(a);
            }
        }
        Ok(out)
    }

    /// `MigrateStub::createStub($migration_id, $source_ids, [], FALSE)`:
    /// `Ok(None)` for PHP's `FALSE` and the logic errors that
    /// `migration_lookup` ignores.
    ///
    /// # Errors
    ///
    /// The errors of the stub's process and destination plugins.
    pub fn create_stub<'b>(
        &'b self,
        migration_id: &'b str,
        source_ids: PhpArray,
    ) -> BoxFuture<'b, Result<Option<Vec<Value>>>> {
        Box::pin(async move {
            let migrations = definition::create_instances(self.defs, &[migration_id.to_owned()]);
            if migrations.len() != 1 {
                return Ok(None);
            }
            let Some(m) = migrations.into_iter().next() else {
                return Ok(None);
            };
            let mut e = Executable::new(self.site, self.defs, m).await?;
            let keys: Vec<ArrayKey> = e.source.ids.iter().map(|(k, _)| k.clone()).collect();
            if keys.len() != source_ids.len() {
                return Err(MigrateError::Other(
                    "Expected and provided source id counts do not match.".into(),
                ));
            }
            let mut values = if php::is_list(&source_ids) {
                let mut a = PhpArray::new();
                for (k, (_, v)) in keys.iter().zip(source_ids.iter()) {
                    a.insert(k.clone(), v.clone());
                }
                a
            } else {
                source_ids
            };
            for (k, v) in e.source.config.iter() {
                if !values.contains_key(k.clone()) {
                    values.insert(k.clone(), v.clone());
                }
            }
            let mut row = Row::new(values, e.source.ids.clone(), true)?;
            e.process_row(&mut row, None, Value::Null).await?;
            let outcome = {
                let mut dest = e.dest.clone();
                let r = dest.import(&e, &mut row, &[], true).await;
                e.dest = dest;
                r
            };
            let ids = match outcome {
                Ok(ImportResult::Ids(ids)) => ids,
                Ok(ImportResult::True) => Vec::new(),
                Err(err @ (MigrateError::NotPorted(_) | MigrateError::PluginNotFound(_))) => {
                    return Err(err);
                }
                Err(err) => {
                    e.map
                        .save_message(
                            self.site,
                            &row.source_id_values(),
                            &err.to_string(),
                            MESSAGE_ERROR,
                        )
                        .await?;
                    Vec::new()
                }
            };
            if ids.is_empty() {
                return Ok(None);
            }
            e.map
                .save_id_mapping(self.site, &row, &ids, STATUS_NEEDS_UPDATE, 0)
                .await?;
            Ok(Some(ids))
        })
    }
}

/// The exception of a plugin in a pipeline: `"<plugin>: <message>"`, a new
/// `MigrateException` (level and status reset).
fn wrap(plugin: &Plugin, e: MigrateError) -> MigrateError {
    match e {
        MigrateError::Migrate { message, .. } => {
            MigrateError::migrate(format!("{}: {}", plugin.id, message))
        }
        other => other,
    }
}
