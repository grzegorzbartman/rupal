//! Comment threads (`Comment::preSave()`, `CommentStorage::getMaxThread()`,
//! `getMaxThreadPerThread()`, `Number::intToAlphadecimal()`) and
//! `CommentStatistics::update()` (`comment_entity_statistics`).

use rupal_database::{Connection, Value as DbValue};

/// `Number::intToAlphadecimal()`: base 36 with a length prefix
/// (`chr(strlen + ord('0') - 1)`), so threads sort as strings.
#[must_use]
pub fn int_to_alphadecimal(i: i64) -> String {
    let mut n = u64::try_from(i).unwrap_or(0);
    let mut digits = Vec::new();
    loop {
        let d = u8::try_from(n % 36).unwrap_or(0);
        digits.push(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        n /= 36;
        if n == 0 {
            break;
        }
    }
    digits.reverse();
    let prefix = u8::try_from(digits.len())
        .ok()
        .and_then(|l| (b'0' + l).checked_sub(1))
        .unwrap_or(b'0');
    let mut out = String::with_capacity(digits.len() + 1);
    out.push(char::from(prefix));
    out.push_str(&String::from_utf8_lossy(&digits));
    out
}

/// `Number::alphadecimalToInt()`: `base_convert(substr($s, 1), 36, 10)`.
#[must_use]
pub fn alphadecimal_to_int(s: &str) -> i64 {
    let digits = s.get(1..).unwrap_or_default();
    let mut n: i64 = 0;
    for c in digits.chars() {
        let Some(d) = c.to_digit(36) else { continue };
        n = n.saturating_mul(36).saturating_add(i64::from(d));
    }
    n
}

/// The host of a comment: `entity_type`, `entity_id`, `field_name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// `entity_type`.
    pub entity_type: String,
    /// `entity_id`.
    pub entity_id: i64,
    /// `field_name`.
    pub field_name: String,
}

async fn max_thread(conn: &Connection, host: &Host, like: Option<&str>) -> Result<String, String> {
    let mut sql = "SELECT MAX([thread]) AS [thread] FROM {comment_field_data} WHERE [entity_id] = :id AND [field_name] = :f AND [entity_type] = :t".to_owned();
    let mut args = rupal_database::args![
        ":id" => host.entity_id,
        ":f" => host.field_name.clone(),
        ":t" => host.entity_type.clone(),
    ];
    if let Some(like) = like {
        sql.push_str(" AND [thread] LIKE :like");
        args.add(":like", like.to_owned());
    }
    sql.push_str(" AND [default_langcode] = 1");
    let v = conn
        .fetch_field(&sql, &args)
        .await
        .map_err(|e| e.to_string())?;
    Ok(v.and_then(|v| v.to_php_string()).unwrap_or_default())
}

/// The `thread` of a new comment (`Comment::preSave()`): the next top-level
/// number, or the next child number under the parent's thread. PHP takes a
/// lock per candidate thread; Rupal's requests on one host run the same
/// query, the database has no unique key on `thread` either.
///
/// # Errors
///
/// A database error.
pub async fn new_thread(
    conn: &Connection,
    host: &Host,
    parent_thread: Option<&str>,
) -> Result<String, String> {
    let (prefix, n) = match parent_thread {
        None => {
            let max = max_thread(conn, host, None).await?;
            let max = max.trim_end_matches('/');
            let first = max.split('.').next().unwrap_or_default();
            let n = if first.is_empty() {
                0
            } else {
                alphadecimal_to_int(first)
            };
            (String::new(), n)
        }
        Some(parent) => {
            let parent = parent.trim_end_matches('/');
            let like = format!("{}.%", escape_like(parent));
            let max = max_thread(conn, host, Some(&like)).await?;
            let n = if max.is_empty() {
                -1
            } else {
                let max = max.trim_end_matches('/');
                let depth = parent.split('.').count();
                max.split('.').nth(depth).map_or(-1, alphadecimal_to_int)
            };
            (format!("{parent}."), n)
        }
    };
    Ok(format!("{prefix}{}/", int_to_alphadecimal(n + 1)))
}

