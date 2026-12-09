//! The delete side of `menu_link_content` entities that every content entity
//! delete needs:
//!
//! - [`delete_menu_link_content`] is `MenuLinkContent::delete()`:
//!   `preDelete()` removes the link's `menu_tree` definition
//!   (`MenuLinkManager::removeDefinition($id, FALSE)`), then the entity rows
//!   and the entity's cache tags (`invalidateTagsOnDelete()`).
//! - [`delete_entity_menu_links`] is `MenuLinkContentHooks::entityPredelete()`:
//!   the `menu_link_content` links to the entity's own routes
//!   (`loadLinksByRoute()` of each link template with the entity parameter)
//!   are deleted with the entity, e.g. a node's "Menu settings" link.
//!
//! `preDelete()` also re-attaches the link's children to its parent: the
//! tree rows move with `removeDefinition()` ([`rupal_menu::links::delete_link`])
//! and the child entities are saved with the new `parent`
//! ([`save_children_with_parent`]).

use rupal_database::{Connection, Value as DbValue};

/// The cache tags that a `menu_link_content` delete invalidates.
fn delete_tags(id: i64) -> [String; 4] {
    [
        format!("menu_link_content:{id}"),
        format!("menu_link_content:{id}:revisions"),
        "menu_link_content_list".to_owned(),
        "menu_link_content_list:menu_link_content".to_owned(),
    ]
}

/// `Ok(())` for an error on a missing table (`catchException()`),
/// else the error.
async fn missing(conn: &Connection, table: &str, e: &rupal_database::Error) -> Result<(), String> {
    if conn
        .missing_table(table, e)
        .await
        .map_err(|x| x.to_string())?
    {
        Ok(())
    } else {
        Err(e.to_string())
    }
}

/// `$menu_link_content->delete()` by entity ID: the `menu_tree` row (and the
/// parent's `has_children`), the entity rows, the cache tags. A missing
/// entity is no error.
///
/// # Errors
///
/// A database error.
pub async fn delete_menu_link_content(conn: &Connection, id: i64) -> Result<(), String> {
    let uuid = conn
        .fetch_all(
            "SELECT [uuid] FROM {menu_link_content} WHERE [id] = :id",
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(|e| e.to_string())?
        .first()
        .and_then(|r| r.get("uuid").and_then(DbValue::to_php_string));
    let Some(uuid) = uuid else {
        return Ok(());
    };
    let plugin_id = format!("menu_link_content:{uuid}");
    let parent = conn
        .fetch_field(
            "SELECT [parent] FROM {menu_link_content_data} WHERE [id] = :id ORDER BY [default_langcode] DESC",
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    // preDelete(): removeDefinition() (the children's tree rows go to the
    // link's parent), then "Children get re-attached to the menu link's
    // parent." (each child entity saved with that parent).
    rupal_menu::links::delete_link(conn, &plugin_id)
        .await
        .map_err(|e| e.to_string())?;
    save_children_with_parent(conn, &plugin_id, &parent).await?;
    crate::delete_entity(conn, "menu_link_content", id).await?;
    rupal_cache::invalidate_tags_now(conn, &delete_tags(id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `$storage->loadByProperties(['parent' => $plugin_id])` and
/// `$child->set('parent', $parent)->save()` of `MenuLinkContent::preDelete()`:
/// the entity rows of each child (by ID) with the new `parent` and `changed`,
/// its cache tags. Its tree row already has the parent
/// (`MenuTreeStorage::delete()` saved it), so `postSave()`'s
/// `updateDefinition()` changes nothing there.
///
/// # Errors
///
/// A database error.
pub async fn save_children_with_parent(
    conn: &Connection,
    plugin_id: &str,
    parent: &str,
) -> Result<(), String> {
    let children = conn
        .fetch_all(
            "SELECT DISTINCT [id] FROM {menu_link_content_data} WHERE [parent] = :p ORDER BY [id]",
            &rupal_database::args![":p" => plugin_id],
        )
        .await
        .map_err(|e| e.to_string())?;
    let ids: Vec<i64> = children
        .iter()
        .filter_map(|r| r.get("id").and_then(DbValue::as_i64))
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let t = rupal_entity::entity_type::entity_type("menu_link_content")
        .ok_or("no menu_link_content entity type")?;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| e.to_string())?;
    // The request time of the current request (outside one: now).
    let time = rupal_kernel::ContextTime::new(rupal_kernel::Clock::System);
    let mut value = rupal_php_compat::PhpArray::new();
    let mut item = rupal_php_compat::PhpArray::new();
    item.insert("value", rupal_php_compat::Value::str(parent));
    value.push(rupal_php_compat::Value::Array(item));
    let value = rupal_php_compat::Value::Array(value);
    for child in ids {
        let Some(mut e) = storage
            .load_entity(child)
            .await
            .map_err(|e| e.to_string())?
        else {
            continue;
        };
        storage.set_php(&mut e, "parent", &value);
        let langcode = e.langcode();
        let ctx = rupal_entity::save::SaveContext {
            time: &time,
            current_user: 0,
            default_langcode: &langcode,
        };
        storage
            .save(&mut e, &ctx)
            .await
            .map_err(|e| e.to_string())?;
        // MenuLinkContent::postSave(): ContentEntityStorageBase::resetCache()'s
        // revision tag (the entity save invalidated the others).
        rupal_cache::invalidate_tags_now(conn, &[format!("menu_link_content:{child}:revisions")])
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `MenuLinkContentHooks::entityPredelete()` for the entity
/// `<entity_type>:<id>`: the `menu_link_content` links whose `menu_tree`
/// row points to one of the entity's routes (`entity.<type>.*` with the
/// single parameter `<type>=<id>`) are deleted. No `menu_tree` or
/// `menu_link_content` table: nothing to delete.
///
/// # Errors
///
/// A database error.
pub async fn delete_entity_menu_links(
    conn: &Connection,
    entity_type: &str,
    id: i64,
) -> Result<(), String> {
    if entity_type == "menu_link_content" {
        return Ok(());
    }
    let mut params = rupal_php_compat::PhpArray::new();
    params.insert(entity_type, rupal_php_compat::Value::str(&id.to_string()));
    let key = rupal_menu::links::route_param_key(&params);
    let rows = match conn
        .fetch_all(
            "SELECT [id], [route_name] FROM {menu_tree} WHERE [route_param_key] = :key ORDER BY [mlid]",
            &rupal_database::args![":key" => key],
        )
        .await
    {
        Ok(rows) => rows,
        Err(e) => return missing(conn, "menu_tree", &e).await,
    };
    let prefix = format!("entity.{entity_type}.");
    let uuids: Vec<String> = rows
        .iter()
        .filter(|r| {
            r.get("route_name")
                .and_then(DbValue::to_php_string)
                .is_some_and(|n| n.starts_with(&prefix))
        })
        .filter_map(|r| r.get("id").and_then(DbValue::to_php_string))
        .filter_map(|plugin| plugin.strip_prefix("menu_link_content:").map(str::to_owned))
        .collect();
    for uuid in uuids {
        let ids = match conn
            .fetch_all(
                "SELECT [id] FROM {menu_link_content} WHERE [uuid] = :uuid",
                &rupal_database::args![":uuid" => uuid],
            )
            .await
        {
            Ok(rows) => rows,
            Err(e) => return missing(conn, "menu_link_content", &e).await,
        };
        for link in ids
            .iter()
            .filter_map(|r| r.get("id").and_then(DbValue::as_i64))
        {
            Box::pin(delete_menu_link_content(conn, link)).await?;
        }
    }
    Ok(())
}
