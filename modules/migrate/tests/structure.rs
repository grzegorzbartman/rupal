//! The structure destinations on a
//! SQLite temp database: `entity:node_type`, `entity:field_storage_config`
//! and `entity:field_config` with the migrations of the parity test module
//! (`reference/modules/rupal_migrate_test/migrations/rmt_{node_types,
//! field_storages,field_instances}.yml`): 2 node types, 2 field storages
//! with their dedicated tables, 3 fields and a field without a storage
//! (failed row, message); an `--update` run of the node types; the
//! rollback (fields, the storages with their tables, node types); a second
//! import and PHP's `--update` failure of the destinations with several
//! IDs ("... already exists.").

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_module_migrate::MigrateSite;
use rupal_module_migrate::drush::{self, ImportOptions};
use rupal_php_compat::{PhpArray, Value};

const NODE_TYPES: &str =
    include_str!("../../../reference/modules/rupal_migrate_test/migrations/rmt_node_types.yml");
const STORAGES: &str =
    include_str!("../../../reference/modules/rupal_migrate_test/migrations/rmt_field_storages.yml");
const FIELDS: &str = include_str!(
    "../../../reference/modules/rupal_migrate_test/migrations/rmt_field_instances.yml"
);

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// A site root with the module `rmt_structure` and its three migrations,
/// and a SQLite database with the config of an installed site (`node`,
/// `text`, `field`).
async fn site_db(name: &str) -> (PathBuf, Connection) {
    let dir = std::env::temp_dir().join(format!("rupal-mig-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let migrations = dir.join("modules/rmt_structure/migrations");
    std::fs::create_dir_all(&migrations).unwrap();
    for (file, yaml) in [
        ("rmt_node_types.yml", NODE_TYPES),
        ("rmt_field_storages.yml", STORAGES),
        ("rmt_field_instances.yml", FIELDS),
    ] {
        std::fs::write(migrations.join(file), yaml).unwrap();
    }
    let url = format!("sqlite://{}", dir.join("t.sqlite").display());
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let storage = rupal_config::DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    let mut modules = PhpArray::new();
    for m in [
        "field", "filter", "node", "system", "text", "user", "migrate",
    ] {
        modules.insert(m, Value::Int(0));
    }
    let extension = arr(&[
        ("module", Value::Array(modules)),
        ("theme", Value::Array(PhpArray::new())),
        ("profile", Value::str("minimal")),
    ]);
    storage
        .write("", "core.extension", &Value::Array(extension))
        .await
        .unwrap();
    storage
        .write(
            "",
            "system.site",
            &Value::Array(arr(&[("default_langcode", Value::str("en"))])),
        )
        .await
        .unwrap();
    (dir, conn)
}

async fn site<'c>(conn: &'c Connection, root: &Path) -> MigrateSite<'c> {
    let time: Arc<dyn rupal_kernel::TimeInterface> =
        Arc::new(rupal_kernel::ManualTime::new(1_767_225_600));
    let mut site = MigrateSite::new(conn, root, time).await.unwrap();
    site.modules.push("rmt_structure".into());
    site.module_dirs = rupal_module_migrate::site::extension_dirs(root);
    site
}

async fn config(conn: &Connection, name: &str) -> Option<PhpArray> {
    match rupal_config::DatabaseStorage::new(conn)
        .read("", name)
        .await
        .unwrap()
    {
        Some(Value::Array(a)) => Some(a),
        _ => None,
    }
}

