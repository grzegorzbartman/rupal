//! Shared parts of the admin list pages of config entities
//! (`ConfigEntityListBuilder`, `EntityListBuilder::render()`) and of the
//! module admin links (`ModuleAdminLinksHelper`), revision 7:
//!
//! - [`config_entities`]: the config entities of a prefix, read fresh from
//!   the cached config storage (a list must show what a form just saved);
//! - [`sort_config_entities`]: `ConfigEntityBase::sort()` (weight, then
//!   label);
//! - [`operation`], [`operations_cell`]: `getDefaultOperations()` links and
//!   the `#type operations` cell of a row;
//! - [`page`]: a render array as the main content of a controller;
//! - [`module_admin_links`], [`provides_permissions`]: the admin links of a
//!   module (`/admin/index`, the help pages);
//! - [`request_controller!`](crate::request_controller): a `Controller`
//!   plugin whose `handle()` is one async block.

use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;
use rupal_routing::Url;

use crate::controller::{ControllerResponse, MainContent};
use crate::{PageContext, PageError};

/// A PHP array from pairs.
#[must_use]
pub fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// A PHP list of strings.
#[must_use]
pub fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// The text of a value (`(string) $value`).
#[must_use]
pub fn text(v: Option<&Value>) -> String {
    v.map(rupal_form::php::to_str).unwrap_or_default()
}

/// `$config->getStorage()->loadMultiple()`: the config entities whose
/// names start with `prefix`, as `(id, values)` in name order.
///
/// # Errors
///
/// A config or database error.
pub async fn config_entities(
    conn: &Arc<rupal_database::Connection>,
    prefix: &str,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage
        .list_all("", prefix)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    let mut out = Vec::new();
    for (name, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
    {
        if let Value::Array(a) = data {
            out.push((name[prefix.len()..].to_owned(), a));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// One config object (`None` when it does not exist).
///
/// # Errors
///
/// A config or database error.
pub async fn config_object(
    conn: &Arc<rupal_database::Connection>,
    name: &str,
) -> Result<Option<PhpArray>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    match storage
        .read("", name)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
    {
        Some(Value::Array(a)) => Ok(Some(a)),
        _ => Ok(None),
    }
}

/// `ConfigEntityBase::sort()`: by `weight` (when the type has one), then
/// by the label (`strnatcasecmp()` of `label_key`).
pub fn sort_config_entities(entities: &mut [(String, PhpArray)], label_key: &str) {
    entities.sort_by(|(_, a), (_, b)| {
        let w = |e: &PhpArray| e.get("weight").and_then(Value::as_int).unwrap_or(0);
        w(a).cmp(&w(b))
            .then_with(|| natural_case_cmp(&text(a.get(label_key)), &text(b.get(label_key))))
    });
}

/// PHP `strnatcasecmp()` of two labels.
#[must_use]
pub fn natural_case_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    rupal_config::entity::strnatcasecmp(a.as_bytes(), b.as_bytes())
}

/// A route URL with parameters and an optional `destination` query.
#[must_use]
pub fn route_url(route: &str, params: &[(&str, &str)], destination: Option<&str>) -> Url {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    let mut options = PhpArray::new();
    if let Some(d) = destination {
        options.insert(
            "query",
            Value::Array(arr(&[("destination", Value::str(d))])),
        );
    }
    Url::from_route(route, p, options)
}

/// One operation link (`['title' => ..., 'url' => ...]`).
#[must_use]
pub fn operation(title: Value, url: &Url) -> Value {
    Value::Array(arr(&[
        ("title", title),
        ("url", rupal_theme::values::url_value(url)),
    ]))
}

/// The `#type operations` cell of a row: the links in order (callers sort
/// by weight first).
#[must_use]
pub fn operations_cell(links: Vec<(&str, Value)>, theme: &str) -> Value {
    let mut l = PhpArray::new();
    for (k, v) in links {
        l.insert(k, v);
    }
    Value::Array(arr(&[(
        "data",
        Value::Array(rupal_form::admin_elements::operations_element(l, theme)),
    )]))
}

/// A table with the element info defaults of the active theme.
#[must_use]
pub fn table(ctx: &PageContext, header: PhpArray, rows: PhpArray, empty: Value) -> PhpArray {
    rupal_form::admin_elements::table_element(header, rows, empty, PhpArray::new(), &ctx.theme)
}

/// A render array as the page's main content.
///
/// # Errors
///
/// A render array that is not one.
pub fn page(element: &PhpArray) -> Result<ControllerResponse, PageError> {
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(element)?,
        // `#title` of the render array (`HtmlRenderer::prepare()`).
        title: element.get("#title").cloned(),
        parameters: Vec::new(),
    })))
}

/// PHP `(bool) $value` of a config value (`TRUE`, `1`, `"1"`, ...).
#[must_use]
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Int(i)) => *i != 0,
        Some(Value::Float(f)) => *f != 0.0,
        Some(Value::String(s)) => !(s.is_empty() || s.as_slice() == b"0"),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

