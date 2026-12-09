//! `MenuController::getParentOptions()` (route `menu_ui.parent_options_js`,
//! `/admin/structure/menu/parents`): the parent options of the menus named
//! in the POST value `menus[]` as JSON (`{"main:": "<main>", "main:x": "--
//! Home"}`), for the menu settings of the node type form. The label of each menu is its machine name, like
//! PHP's `$available_menus[$menu] = $menu`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `Drupal\menu_ui\Controller\MenuController.getParentOptions`.
#[plugin(Controller, id = "Drupal\\menu_ui\\Controller\\MenuController.getParentOptions", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\menu_ui\\Controller\\MenuController::getParentOptions"),
})]
#[derive(Debug)]
pub struct ParentOptionsController;

impl CreatePlugin<Controller> for ParentOptionsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `$request->request->all('menus')`: the values, in order, without
/// duplicates (`$available_menus[$menu] = $menu`).
#[must_use]
pub fn posted_menus(post: &PhpArray) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    if let Some(Value::Array(menus)) = post.get("menus") {
        for (_, m) in menus.iter() {
            let m = rupal_page::context::php_text(m);
            if !out.iter().any(|(x, _)| *x == m) {
                out.push((m.clone(), m));
            }
        }
    }
    out
}

/// The JSON object of the options (`[]` when there are none, like PHP's
/// empty array).
#[must_use]
pub fn options_json(options: &[(String, String)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in options {
        a.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
    }
    Value::Array(a)
}

impl HtmlController for ParentOptionsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "MenuController::getParentOptions needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let menus = posted_menus(&request.post);
            let options = if menus.is_empty() {
                Vec::new()
            } else {
                let m = ctx
                    .menu
                    .as_ref()
                    .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
                rupal_menu::tree::parent_select_options(
                    &m.storage,
                    m.access.as_ref(),
                    &m.link,
                    &menus,
                    "",
                    rupal_menu::links::MAX_DEPTH - 1,
                )
                .map_err(rupal_page::context::menu_error)?
            };
            Ok(rupal_page::json::json_response(
                200,
                &options_json(&options),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_and_json() {
        let mut post = PhpArray::new();
        let mut menus = PhpArray::new();
        menus.push(Value::str("main"));
        menus.push(Value::str("footer"));
        menus.push(Value::str("main"));
        post.insert("menus", Value::Array(menus));
        assert_eq!(
            posted_menus(&post),
            vec![
                ("main".to_owned(), "main".to_owned()),
                ("footer".to_owned(), "footer".to_owned())
            ]
        );
        let options = vec![
            ("main:".to_owned(), "<main>".to_owned()),
            ("main:standard.front_page".to_owned(), "-- Home".to_owned()),
        ];
        assert_eq!(
            rupal_page::json::encode(&options_json(&options)),
            "{\"main:\":\"\\u003Cmain\\u003E\",\"main:standard.front_page\":\"-- Home\"}"
        );
        assert_eq!(rupal_page::json::encode(&options_json(&[])), "[]");
    }
}
