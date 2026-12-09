//! The comment module's account hooks:
//! `CommentHooks::userCancel()` (`hook_user_cancel()`: unpublish the
//! account's comments for `user_cancel_block_unpublish`, give them to the
//! anonymous user for `user_cancel_reassign`) and
//! `CommentHooks::userPredelete()` (`hook_user_predelete()`: delete them
//! with their replies), each followed by `Comment::postSave()`/
//! `postDelete()`: the host's cache tags and `CommentStatistics::update()`.
//! The user module's `AccountCancellation` calls them
//! (`modules/user/src/cancel.rs`), so the REST and JSON:API user deletes
//! run them too.

use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_page::{PageError, RequestServices};

use crate::setup;
use crate::statistics::{self, Host};

pub(crate) async fn comment_storage(
    conn: &rupal_database::Connection,
) -> Result<SqlContentEntityStorage<'_>, PageError> {
    let t = rupal_entity::entity_type::entity_type("comment")
        .ok_or_else(|| setup("no comment entity type"))?;
    SqlContentEntityStorage::new(conn, t).await.map_err(setup)
}

/// The comment IDs of the account (`loadByProperties(['uid' => $uid])`,
/// the entity query of `userPredelete()`: any translation, by ID).
async fn comments_of(conn: &rupal_database::Connection, uid: u64) -> Result<Vec<i64>, PageError> {
    Ok(conn
        .fetch_all(
            "SELECT DISTINCT [cid] FROM {comment_field_data} WHERE [uid] = :uid ORDER BY [cid]",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(setup)?
        .iter()
        .filter_map(|r| r.get("cid").and_then(int))
        .collect())
}

fn int(v: &DbValue) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
}

/// The commented entity of a comment (`entity_type`, `entity_id`,
/// `field_name`).
pub(crate) fn host_of(comment: &ContentEntity) -> Option<Host> {
    let text = |f: &str, p: &str| comment.get_value(f, p).and_then(DbValue::to_php_string);
    Some(Host {
        entity_type: text("entity_type", "value")?,
        entity_id: comment.get_value("entity_id", "target_id").and_then(int)?,
        field_name: text("field_name", "value")?,
    })
}

/// `Comment::postSave()`/`postDelete()` for the host: its cache tags and
/// `CommentStatistics::update()` with the host's owner and
/// `getChangedTimeAcrossTranslations()` (the reset of a host without
/// published comments).
pub(crate) async fn update_host(services: &RequestServices, host: &Host) -> Result<(), PageError> {
    let conn = &services.conn;
    rupal_entity_form::invalidate_tags(
        services,
        &[format!("{}:{}", host.entity_type, host.entity_id)],
    )
    .await;
    let (mut owner, mut changed) = (0, services.time.request_time());
    if let Some(t) = rupal_entity::entity_type::entity_type(&host.entity_type) {
        let storage = SqlContentEntityStorage::new(conn, t).await.map_err(setup)?;
        if let Some(mut entity) = storage.load_entity(host.entity_id).await.map_err(setup)? {
            owner = t
                .key("owner")
                .or_else(|| t.key("uid"))
                .and_then(|k| entity.get_value(k, "target_id").and_then(int))
                .unwrap_or(i64::try_from(services.session.uid()).unwrap_or(0));
            let mut latest = None;
            for langcode in entity.translation_langcodes() {
                entity.switch_translation(&langcode);
                let c = entity.get_value("changed", "value").and_then(int);
                latest = latest.max(c);
            }
            if let Some(c) = latest {
                changed = c;
            }
        }
    }
    statistics::update(conn, host, owner, changed)
        .await
        .map_err(setup)
}

/// `CommentHooks::userCancel()`: for `user_cancel_block_unpublish` each
/// comment of the account is unpublished (`setUnpublished()`), for
/// `user_cancel_reassign` every translation gets the owner 0 and the
/// anonymous name (`user.settings:anonymous`); each is saved (`changed`
/// moves to the request time) and its host's statistics are updated. Other
/// methods change nothing.
///
/// # Errors
///
/// A database error.
pub async fn user_cancel(
    services: &RequestServices,
    current_uid: u64,
    anonymous_name: &str,
    uid: u64,
    method: &str,
) -> Result<(), PageError> {
    if !matches!(
        method,
        "user_cancel_block_unpublish" | "user_cancel_reassign"
    ) {
        return Ok(());
    }
    let conn = &services.conn;
    let storage = comment_storage(conn).await?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(current_uid).unwrap_or(0),
        default_langcode: "en",
    };
    for cid in comments_of(conn, uid).await? {
        let Some(mut comment) = storage.load_entity(cid).await.map_err(setup)? else {
            continue;
        };
        if method == "user_cancel_block_unpublish" {
            comment.set("status", vec![vec![("value".into(), DbValue::Int(0))]]);
        } else {
            let active = comment.langcode();
            for langcode in comment.translation_langcodes() {
                comment.switch_translation(&langcode);
                comment.set("uid", vec![vec![("target_id".into(), DbValue::Int(0))]]);
                comment.set(
                    "name",
                    vec![vec![(
                        "value".into(),
                        DbValue::Str(anonymous_name.to_owned()),
                    )]],
                );
            }
            comment.switch_translation(&active);
        }
        storage.save(&mut comment, &ctx).await.map_err(setup)?;
        if let Some(host) = host_of(&comment) {
            update_host(services, &host).await?;
        }
    }
    Ok(())
}

/// `CommentHooks::userPredelete()`: the account's comments are deleted
/// (`$storage->delete($comments)`), then `Comment::postDelete()`: their
/// replies (`getChildCids()`, recursively, whoever wrote them) and the
/// statistics of each host.
///
/// # Errors
///
/// A database error.
pub async fn user_predelete(services: &RequestServices, uid: u64) -> Result<(), PageError> {
    let conn = &services.conn;
    let storage = comment_storage(conn).await?;
    let mut pending = comments_of(conn, uid).await?;
    let mut hosts: Vec<Host> = Vec::new();
    while !pending.is_empty() {
        let mut deleted = Vec::new();
        for cid in std::mem::take(&mut pending) {
            let Some(comment) = storage.load_entity(cid).await.map_err(setup)? else {
                continue;
            };
            rupal_entity_form::delete_entity(conn, "comment", cid)
                .await
                .map_err(setup)?;
            rupal_entity_form::invalidate_tags(services, &[format!("comment:{cid}")]).await;
            if let Some(host) = host_of(&comment)
                && !hosts.contains(&host)
            {
                hosts.push(host);
            }
            deleted.push(cid);
        }
        // CommentStorage::getChildCids(): the replies of the deleted ones.
        for cid in deleted {
            for row in conn
                .fetch_all(
                    "SELECT [cid] FROM {comment_field_data} WHERE [pid] = :cid AND [default_langcode] = 1 ORDER BY [cid]",
                    &rupal_database::args![":cid" => cid],
                )
                .await
                .map_err(setup)?
            {
                if let Some(child) = row.get("cid").and_then(int)
                    && !pending.contains(&child)
                {
                    pending.push(child);
                }
            }
        }
    }
    if !hosts.is_empty() {
        rupal_entity_form::invalidate_tags(services, &["comment_list".to_owned()]).await;
    }
    for host in &hosts {
        update_host(services, host).await?;
    }
    Ok(())
}
