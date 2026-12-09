//! `LocaleHooks::configurableLanguageDelete()`: what locale removes when a
//! language is deleted through `language_delete_form`
//! (`rupal_module_language::delete::LanguageDeletedRegistration`).
//!
//! In PHP's order: the translations of the language (`locales_target`), its
//! `locale_file` rows and translation files (`{project}.{langcode}.po`,
//! `{project}-{version}.{langcode}.po` of a known project in the
//! translations directory), the config overrides of its collection
//! `language.<langcode>` (`deleteLanguageTranslations()`), the render cache,
//! its sources in `locale.translation_status` (`deleteSourcesByLanguage()`)
//! and the `locale:<langcode>` cache item. `LocaleJs::invalidate()` (the
//! `system.javascript_parsed` state of Drupal's JavaScript translation
//! files) is not ported, as for an added language.

use rupal_database::{Args, Connection, Value as Db, args};
use rupal_module_language::delete::{
    LanguageDeleted, LanguageDeletedFuture, LanguageDeletedRegistration,
};
use rupal_page::PageError;
use rupal_php_compat::Value;
use rupal_php_compat::{ClassAllowlist, UnserializeOptions};

fn db_err(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// The project names of `locale.project`.
async fn project_names(conn: &Connection) -> Result<Vec<String>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [name] FROM {key_value} WHERE [collection] = 'locale.project' ORDER BY [name]",
            &args![],
        )
        .await
        .map_err(db_err)?;
    Ok(rows
        .iter()
        .filter_map(|r| r.get("name").and_then(Db::to_php_string))
        .collect())
}

/// Whether `file_name` is a translation file of a known project in
/// `langcode` (`LocaleFile::createFromPath()` on the pattern of
/// `getInterfaceTranslationFiles()`).
#[must_use]
pub fn is_translation_file(file_name: &str, projects: &[String], langcode: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(".po") else {
        return false;
    };
    let Some((base, lang)) = stem.rsplit_once('.') else {
        return false;
    };
    if lang != langcode || lang.is_empty() || lang.contains('/') {
        return false;
    }
    // `![a-z_]+(\-[0-9a-z\.\-\+]+|)\.[^\./]+\.po$!`: the project is the
    // part before the first `-`.
    let project = base.split_once('-').map_or(base, |(p, _)| p);
    let version_ok = base.split_once('-').is_none_or(|(_, v)| {
        !v.is_empty()
            && v.bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b"-.+".contains(&b))
    });
    !project.is_empty()
        && project.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        && version_ok
        && projects.iter().any(|p| p == project)
}

/// `TranslationsStream::basePath()` on disk.
async fn translations_directory(d: &LanguageDeleted<'_>) -> std::path::PathBuf {
    let storage = rupal_config::DatabaseStorage::new(&d.services.conn);
    let configured = match storage.read("", "locale.settings").await {
        Ok(Some(Value::Array(s))) => s
            .get("translation")
            .and_then(Value::as_array)
            .and_then(|t| t.get("path"))
            .map(rupal_page::context::php_text)
            .filter(|p| !p.is_empty()),
        _ => None,
    };
    let dir = configured.map_or_else(
        || d.services.settings.public_files().join("translations"),
        std::path::PathBuf::from,
    );
    if dir.is_absolute() {
        dir
    } else {
        d.site_root.join(dir)
    }
}

