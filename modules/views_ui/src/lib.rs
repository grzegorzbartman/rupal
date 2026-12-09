//! Rupal port of the Drupal core module `views_ui` (`docs/guides/modules/views_ui.md`):
//!
//! - [`listing`][]: `ViewListBuilder` (`entity.view.collection`,
//!   `/admin/structure/views`) and the `views_ui_views_listing_table`
//!   preprocess.
//! - [`operations`][]: `ViewsUIController::ajaxOperation()` (enable and
//!   disable with a CSRF token), the delete form (`EntityDeleteForm`) and
//!   `ViewDuplicateForm`.
//! - [`wizard`][]: `ViewAddForm` (`views_ui.add`) with the `node` wizard
//!   (`WizardPluginBase` + `Node`): the view config it saves.
//! - [`save`][]: `View::save()` on the cached config storage: schema
//!   cast and key order (`Config::save()`), cache tags.

rupal_hook::module!("views_ui");

pub mod cache_metadata;
mod data;
pub mod dependency_removal;
pub mod display_form;
pub mod display_ops;
pub mod edit;
pub mod form_base;
pub mod form_tpl;
pub mod handler_extra;
pub mod handler_forms;
pub mod handler_options;
pub mod help;
pub mod listing;
pub mod operations;
pub mod preview;
pub mod rearrange_filter;
pub mod reports;
pub mod save;
pub mod sections;
pub mod settings;
pub mod summary;
pub mod ui;
pub mod view_forms;
pub mod wizard;

use rupal_page::PageError;
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "views_ui";

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

pub(crate) fn needs_request() -> PageError {
    PageError::NotImplemented("views_ui pages need the request".into())
}

pub(crate) fn route_url(
    route: &str,
    params: &[(&str, &str)],
    query: &[(&str, &str)],
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    let mut options = PhpArray::new();
    if !query.is_empty() {
        let mut q = PhpArray::new();
        for (k, v) in query {
            q.insert(*k, Value::str(v));
        }
        options.insert("query", Value::Array(q));
    }
    rupal_routing::Url::from_route(route, p, options)
}

/// Reads all `views.view.*` config objects (cached storage), in
/// config name order (`loadMultiple()`).
pub(crate) async fn load_views(
    conn: &rupal_database::Connection,
) -> Result<Vec<PhpArray>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut out = Vec::new();
    for name in storage.list_all("", "views.view.").await.map_err(setup)? {
        if let Some(Value::Array(d)) = storage.read("", &name).await.map_err(setup)? {
            out.push(d);
        }
    }
    Ok(out)
}

/// Reads one view config object.
pub(crate) async fn load_view(
    conn: &rupal_database::Connection,
    id: &str,
) -> Result<Option<PhpArray>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    match storage
        .read("", &format!("views.view.{id}"))
        .await
        .map_err(setup)?
    {
        Some(Value::Array(d)) => Ok(Some(d)),
        _ => Ok(None),
    }
}

/// The form context of a views_ui form, with `Views::getView` as the
/// machine name `exists` callback (the IDs of the existing views).
pub(crate) async fn form_context(
    ctx: &rupal_page::PageContext,
    request: &rupal_page::ControllerRequest,
) -> Result<rupal_form::FormContext, PageError> {
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let existing: Vec<String> = load_views(&request.services.conn)
        .await?
        .iter()
        .map(|v| rupal_form::php::str_of(v, "id"))
        .collect();
    let mut callbacks = (*fctx.callbacks).clone();
    for name in [
        "\\Drupal\\views\\Views::getView",
        "Drupal\\views\\Views::getView",
    ] {
        let existing = existing.clone();
        callbacks.exists(name, move |v| existing.iter().any(|e| e == v));
    }
    callbacks.process(
        handler_options::argument::PROCESS_CONTAINER_RADIOS,
        |el, _state, build| {
            Ok(handler_options::argument::process_container_radios(
                el, build,
            ))
        },
    );
    fctx.callbacks = std::sync::Arc::new(callbacks);
    Ok(fctx)
}

/// The `{view}` route parameter.
pub(crate) fn view_param(ctx: &rupal_page::PageContext) -> Result<String, PageError> {
    ctx.request
        .raw_parameter("view")
        .map(str::to_owned)
        .ok_or_else(|| setup("no view parameter"))
}
