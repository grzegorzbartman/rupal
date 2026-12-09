//! Rupal port of the test module `rupal_migrate_test`
//! (`reference/modules/rupal_migrate_test`): the `rmt_sql` source plugin
//! (`RmtSql extends SqlBase`) of the migrate parity proof and the hooks of `RupalMigrateTestHooks`. The migrations are the
//! module's `migrations/*.yml` files, read from the site's module folder.

use rupal_database::{Connection, Select};
use rupal_hook::hook;
use rupal_module_migrate::hooks::{
    MigratePrepareRow, MigratePrepareRowArgs, MigrationPluginsAlter, MigrationPluginsAlterArgs,
};
use rupal_module_migrate::row::Row;
use rupal_module_migrate::{MigrateError, Result, SqlSource, SqlSourceRegistration, php};
use rupal_php_compat::{PhpArray, Value};

rupal_hook::module!("rupal_migrate_test");

/// `RmtSql`: the rows of the table `rmt_source` of one `kind`.
#[derive(Debug)]
pub struct RmtSql;

impl SqlSource for RmtSql {
    fn id(&self) -> &'static str {
        "rmt_sql"
    }

    fn query(&self, conn: &Connection, config: &PhpArray) -> Result<Select> {
        let mut q = conn.select("rmt_source", Some("s"));
        q.fields("s", &["id", "kind", "title", "body", "changed"]);
        if let Some(kind) = config.get("kind").filter(|v| php::truthy(v)) {
            q.condition("s.kind", rupal_module_migrate::id_map::db(kind), "=");
        }
        q.order_by("s.id", "ASC");
        Ok(q)
    }

    fn ids(&self, _config: &PhpArray) -> PhpArray {
        let mut id = PhpArray::new();
        id.insert("type", Value::str("integer"));
        id.insert("alias", Value::str("s"));
        let mut ids = PhpArray::new();
        ids.insert("id", Value::Array(id));
        ids
    }

    /// `title_length`: `mb_strlen()` of the title.
    fn prepare_row(&self, row: &mut Row) -> Result<()> {
        let title = row
            .source_property("title")
            .map(php::strval)
            .unwrap_or_default();
        let len = i64::try_from(title.chars().count()).unwrap_or(0);
        row.set_source_property("title_length", Value::Int(len))
    }
}

inventory::submit! { SqlSourceRegistration(&RmtSql) }

/// `hook_migration_plugins_alter()`: a default description for the
/// vocabulary of `rmt_vocabulary`.
#[hook(MigrationPluginsAlter)]
fn migration_plugins_alter(args: &mut MigrationPluginsAlterArgs<'_>) {
    let Some(def) = args.migrations.get_mut("rmt_vocabulary") else {
        return;
    };
    let mut plugin = PhpArray::new();
    plugin.insert("plugin", Value::str("default_value"));
    plugin.insert(
        "default_value",
        Value::str("Altered by hook_migration_plugins_alter"),
    );
    let process = def.entry("process");
    if !matches!(process, Value::Array(_)) {
        *process = Value::Array(PhpArray::new());
    }
    if let Value::Array(process) = process {
        process.insert("description", Value::Array(plugin));
    }
}

fn title_is(row: &Row, title: &str) -> bool {
    matches!(row.source_property("title"), Some(Value::String(s)) if s.as_slice() == title.as_bytes())
}

/// `hook_migrate_prepare_row()` (FALSE for the fourth page of
/// `rmt_sql_pages`) and `hook_migrate_rmt_sql_tracked_prepare_row()` (a
/// `MigrateSkipRowException` with a message).
#[hook(MigratePrepareRow)]
fn migrate_prepare_row(args: &mut MigratePrepareRowArgs<'_>) -> Result<bool> {
    if args.migration_id == "rmt_sql_pages" && title_is(args.row, "Fourth page") {
        return Ok(false);
    }
    if args.migration_id == "rmt_sql_tracked" && title_is(args.row, "Tracked three") {
        return Err(MigrateError::skip(
            "Skipped by hook_migrate_MIGRATION_ID_prepare_row",
        ));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn registered() {
        assert!(rupal_module_migrate::source::sql_source("rmt_sql").is_some());
    }
}
