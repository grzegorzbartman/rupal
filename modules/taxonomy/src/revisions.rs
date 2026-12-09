//! Term revisions: the generic
//! `VersionHistoryController` (`entity.taxonomy_term.version_history`, also
//! `entity.media.version_history`) and
//! the `revision-revert`/`revision-delete` entity forms of terms; the
//! version history of content blocks (`entity.block_content.version_history`) too
//! (`RevisionRevertForm`, `RevisionDeleteForm`; `rupal_entity_form::revision`).
//! The revision page (`EntityRevisionViewController`) renders through the
//! term view builder of the views crate (`rupal_module_views::style`).

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::revision::{self, Flavor, Operation, RevisionForm};
use rupal_form::php::t;
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{ControllerRequest, ControllerResponse, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;

use crate::{arr, setup};

/// `VersionHistoryController::REVISIONS_PER_PAGE`.
const PER_PAGE: usize = 50;

fn int(entity: &ContentEntity, field: &str) -> i64 {
    entity
        .get_value(field, "value")
        .or_else(|| entity.get_value(field, "target_id"))
        .and_then(DbValue::to_php_string)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn list(values: Vec<Value>) -> Value {
    let mut a = PhpArray::new();
    for v in values {
        a.push(v);
    }
    Value::Array(a)
}

/// The revision's `{type}_revision` parameters.
fn revision_params(entity_type: &str, id: i64, vid: i64) -> PhpArray {
    arr(&[
        (entity_type, Value::Int(id)),
        (&format!("{entity_type}_revision"), Value::Int(vid)),
    ])
}

/// `VersionHistoryController::revisionOverview()` of terms and media items:
/// the entity types whose revision log
/// fields are `revision_created`/`revision_user`/`revision_log_message`.
async fn version_history(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let entity_type = match ctx.request.route.as_str() {
        "entity.taxonomy_term.version_history" => "taxonomy_term",
        "entity.media.version_history" => "media",
        // block_content: no `revision`
        // link template, its log field is `revision_log`.
        "entity.block_content.version_history" => "block_content",
        other => {
            return Err(PageError::NotImplemented(format!(
                "VersionHistoryController of {other}"
            )));
        }
    };
    let conn = &request.services.conn;
    let id = ctx
        .request
        .raw_parameter(entity_type)
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let term_type = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| setup(format!("no {entity_type} entity type")))?;
    let storage = SqlContentEntityStorage::new(conn, term_type)
        .await
        .map_err(setup)?;
    let content = ctx.request.language.content.clone();
    let mut entity = storage
        .load_entity(id)
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    if entity.has_translation(&content) {
        entity.switch_translation(&content);
    }
    let langcode = entity
        .get_value("langcode", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_else(|| "en".into());
    let (_, total) = storage
        .revision_ids(id, Some(&langcode), 0, 0)
        .await
        .map_err(setup)?;
    let pager = ctx.pager.create_pager(
        u64::try_from(total).unwrap_or(0),
        u64::try_from(PER_PAGE).unwrap_or(50),
        0,
    );
    let offset = usize::try_from(pager.current_page).unwrap_or(0) * PER_PAGE;
    let (vids, _) = storage
        .revision_ids(id, Some(&langcode), offset, PER_PAGE)
        .await
        .map_err(setup)?;
    let profile_access = ctx.account.has_permission("access user profiles");
    // `hasLinkTemplate('revision')`: block_content has none, its dates are
    // plain text.
    let revision_link = entity_type != "block_content";
    let log_field = term_type
        .revision_metadata_key("revision_log_message")
        .unwrap_or("revision_log_message");
    let mut rows = PhpArray::new();
    for vid in vids {
        let Some(mut rev) = storage.load_revision_entity(vid).await.map_err(setup)? else {
            continue;
        };
        if rev.has_translation(&content) {
            rev.switch_translation(&content);
        }
        let date = rupal_page::context::format_date(
            &ctx.config,
            int(&rev, "revision_created"),
            "short",
            "",
            "",
        );
        let user = revision::revision_user(ctx, conn, int(&rev, "revision_user")).await?;
        let params = revision_params(entity_type, id, vid);
        // EntityBase::toUrl('revision') is the canonical URL of the default
        // revision.
        let (route, operation, route_params) = if rev.is_default_revision() {
            (
                format!("entity.{entity_type}.canonical"),
                "view",
                arr(&[(entity_type, Value::Int(id))]),
            )
        } else {
            (
                format!("entity.{entity_type}.revision"),
                "view revision",
                params.clone(),
            )
        };
        let link = if revision_link && revision::entity_access(ctx, conn, &rev, operation).await? {
            revision::link(
                &date,
                &rupal_routing::Url::from_route(&route, route_params, PhpArray::new()),
            )
        } else {
            Value::str(&date)
        };
        let log = rev
            .get_value(log_field, "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        let description = revision::revision_description(
            revision::HISTORY_TEMPLATE,
            link,
            &user,
            profile_access,
            &log,
        );
        let mut operations = PhpArray::new();
        let mut row = PhpArray::new();
        let current = rev.is_default_revision();
        if current {
            operations.insert(
                "status",
                Value::Array(arr(&[("#markup", t("<em>Current revision</em>", &[]))])),
            );
        }
        let mut links = PhpArray::new();
        if revision::entity_access(ctx, conn, &rev, "revert").await? {
            links.insert(
                "revert",
                Value::Array(arr(&[
                    ("title", t("Revert", &[])),
                    (
                        "url",
                        rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                            &format!("entity.{entity_type}.revision_revert_form"),
                            params.clone(),
                            PhpArray::new(),
                        )),
                    ),
                ])),
            );
        }
        if revision::entity_access(ctx, conn, &rev, "delete revision").await? {
            links.insert(
                "delete",
                Value::Array(arr(&[
                    ("title", t("Delete", &[])),
                    (
                        "url",
                        rupal_theme::values::url_value(&rupal_routing::Url::from_route(
                            &format!("entity.{entity_type}.revision_delete_form"),
                            params.clone(),
                            PhpArray::new(),
                        )),
                    ),
                ])),
            );
        }
        if !links.is_empty() {
            operations.insert(
                "operations",
                Value::Array(rupal_form::admin_elements::operations_element(
                    links, &ctx.theme,
                )),
            );
        }
        row.insert("revision", Value::Array(arr(&[("data", description)])));
        row.insert(
            "operations",
            Value::Array(arr(&[("data", Value::Array(operations))])),
        );
        let mut r = arr(&[("data", Value::Array(row))]);
        if current {
            r.insert("class", list(vec![Value::str("revision-current")]));
        }
        rows.insert(vid.to_string().as_str(), Value::Array(r));
    }
    let header = arr(&[
        (
            "revision",
            Value::Array(arr(&[("data", t("Revision", &[]))])),
        ),
        (
            "operations",
            Value::Array(arr(&[("data", t("Operations", &[]))])),
        ),
    ]);
    let build = arr(&[
        (
            "entity_revisions_table",
            Value::Array(arr(&[
                ("#theme", Value::str("table")),
                ("#header", Value::Array(header)),
                ("#rows", Value::Array(rows)),
            ])),
        ),
        (
            "pager",
            Value::Array(arr(&[("#type", Value::str("pager"))])),
        ),
        (
            "#cache",
            Value::Array(arr(&[
                (
                    "tags",
                    list(vec![Value::str(&format!("{entity_type}:{id}"))]),
                ),
                (
                    "contexts",
                    list(vec![Value::str("languages:language_content")]),
                ),
            ])),
        ),
    ]);
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: None,
        parameters: Vec::new(),
    })))
}