fn deleted<'a>(d: &'a LanguageDeleted<'a>) -> LanguageDeletedFuture<'a> {
    Box::pin(async move {
        let conn = d.services.conn.as_ref();
        let lc = d.langcode;
        // StringDatabaseStorage::deleteTranslations().
        conn.query(
            "DELETE FROM {locales_target} WHERE [language] = :l",
            &args![":l" => lc],
        )
        .await
        .map_err(db_err)?;
        // LocaleFileManager::deleteTranslationFiles([], [$langcode]).
        conn.query(
            "DELETE FROM {locale_file} WHERE [langcode] = :l",
            &args![":l" => lc],
        )
        .await
        .map_err(db_err)?;
        rupal_cache::invalidate_tags_now(conn, &["locale_current_import".into()])
            .await
            .map_err(db_err)?;
        let projects = project_names(conn).await?;
        if !projects.is_empty()
            && let Ok(entries) = std::fs::read_dir(translations_directory(d).await)
        {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.path().is_file() && is_translation_file(&name, &projects, lc) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        // LocaleConfigManager::deleteLanguageTranslations().
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let collection = format!("language.{lc}");
        let mut tags = Vec::new();
        for name in storage.list_all(&collection, "").await.map_err(db_err)? {
            if storage.delete(&collection, &name).await.map_err(db_err)? {
                tags.push(format!("config:{name}"));
            }
        }
        if !tags.is_empty() {
            rupal_cache::invalidate_tags_now(conn, &tags)
                .await
                .map_err(db_err)?;
        }
        // The render cache.
        let _ = conn
            .query("DELETE FROM {cache_render}", &Args::default())
            .await;
        // LocaleSource::deleteSourcesByLanguage().
        let rows = conn
            .fetch_all(
                "SELECT [name], [value] FROM {key_value} WHERE [collection] = 'locale.translation_status' ORDER BY [name]",
                &args![],
            )
            .await
            .map_err(db_err)?;
        let opts = UnserializeOptions {
            // The source objects of `LocaleSource::sourceBuild()`.
            allowlist: ClassAllowlist::new([
                "Drupal\\locale\\LocaleTranslationSource",
                "Drupal\\locale\\File\\LocaleFile",
                "stdClass",
            ]),
            ..UnserializeOptions::default()
        };
        for r in &rows {
            let Some(name) = r.get("name").and_then(Db::to_php_string) else {
                continue;
            };
            if !projects.contains(&name) {
                continue;
            }
            let raw = match r.get("value") {
                Some(Db::Bytes(b)) => b.clone(),
                Some(Db::Str(s)) => s.clone().into_bytes(),
                _ => continue,
            };
            let Ok(Value::Array(mut sources)) = rupal_php_compat::unserialize_with(&raw, &opts)
            else {
                continue;
            };
            if sources.remove(lc).is_none() {
                continue;
            }
            conn.query(
                "UPDATE {key_value} SET [value] = :v WHERE [collection] = 'locale.translation_status' AND [name] = :n",
                &args![
                    ":v" => Db::Bytes(rupal_php_compat::serialize(&Value::Array(sources))),
                    ":n" => name.as_str(),
                ],
            )
            .await
            .map_err(db_err)?;
        }
        // \Drupal::cache()->delete('locale:' . $langcode) (the bin's table
        // is made on its first write: none, nothing to delete).
        let _ = conn
            .query(
                "DELETE FROM {cache_default} WHERE [cid] = :c",
                &args![":c" => format!("locale:{lc}")],
            )
            .await;
        Ok(())
    })
}

inventory::submit! {
    LanguageDeletedRegistration {
        module: "locale",
        callback: deleted,
    }
}

#[cfg(test)]
mod tests {
    use super::is_translation_file;

    #[test]
    fn translation_files_of_known_projects_in_the_language() {
        let p = vec!["drupal".to_owned(), "token".to_owned()];
        assert!(is_translation_file("drupal-12.0.0-rc1.nl.po", &p, "nl"));
        assert!(is_translation_file("token.nl.po", &p, "nl"));
        assert!(!is_translation_file("drupal-12.0.0-rc1.es.po", &p, "nl"));
        assert!(!is_translation_file("views.nl.po", &p, "nl"));
        assert!(!is_translation_file("drupal-12.0.0-rc1.nl.txt", &p, "nl"));
        assert!(!is_translation_file("Drupal.nl.po", &p, "nl"));
    }
}