/// `Connection::escapeLike()`.
fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `CommentStatistics::update()`: the published comment count and the last
/// published comment of the host field, upserted into
/// `comment_entity_statistics`; without published comments the row is
/// reset to the host's owner and changed time.
///
/// # Errors
///
/// A database error.
pub async fn update(
    conn: &Connection,
    host: &Host,
    host_owner: i64,
    host_changed: i64,
) -> Result<(), String> {
    let maintain = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = 'comment.maintain_entity_statistics'",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.to_php_string());
    // `b:1;` (PHP serialized TRUE) or, after an import, JSON `true`; a
    // missing row is FALSE in PHP.
    let maintain = maintain.and_then(|v| rupal_keyvalue::decode_stored_php(v.as_bytes()).ok());
    if maintain != Some(rupal_php_compat::Value::Bool(true)) {
        return Ok(());
    }
    let args = || {
        rupal_database::args![
            ":id" => host.entity_id,
            ":t" => host.entity_type.clone(),
            ":f" => host.field_name.clone(),
        ]
    };
    let count = conn
        .fetch_field(
            "SELECT COUNT([cid]) FROM {comment_field_data} WHERE [entity_id] = :id AND [entity_type] = :t AND [field_name] = :f AND [status] = 1 AND [default_langcode] = 1",
            &args(),
        )
        .await
        .map_err(|e| e.to_string())?
        .and_then(|v| v.as_i64().or_else(|| v.to_php_string().and_then(|s| s.parse().ok())))
        .unwrap_or(0);
    if count > 0 {
        let rows = conn
            .fetch_all(
                "SELECT [cid], [name], [changed], [uid] FROM {comment_field_data} WHERE [entity_id] = :id AND [entity_type] = :t AND [field_name] = :f AND [status] = 1 AND [default_langcode] = 1 ORDER BY [created] DESC LIMIT 1",
                &args(),
            )
            .await
            .map_err(|e| e.to_string())?;
        let Some(last) = rows.first() else {
            return Ok(());
        };
        let int = |k: &str| {
            last.get(k)
                .and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
                })
                .unwrap_or(0)
        };
        let uid = int("uid");
        let name = if uid != 0 {
            DbValue::Str(String::new())
        } else {
            last.get("name").cloned().unwrap_or(DbValue::Null)
        };
        let exists = conn
            .fetch_field(
                "SELECT 1 FROM {comment_entity_statistics} WHERE [entity_id] = :id AND [entity_type] = :t AND [field_name] = :f",
                &args(),
            )
            .await
            .map_err(|e| e.to_string())?
            .is_some();
        let mut a = args();
        a.add(":cid", int("cid"));
        a.add(":count", count);
        a.add(":ts", int("changed"));
        a.add(":name", name);
        a.add(":uid", uid);
        let sql = if exists {
            "UPDATE {comment_entity_statistics} SET [cid] = :cid, [comment_count] = :count, [last_comment_timestamp] = :ts, [last_comment_name] = :name, [last_comment_uid] = :uid WHERE [entity_id] = :id AND [entity_type] = :t AND [field_name] = :f"
        } else {
            "INSERT INTO {comment_entity_statistics} ([entity_id], [entity_type], [field_name], [cid], [comment_count], [last_comment_timestamp], [last_comment_name], [last_comment_uid]) VALUES (:id, :t, :f, :cid, :count, :ts, :name, :uid)"
        };
        conn.query(sql, &a).await.map_err(|e| e.to_string())?;
    } else {
        let mut a = args();
        a.add(":ts", host_changed);
        a.add(":uid", host_owner);
        conn.query(
            "UPDATE {comment_entity_statistics} SET [cid] = 0, [comment_count] = 0, [last_comment_timestamp] = :ts, [last_comment_name] = '', [last_comment_uid] = :uid WHERE [entity_id] = :id AND [entity_type] = :t AND [field_name] = :f",
            &a,
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    rupal_entity::memory_cache::reset_cache(conn, &host.entity_type, &[host.entity_id]).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphadecimal_matches_php() {
        // php -r 'echo Number::intToAlphadecimal(N);'
        assert_eq!(int_to_alphadecimal(0), "00");
        assert_eq!(int_to_alphadecimal(1), "01");
        assert_eq!(int_to_alphadecimal(35), "0z");
        assert_eq!(int_to_alphadecimal(36), "110");
        assert_eq!(int_to_alphadecimal(1295), "1zz");
        assert_eq!(int_to_alphadecimal(1296), "2100");
        for n in [0, 1, 35, 36, 1295, 1296, 99_999] {
            assert_eq!(alphadecimal_to_int(&int_to_alphadecimal(n)), n);
        }
    }
}
