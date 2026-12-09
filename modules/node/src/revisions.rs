//! Node revisions:
//! `NodeController::revisionOverview()` (`entity.node.version_history`,
//! `/node/{node}/revisions`) and the confirm forms `NodeRevisionRevertForm`,
//! `NodeRevisionRevertTranslationForm` and `NodeRevisionDeleteForm`
//! (`rupal_entity_form::revision`). The revision page
//! (`NodeController::revisionShow()`) is in `controller.rs`.

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::arr;
use rupal_entity_form::revision::{self, Flavor, Operation, RevisionForm};
use rupal_form::php::t;
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{ControllerRequest, ControllerResponse, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;

use crate::view;

/// `ControllerBase::REVISIONS_PER_PAGE` of the node overview (`pager(50)`).
const PER_PAGE: u64 = 50;

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn int(entity: &ContentEntity, field: &str, prop: &str) -> i64 {
    entity
        .get_value(field, prop)
        .and_then(DbValue::to_php_string)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn list_of(values: Vec<Value>) -> PhpArray {
    let mut a = PhpArray::new();
    for v in values {
        a.push(v);
    }
    a
}

async fn revision_overview(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let nid = ctx
        .request
        .raw_parameter("node")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let node_type =
        rupal_entity::entity_type::entity_type("node").ok_or_else(|| setup("no node type"))?;
    let storage = SqlContentEntityStorage::new(conn, node_type)
        .await
        .map_err(setup)?;
    // getActive(): the latest revision in the content language.
    let content = ctx.request.language.content.clone();
    let mut node = storage
        .load_active_entity(nid, Some(&content))
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    if node.has_translation(&content) {
        node.switch_translation(&content);
    }
    let langcode = node
        .get_value("langcode", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_else(|| "en".into());
    let languages = node.translation_langcodes();
    let has_translations = languages.len() > 1;
    let label = node
        .get_value("title", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    let title = if has_translations {
        let language_name = language_name(ctx, &langcode);
        t(
            "@language_name revisions for %title",
            &[
                ("@language_name", Value::str(&language_name)),
                ("%title", Value::str(&label)),
            ],
        )
    } else {
        t("Revisions for %title", &[("%title", Value::str(&label))])
    };
    // getRevisionIds(): the revisions that affected the language, newest
    // first, 50 per page.
    let (_, total) = storage
        .revision_ids(nid, Some(&langcode), 0, 0)
        .await
        .map_err(setup)?;
    let pager = ctx
        .pager
        .create_pager(u64::try_from(total).unwrap_or(0), PER_PAGE, 0);
    let offset =
        usize::try_from(pager.current_page).unwrap_or(0) * usize::try_from(PER_PAGE).unwrap_or(50);
    let (vids, _) = storage
        .revision_ids(
            nid,
            Some(&langcode),
            offset,
            usize::try_from(PER_PAGE).unwrap_or(50),
        )
        .await
        .map_err(setup)?;
    let node_vid = node.revision_id().unwrap_or(0);
    let profile_access = ctx.account.has_permission("access user profiles");
    let mut rows = PhpArray::new();
    let mut current_displayed = false;
    for vid in vids {
        let Some(mut rev) = storage.load_revision_entity(vid).await.map_err(setup)? else {
            continue;
        };
        if rev.has_translation(&langcode) {
            rev.switch_translation(&langcode);
        }
        let user =
            revision::revision_user(ctx, conn, int(&rev, "revision_uid", "target_id")).await?;
        let date = view::format_date(
            &ctx.config,
            int(&rev, "revision_timestamp", "value"),
            "short",
            "",
            "",
        );
        let was_default = int(&rev, "revision_default", "value") == 1;
        let is_current = rev.is_default_revision() || (!current_displayed && was_default);
        let url = if is_current {
            current_displayed = true;
            rupal_routing::Url::from_route(
                "entity.node.canonical",
                arr(&[("node", Value::Int(nid))]),
                arr(&[("language", Value::str(&langcode))]),
            )
        } else {
            rupal_routing::Url::from_route(
                "entity.node.revision",
                arr(&[
                    ("node", Value::Int(nid)),
                    ("node_revision", Value::Int(vid)),
                ]),
                PhpArray::new(),
            )
        };
        let link = revision::link(&date, &url);
        let log = rev
            .get_value("revision_log", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        let mut row = PhpArray::new();
        row.push(Value::Array(arr(&[(
            "data",
            revision::revision_description(
                revision::NODE_TEMPLATE,
                link,
                &user,
                profile_access,
                &log,
            ),
        )])));
        if is_current {
            row.push(Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#prefix", Value::str("<em>")),
                    ("#markup", t("Current revision", &[])),
                    ("#suffix", Value::str("</em>")),
                ])),
            )])));
            rows.push(Value::Array(arr(&[
                ("data", Value::Array(row)),
                (
                    "class",
                    Value::Array(list_of(vec![Value::str("revision-current")])),
                ),
            ])));
            continue;
        }
        let mut links = PhpArray::new();
        if revision::entity_access(ctx, conn, &rev, "revert revision").await? {
            let url = if has_translations {
                rupal_routing::Url::from_route(
                    "node.revision_revert_translation_confirm",
                    arr(&[
                        ("node", Value::Int(nid)),
                        ("node_revision", Value::Int(vid)),
                        ("langcode", Value::str(&langcode)),
                    ]),
                    PhpArray::new(),
                )
            } else {
                rupal_routing::Url::from_route(
                    "node.revision_revert_confirm",
                    arr(&[
                        ("node", Value::Int(nid)),
                        ("node_revision", Value::Int(vid)),
                    ]),
                    PhpArray::new(),
                )
            };
            let title = if vid < node_vid {
                "Revert"
            } else {
                "Set as current revision"
            };
            links.insert("revert", crate::node_type::operation(title, &url, None));
        }
        if revision::entity_access(ctx, conn, &rev, "delete revision").await? {
            let url = rupal_routing::Url::from_route(
                "node.revision_delete_confirm",
                arr(&[
                    ("node", Value::Int(nid)),
                    ("node_revision", Value::Int(vid)),
                ]),
                PhpArray::new(),
            );
            links.insert("delete", crate::node_type::operation("Delete", &url, None));
        }
        row.push(Value::Array(arr(&[(
            "data",
            Value::Array(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            )),
        )])));
        rows.push(Value::Array(row));
    }
    let header = list_of(vec![t("Revision", &[]), t("Operations", &[])]);
    let build = arr(&[
        ("#title", title),
        (
            "node_revisions_table",
            Value::Array(arr(&[
                ("#theme", Value::str("table")),
                ("#rows", Value::Array(rows)),
                ("#header", Value::Array(header)),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        Value::Array(list_of(vec![Value::str("node-revision-table")])),
                    )])),
                ),
            ])),
        ),
        (
            "pager",
            Value::Array(arr(&[("#type", Value::str("pager"))])),
        ),
    ]);
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: build.get("#title").cloned(),
        parameters: Vec::new(),
    })))
}

