//! `Config::save()` and `delete()` invalidate `config:<name>`: the page cache entries that show the config become invalid.

use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::Value;

async fn invalidations(conn: &Connection, tag: &str) -> i64 {
    conn.fetch_field(
        "SELECT [invalidations] FROM {cachetags} WHERE [tag] = :tag",
        &rupal_database::args![":tag" => tag],
    )
    .await
    .ok()
    .flatten()
    .and_then(|v| v.as_i64())
    .unwrap_or(0)
}

#[tokio::test]
async fn save_and_delete_invalidate_config_tag() {
    let tmp = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        tmp.path().join("c.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    let factory = ConfigFactory::new(&storage);
    // The first invalidation creates `cachetags` and changes nothing (PHP:
    // a new table has no checksums to change).
    rupal_cache::invalidate_tags_now(&conn, &["x".to_owned()])
        .await
        .unwrap();

    // A new config object: PHP invalidates only existing config.
    let mut c = factory.get_editable("pcache.test").await.unwrap();
    c.set("a", Value::Int(1)).unwrap();
    c.save().await.unwrap();
    assert_eq!(invalidations(&conn, "config:pcache.test").await, 0);

    let mut c = factory.get_editable("pcache.test").await.unwrap();
    c.set("a", Value::Int(2)).unwrap();
    c.save().await.unwrap();
    assert_eq!(invalidations(&conn, "config:pcache.test").await, 1);

    c.delete().await.unwrap();
    assert_eq!(invalidations(&conn, "config:pcache.test").await, 2);
}
