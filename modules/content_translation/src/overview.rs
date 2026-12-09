//! `ContentTranslationController::overview()` for nodes and the other translatable content entity types
//! (block_content, media, taxonomy_term, ...; revision 4).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_form::php::t;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::Url;

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn text(node: &ContentEntity, field: &str, property: &str) -> String {
    node.get_value(field, property)
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// `NodeAccessControlHandler` for `update`/`delete` without node grants:
/// bypass, `<op> any <bundle> content`, or the owner's `<op> own`.
fn node_op_access(ctx: &PageContext, node: &ContentEntity, op: &str) -> bool {
    let bundle = node.bundle();
    let verb = if op == "update" { "edit" } else { "delete" };
    let account = &ctx.account;
    account.has_permission("bypass node access")
        || account.has_permission(&format!("{verb} any {bundle} content"))
        || (account.has_permission(&format!("{verb} own {bundle} content"))
            && text(node, "uid", "target_id") == account.uid.to_string())
}

/// The path of an internal path in a language, with its alias.
fn path_in(ctx: &PageContext, path: &str, langcode: &str) -> String {
    let aliased = match &ctx.request.aliases {
        Some(a) => a.alias_by_path(path, langcode).to_owned(),
        None => path.to_owned(),
    };
    ctx.request.language.path_in_language(&aliased, langcode)
}

fn operation(title: &str, route: &str, params: PhpArray, langcode: &str) -> Value {
    let url = Url::from_route(route, params, arr(&[("language", Value::str(langcode))]));
    Value::Array(arr(&[
        ("title", t(title, &[])),
        ("url", rupal_theme::values::url_value(&url)),
    ]))
}

/// `ContentTranslationController::overview()`.
#[plugin(Controller, id = "Drupal\\content_translation\\Controller\\ContentTranslationController.overview", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\content_translation\\Controller\\ContentTranslationController::overview"),
})]
#[derive(Debug)]
pub struct OverviewController;