/// `LanguageManagerInterface::getLanguageName()`: the configurable
/// language's label, the standard name of the default language on a site
/// without the language module, else "Unknown (@langcode)".
fn language_name(ctx: &PageContext, langcode: &str) -> String {
    if let Some(label) = ctx
        .config
        .string(&format!("language.entity.{langcode}"), &["label"])
    {
        return label;
    }
    let standard = match langcode {
        "en" => Some("English"),
        "und" => Some("Not specified"),
        "zxx" => Some("Not applicable"),
        _ => None,
    };
    match standard {
        Some(name) => rupal_form::php::to_str(&t(name, &[])),
        None => rupal_form::php::to_str(&t(
            "Unknown (@langcode)",
            &[("@langcode", Value::str(langcode))],
        )),
    }
}

rupal_page::request_controller!(
    /// `NodeController::revisionOverview()` (`entity.node.version_history`).
    RevisionOverviewController,
    "Drupal\\node\\Controller\\NodeController.revisionOverview",
    |ctx, request| { revision_overview(ctx, request).await }
);

/// The node revision form of a request.
async fn revision_form_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    flavor: Flavor,
    operation: Operation,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let vid = ctx
        .request
        .raw_parameter("node_revision")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let rev = revision::load_revision(conn, "node", vid).await?;
    let default = revision::load_default(conn, &rev).await?;
    let history_access = revision::entity_access(ctx, conn, &default, "view all revisions").await?;
    let canonical_access = revision::entity_access(ctx, conn, &default, "view").await?;
    let bundle = rev.bundle();
    let bundle_label = ctx
        .config
        .string(&format!("node.type.{bundle}"), &["name"])
        .unwrap_or_else(|| bundle.clone());
    let revision_date = view::format_date(
        &ctx.config,
        int(&rev, "revision_timestamp", "value"),
        "medium",
        "",
        "",
    );
    let translation = match flavor {
        Flavor::NodeTranslation => {
            let langcode = ctx
                .request
                .raw_parameter("langcode")
                .unwrap_or_default()
                .to_owned();
            let name = language_name(ctx, &langcode);
            Some((langcode, name))
        }
        _ => None,
    };
    let form = RevisionForm {
        flavor,
        operation,
        revision: rev,
        bundle_label,
        revision_date,
        history_access,
        canonical_access,
        translation,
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
    /// `NodeRevisionRevertForm` (`node.revision_revert_confirm`).
    NodeRevisionRevertController,
    "Drupal\\node\\Form\\NodeRevisionRevertForm",
    |ctx, request| { revision_form_page(ctx, request, Flavor::Node, Operation::Revert).await }
);

rupal_page::request_controller!(
    /// `NodeRevisionRevertTranslationForm`
    /// (`node.revision_revert_translation_confirm`).
    NodeRevisionRevertTranslationController,
    "Drupal\\node\\Form\\NodeRevisionRevertTranslationForm",
    |ctx, request| {
        revision_form_page(ctx, request, Flavor::NodeTranslation, Operation::Revert).await
    }
);

rupal_page::request_controller!(
    /// `NodeRevisionDeleteForm` (`node.revision_delete_confirm`).
    NodeRevisionDeleteController,
    "Drupal\\node\\Form\\NodeRevisionDeleteForm",
    |ctx, request| { revision_form_page(ctx, request, Flavor::Node, Operation::Delete).await }
);
