//! The batch pages without JavaScript (`system.batch_page.html`, `/batch`) for Rupal's batches: the configuration import of the
//! config module. `BatchController::batchPage()` with `op=start` (the
//! progress page with the init message), `op=do_nojs` (the sync steps for
//! up to one second, then the progress page again) and `op=finished` (the
//! finish callback's messages, then the redirect to the form's page), each
//! page refreshing itself with a `<meta http-equiv="Refresh">` like PHP's
//! no-JS batch.
//!
//! Other modules start their batches with [`start`] and register the work
//! of a batch kind with a [`BatchKind`] (the user module's account
//! cancellation): the whole work runs in
//! the first `op=do_nojs` request, the finish callback in `op=finished`.
//!
//! A batch is a Rust-format row of `key_value_expire` (collection
//! `rupal.batch`): PHP never reads it; PHP's own
//! `batch` table is not used. Like PHP's `batch.token` column, the row keeps
//! the CSRF token of the batch ID (`CsrfTokenGenerator::get($id)`), so only
//! the session that started a batch can load it (`BatchStorage::load()`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rupal_form::php::t;
use rupal_installer::config_importer::{ConfigImporter, ImportError, LOCK_NAME, Step, StorageData};
use rupal_keyvalue::{KeyValueStore, KeyValueStoreExpirable};
use rupal_page::admin_list::{self, arr};
use rupal_page::controller::{ControllerRequest, ControllerResponse, RequestServices};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Value as Json, json};

const COLLECTION: &str = "rupal.batch";

/// How long a batch is kept (PHP's batch table is cleaned after 10 days).
pub(crate) const EXPIRE: i64 = 864_000;

/// What a configuration import batch imports.
#[derive(Debug, Clone)]
pub struct ImportJob {
    /// The object of a single import (name, data).
    pub single: Option<(String, Value)>,
    /// The sync directory (`ConfigSync`).
    pub sync: bool,
    /// The route of the page the batch returns to.
    pub redirect: String,
}

/// The future of a [`BatchKind`] callback.
pub type BatchFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), PageError>> + Send + 'a>>;

/// A batch callback: the page, the request and the batch's `data`.
pub type BatchCallback =
    for<'a> fn(&'a PageContext, &'a ControllerRequest, &'a Json) -> BatchFuture<'a>;

/// The operations and the finish callback of a module's batch kind
/// (`batch_set()` sets whose operations Rupal runs in one `do_nojs`
/// request).
#[derive(Debug)]
pub struct BatchKind {
    /// The `kind` given to [`start`].
    pub kind: &'static str,
    /// The operations of all sets.
    pub process: BatchCallback,
    /// The finish callbacks (`_batch_finished()`), before the redirect.
    pub finished: Option<BatchCallback>,
}

inventory::collect!(BatchKind);

/// A batch of another module: what [`start`] stores.
#[derive(Debug, Clone)]
pub struct BatchJob {
    /// The registered [`BatchKind::kind`].
    pub kind: &'static str,
    /// The title of the first set (`BatchBuilder::setTitle()`), translated.
    pub title: String,
    /// The init message of the first set (`Initializing.` by default).
    pub init_message: String,
    /// The data the callbacks read.
    pub data: Json,
    /// The route the finished page redirects to (the form's redirect,
    /// `batch_process($redirect)`).
    pub redirect: String,
    /// The parameters of the redirect route.
    pub redirect_parameters: Vec<(String, String)>,
}

/// `batch_set()` + `batch_process()` of a module's batch: stores the batch
/// (bound to the session like [`start_import`]) and returns the URL of the
/// batch page (`/batch?id=N&op=start`).
///
/// # Errors
///
/// A database error.
pub async fn start(
    services: &RequestServices,
    job: BatchJob,
) -> Result<rupal_routing::Url, PageError> {
    let db = |e: rupal_keyvalue::Error| PageError::Setup(e.to_string());
    let params: serde_json::Map<String, Json> = job
        .redirect_parameters
        .iter()
        .map(|(k, v)| (k.clone(), json!(v)))
        .collect();
    let batch = json!({
        "kind": job.kind,
        "title": job.title,
        "init": job.init_message,
        "data": job.data,
        "steps": ["process"],
        "current": 0,
        "errors": [],
        "message": "",
        "redirect": job.redirect,
        "redirect_parameters": params,
    });
    create(services, batch).await.map_err(db)
}

