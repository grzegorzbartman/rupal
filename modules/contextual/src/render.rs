//! `ContextualController::render()` (route `contextual.render`,
//! `/contextual/render`, `access contextual links`): the contextual links of the posted `ids[]` as JSON
//! `{"<id>": "<ul class=\"contextual-links\">...</ul>"}`, after the check of
//! each `tokens[]` (`Crypt::hmacBase64($id, $hash_salt . $private_key)`).
//! Without `ids[]`, without `tokens[]` or with a wrong token: PHP's 400
//! with its message as plain text.
//!
//! An ID is `ContextualLinksSerializer::linksToId()`'s
//! `group:route_parameters:metadata|...`; each group lists the declared
//! contextual links of the enabled modules (`ContextualLinkManager::
//! getContextualLinksArrayByGroup()`) whose route the user may open, as
//! `links__contextual` prints them: `<li class="<Html::getClass(plugin
//! ID)>"><a href="...">Title</a></li>`. The client adds the destination.
//! Contextual link derivers and `hook_contextual_links_alter()` are not
//! ported; of `hook_contextual_links_view_alter()` views_ui's "Edit view"
//! display link is. The `_entity_access` of the links' routes is computed
//! by rupal-http for the posted IDs before this controller runs. A Rupal theme does not print contextual links; the route serves
//! sites on Drupal themes.

use std::sync::Arc;

