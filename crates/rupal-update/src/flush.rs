//! `drupal_flush_all_caches()` as Rupal does it (`rupal cache:rebuild`): all
//! cache bins and the cache tag checksums are emptied. PHP also rebuilds the
//! router, the menu tree and the container; Rupal builds those in memory at
//! boot, and PHP rebuilds its rows on its next `drush cr`.

use rupal_database::{Args, Connection, Driver};

use crate::UpdateError;

/// Names of the cache bin tables (`cache_*`) in the database, sorted.
///
/// # Errors
///
/// A database error.
pub async fn cache_tables(conn: &Connection) -> Result<Vec<String>, UpdateError> {
    let sql = match conn.driver() {
        Driver::MySql => {
            "SELECT table_name AS name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache\\_%'"
        }
        Driver::PgSql => {
            "SELECT tablename AS name FROM pg_catalog.pg_tables WHERE schemaname = current_schema() AND tablename LIKE 'cache\\_%'"
        }
        Driver::Sqlite => {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'cache\\_%' ESCAPE '\\'"
        }
    };
    let mut names: Vec<String> = conn
        .fetch_all(sql, &Args::default())
        .await?
        .iter()
        // MySQL returns information_schema names as binary values: read them as PHP strings.
        .filter_map(|r| r.to_strings().into_iter().next().and_then(|(_, v)| v))
        .collect();
    names.sort();
    Ok(names)
}

/// Empties all cache bins and `cachetags`; returns the emptied tables.
///
/// # Errors
///
/// A database error.
pub async fn drupal_flush_all_caches(conn: &Connection) -> Result<Vec<String>, UpdateError> {
    let mut tables = cache_tables(conn).await?;
    for table in &tables {
        let sql = match conn.driver() {
            Driver::Sqlite => format!("DELETE FROM \"{table}\""),
            _ => format!("TRUNCATE TABLE {table}"),
        };
        conn.query(&sql, &Args::default()).await?;
    }
    let args = Args::default();
    if conn
        .fetch_all("SELECT 1 FROM {cachetags} WHERE 1 = 0", &args)
        .await
        .is_ok()
    {
        conn.query("DELETE FROM {cachetags}", &args).await?;
        tables.push("cachetags".to_string());
    }
    Ok(tables)
}
