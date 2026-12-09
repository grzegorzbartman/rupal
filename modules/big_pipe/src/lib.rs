//! Rupal port of the Drupal core module `big_pipe`.
//!
//! - [`page_attachments()`]: `BigPipeHooks::pageAttachments()` (the
//!   `session.exists` and `cookies:big_pipe_nojs` contexts, the no-JS
//!   detection `<noscript>` refresh and the cookie reset script).
//!
//! The placeholder strategy is `rupal_render::placeholder::BigPipeStrategy`;
//! the strategy chain and the embedded AJAX responses are in
//! `rupal_page::big_pipe`; the streamed body is in rupal-http.

rupal_hook::module!("big_pipe");

pub mod help;

use rupal_page::hooks::{PageAttachments, PageAttachmentsArgs};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::placeholder::NOJS_COOKIE;

/// `NoBigPipeRouteAlterSubscriber`: the batch page and the module list
/// (its status messages after an install) are never streamed.
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    for (name, route) in args.collection.iter_mut() {
        if matches!(
            name.as_str(),
            "system.batch_page.html" | "system.modules_list"
        ) {
            route.set_option("_no_big_pipe", Value::Bool(true));
        }
    }
}

/// `BigPipeHooks::pageAttachments()`.
#[rupal_hook::hook(PageAttachments)]
pub fn page_attachments(args: &mut PageAttachmentsArgs<'_>) {
    let request = args.ctx.request.big_pipe;
    if request.no_big_pipe_route {
        return;
    }
    for context in [
        "session.exists".to_owned(),
        format!("cookies:{NOJS_COOKIE}"),
    ] {
        if !args.cache_contexts.contains(&context) {
            args.cache_contexts.push(context);
        }
    }
    if !request.has_session {
        return;
    }
    let mut element = PhpArray::new();
    let key = if request.nojs_cookie {
        element.insert("#tag", Value::str("script"));
        element.insert(
            "#value",
            Value::str(&format!(
                "document.cookie = \"{NOJS_COOKIE}=1; path=/; expires=Thu, 01 Jan 1970 00:00:00 GMT\""
            )),
        );
        "big_pipe_detect_js"
    } else {
        // Url::fromRoute('big_pipe.nojs', [], ['query' => destination]).
        let mut query = PhpArray::new();
        query.insert("destination", Value::str(&args.ctx.request.destination));
        let language = &args.ctx.request.language;
        let url = format!(
            "{}?{}",
            language.path_in_language("/big_pipe/no-js", &language.url),
            rupal_component::url_helper::build_query(&query)
        );
        element.insert("#tag", Value::str("meta"));
        element.insert("#noscript", Value::Bool(true));
        let mut attributes = PhpArray::new();
        attributes.insert("http-equiv", Value::str("Refresh"));
        attributes.insert("content", Value::str(&format!("0; URL={url}")));
        element.insert("#attributes", Value::Array(attributes));
        "big_pipe_detect_nojs"
    };
    let mut item = PhpArray::new();
    item.push(Value::Array(element));
    item.push(Value::str(key));
    args.push("html_head", Value::Array(item));
}

// Update registrations of the module.
mod updates;
