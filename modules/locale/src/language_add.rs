//! What locale does when a language is added through `language_admin_add_form`
//! (`rupal_module_language::add::LanguageAddedRegistration`):
//! `LocaleHooks::configurableLanguageInsert()` (the render cache emptied) and
//! `LocaleFormHooks::formLanguageAdminAddFormAlterSubmit()`: with
//! `translation.import_enabled` (or for English) the translation update
//! batch for the new language, then the configuration batch.
//!
//! The batch runs the part that needs no remote server
//! (`LocaleFetch::buildUpdateBatch()` without the download): the
//! `locale_file` row of each project (`CurrentImport::createFromSource()`),
//! no local file to import, `LocaleSource::updateLastChecked()`; then
//! `LocaleConfigBatch` for the language with its message and log entry.
//! Rupal requests no translation file from a remote server: PHP's failed
//! download leaves an error log entry ("HTTP request to @url failed ...")
//! that Rupal does not write. `LocaleJs::invalidate()` (the
//! `system.javascript_parsed` state of Drupal's JavaScript files) is not
//! ported.

use rupal_database::{Args, Connection, Value as Db, args};
use rupal_form::php::{self, t};
use rupal_module_language::add::{LanguageAdded, LanguageAddedFuture, LanguageAddedRegistration};
use rupal_page::PageContext;
use rupal_page::PageError;
use rupal_page::controller::ControllerRequest;
use rupal_php_compat::Value;
use serde_json::{Value as Json, json};

const BATCH_KIND: &str = "locale_language_add";

fn db_err(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// `locale.settings:translation.import_enabled`.
async fn import_enabled(conn: &Connection) -> bool {
    let storage = rupal_config::DatabaseStorage::new(conn);
    let Ok(Some(Value::Array(s))) = storage.read("", "locale.settings").await else {
        return false;
    };
    s.get("translation")
        .and_then(Value::as_array)
        .and_then(|t| t.get("import_enabled"))
        .is_some_and(|v| !rupal_render::markup::php_empty(v))
}

fn added<'a>(a: &'a LanguageAdded<'a>) -> LanguageAddedFuture<'a> {
    Box::pin(async move {
        let conn = &a.services.conn;
        // configurableLanguageInsert(): the render cache.
        let _ = conn
            .query("DELETE FROM {cache_render}", &Args::default())
            .await;
        let import = import_enabled(conn).await;
        if !import && a.langcode != "en" {
            return Ok(None);
        }
        let url = rupal_module_system::batch::start(
            a.services,
            rupal_module_system::batch::BatchJob {
                kind: BATCH_KIND,
                title: php::to_str(&t("Updating translations", &[])),
                init_message: php::to_str(&t("Initializing.", &[])),
                data: json!({ "langcode": a.langcode, "import": import }),
                redirect: "entity.configurable_language.collection".to_owned(),
                redirect_parameters: Vec::new(),
            },
        )
        .await?;
        let mut url = url;
        url.options.insert("absolute", Value::Bool(true));
        if let Some(f) = a.url
            && let Some(location) = f(&url)
        {
            return Ok(Some(location));
        }
        let generated = rupal_routing::UrlGenerator::new(
            &a.services.routes,
            rupal_routing::UrlContext::root("http", a.host),
        )
        .to_string(&url)
        .map_err(db_err)?;
        Ok(Some(generated.url))
    })
}

inventory::submit! {
    LanguageAddedRegistration {
        module: "locale",
        callback: added,
    }
}

/// The projects of `locale.project`: (name, version).
async fn projects(conn: &Connection) -> Result<Vec<(String, String)>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [name], [value] FROM {key_value} WHERE [collection] = 'locale.project' ORDER BY [name]",
            &args![],
        )
        .await
        .map_err(db_err)?;
    let mut out = Vec::new();
    for r in &rows {
        let raw = match r.get("value") {
            Some(Db::Bytes(b)) => b.clone(),
            Some(Db::Str(s)) => s.clone().into_bytes(),
            _ => continue,
        };
        let Ok(Value::Array(p)) = rupal_keyvalue::decode_stored_php(&raw) else {
            continue;
        };
        let text = |k: &str| {
            p.get(k)
                .map(rupal_page::context::php_text)
                .unwrap_or_default()
        };
        out.push((text("name"), text("version")));
    }
    Ok(out)
}