fn kind_of(batch: &Json) -> Option<&'static BatchKind> {
    let kind = batch["kind"].as_str()?;
    inventory::iter::<BatchKind>
        .into_iter()
        .find(|k| k.kind == kind)
}

pub(crate) fn store(services: &RequestServices) -> rupal_keyvalue::DatabaseStorageExpirable {
    rupal_keyvalue::DatabaseStorageExpirable::new(
        Arc::clone(&services.conn),
        COLLECTION,
        Arc::clone(&services.time),
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len())
        .step_by(2)
        .map(|i| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect()
}

/// The importer of a batch: the sync directory, or the active
/// configuration with the single object replaced.
async fn importer_of(
    services: &RequestServices,
    root: &Path,
    batch: &Json,
) -> Result<ConfigImporter, ImportError> {
    let source = if batch["sync"].as_bool() == Some(true) {
        let dir: PathBuf = crate::config_import::sync_directory(services, root)
            .ok_or_else(|| ImportError::NotPorted("an import without a sync directory".into()))?;
        StorageData::files(&rupal_config::FileStorage::new(dir))?
    } else {
        let mut source = StorageData::active(&services.conn).await?;
        let name = batch["single_name"].as_str().unwrap_or_default();
        let data = unhex(batch["single_data"].as_str().unwrap_or_default())
            .and_then(|b| rupal_php_compat::unserialize(&b).ok())
            .unwrap_or(Value::Null);
        source.replace(name, data);
        source
    };
    ConfigImporter::new(&services.conn, source).await
}

/// `ConfigImporter::initialize()` and `batch_set()`: validates, takes the
/// `config_importer` lock and stores the batch. `Ok(None)` when the import
/// cannot start (validation errors, in [`ConfigImporter::errors`], or the
/// lock is taken); else the URL of the batch page.
///
/// # Errors
///
/// [`ImportError::NotPorted`] for a change Rupal cannot import; a database
/// error.
pub async fn start_import(
    services: &RequestServices,
    _root: &Path,
    importer: &mut ConfigImporter,
    job: ImportJob,
) -> Result<Option<rupal_routing::Url>, ImportError> {
    if !importer.validate(&services.conn, false).await? {
        return Ok(None);
    }
    let lock = rupal_keyvalue::DatabaseLockBackend::persistent(
        Arc::clone(&services.conn),
        Arc::clone(&services.time),
    );
    let db = |e: rupal_keyvalue::Error| {
        ImportError::Install(rupal_installer::InstallError::Data(e.to_string()))
    };
    if !lock.acquire(LOCK_NAME, 30.0).await.map_err(db)? {
        return Ok(None);
    }
    let steps: Vec<&str> = importer.steps().iter().map(|s| s.name()).collect();
    let (single_name, single_data) = match &job.single {
        Some((n, d)) => (n.clone(), hex(&rupal_php_compat::serialize(d))),
        None => (String::new(), String::new()),
    };
    let batch = json!({
        "kind": "config_import",
        "sync": job.sync,
        "single_name": single_name,
        "single_data": single_data,
        "steps": steps,
        "current": 0,
        "errors": [],
        "message": "",
        "redirect": job.redirect,
    });
    create(services, batch).await.map(Some).map_err(db)
}

/// `BatchStorage::create()`: stores `batch` (an object) under the next
/// batch ID with the user and the CSRF token of the ID; returns the URL of
/// the batch page.
///
/// # Errors
///
/// A database error.
pub async fn create(
    services: &RequestServices,
    mut batch: Json,
) -> Result<rupal_routing::Url, rupal_keyvalue::Error> {
    let kv = store(services);
    let id = kv
        .get("next_id")
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        + 1;
    kv.set("next_id", &json!(id)).await?;
    // BatchStorage::create(): the `token` column is
    // `\Drupal::csrfToken()->get($batch['id'])`, which ties the batch to
    // this session (security follow-up S-15).
    let token = services
        .csrf
        .get(services.session.as_ref(), &id.to_string())
        .await?;
    batch["uid"] = json!(services.session.uid());
    batch["token"] = json!(token);
    kv.set_with_expire(&id.to_string(), &batch, EXPIRE).await?;
    let mut query = PhpArray::new();
    query.insert("id", Value::Int(id));
    query.insert("op", Value::str("start"));
    let mut options = PhpArray::new();
    options.insert("query", Value::Array(query));
    Ok(rupal_routing::Url::from_route(
        "system.batch_page.html",
        PhpArray::new(),
        options,
    ))
}

/// The batch's texts (`BatchBuilder` of the two forms).
fn texts(batch: &Json) -> (Value, Value, &'static str) {
    if let (Some(title), Some(init)) = (batch["title"].as_str(), batch["init"].as_str()) {
        return (
            Value::str(title),
            Value::str(init),
            "Completed @current of @total.",
        );
    }
    if batch["sync"].as_bool() == Some(true) {
        (
            t("Synchronizing configuration", &[]),
            t("Starting configuration synchronization.", &[]),
            "Completed step @current of @total.",
        )
    } else {
        (
            t("Importing configuration", &[]),
            t("Starting configuration import.", &[]),
            "Completed @current step of @total.",
        )
    }
}

/// The progress page of a batch with its own texts: the title, the
/// message under the bar and the percentage; it refreshes to `next_op`.
///
/// # Errors
///
/// A render array error.
pub fn progress(
    ctx: &PageContext,
    id: &str,
    next_op: &str,
    title: Value,
    message: Value,
    percent: i64,
) -> Result<ControllerResponse, PageError> {
    let url = format!(
        "{}?id={id}&op={next_op}",
        ctx.request
            .language
            .path_in_language("/batch", &ctx.request.language.url)
    );
    let mut attributes = PhpArray::new();
    attributes.insert("http-equiv", Value::str("Refresh"));
    attributes.insert("content", Value::str(&format!("0; URL={url}")));
    let meta = arr(&[
        ("#tag", Value::str("meta")),
        ("#attributes", Value::Array(attributes)),
    ]);
    let mut head_item = PhpArray::new();
    head_item.push(Value::Array(meta));
    head_item.push(Value::str("batch_progress_meta_refresh"));
    let mut head = PhpArray::new();
    head.push(Value::Array(head_item));
    let mut build = arr(&[
        ("#title", title),
        (
            "#attached",
            Value::Array(arr(&[("html_head", Value::Array(head))])),
        ),
        ("#cache", Value::Array(arr(&[("max-age", Value::Int(0))]))),
    ]);
    build.insert(
        "progress",
        Value::Array(arr(&[
            ("#theme", Value::str("progress_bar")),
            ("#percent", Value::Int(percent)),
            ("#message", Value::Array(arr(&[("#markup", message)]))),
            ("#label", Value::str("")),
        ])),
    );
    admin_list::page(&build)
}

/// The progress page (`_batch_progress_page()` without JavaScript).
fn progress_page(
    ctx: &PageContext,
    id: &str,
    batch: &Json,
    next_op: &str,
    label: Value,
) -> Result<ControllerResponse, PageError> {
    let (title, init, progress) = texts(batch);
    let total = batch["steps"].as_array().map_or(0, Vec::len);
    let current = usize::try_from(batch["current"].as_u64().unwrap_or(0)).unwrap_or(0);
    let percent = (current * 100).checked_div(total).unwrap_or(100);
    let message = if current == 0 {
        init
    } else if progress == "Completed @current of @total." {
        t(
            "Completed @current of @total.",
            &[
                ("@current", Value::Int(i64::try_from(current).unwrap_or(0))),
                ("@total", Value::Int(i64::try_from(total).unwrap_or(0))),
            ],
        )
    } else if progress.starts_with("Completed step") {
        t(
            "Completed step @current of @total.",
            &[
                ("@current", Value::Int(i64::try_from(current).unwrap_or(0))),
                ("@total", Value::Int(i64::try_from(total).unwrap_or(0))),
            ],
        )
    } else {
        t(
            "Completed @current step of @total.",
            &[
                ("@current", Value::Int(i64::try_from(current).unwrap_or(0))),
                ("@total", Value::Int(i64::try_from(total).unwrap_or(0))),
            ],
        )
    };
    let url = format!(
        "{}?id={id}&op={next_op}",
        ctx.request
            .language
            .path_in_language("/batch", &ctx.request.language.url)
    );
    let mut attributes = PhpArray::new();
    attributes.insert("http-equiv", Value::str("Refresh"));
    attributes.insert("content", Value::str(&format!("0; URL={url}")));
    let meta = arr(&[
        ("#tag", Value::str("meta")),
        ("#attributes", Value::Array(attributes)),
    ]);
    let mut head_item = PhpArray::new();
    head_item.push(Value::Array(meta));
    head_item.push(Value::str("batch_progress_meta_refresh"));
    let mut head = PhpArray::new();
    head.push(Value::Array(head_item));
    let mut build = arr(&[
        ("#title", title),
        (
            "#attached",
            Value::Array(arr(&[("html_head", Value::Array(head))])),
        ),
        ("#cache", Value::Array(arr(&[("max-age", Value::Int(0))]))),
    ]);
    build.insert(
        "progress",
        Value::Array(arr(&[
            ("#theme", Value::str("progress_bar")),
            ("#percent", Value::Int(i64::try_from(percent).unwrap_or(0))),
            ("#message", Value::Array(arr(&[("#markup", message)]))),
            ("#label", label),
        ])),
    );
    admin_list::page(&build)
}

/// A 303 to the absolute URL of `route` (the end of a batch).
///
/// # Errors
///
/// The route cannot be generated.
pub fn redirect(
    ctx: &PageContext,
    request: &ControllerRequest,
    route: &str,
) -> Result<ControllerResponse, PageError> {
    redirect_with(ctx, request, route, PhpArray::new())
}

fn redirect_with(
    ctx: &PageContext,
    request: &ControllerRequest,
    route: &str,
    parameters: PhpArray,
) -> Result<ControllerResponse, PageError> {
    let mut options = PhpArray::new();
    options.insert("absolute", Value::Bool(true));
    let url = rupal_routing::Url::from_route(route, parameters, options);
    // The URL language's outbound path processors: the redirect keeps the
    // language prefix (`/en/admin/...` on a site with URL prefixes).
    let location = rupal_routing::UrlGenerator::new(
        &request.services.routes,
        ctx.request
            .language
            .url_context(rupal_page::form::http_host(ctx)),
    )
    .to_string(&url)
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("batch redirect: {e}")))?;
    Ok(ControllerResponse::Redirect {
        status: 303,
        location,
    })
}