use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `ContextualLinksSerializer::idToLinks()`: (group, route parameters,
/// metadata) of each part of an ID.
#[must_use]
pub fn id_to_links(id: &str) -> Vec<(String, PhpArray, PhpArray)> {
    let mut out = Vec::new();
    for part in id.split('|') {
        let mut pieces = part.splitn(3, ':');
        let group = pieces.next().unwrap_or_default().to_owned();
        let params = rupal_component::php::parse_str(pieces.next().unwrap_or_default().as_bytes());
        let metadata =
            rupal_component::php::parse_str(pieces.next().unwrap_or_default().as_bytes());
        out.push((group, params, metadata));
    }
    out
}

/// PHP `hash_equals()`: a comparison in constant time for equal lengths.
fn hash_equals(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn bad_request(message: &str) -> ControllerResponse {
    ControllerResponse::Binary {
        status: 400,
        headers: vec![("content-type".into(), "text/plain; charset=utf-8".into())],
        body: message.as_bytes().to_vec(),
    }
}

/// The contextual links of `group` (provider, plugin ID, definition) of the
/// enabled modules, in discovery order.
fn group_links(modules: &[String], group: &str) -> Vec<(String, PhpArray)> {
    let extensions: Vec<rupal_menu::links::Extension> = modules
        .iter()
        .map(|m| rupal_menu::links::Extension::declared(m))
        .collect();
    rupal_menu::links::declared_definitions(&extensions, rupal_menu::links::LinkKind::Contextual)
        .into_iter()
        .filter(|(_, _, def)| def.get("group").and_then(Value::as_str) == Some(group))
        .map(|(_, id, def)| (id, def))
        .collect()
}

/// The markup of one contextual links element (`''` without links).
fn render_links(
    ctx: &PageContext,
    request: &ControllerRequest,
    id: &str,
) -> Result<String, PageError> {
    let menu = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu access".into()))?;
    let generator = rupal_routing::UrlGenerator::new(
        &request.services.routes,
        rupal_routing::UrlContext::root("http", rupal_page::form::http_host(ctx)),
    );
    let mut items = String::new();
    let mut seen: Vec<String> = Vec::new();
    for (group, params, metadata) in id_to_links(id) {
        for (plugin_id, def) in group_links(&ctx.modules, &group) {
            // `$items += ...`: the first group's link wins.
            if seen.contains(&plugin_id) {
                continue;
            }
            let route = def
                .get("route_name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let allowed = menu
                .access
                .check_named_route(&route, &params)
                .unwrap_or(false);
            if !allowed {
                continue;
            }
            seen.push(plugin_id.clone());
            let title = def
                .get("title")
                .map(rupal_page::context::php_text)
                .unwrap_or_default();
            let context = def
                .get("title_context")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let title = rupal_string_translation::translate(&title, context).into_owned();
            let options = def
                .get("options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut url = rupal_routing::Url::from_route(&route, params.clone(), options);
            // ViewsUiHooks::contextualLinksViewAlter(): "Edit view" opens
            // the display of the metadata (`entity.view.edit_display_form`).
            if plugin_id == "entity.view.edit_form"
                && ctx.module_exists("views_ui")
                && let Some(display_id) = metadata.get("display_id")
            {
                let mut display_params = params.clone();
                display_params.insert("display_id", display_id.clone());
                url = rupal_routing::Url::from_route(
                    "entity.view.edit_display_form",
                    display_params,
                    PhpArray::new(),
                );
            }
            let href = generator
                .to_string(&url)
                .map(|g| g.url)
                .map_err(|e| PageError::Setup(format!("contextual link {plugin_id}: {e}")))?;
            items.push_str(&format!(
                "<li class=\"{}\"><a href=\"{}\">{}</a></li>",
                rupal_component::html::escape(&rupal_component::html::get_class(&plugin_id)),
                rupal_component::html::escape(&href),
                rupal_component::html::escape(&title)
            ));
        }
    }
    Ok(if items.is_empty() {
        String::new()
    } else {
        format!("<ul class=\"contextual-links\">{items}</ul>")
    })
}

async fn render(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let Some(ids) = request.post.get("ids") else {
        return Ok(bad_request("No contextual ids specified."));
    };
    let ids: Vec<(ArrayKey, String)> = match ids {
        Value::Array(a) => a
            .iter()
            .map(|(k, v)| (k.clone(), rupal_page::context::php_text(v)))
            .collect(),
        other => vec![(ArrayKey::Int(0), rupal_page::context::php_text(other))],
    };
    let Some(Value::Array(tokens)) = request.post.get("tokens") else {
        return Ok(bad_request("No contextual ID tokens specified."));
    };
    let key = format!("{}{}", ctx.config.hash_salt, ctx.config.private_key);
    let mut rendered = PhpArray::new();
    for (k, id) in ids {
        let expected = rupal_component::crypt::hmac_base64(id.as_bytes(), key.as_bytes());
        let valid = tokens
            .get(k)
            .map(rupal_page::context::php_text)
            .is_some_and(|t| hash_equals(t.as_bytes(), expected.as_bytes()));
        if !valid {
            return Ok(bad_request("Invalid contextual ID specified."));
        }
        let html = render_links(ctx, request, &id)?;
        rendered.insert(ArrayKey::php(id.as_bytes()), Value::str(&html));
    }
    Ok(rupal_page::json::json_response(
        200,
        &Value::Array(rendered),
    ))
}

rupal_page::request_controller!(
    /// `ContextualController::render()`.
    ContextualRenderController,
    "Drupal\\contextual\\ContextualController.render",
    |ctx, request| { render(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_split_into_groups() {
        let links =
            id_to_links("block:block=default_admin_help:langcode=en|menu:menu=main:langcode=en");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "block");
        assert_eq!(
            links[0]
                .1
                .get("block")
                .map(rupal_page::context::php_text)
                .as_deref(),
            Some("default_admin_help")
        );
        assert_eq!(links[1].0, "menu");
        assert_eq!(
            links[1]
                .2
                .get("langcode")
                .map(rupal_page::context::php_text)
                .as_deref(),
            Some("en")
        );
    }

    #[test]
    fn plugin_ids_become_classes() {
        assert_eq!(
            rupal_component::html::get_class("block_configure"),
            "block-configure"
        );
        assert_eq!(
            rupal_component::html::get_class("entity.menu.edit_form"),
            "entitymenuedit-form"
        );
    }
}
