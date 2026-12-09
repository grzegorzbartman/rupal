//! `BlockContentTypeDeleteForm` (`entity.block_content_type.delete_form`): with content blocks of the type, only
//! PHP's caption; else `EntityDeleteForm` of the config entity with
//! `addDependencyListsToForm()` (the fields and displays of the bundle that
//! the delete removes). The submit deletes the bundle like
//! `ConfigEntityBundleBase::preDelete()` and `field_entity_bundle_delete()`
//! (the fields, the storages without fields that do not persist, the
//! displays and base field overrides), says "The block type %label has
//! been deleted.", logs it on the `block_content` channel and returns to
//! the block type list.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::form::{arr, form_err, setup};

/// One item list of `addDependencyListsToForm()`: element key, entity type
/// label, labels.
type DependencyGroup = (String, String, Vec<String>);

/// The form.
#[derive(Debug, Clone)]
pub struct BlockContentTypeDeleteForm {
    id: String,
    label: String,
    count: i64,
    deletes: Vec<DependencyGroup>,
    conn: Arc<rupal_database::Connection>,
    log: LogContext,
}

/// The config that depends on the block type, grouped by entity type in
/// PHP's order (form displays, view displays, fields), with their labels
/// (`label() ?: id()`; a view display is "<bundle> <plural label>").
async fn dependency_lists(
    conn: &rupal_database::Connection,
    id: &str,
    label: &str,
) -> Result<Vec<DependencyGroup>, PageError> {
    let mut out: Vec<DependencyGroup> = Vec::new();
    let mut push =
        |key: &str, title: &str, item: String| match out.iter_mut().find(|(k, _, _)| k == key) {
            Some((_, _, items)) => items.push(item),
            None => out.push((key.to_owned(), title.to_owned(), vec![item])),
        };
    for name in crud::list_config(
        conn,
        &format!("core.entity_form_display.block_content.{id}."),
    )
    .await
    .map_err(setup)?
    {
        let item = name
            .trim_start_matches("core.entity_form_display.")
            .to_owned();
        push("entity_form_display", "Entity form display", item);
    }
    for _ in crud::list_config(
        conn,
        &format!("core.entity_view_display.block_content.{id}."),
    )
    .await
    .map_err(setup)?
    {
        push(
            "entity_view_display",
            "Entity view display",
            format!("{label} content blocks"),
        );
    }
    for name in crud::list_config(conn, &format!("field.field.block_content.{id}."))
        .await
        .map_err(setup)?
    {
        let data = crud::read_config(conn, &name).await.map_err(setup)?;
        let item = data
            .as_ref()
            .and_then(|d| d.get("label"))
            .map(php::to_str)
            .unwrap_or_default();
        push("field_config", "Field", item);
    }
    Ok(out)
}

/// Deletes the block type and the config of its bundle.
///
/// # Errors
///
/// A config or database error.
pub async fn delete_block_content_type(
    conn: &rupal_database::Connection,
    bundle: &str,
) -> Result<(), crud::CrudError> {
    for name in crud::list_config(conn, &format!("field.field.block_content.{bundle}.")).await? {
        let field = name.rsplit('.').next().unwrap_or_default().to_owned();
        crud::delete_field(conn, Vec::new(), "block_content", bundle, &field).await?;
    }
    for prefix in [
        format!("core.entity_form_display.block_content.{bundle}."),
        format!("core.entity_view_display.block_content.{bundle}."),
        format!("core.base_field_override.block_content.{bundle}."),
    ] {
        for name in crud::list_config(conn, &prefix).await? {
            crud::delete_config(conn, &name).await?;
        }
    }
    crud::delete_config(conn, &format!("block_content.type.{bundle}")).await?;
    crud::invalidate(
        conn,
        &[
            "config:block_content_type_list",
            "config:entity_form_display_list",
            "config:entity_view_display_list",
            "config:field_config_list",
            "entity_bundles",
            "entity_field_info",
            "views_data",
        ],
    )
    .await
}

#[async_trait]
impl FormInterface for BlockContentTypeDeleteForm {
    fn form_id(&self) -> String {
        "block_content_type_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("block_content_type_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.count > 0 {
            let args = [
                ("%label", Value::str(&self.label)),
                ("@count", Value::Int(self.count)),
            ];
            let caption = if self.count == 1 {
                t(
                    "%label is used by 1 content block on your site. You can not remove this block type until you have removed all of the %label blocks.",
                    &args,
                )
            } else {
                t(
                    "%label is used by @count content blocks on your site. You may not remove %label until you have removed all of the %label content blocks.",
                    &args,
                )
            };
            set(
                &mut form,
                "description",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!("<p>{}</p>", php::to_str(&caption))),
                )])),
            );
            // EntityController::deleteTitle() of the route.
            set(
                &mut form,
                "#title",
                t("Delete %label", &[("%label", Value::str(&self.label))]),
            );
            return Ok(form);
        }
        let cancel = Url::from_route(
            "entity.block_content_type.collection",
            PhpArray::new(),
            PhpArray::new(),
        );
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("block type")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            t("Delete", &[]),
            &cancel,
        );
        if !self.deletes.is_empty() {
            let mut details = arr(&[
                ("#type", Value::str("details")),
                ("#title", t("Configuration deletions", &[])),
                (
                    "#description",
                    t("The listed configuration will be deleted.", &[]),
                ),
                ("#open", Value::Bool(true)),
                ("#access", Value::Bool(true)),
            ]);
            for (key, title, items) in &self.deletes {
                let mut l = PhpArray::new();
                for i in items {
                    l.push(Value::str(i));
                }
                details.insert(
                    key.as_str(),
                    Value::Array(arr(&[
                        ("#theme", Value::str("item_list")),
                        ("#title", Value::str(title)),
                        ("#items", Value::Array(l)),
                    ])),
                );
            }
            form.insert("entity_deletes", Value::Array(details));
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        delete_block_content_type(&self.conn, &self.id)
            .await
            .map_err(form_err)?;
        let args = [
            ("@entity-type", Value::str("block type")),
            ("%label", Value::str(&self.label)),
        ];
        ctx.messenger.add_message(
            t("The @entity-type %label has been deleted.", &args),
            "status",
        );
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "block_content",
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", "block type".to_owned()),
                    ("%label", self.label.clone()),
                ],
                "",
            )
            .await;
        state.set_redirect("entity.block_content_type.collection", PhpArray::new());
        Ok(())
    }
}

async fn page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let id = ctx
        .request
        .raw_parameter("block_content_type")
        .ok_or_else(|| setup("no block_content_type parameter"))?
        .to_owned();
    let conn = Arc::clone(&request.services.conn);
    let values = crud::read_config(&conn, &format!("block_content.type.{id}"))
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    let label = values.get("label").map(php::to_str).unwrap_or_default();
    let count = conn
        .fetch_field(
            "SELECT COUNT(*) FROM {block_content} WHERE [type] = :type",
            &rupal_database::args![":type" => id.as_str()],
        )
        .await
        .map_err(setup)?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let deletes = if count == 0 {
        dependency_lists(&conn, &id, &label).await?
    } else {
        Vec::new()
    };
    let form = BlockContentTypeDeleteForm {
        id,
        label: label.clone(),
        count,
        deletes,
        log: LogContext::of(ctx, request),
        conn,
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, request)).await
}

rupal_page::request_controller!(
    /// `entity_form.block_content_type.delete`.
    BlockContentTypeDeleteController,
    "entity_form.block_content_type.delete",
    |ctx, request| { page(ctx, request).await }
);