async fn batch_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let services = &request.services;
    let setup = |e: String| PageError::Setup(e);
    let id = admin_list::text(request.query.get("id"));
    let op = admin_list::text(request.query.get("op"));
    let kv = store(services);
    let batch = if id.is_empty() {
        None
    } else {
        kv.get(&id).await.map_err(|e| setup(e.to_string()))?
    };
    // BatchStorage::load(): `WHERE bid = :bid AND token = :token` with the
    // CSRF token of the ID in this session; a batch of another session
    // (also of the same user) is no batch (security follow-up S-15).
    let batch = match batch {
        Some(batch) => {
            let token = batch["token"].as_str().unwrap_or_default();
            let valid = !token.is_empty()
                && services
                    .csrf
                    .validate(services.session.as_ref(), token, &id)
                    .await
                    .map_err(|e| setup(e.to_string()))?;
            (valid && batch["uid"].as_u64() == Some(services.session.uid())).then_some(batch)
        }
        None => None,
    };
    let messenger = rupal_page::form::form_context(ctx, request).messenger;
    let Some(mut batch) = batch else {
        // _batch_page(): no batch.
        messenger.add_message(t("No active batch.", &[]), "error");
        return redirect(ctx, request, "<front>");
    };
    if batch["kind"].as_str() == Some(crate::entity_uninstall::BATCH_KIND) {
        return crate::entity_uninstall::batch_step(
            ctx,
            request,
            &id,
            batch,
            &op,
            messenger.as_ref(),
        )
        .await;
    }
    if batch["kind"].as_str() != Some("config_import") {
        let kind = kind_of(&batch).ok_or_else(|| {
            PageError::NotImplemented(format!(
                "the batch kind {}",
                batch["kind"].as_str().unwrap_or_default()
            ))
        })?;
        return match op.as_str() {
            "start" | "" => progress_page(ctx, &id, &batch, "do_nojs", Value::str("")),
            "do_nojs" => {
                if batch["current"].as_u64() == Some(0) {
                    (kind.process)(ctx, request, &batch["data"]).await?;
                    batch["current"] = json!(1);
                    kv.set_with_expire(&id, &batch, EXPIRE)
                        .await
                        .map_err(|e| setup(e.to_string()))?;
                }
                progress_page(ctx, &id, &batch, "finished", Value::str(""))
            }
            "finished" => {
                if let Some(finished) = kind.finished {
                    finished(ctx, request, &batch["data"]).await?;
                }
                kv.delete(&id).await.map_err(|e| setup(e.to_string()))?;
                let route = batch["redirect"].as_str().unwrap_or("<front>").to_owned();
                let mut params = PhpArray::new();
                if let Some(p) = batch["redirect_parameters"].as_object() {
                    for (k, v) in p {
                        params.insert(k.as_str(), Value::str(v.as_str().unwrap_or_default()));
                    }
                }
                redirect_with(ctx, request, &route, params)
            }
            _ => Err(PageError::NotFound),
        };
    }
    match op.as_str() {
        "start" | "" => progress_page(ctx, &id, &batch, "do_nojs", Value::str("")),
        "do_nojs" => {
            let steps: Vec<Step> = batch["steps"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().and_then(Step::from_name))
                        .collect()
                })
                .unwrap_or_default();
            let mut current = usize::try_from(batch["current"].as_u64().unwrap_or(0)).unwrap_or(0);
            let started = std::time::Instant::now();
            let mut label = Value::str("");
            let root = crate::config_import::app_root(ctx);
            let opts = rupal_installer::module_installer::ModuleOptions::new();
            let mut changed = false;
            while current < steps.len() && started.elapsed() < std::time::Duration::from_secs(1) {
                let mut importer = importer_of(services, &root, &batch)
                    .await
                    .map_err(page_error)?;
                importer.prepare();
                let step = steps[current];
                importer
                    .run_step(&services.conn, &opts, step)
                    .await
                    .map_err(page_error)?;
                if step == Step::Finish {
                    let lock = rupal_keyvalue::DatabaseLockBackend::persistent(
                        Arc::clone(&services.conn),
                        Arc::clone(&services.time),
                    );
                    lock.release(LOCK_NAME)
                        .await
                        .map_err(|e| setup(e.to_string()))?;
                }
                if matches!(step, Step::ProcessExtensions | Step::ProcessConfigurations) {
                    changed = true;
                }
                // ConfigImporterBatch::process(): the step's errors before
                // the earlier ones.
                let mut errors: Vec<Json> = importer
                    .errors()
                    .iter()
                    .map(|m| json!(rupal_form::php::to_str(&crate::config_import::message(m))))
                    .collect();
                if let Some(earlier) = batch["errors"].as_array() {
                    errors.extend(earlier.iter().cloned());
                }
                batch["errors"] = Json::Array(errors);
                label = match step {
                    Step::Finish => t("Finalizing configuration synchronization.", &[]),
                    _ => Value::str(""),
                };
                current += 1;
                batch["current"] = json!(current);
            }
            kv.set_with_expire(&id, &batch, EXPIRE)
                .await
                .map_err(|e| setup(e.to_string()))?;
            if changed && let Some(reload) = &services.site_reload {
                // The next request sees the new routes, hooks and themes.
                reload().await;
            }
            let next = if current >= steps.len() {
                "finished"
            } else {
                "do_nojs"
            };
            progress_page(ctx, &id, &batch, next, label)
        }
        "finished" => {
            // ConfigImporterBatch::finish().
            let errors: Vec<String> = batch["errors"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if errors.is_empty() {
                messenger.add_message(
                    t("The configuration was imported successfully.", &[]),
                    "status",
                );
            } else {
                for e in &errors {
                    messenger.add_message(rupal_render::markup::markup_value(e), "error");
                }
                messenger.add_message(
                    t("The configuration was imported with errors.", &[]),
                    "warning",
                );
            }
            kv.delete(&id).await.map_err(|e| setup(e.to_string()))?;
            let route = batch["redirect"].as_str().unwrap_or("<front>").to_owned();
            batch["redirect"] = Json::Null;
            redirect(ctx, request, &route)
        }
        _ => Err(PageError::NotFound),
    }
}

fn page_error(e: ImportError) -> PageError {
    match e {
        ImportError::NotPorted(what) => PageError::NotImplemented(what),
        ImportError::Install(e) => PageError::Setup(e.to_string()),
    }
}

rupal_page::request_controller!(
    /// `BatchController::batchPage` (`system.batch_page.html`).
    BatchController,
    "Drupal\\system\\Controller\\BatchController.batchPage",
    |ctx, request| { batch_page(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let b = rupal_php_compat::serialize(&Value::str("a:b"));
        assert_eq!(unhex(&hex(&b)), Some(b));
    }
}
