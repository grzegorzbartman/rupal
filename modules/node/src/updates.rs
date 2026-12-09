//! `node.install` / `node.post_update.php` update registrations and
//! `NodeAccessRebuild` (`node_access_rebuild()`).

use std::sync::Arc;

use rupal_database::{Args, Connection};
use rupal_entity::access::{EntityAccessContext, acquire_grants, has_node_grants, write_grants};
use rupal_hook::HookRegistry;
use rupal_php_compat::{Value, serialize};

rupal_update::update_last_removed!("node", 8700);
rupal_update::removed_post_updates!(
    "node",
    [
        ("node_post_update_configure_status_field_widget", "9.0.0"),
        ("node_post_update_node_revision_views_data", "9.0.0"),
        ("node_post_update_glossary_view_published", "10.0.0"),
        ("node_post_update_rebuild_node_revision_routes", "10.0.0"),
        (
            "node_post_update_modify_base_field_author_override",
            "10.0.0"
        ),
        (
            "node_post_update_set_node_type_description_and_help_to_null",
            "11.0.0"
        ),
        (
            "node_post_update_create_promote_base_field_overrides",
            "12.0.0"
        ),
        ("node_post_update_add_rebuild_permission_to_roles", "12.0.0"),
    ]
);

/// `NodeAccessRebuild::STATE_KEY`.
pub const NEEDS_REBUILD_STATE_KEY: &str = "node.node_access_needs_rebuild";

/// Errors of [`node_access_rebuild`].
#[derive(Debug, thiserror::Error)]
pub enum NodeAccessRebuildError {
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// A grant write or load error.
    #[error("{0}")]
    Other(String),
}

/// `NodeAccessRebuild::setNeedsRebuild($rebuild)`. The state row is written
/// in PHP format: PHP reads it on every admin page.
///
/// # Errors
///
/// A database error.
pub async fn set_needs_rebuild(
    conn: &Connection,
    rebuild: bool,
) -> Result<(), NodeAccessRebuildError> {
    if rebuild {
        let mut q = conn.merge("key_value");
        q.keys([
            ("collection", rupal_database::Value::from("state")),
            ("name", rupal_database::Value::from(NEEDS_REBUILD_STATE_KEY)),
        ])
        .fields([(
            "value",
            rupal_database::Value::Bytes(serialize(&Value::Bool(true))),
        )]);
        conn.execute_merge(&q).await?;
    } else {
        conn.query(
            "DELETE FROM {key_value} WHERE [collection] = 'state' AND [name] = :n",
            &rupal_database::args![":n" => NEEDS_REBUILD_STATE_KEY],
        )
        .await?;
    }
    Ok(())
}

/// `NodeAccessRebuild::rebuild(FALSE)` (`node_access_rebuild()`): deletes all
/// grants; with `hook_node_grants()` implementations it writes the grants of
/// every node (newest first), else the default `all` grant. Returns the
/// number of nodes whose grants were written.
///
/// # Errors
///
/// A database error or a node that does not load.
pub async fn node_access_rebuild(
    conn: &Arc<Connection>,
    hooks: Option<&HookRegistry>,
) -> Result<usize, NodeAccessRebuildError> {
    set_needs_rebuild(conn, true).await?;
    // NodeGrantDatabaseStorage::delete(): truncate.
    conn.query("DELETE FROM {node_access}", &Args::new())
        .await?;
    let ctx = EntityAccessContext {
        conn,
        hooks,
        multilingual: false,
        content_moderation: false,
    };
    let mut written = 0;
    if has_node_grants(&ctx) {
        let rows = conn
            .fetch_all("SELECT [nid] FROM {node} ORDER BY [nid] DESC", &Args::new())
            .await?;
        let t = rupal_entity::entity_type::entity_type("node")
            .ok_or_else(|| NodeAccessRebuildError::Other("no node entity type".into()))?;
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
            .await
            .map_err(|e| NodeAccessRebuildError::Other(e.to_string()))?;
        for row in rows {
            let nid = row
                .to_strings()
                .into_iter()
                .next()
                .and_then(|(_, v)| v)
                .and_then(|v| v.parse::<i64>().ok());
            let Some(nid) = nid else { continue };
            let Some(node) = storage
                .load_entity(nid)
                .await
                .map_err(|e| NodeAccessRebuildError::Other(e.to_string()))?
            else {
                continue;
            };
            let grants = acquire_grants(&ctx, &node);
            write_grants(&ctx, &node, &grants)
                .await
                .map_err(|e| NodeAccessRebuildError::Other(e.to_string()))?;
            written += 1;
        }
    } else {
        // NodeGrantDatabaseStorage::writeDefault().
        conn.query(
            "INSERT INTO {node_access} ([nid], [realm], [gid], [grant_view], [grant_update], [grant_delete]) VALUES (0, 'all', 0, 1, 0, 0)",
            &Args::new(),
        )
        .await?;
    }
    set_needs_rebuild(conn, false).await?;
    Ok(written)
}