impl CreatePlugin<Controller> for OverviewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for OverviewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the translations overview needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity_type = ctx.request.route_default("entity_type_id").unwrap_or("");
            if entity_type != "node" {
                return crate::overview_other::overview_other(ctx, request, entity_type).await;
            }
            let nid = ctx
                .request
                .raw_parameter("node")
                .and_then(|n| n.parse::<i64>().ok())
                .ok_or_else(|| PageError::Setup("no node parameter".into()))?;
            let page = rupal_module_node::view::load_in(
                &request.services.conn,
                &ctx.config,
                nid,
                &ctx.request.language.content,
            )
            .await?
            .ok_or(PageError::NotFound)?;
            let node = page.node.clone();
            let languages =
                rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
            let original = node.default_translation_langcode();
            let translations = node.translation_langcodes();
            let translation = |lc: &str| {
                let mut c = node.clone();
                c.switch_translation(lc);
                c
            };
            // Show the source column when a translation has a source other
            // than the original language and `und`.
            let show_source = translations.iter().any(|lc| {
                let source = text(&translation(lc), "content_translation_source", "value");
                !source.is_empty() && source != original && source != "und"
            });
            let account = &ctx.account;
            let translate = account.has_permission("translate any entity")
                || account.has_permission(&format!("translate {} node", node.bundle()));
            let translation_access = |op: &str| {
                (translate && account.has_permission(&format!("{op} content translations")))
                    || (account.has_permission("translate editable entities")
                        && node_op_access(ctx, &node, "update"))
            };
            let mut rows = PhpArray::new();
            if languages.is_multilingual() {
                for language in languages.configurable() {
                    let langcode = language.id.as_str();
                    let mut links = PhpArray::new();
                    let params = arr(&[("node", Value::Int(nid))]);
                    let (language_name, row_title, source_name, status) = if translations
                        .iter()
                        .any(|l| l == langcode)
                    {
                        let tr = translation(langcode);
                        let is_original = langcode == original;
                        let label = text(&tr, "title", "value");
                        let href = path_in(ctx, &format!("/node/{nid}"), langcode);
                        let row_title = format!(
                            "<a href=\"{}\" hreflang=\"{langcode}\">{}</a>",
                            rupal_component::html::escape(&href),
                            rupal_component::html::escape(&label)
                        );
                        if node_op_access(ctx, &tr, "update") {
                            links.insert(
                                "edit",
                                operation(
                                    "Edit",
                                    "entity.node.edit_form",
                                    params.clone(),
                                    langcode,
                                ),
                            );
                        } else if !is_original && translation_access("update") {
                            let mut p = params.clone();
                            p.insert("language", Value::str(langcode));
                            links.insert(
                                "edit",
                                operation(
                                    "Edit",
                                    "entity.node.content_translation_edit",
                                    p,
                                    langcode,
                                ),
                            );
                        }
                        let published = text(&tr, "status", "value") == "1";
                        let outdated = text(&tr, "content_translation_outdated", "value") == "1";
                        let mut status = format!(
                            "<span class=\"status\">{}</span>",
                            rupal_form::php::to_str(&t(
                                if published {
                                    "Published"
                                } else {
                                    "Not published"
                                },
                                &[]
                            ))
                        );
                        if outdated {
                            status.push_str(&format!(
                                " <span class=\"marker\">{}</span>",
                                rupal_form::php::to_str(&t("outdated", &[]))
                            ));
                        }
                        let (language_name, source_name) = if is_original {
                            (
                                rupal_form::php::to_str(&t(
                                    "<strong>@language_name (Original language)</strong>",
                                    &[("@language_name", Value::str(&language.name))],
                                )),
                                rupal_form::php::to_str(&t("n/a", &[])),
                            )
                        } else {
                            let source = text(&tr, "content_translation_source", "value");
                            let source_name = languages.configurable_language(&source).map_or_else(
                                || rupal_form::php::to_str(&t("n/a", &[])),
                                |l| rupal_component::html::escape(&l.name),
                            );
                            if node_op_access(ctx, &tr, "delete") {
                                links.insert(
                                    "delete",
                                    operation(
                                        "Delete",
                                        "entity.node.delete_form",
                                        params.clone(),
                                        langcode,
                                    ),
                                );
                            } else if translation_access("delete") {
                                let mut p = params.clone();
                                p.insert("language", Value::str(langcode));
                                links.insert(
                                    "delete",
                                    operation(
                                        "Delete",
                                        "entity.node.content_translation_delete",
                                        p,
                                        langcode,
                                    ),
                                );
                            }
                            (rupal_component::html::escape(&language.name), source_name)
                        };
                        (language_name, row_title, source_name, status)
                    } else {
                        let na = rupal_form::php::to_str(&t("n/a", &[]));
                        if original != langcode && translation_access("create") {
                            let mut p = params.clone();
                            p.insert("source", Value::str(&original));
                            p.insert("target", Value::str(langcode));
                            links.insert(
                                "add",
                                operation(
                                    "Add",
                                    "entity.node.content_translation_add",
                                    p,
                                    langcode,
                                ),
                            );
                        }
                        (
                            rupal_component::html::escape(&language.name),
                            na.clone(),
                            na,
                            rupal_form::php::to_str(&t("Not translated", &[])),
                        )
                    };
                    let markup = |s: &str| {
                        Value::Array(arr(&[(
                            "data",
                            Value::Array(arr(&[("#markup", Value::str(s))])),
                        )]))
                    };
                    let mut row = PhpArray::new();
                    row.push(markup(&language_name));
                    row.push(markup(&row_title));
                    if show_source {
                        row.push(markup(&source_name));
                    }
                    row.push(markup(&status));
                    row.push(Value::Array(arr(&[(
                        "data",
                        Value::Array(rupal_form::admin_elements::operations_element(
                            links, &ctx.theme,
                        )),
                    )])));
                    rows.push(Value::Array(row));
                }
            }
            let mut header = PhpArray::new();
            header.push(t("Language", &[]));
            header.push(t("Translation", &[]));
            if show_source {
                header.push(t("Source language", &[]));
            }
            header.push(t("Status", &[]));
            header.push(t("Operations", &[]));
            let label = text(&node, "title", "value");
            let mut build = PhpArray::new();
            build.insert(
                "content_translation_overview",
                Value::Array(arr(&[
                    ("#theme", Value::str("table")),
                    ("#header", Value::Array(header)),
                    ("#rows", Value::Array(rows)),
                ])),
            );
            let mut tags = PhpArray::new();
            tags.push(Value::str(&format!("node:{nid}")));
            build.insert("#cache", Value::Array(arr(&[("tags", Value::Array(tags))])));
            let object = rupal_module_node::view::node_object(ctx, &page);
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build).map_err(setup)?,
                title: Some(t(
                    "Translations of %label",
                    &[("%label", Value::str(&label))],
                )),
                parameters: vec![("node".into(), object)],
            })))
        })
    }
}
