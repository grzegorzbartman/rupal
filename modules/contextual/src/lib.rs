//! Rupal port of the Drupal core module `contextual`.
//!
//! - [`page_attachments()`]: `ContextualHooks::pageAttachments()`: the
//!   `contextual/drupal.contextual-links` library (and so its
//!   `drupalSettings.contextual`) for users with `access contextual links`.
//! - [`render_setup()`]: `ContextualThemeHooks::preprocess()` (the
//!   `contextual-region` class and the placeholder in `title_suffix` of
//!   elements with `#contextual_links`), the `contextual_links_placeholder`
//!   element (`ContextualLinksPlaceholder::preRenderPlaceholder()`).
//!
//! - [`render`]: `ContextualController::render()` (`contextual.render`, the
//!   links that the client loads).

rupal_hook::module!("contextual");

pub mod render;

use std::sync::Arc;

use rupal_page::PageContext;
use rupal_page::hooks::{PageAttachments, PageAttachmentsArgs, RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::values::{attribute_array, attribute_value};

/// The `#pre_render` callback of `contextual_links_placeholder`.
pub const PRE_RENDER_PLACEHOLDER: &str =
    "Drupal\\contextual\\Element\\ContextualLinksPlaceholder::preRenderPlaceholder";

/// `ContextualHooks::pageAttachments()`.
#[rupal_hook::hook(PageAttachments)]
pub fn page_attachments(args: &mut PageAttachmentsArgs<'_>) {
    if !args.ctx.account.has_permission("access contextual links") {
        return;
    }
    args.library("contextual/drupal.contextual-links");
}

/// `ContextualLinksSerializer::linksToId()`: `langcode` is the URL
/// language (`getCurrentLanguage(TYPE_URL)`).
pub fn links_to_id(links: &PhpArray, langcode: &str) -> String {
    let mut ids = Vec::new();
    for (group, args) in links.iter() {
        let group = String::from_utf8_lossy(&group.to_php_string()).into_owned();
        let args = args.as_array().cloned().unwrap_or_default();
        let params = match args.get("route_parameters") {
            Some(Value::Array(p)) => p.clone(),
            _ => PhpArray::new(),
        };
        let mut metadata = match args.get("metadata") {
            Some(Value::Array(m)) => m.clone(),
            _ => PhpArray::new(),
        };
        if !metadata.contains_key("langcode") {
            metadata.insert("langcode", Value::str(langcode));
        }
        ids.push(format!(
            "{group}:{}:{}",
            rupal_component::url_helper::build_query(&params),
            rupal_component::url_helper::build_query(&metadata)
        ));
    }
    ids.join("|")
}

fn push_list(a: &mut PhpArray, key: &str, value: Value) {
    let mut list = match a.get(key) {
        Some(Value::Array(l)) => l.clone(),
        _ => PhpArray::new(),
    };
    if !list.iter().any(|(_, v)| *v == value) {
        list.push(value);
    }
    a.insert(key, Value::Array(list));
}

/// `ContextualThemeHooks::preprocess()` for render element hooks.
fn preprocess(v: &mut PhpArray, hook: &str, can_access: bool, langcode: &str) {
    // The user module's preprocessUser() adds the class to `user`.
    if hook == "user" {
        return;
    }
    // The hook's render element: `elements` (block, node, ...) or
    // `element` (`container`: the views page wrapper).
    let key = if v.contains_key("elements") {
        "elements"
    } else {
        "element"
    };
    let links = match v.get(key).and_then(Value::as_array) {
        Some(el) => match el.get("#contextual_links") {
            Some(Value::Array(l)) if !l.is_empty() => l.clone(),
            _ => return,
        },
        None => return,
    };
    let mut cache = match v.get("#cache") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    push_list(&mut cache, "contexts", Value::str("user.permissions"));
    v.insert("#cache", Value::Array(cache));
    if !can_access {
        return;
    }
    let mut attrs = v
        .get("attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    let mut classes = match attrs.get("class") {
        Some(Value::Array(c)) => c.clone(),
        Some(Value::String(s)) => {
            let mut c = PhpArray::new();
            c.push(Value::String(s.clone()));
            c
        }
        _ => PhpArray::new(),
    };
    classes.push(Value::str("contextual-region"));
    attrs.insert("class", Value::Array(classes));
    v.insert("attributes", attribute_value(attrs));
    let mut suffix = match v.get("title_suffix") {
        Some(Value::Array(s)) => s.clone(),
        _ => PhpArray::new(),
    };
    let mut placeholder = PhpArray::new();
    placeholder.insert("#type", Value::str("contextual_links_placeholder"));
    placeholder.insert("#id", Value::str(&links_to_id(&links, langcode)));
    suffix.insert("contextual_links", Value::Array(placeholder));
    v.insert("title_suffix", Value::Array(suffix));
}

/// The markup of `ContextualLinksPlaceholder::preRenderPlaceholder()`.
pub fn placeholder_markup(id: &str, hash_salt: &str, private_key: &str) -> String {
    let token = rupal_component::crypt::hmac_base64(
        id.as_bytes(),
        format!("{hash_salt}{private_key}").as_bytes(),
    );
    format!(
        "<div data-contextual-id=\"{}\" data-contextual-token=\"{}\" data-drupal-ajax-container=\"\"></div>",
        rupal_component::html::escape(id),
        rupal_component::html::escape(&token)
    )
}

/// Registers the preprocess callback, the element type and its pre-render.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    if !ctx.module_exists("contextual") {
        return;
    }
    let can_access = ctx.account.has_permission("access contextual links");
    let langcode = ctx.request.language.url.clone();
    args.preprocess
        .register("contextual_preprocess", move |v, p| {
            preprocess(v, p.hook, can_access, &langcode)
        });
    let mut info = PhpArray::new();
    let mut pre = PhpArray::new();
    pre.push(Value::str(PRE_RENDER_PLACEHOLDER));
    info.insert("#pre_render", Value::Array(pre));
    info.insert("#id", Value::Null);
    args.element_info
        .register("contextual_links_placeholder", info);
    let c = Arc::clone(&ctx);
    args.callbacks
        .pre_render(PRE_RENDER_PLACEHOLDER, move |mut el, _| {
            let id = el
                .get_prop("#id")
                .map(|v| rupal_page::context::php_text(&v))
                .unwrap_or_default();
            el.markup = Some(rupal_render::markup::RenderString::markup(
                placeholder_markup(&id, &c.config.hash_salt, &c.config.private_key),
            ));
            let mut attached = el.attached.take().unwrap_or_default();
            let mut settings = match attached.get("drupalSettings") {
                Some(Value::Array(s)) => s.clone(),
                _ => PhpArray::new(),
            };
            let mut contextual = PhpArray::new();
            contextual.insert("theme", Value::str(&c.theme));
            settings.insert("contextual", Value::Array(contextual));
            attached.insert("drupalSettings", Value::Array(settings));
            el.attached = Some(attached);
            let cache = el.cache_mut();
            let contexts = cache.contexts.get_or_insert_with(Vec::new);
            if !contexts.iter().any(|x| x == "theme") {
                contexts.push("theme".into());
            }
            Ok(el)
        });
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_id_adds_the_langcode() {
        let mut params = PhpArray::new();
        params.insert("node", Value::Int(1));
        let mut meta = PhpArray::new();
        meta.insert("changed", Value::str("1796183123"));
        let mut node = PhpArray::new();
        node.insert("route_parameters", Value::Array(params));
        node.insert("metadata", Value::Array(meta));
        let mut links = PhpArray::new();
        links.insert("node", Value::Array(node));
        assert_eq!(
            links_to_id(&links, "en"),
            "node:node=1:changed=1796183123&langcode=en"
        );
    }
}