/// The operations of both batch sets.
fn batch_process<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    data: &'a Json,
) -> rupal_module_system::batch::BatchFuture<'a> {
    Box::pin(async move {
        let conn = &request.services.conn;
        let langcode = data["langcode"].as_str().unwrap_or_default().to_owned();
        let now = request.services.time.request_time();
        if data["import"].as_bool() == Some(true) {
            for (project, version) in projects(conn).await? {
                // LocaleSource: the status check of the project in the new
                // language makes its `locale_file` row.
                let exists = conn
                    .fetch_field(
                        "SELECT 1 FROM {locale_file} WHERE [project] = :p AND [langcode] = :l",
                        &args![":p" => project.as_str(), ":l" => langcode.as_str()],
                    )
                    .await
                    .map_err(db_err)?
                    .is_some();
                if !exists {
                    let mut q = conn.insert("locale_file");
                    q.set([
                        ("project", Db::from(project.as_str())),
                        ("langcode", Db::from(langcode.as_str())),
                        ("filename", Db::from("")),
                        ("version", Db::from(version.as_str())),
                        ("uri", Db::from("")),
                        ("timestamp", Db::Int(0)),
                        ("hash", Db::from("")),
                        ("last_checked", Db::Int(0)),
                    ]);
                    conn.execute_insert(&q).await.map_err(db_err)?;
                }
            }
            // LocaleFetch::batchFinished(): LocaleSource::updateLastChecked().
            let mut q = conn.merge("key_value");
            q.keys([
                ("collection", Db::from("locale.translation_status")),
                ("name", Db::from("last-checked")),
            ]);
            q.fields([(
                "value",
                Db::Bytes(rupal_php_compat::serialize(&Value::Int(now))),
            )]);
            conn.execute_merge(&q).await.map_err(db_err)?;
        }
        // LocaleConfigBatch for the language, then batchFinished().
        let mut manager = crate::config::LocaleConfigManager::load(conn)
            .await
            .map_err(db_err)?;
        let names = manager.component_names();
        let mut count = 0;
        for chunk in names.chunks(20) {
            count += manager
                .update_config_translations(chunk, std::slice::from_ref(&langcode))
                .await
                .map_err(db_err)?;
        }
        let messenger = rupal_page::form::form_context(ctx, request).messenger;
        let (message, log, vars) = if count > 0 {
            (
                t(
                    "The configuration was successfully updated. There are %number configuration objects updated.",
                    &[("%number", Value::Int(count))],
                ),
                "The configuration was successfully updated. %number configuration objects updated.",
                vec![("%number".to_owned(), rupal_logger::LogValue::Int(count))],
            )
        } else {
            (
                t("No configuration objects have been updated.", &[]),
                "No configuration objects have been updated.",
                Vec::new(),
            )
        };
        messenger.add_message(message, "status");
        let meta = rupal_logger::LogMeta {
            channel: "locale".into(),
            link: String::new(),
            uid: i64::try_from(ctx.account.uid).unwrap_or(0),
            request_uri: format!(
                "http://{}{}",
                rupal_page::form::http_host(ctx),
                request.request_uri
            ),
            referer: String::new(),
            ip: request.client_ip.clone(),
            timestamp: now,
        };
        let _ = rupal_logger::DbLog::new(std::sync::Arc::clone(conn))
            .log(rupal_logger::RfcLogLevel::Notice, log, &vars, &meta)
            .await;
        Ok(())
    })
}

inventory::submit! {
    rupal_module_system::batch::BatchKind {
        kind: BATCH_KIND,
        process: batch_process,
        finished: None,
    }
}
