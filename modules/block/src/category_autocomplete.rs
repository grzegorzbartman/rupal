//! `CategoryAutocompleteController::autocomplete()` (route
//! `block.category_autocomplete`, `/block-category/autocomplete`): the block
//! categories that start with the typed text `q` as JSON
//! `[{"value": "System", "label": "System"}]`.
//!
//! `BlockManager::getCategories()`: the categories of the block plugin
//! definitions of the enabled modules (the declared list, the content block
//! derivatives and the `views_block` derivatives of enabled views),
//! `natcasesort()`ed and unique.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::admin::{content_block_definitions, plugin_definitions};

/// `Drupal\block\Controller\CategoryAutocompleteController.autocomplete`.
#[plugin(Controller, id = "Drupal\\block\\Controller\\CategoryAutocompleteController.autocomplete", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\block\\Controller\\CategoryAutocompleteController::autocomplete"),
})]
#[derive(Debug)]
pub struct CategoryAutocomplete;

impl CreatePlugin<Controller> for CategoryAutocomplete {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `getCategories()` of `categories` (the category of every definition):
/// unique (first occurrence) and `natcasesort()`ed.
#[must_use]
pub fn sort_categories(categories: Vec<String>) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for c in categories {
        if !unique.contains(&c) {
            unique.push(c);
        }
    }
    unique.sort_by(|a, b| rupal_config::entity::strnatcasecmp(a.as_bytes(), b.as_bytes()));
    unique
}

/// The JSON body of `autocomplete()`: the categories whose start is `typed`
/// (`stripos($category, $typed) === 0`, ASCII case-insensitive; no `q`
/// matches everything).
#[must_use]
pub fn matches(categories: &[String], typed: &str) -> String {
    let typed = typed.to_ascii_lowercase();
    let mut out = PhpArray::new();
    for c in categories {
        if c.to_ascii_lowercase().starts_with(&typed) {
            let mut m = PhpArray::new();
            m.insert("value", Value::str(c));
            m.insert("label", Value::str(&rupal_component::html::escape(c)));
            out.push(Value::Array(m));
        }
    }
    rupal_page::json::encode(&Value::Array(out))
}

/// The enabled modules (`core.extension:module`).
async fn enabled_modules(conn: &rupal_database::Connection) -> Result<Vec<String>, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let ext = storage
        .read("", "core.extension")
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or(Value::Null);
    Ok(ext
        .get("module")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect()
        })
        .unwrap_or_default())
}

/// The categories of the `views_block` derivatives (`ViewsBlock` deriver):
/// the `block_category` option of each block display of an enabled view
/// (default `Lists (Views)`).
async fn views_categories(conn: &rupal_database::Connection) -> Result<Vec<String>, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage
        .list_all("", "views.view.")
        .await
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (_, view) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if !matches!(view.get("status"), Some(Value::Bool(true))) {
            continue;
        }
        let Some(Value::Array(displays)) = view.get("display") else {
            continue;
        };
        for (_, d) in displays.iter() {
            if d.get("display_plugin").and_then(Value::as_str) != Some("block") {
                continue;
            }
            let category = d
                .get("display_options")
                .and_then(|o| o.get("block_category"))
                .and_then(Value::as_str)
                .unwrap_or("Lists (Views)");
            out.push(category.to_owned());
        }
    }
    Ok(out)
}

/// `BlockManager::getCategories()` of the site.
async fn categories(conn: &rupal_database::Connection) -> Result<Vec<String>, String> {
    let modules = enabled_modules(conn).await?;
    let mut all: Vec<String> = plugin_definitions()
        .into_iter()
        .filter(|d| d.provider == "core" || modules.contains(&d.provider))
        .map(|d| d.category)
        .collect();
    all.extend(
        content_block_definitions(conn, &modules)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|d| d.category),
    );
    if modules.iter().any(|m| m == "views") {
        all.extend(views_categories(conn).await?);
    }
    Ok(sort_categories(all))
}

impl HtmlController for CategoryAutocomplete {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "CategoryAutocompleteController needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        _ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let typed = request
                .query
                .get("q")
                .map(rupal_page::context::php_text)
                .unwrap_or_default();
            let c = categories(&request.services.conn)
                .await
                .map_err(PageError::Setup)?;
            Ok(ControllerResponse::Binary {
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: matches(&c, &typed).into_bytes(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The categories and bodies of the PHP scratch site (`standard`).
    #[test]
    fn standard_site() {
        let modules: Vec<String> = [
            "announcements_feed",
            "help",
            "layout_builder",
            "navigation",
            "system",
            "user",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let all: Vec<String> = plugin_definitions()
            .into_iter()
            .filter(|d| d.provider == "core" || modules.contains(&d.provider))
            .map(|d| d.category)
            .collect();
        let sorted = sort_categories(all);
        assert_eq!(
            matches(&sorted, ""),
            r#"[{"value":"Announcements","label":"Announcements"},{"value":"Block","label":"Block"},{"value":"core","label":"core"},{"value":"Forms","label":"Forms"},{"value":"Help","label":"Help"},{"value":"Inline blocks","label":"Inline blocks"},{"value":"Menus","label":"Menus"},{"value":"Menus (Navigation)","label":"Menus (Navigation)"},{"value":"Navigation","label":"Navigation"},{"value":"System","label":"System"}]"#
        );
        assert_eq!(
            matches(&sorted, "c"),
            r#"[{"value":"core","label":"core"}]"#
        );
        assert_eq!(
            matches(&sorted, "Menus ("),
            r#"[{"value":"Menus (Navigation)","label":"Menus (Navigation)"}]"#
        );
        assert_eq!(matches(&sorted, "zz"), "[]");
    }
}