rupal_page::request_controller!(
    /// `VersionHistoryController` (the `version-history` link template).
    VersionHistoryController,
    "Drupal\\Core\\Entity\\Controller\\VersionHistoryController",
    |ctx, request| { version_history(ctx, request).await }
);

/// A term revision form page.
async fn revision_form_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    operation: Operation,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let vid = ctx
        .request
        .raw_parameter("taxonomy_term_revision")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let rev = revision::load_revision(conn, "taxonomy_term", vid).await?;
    let default = revision::load_default(conn, &rev).await?;
    let history_access = revision::entity_access(ctx, conn, &default, "view all revisions").await?;
    let canonical_access = revision::entity_access(ctx, conn, &default, "view").await?;
    let bundle = rev.bundle();
    let bundle_label = ctx
        .config
        .string(&format!("taxonomy.vocabulary.{bundle}"), &["name"])
        .unwrap_or_else(|| bundle.clone());
    let revision_date = rupal_page::context::format_date(
        &ctx.config,
        int(&rev, "revision_created"),
        "medium",
        "",
        "",
    );
    let form = RevisionForm {
        flavor: Flavor::Generic,
        operation,
        revision: rev,
        bundle_label,
        revision_date,
        history_access,
        canonical_access,
        translation: None,
        services: request.services.clone(),
        uid: ctx.account.uid,
        default_langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        log: LogContext::of(ctx, request),
    };
    rupal_page::admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `RevisionRevertForm` of terms (`entity.taxonomy_term.revision_revert_form`).
    TermRevisionRevertController,
    "entity_form.taxonomy_term.revision-revert",
    |ctx, request| { revision_form_page(ctx, request, Operation::Revert).await }
);

rupal_page::request_controller!(
    /// `RevisionDeleteForm` of terms (`entity.taxonomy_term.revision_delete_form`).
    TermRevisionDeleteController,
    "entity_form.taxonomy_term.revision-delete",
    |ctx, request| { revision_form_page(ctx, request, Operation::Delete).await }
);
