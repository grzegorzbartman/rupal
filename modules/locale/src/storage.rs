//! The `locales_*` rows (`StringDatabaseStorage`): the queries of the
//! `.po` import and the translate page.

use rupal_database::{Connection, Value, args};

use crate::Error;

/// A source string with the translation of one language
/// (`TranslationString` from `getTranslations()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceWithTranslation {
    /// `lid`.
    pub lid: i64,
    /// `version`.
    pub version: String,
    /// The translation (`None`: no `locales_target` row of the language).
    pub translation: Option<String>,
    /// `customized` of the translation.
    pub customized: i64,
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::to_php_string)
}

/// `getTranslations(['language' => $langcode, 'source' => $source,
/// 'context' => $context])`, first row.
///
/// # Errors
///
/// A database error.
pub async fn find(
    conn: &Connection,
    langcode: &str,
    source: &str,
    context: &str,
) -> Result<Option<SourceWithTranslation>, Error> {
    let rows = conn
        .fetch_all(
            "SELECT s.[lid], s.[version], t.[translation], t.[customized] FROM {locales_source} s \
             LEFT JOIN {locales_target} t ON t.[lid] = s.[lid] AND t.[language] = :langcode \
             WHERE s.[source] = :source AND s.[context] = :context",
            &args![":langcode" => langcode, ":source" => source, ":context" => context],
        )
        .await?;
    Ok(rows.first().map(|r| SourceWithTranslation {
        lid: r.get_i64("lid").unwrap_or(0),
        version: text(r.get("version")).unwrap_or_default(),
        translation: text(r.get("translation")),
        customized: r.get_i64("customized").unwrap_or(0),
    }))
}

/// `createString(['source' => ..., 'context' => ...])->save()`: version
/// `none`. Returns the `lid`.
///
/// # Errors
///
/// A database error.
pub async fn insert_source(conn: &Connection, source: &str, context: &str) -> Result<i64, Error> {
    let mut q = conn.insert("locales_source");
    q.set([
        ("source", Value::from(source)),
        ("context", Value::from(context)),
        ("version", Value::from("none")),
    ]);
    conn.execute_insert(&q)
        .await?
        .ok_or_else(|| Error::Other("locales_source: no insert ID".into()))
}

/// `createTranslation([...])->save()`.
///
/// # Errors
///
/// A database error.
pub async fn insert_translation(
    conn: &Connection,
    lid: i64,
    langcode: &str,
    translation: &str,
    customized: i64,
) -> Result<(), Error> {
    let mut q = conn.insert("locales_target");
    q.set([
        ("lid", Value::Int(lid)),
        ("language", Value::from(langcode)),
        ("translation", Value::from(translation)),
        ("customized", Value::Int(customized)),
    ]);
    conn.execute_insert(&q).await?;
    Ok(())
}

/// `dbStringUpdate()` of a translation.
///
/// # Errors
///
/// A database error.
pub async fn update_translation(
    conn: &Connection,
    lid: i64,
    langcode: &str,
    translation: &str,
    customized: i64,
) -> Result<(), Error> {
    conn.query(
        "UPDATE {locales_target} SET [translation] = :translation, [customized] = :customized \
         WHERE [lid] = :lid AND [language] = :langcode",
        &args![
            ":translation" => translation,
            ":customized" => customized,
            ":lid" => lid,
            ":langcode" => langcode,
        ],
    )
    .await?;
    Ok(())
}

/// `TranslationString::delete()`.
///
/// # Errors
///
/// A database error.
pub async fn delete_translation(conn: &Connection, lid: i64, langcode: &str) -> Result<(), Error> {
    conn.query(
        "DELETE FROM {locales_target} WHERE [lid] = :lid AND [language] = :langcode",
        &args![":lid" => lid, ":langcode" => langcode],
    )
    .await?;
    Ok(())
}

/// Whether any of `lids` has a location of `type` (`getStrings(['lid' =>
/// $lids, 'type' => $type])`).
///
/// # Errors
///
/// A database error.
pub async fn any_location(conn: &Connection, lids: &[i64], kind: &str) -> Result<bool, Error> {
    if lids.is_empty() {
        return Ok(false);
    }
    let list: Vec<String> = lids.iter().map(i64::to_string).collect();
    let sql = format!(
        "SELECT COUNT(*) FROM {{locales_location}} WHERE [type] = :type AND [sid] IN ({})",
        list.join(", ")
    );
    Ok(conn
        .fetch_field(&sql, &args![":type" => kind])
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        > 0)
}