/// Runs a form with the request's form context: the page, or the redirect
/// of its submit.
///
/// # Errors
///
/// Form API and render errors.
pub async fn form(
    form: &dyn rupal_form::FormInterface,
    ctx: &PageContext,
    request: &crate::controller::ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    crate::form::run_form(form, crate::form::form_context(ctx, request)).await
}

/// `ModuleAdminLinksHelper::getModuleAdminLinks()`: the accessible links
/// of the admin menu tree (flattened) that the module provides, as
/// `(title, description, url)`.
///
/// # Errors
///
/// No menu context, a menu error.
pub fn module_admin_links(
    ctx: &PageContext,
    module: &str,
) -> Result<Vec<(String, String, Url)>, PageError> {
    use rupal_menu::MenuTreeParameters;
    use rupal_menu::tree::{check_access, flatten, generate_index_and_sort, link_title, link_url};
    let menu = ctx
        .menu
        .as_deref()
        .ok_or_else(|| PageError::NotImplemented("admin links: no menu context".into()))?;
    let params = MenuTreeParameters::default()
        .root("system.admin")
        .exclude_root()
        .only_enabled_links();
    let mut tree = menu.storage.load_tree("system.admin", &params);
    check_access(&mut tree, menu.access.as_ref(), &menu.link)
        .map_err(crate::context::menu_error)?;
    let tree = flatten(generate_index_and_sort(tree, &menu.link));
    Ok(tree
        .into_iter()
        .filter(|(_, e)| e.access == Some(true) && e.link.provider == module)
        .map(|(_, e)| {
            (
                link_title(&e.link, &menu.link),
                e.link.description.translated(),
                link_url(&e.link, &menu.link, true),
            )
        })
        .collect())
}

/// `PermissionHandler::moduleProvidesPermissions()`: the module declares a
/// permission or permission callbacks.
#[must_use]
pub fn provides_permissions(module: &str) -> bool {
    rupal_extension::find(module)
        .is_some_and(|m| !m.permissions.is_empty() || !m.permission_callbacks.is_empty())
}

/// Declares a `Controller` plugin whose `handle()` is one async block
/// returning `Result<ControllerResponse, PageError>` (the page needs the
/// request: forms, database reads).
///
/// ```ignore
/// rupal_page::request_controller!(
///     /// `entity_list.date_format`.
///     DateFormatList, "entity_list.date_format", |ctx, request| {
///         rupal_page::admin_list::page(&build(ctx, request).await?)
///     }
/// );
/// ```
#[macro_export]
macro_rules! request_controller {
    ($(#[$m:meta])* $name:ident, $id:literal, |$ctx:ident, $request:ident| $body:block) => {
        $(#[$m])*
        #[::rupal_plugin::plugin($crate::controller::Controller, id = $id, definition = $crate::controller::ControllerDefinition {
            callable: ::std::borrow::Cow::Borrowed($id),
        })]
        #[derive(Debug)]
        pub struct $name;

        impl ::rupal_plugin::CreatePlugin<$crate::controller::Controller> for $name {
            fn create(
                _args: ::rupal_plugin::CreateArgs<'_, $crate::controller::Controller>,
            ) -> ::std::result::Result<Self, ::rupal_plugin::PluginError> {
                Ok(Self)
            }
        }

        impl $crate::controller::HtmlController for $name {
            fn main_content(
                &self,
                _ctx: &$crate::PageContext,
            ) -> ::std::result::Result<$crate::MainContent, $crate::PageError> {
                Err($crate::PageError::NotImplemented(
                    concat!($id, " needs the request").into(),
                ))
            }

            fn handle<'a>(
                &'a self,
                $ctx: &'a $crate::PageContext,
                $request: &'a ::std::sync::Arc<$crate::controller::ControllerRequest>,
            ) -> $crate::controller::ControllerFuture<'a> {
                Box::pin(async move $body)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_case_order() {
        use std::cmp::Ordering::*;
        assert_eq!(natural_case_cmp("Item 2", "item 10"), Less);
        assert_eq!(natural_case_cmp("Large", "medium"), Less);
        assert_eq!(natural_case_cmp("abc", "ABC"), Equal);
        assert_eq!(natural_case_cmp("a", "ab"), Less);
    }

    #[test]
    fn config_entities_sort_by_weight_then_label() {
        let mut e = vec![
            (
                "b".to_owned(),
                arr(&[("label", Value::str("Beta")), ("weight", Value::Int(1))]),
            ),
            (
                "a".to_owned(),
                arr(&[("label", Value::str("alpha")), ("weight", Value::Int(1))]),
            ),
            (
                "c".to_owned(),
                arr(&[("label", Value::str("Zed")), ("weight", Value::Int(-5))]),
            ),
        ];
        sort_config_entities(&mut e, "label");
        let ids: Vec<&str> = e.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
    }
}