fn get(a: &PhpArray, path: &str) -> Value {
    let mut v = Value::Array(a.clone());
    for k in path.split('/') {
        v = match v {
            Value::Array(x) => x.get(k).cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
    }
    v
}

async fn rows(conn: &Connection, sql: &str) -> Vec<Vec<String>> {
    conn.fetch_all(sql, &Args::new())
        .await
        .unwrap()
        .iter()
        .map(|r| {
            r.columns()
                .iter()
                .map(|(_, v)| v.to_php_string().unwrap_or_else(|| "NULL".into()))
                .collect()
        })
        .collect()
}

async fn import(site: &MigrateSite<'_>, ids: Option<&str>, tag: Option<&str>, update: bool) -> i32 {
    let opts = ImportOptions {
        tag: tag.map(str::to_owned),
        update,
        ..ImportOptions::default()
    };
    drush::import(site, ids, &opts).await.unwrap()
}

#[tokio::test]
async fn structure_import_update_and_rollback() {
    let (root, conn) = site_db("structure").await;
    let site = site(&conn, &root).await;

    import(&site, None, Some("rmt_structure"), false).await;

    // Node types: the values, `EntityNodeType::getEntity()` ('' -> NULL),
    // the class defaults of the row without them.
    let recipe = config(&conn, "node.type.rmt_recipe").await.unwrap();
    assert_eq!(get(&recipe, "name"), Value::str("Recipe"));
    assert_eq!(
        get(&recipe, "description"),
        Value::str("A recipe with servings.")
    );
    assert_eq!(get(&recipe, "help"), Value::Null);
    assert_eq!(get(&recipe, "new_revision"), Value::Bool(false));
    assert_eq!(get(&recipe, "preview_mode"), Value::Int(2));
    let event = config(&conn, "node.type.rmt_event").await.unwrap();
    assert_eq!(get(&event, "description"), Value::Null);
    assert_eq!(
        get(&event, "help"),
        Value::str("Give the event a date in the note.")
    );
    assert_eq!(get(&event, "new_revision"), Value::Bool(true));
    assert_eq!(get(&event, "preview_mode"), Value::Int(1));
    assert_eq!(get(&event, "display_submitted"), Value::Bool(true));

    // Field storages: `postCreate()` (module, supported settings plus
    // defaults), the ID, the dependencies, the dedicated tables.
    let note = config(&conn, "field.storage.node.field_rmt_note")
        .await
        .unwrap();
    assert_eq!(get(&note, "id"), Value::str("node.field_rmt_note"));
    assert_eq!(get(&note, "module"), Value::str("core"));
    assert_eq!(get(&note, "settings/max_length"), Value::Int(128));
    assert_eq!(get(&note, "settings/not_a_setting"), Value::Null);
    assert_eq!(get(&note, "settings/is_ascii"), Value::Bool(false));
    assert_eq!(get(&note, "dependencies/module/0"), Value::str("node"));
    let count = config(&conn, "field.storage.node.field_rmt_count")
        .await
        .unwrap();
    assert_eq!(get(&count, "cardinality"), Value::Int(3));
    assert_eq!(get(&count, "settings/unsigned"), Value::Bool(true));
    assert_eq!(get(&count, "settings/size"), Value::str("normal"));
    for t in [
        "node__field_rmt_note",
        "node_revision__field_rmt_note",
        "node__field_rmt_count",
        "node_revision__field_rmt_count",
    ] {
        assert!(conn.table_exists(t).await.unwrap(), "{t}");
    }

    // Fields: three saved with the FieldConfigBase defaults and the
    // dependencies; the fourth failed (no storage) with PHP's message.
    let f = config(&conn, "field.field.node.rmt_recipe.field_rmt_note")
        .await
        .unwrap();
    assert_eq!(get(&f, "id"), Value::str("node.rmt_recipe.field_rmt_note"));
    assert_eq!(get(&f, "required"), Value::Bool(true));
    assert_eq!(get(&f, "field_type"), Value::str("string"));
    let deps = get(&f, "dependencies/config");
    let Value::Array(deps) = deps else {
        panic!("no config dependencies")
    };
    let deps: Vec<String> = deps
        .iter()
        .map(|(_, v)| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        deps,
        ["field.storage.node.field_rmt_note", "node.type.rmt_recipe"]
    );
    let f = config(&conn, "field.field.node.rmt_event.field_rmt_note")
        .await
        .unwrap();
    assert_eq!(get(&f, "required"), Value::Bool(false));
    assert_eq!(get(&f, "label"), Value::str("Event note"));
    let f = config(&conn, "field.field.node.rmt_recipe.field_rmt_count")
        .await
        .unwrap();
    assert_eq!(get(&f, "settings/max"), Value::Int(12));
    assert_eq!(get(&f, "settings/prefix"), Value::str(""));
    assert!(
        config(&conn, "field.field.node.rmt_event.field_rmt_missing")
            .await
            .is_none()
    );

    // The map rows (destination IDs of the destinations with several IDs)
    // and the message of the failed row.
    assert_eq!(
        rows(&conn, "SELECT sourceid1, destid1, source_row_status FROM migrate_map_rmt_node_types ORDER BY sourceid1").await,
        [["rmt_event", "rmt_event", "0"], ["rmt_recipe", "rmt_recipe", "0"]]
    );
    assert_eq!(
        rows(&conn, "SELECT sourceid1, destid1, destid2 FROM migrate_map_rmt_field_storages ORDER BY sourceid1").await,
        [["field_rmt_count", "node", "field_rmt_count"], ["field_rmt_note", "node", "field_rmt_note"]]
    );
    assert_eq!(
        rows(&conn, "SELECT sourceid1, sourceid2, destid1, destid2, destid3, source_row_status FROM migrate_map_rmt_field_instances ORDER BY sourceid1, sourceid2").await,
        [
            ["rmt_event", "field_rmt_missing", "NULL", "NULL", "NULL", "3"],
            ["rmt_event", "field_rmt_note", "node", "rmt_event", "field_rmt_note", "0"],
            ["rmt_recipe", "field_rmt_count", "node", "rmt_recipe", "field_rmt_count", "0"],
            ["rmt_recipe", "field_rmt_note", "node", "rmt_recipe", "field_rmt_note", "0"],
        ]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT level, message FROM migrate_message_rmt_field_instances"
        )
        .await,
        [[
            "1",
            "Attempted to create, modify or delete an instance of field with name field_rmt_missing on entity type node when the field storage does not exist."
        ]]
    );

    // --update of the node types: the edited name comes back from the
    // source (EntityConfigBase::updateEntity()).
    let storage = rupal_config::DatabaseStorage::new(&conn);
    let mut edited = recipe.clone();
    edited.insert("name", Value::str("Old recipe"));
    storage
        .write("", "node.type.rmt_recipe", &Value::Array(edited))
        .await
        .unwrap();
    import(&site, Some("rmt_node_types"), None, true).await;
    let recipe2 = config(&conn, "node.type.rmt_recipe").await.unwrap();
    assert_eq!(get(&recipe2, "name"), Value::str("Recipe"));
    assert_eq!(get(&recipe2, "uuid"), get(&recipe, "uuid"));

    // Rollback (fields, storages, node types): the configs, the tables and
    // the map rows are gone.
    drush::rollback(&site, None, false, Some("rmt_structure"), None)
        .await
        .unwrap();
    for name in [
        "node.type.rmt_recipe",
        "node.type.rmt_event",
        "field.storage.node.field_rmt_note",
        "field.storage.node.field_rmt_count",
        "field.field.node.rmt_recipe.field_rmt_note",
        "field.field.node.rmt_event.field_rmt_note",
        "field.field.node.rmt_recipe.field_rmt_count",
    ] {
        assert!(config(&conn, name).await.is_none(), "{name}");
    }
    for t in ["node__field_rmt_note", "node_revision__field_rmt_count"] {
        assert!(!conn.table_exists(t).await.unwrap(), "{t}");
    }
    for t in [
        "rmt_node_types",
        "rmt_field_storages",
        "rmt_field_instances",
    ] {
        assert_eq!(
            rows(&conn, &format!("SELECT COUNT(*) FROM migrate_map_{t}")).await,
            [["0"]],
            "{t}"
        );
    }
    // The key store entries of the deleted config entities.
    assert!(
        rows(
            &conn,
            "SELECT name FROM key_value WHERE collection LIKE 'config.entity.key_store.%'"
        )
        .await
        .is_empty()
    );

    // A second import, then `--update` of the storages: PHP loads
    // `reset($old_destination_id_values)` ("node"), creates the storage
    // again and fails on the existing ID; the map row keeps its IDs (the
    // merge of `saveIdMapping()` without destination values).
    import(&site, None, Some("rmt_structure"), false).await;
    assert!(conn.table_exists("node__field_rmt_note").await.unwrap());
    import(&site, Some("rmt_field_storages"), None, true).await;
    assert_eq!(
        rows(&conn, "SELECT sourceid1, destid1, source_row_status FROM migrate_map_rmt_field_storages ORDER BY sourceid1").await,
        [["field_rmt_count", "node", "3"], ["field_rmt_note", "node", "3"]]
    );
    assert_eq!(
        rows(
            &conn,
            "SELECT message FROM migrate_message_rmt_field_storages ORDER BY msgid"
        )
        .await,
        [
            ["'field_storage_config' entity with ID 'node.field_rmt_note' already exists."],
            ["'field_storage_config' entity with ID 'node.field_rmt_count' already exists."],
        ]
    );
    assert!(
        config(&conn, "field.storage.node.field_rmt_note")
            .await
            .is_some()
    );
    let _ = std::fs::remove_dir_all(&root);
}
