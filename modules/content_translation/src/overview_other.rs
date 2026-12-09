//! `ContentTranslationController::overview()` of the translatable content
//! entity types other than node (block_content, media, taxonomy_term, ...): the label key, the
//! `canonical`/`edit-form`/`delete-form` link templates and the access of
//! the entity type's access handler.

use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_form::php::{t, to_str};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;
use rupal_routing::Url;

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn text(entity: &ContentEntity, field: &str, property: &str) -> String {
    entity
        .get_value(field, property)
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn operation(title: &str, route: &str, params: PhpArray, langcode: &str) -> Value {
    let url = Url::from_route(route, params, arr(&[("language", Value::str(langcode))]));
    Value::Array(arr(&[
        ("title", t(title, &[])),
        ("url", rupal_theme::values::url_value(&url)),
    ]))
}

/// The published state of a translation
/// (`ContentTranslationMetadataWrapper::isPublished()`): the `published`
/// key of an `EntityPublishedInterface` type, else
/// `content_translation_status`.
fn is_published(entity: &ContentEntity) -> bool {
    let field = entity
        .entity_type()
        .key("published")
        .unwrap_or("content_translation_status");
    text(entity, field, "value") == "1"
}

/// `$entity->label() ?? $entity->id()`.
fn label_of(entity: &ContentEntity, id: i64) -> String {
    entity
        .entity_type()
        .key("label")
        .and_then(|k| entity.get_value(k, "value"))
        .and_then(DbValue::to_php_string)
        .unwrap_or_else(|| id.to_string())
}

/// The cell of a `#markup` string.
fn markup(s: &str) -> Value {
    Value::Array(arr(&[(
        "data",
        Value::Array(arr(&[("#markup", Value::str(s))])),
    )]))
}

/// `ContentTranslationController::overview()` of `entity_type` (not node).
///
/// # Errors
///
/// [`PageError::NotFound`] for a missing entity, a database error.
#[allow(clippy::too_many_lines)]
pub(crate) async fn overview_other(
    ctx: &PageContext,
    request: &ControllerRequest,
    entity_type: &str,
) -> Result<ControllerResponse, PageError> {
    let ty = rupal_entity::entity_type::entity_type(entity_type).ok_or_else(|| {
        PageError::NotImplemented(format!("translations overview of {entity_type}"))
    })?;
    let id = ctx
        .request
        .raw_parameter(entity_type)
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| PageError::Setup(format!("no {entity_type} parameter")))?;
    let conn = &request.services.conn;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, ty)
        .await
        .map_err(setup)?;
    let entity = storage
        .load_entity(id)
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    let languages = rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
    let original = entity.default_translation_langcode();
    let translations = entity.translation_langcodes();
    let translation = |lc: &str| {
        let mut c = entity.clone();
        c.switch_translation(lc);
        c
    };
    // The source column when a translation has a source other than the
    // original language and `und`.
    let show_source = translations.iter().any(|lc| {
        let source = text(&translation(lc), "content_translation_source", "value");
        !source.is_empty() && source != original && source != "und"
    });
    let account = rupal_entity_form::access_account(&ctx.account);
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let actx = rupal_entity::access::EntityAccessContext {
        conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: languages.is_multilingual(),
        content_moderation: ctx.module_exists("content_moderation"),
    };
    let access = |op: &'static str| {
        let (actx, account, entity) = (&actx, &account, &entity);
        async move {
            rupal_entity::access::access(actx, entity, op, account)
                .await
                .map(|r| r.is_allowed())
                .map_err(setup)
        }
    };
    let update_allowed = access("update").await?;
    let delete_allowed = access("delete").await?;
    // ContentTranslationHandler::getTranslationAccess(): the permission of
    // the entity type's `permission_granularity`.
    let permission = if matches!(entity_type, "media" | "taxonomy_term") {
        format!("translate {} {entity_type}", entity.bundle())
    } else {
        format!("translate {entity_type}")
    };
    let user = &ctx.account;
    let translate = user.has_permission("translate any entity") || user.has_permission(&permission);
    let translation_access = |op: &str| {
        (translate && user.has_permission(&format!("{op} content translations")))
            || (user.has_permission("translate editable entities") && update_allowed)
    };
    let route = |template: &str| format!("entity.{entity_type}.{template}");
    let na = || to_str(&t("n/a", &[]));
    let mut rows = PhpArray::new();
    if languages.is_multilingual() {
        for language in languages.configurable() {
            let langcode = language.id.as_str();
            let params = arr(&[(entity_type, Value::Int(id))]);
            let mut links = PhpArray::new();
            let mut row = PhpArray::new();
            if translations.iter().any(|l| l == langcode) {
                let tr = translation(langcode);
                let is_original = langcode == original;
                let url = Url::from_route(
                    &route("canonical"),
                    params.clone(),
                    arr(&[("language", Value::str(langcode))]),
                );
                let title = Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", Value::str(&label_of(&tr, id))),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])),
                )]));
                if update_allowed {
                    links.insert(
                        "edit",
                        operation("Edit", &route("edit_form"), params.clone(), langcode),
                    );
                } else if !is_original && translation_access("update") {
                    let mut p = params.clone();
                    p.insert("language", Value::str(langcode));
                    links.insert(
                        "edit",
                        operation("Edit", &route("content_translation_edit"), p, langcode),
                    );
                }
                let mut status = format!(
                    "<span class=\"status\">{}</span>",
                    to_str(&t(
                        if is_published(&tr) {
                            "Published"
                        } else {
                            "Not published"
                        },
                        &[]
                    ))
                );
                if text(&tr, "content_translation_outdated", "value") == "1" {
                    status.push_str(&format!(
                        " <span class=\"marker\">{}</span>",
                        to_str(&t("outdated", &[]))
                    ));
                }
                let (language_name, source_name) = if is_original {
                    (
                        to_str(&t(
                            "<strong>@language_name (Original language)</strong>",
                            &[("@language_name", Value::str(&language.name))],
                        )),
                        na(),
                    )
                } else {
                    let source = text(&tr, "content_translation_source", "value");
                    let source_name = languages
                        .configurable_language(&source)
                        .map_or_else(na, |l| rupal_component::html::escape(&l.name));
                    if delete_allowed {
                        links.insert(
                            "delete",
                            operation("Delete", &route("delete_form"), params.clone(), langcode),
                        );
                    } else if translation_access("delete") {
                        let mut p = params.clone();
                        p.insert("language", Value::str(langcode));
                        links.insert(
                            "delete",
                            operation("Delete", &route("content_translation_delete"), p, langcode),
                        );
                    }
                    (rupal_component::html::escape(&language.name), source_name)
                };
                row.push(markup(&language_name));
                row.push(title);
                if show_source {
                    row.push(markup(&source_name));
                }
                row.push(markup(&status));
            } else {
                if original != langcode && translation_access("create") {
                    let mut p = params.clone();
                    p.insert("source", Value::str(&original));
                    p.insert("target", Value::str(langcode));
                    links.insert(
                        "add",
                        operation("Add", &route("content_translation_add"), p, langcode),
                    );
                }
                row.push(markup(&rupal_component::html::escape(&language.name)));
                row.push(markup(&na()));
                if show_source {
                    row.push(markup(&na()));
                }
                row.push(markup(&to_str(&t("Not translated", &[]))));
            }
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
    tags.push(Value::str(&format!("{entity_type}:{id}")));
    build.insert("#cache", Value::Array(arr(&[("tags", Value::Array(tags))])));
    // The route's entity in the content language (the upcast parameter).
    let current = translation(&ctx.request.language.content);
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build).map_err(setup)?,
        title: Some(t(
            "Translations of %label",
            &[("%label", Value::str(&label_of(&current, id)))],
        )),
        parameters: Vec::new(),
    })))
}
