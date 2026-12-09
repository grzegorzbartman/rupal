//! `MediaTypeDeleteConfirmForm` (`entity.media_type.delete_form`): refused while media items of the type exist
//! (the question as the title and the count as the text, no buttons); else
//! `EntityDeleteForm` and the bundle's fields, displays and base field
//! overrides (`ConfigEntityBundleBase::preDelete()`,
//! `field_entity_bundle_delete()`), its content language settings
//! (`language_entity_bundle_delete()`), then the type.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// The media type collection route (`getRedirectUrl()`, the cancel link).
const COLLECTION: &str = "entity.media_type.collection";

/// `MediaTypeDeleteConfirmForm`.
#[derive(Debug, Clone)]
pub struct MediaTypeDeleteForm {
    /// The type's ID.
    pub id: String,
    /// The type's label.
    pub label: String,
    /// The number of media items of the type.
    pub count: i64,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context of the request.
    pub log: LogContext,
}

impl MediaTypeDeleteForm {
    fn question(&self) -> Value {
        t(
            "Are you sure you want to delete the @entity-type %label?",
            &[
                ("@entity-type", Value::str("media type")),
                ("%label", Value::str(&self.label)),
            ],
        )
    }
}

#[async_trait]
impl FormInterface for MediaTypeDeleteForm {
    fn form_id(&self) -> String {
        "media_type_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("media_type_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.count > 0 {
            form.insert("#title", self.question());
            #[allow(clippy::cast_precision_loss)]
            let message = rupal_string_translation::format_plural(
                self.count as f64,
                "%type is used by @count media item on your site. You can not remove this media type until you have removed all of the %type media items.",
                "%type is used by @count media items on your site. You can not remove this media type until you have removed all of the %type media items.",
                "",
                None,
            );
            let message = rupal_form::php::format(
                &message,
                &[
                    ("%type", Value::str(&self.label)),
                    ("@count", Value::Int(self.count)),
                ],
            );
            form.insert(
                "description",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&format!("<p>{message}</p>")),
                )])),
            );
            return Ok(form);
        }
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        Ok(config_entity::confirm_form(
            form,
            self.question(),
            t("Delete", &[]),
            &cancel,
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        use rupal_field::crud;
        let db = |e: String| rupal_form::FormError::Database(e);
        let bundle = &self.id;
        let prefix = format!("field.field.media.{bundle}.");
        for name in crud::list_config(&self.conn, &prefix)
            .await
            .map_err(|e| db(e.to_string()))?
        {
            let field = name.trim_start_matches(&prefix).to_owned();
            crud::delete_field(&self.conn, Vec::new(), "media", bundle, &field)
                .await
                .map_err(|e| db(e.to_string()))?;
        }
        for prefix in [
            format!("core.entity_form_display.media.{bundle}."),
            format!("core.entity_view_display.media.{bundle}."),
            format!("core.base_field_override.media.{bundle}."),
        ] {
            for name in crud::list_config(&self.conn, &prefix)
                .await
                .map_err(|e| db(e.to_string()))?
            {
                crud::delete_config(&self.conn, &name)
                    .await
                    .map_err(|e| db(e.to_string()))?;
            }
        }
        crud::delete_config(
            &self.conn,
            &format!("language.content_settings.media.{bundle}"),
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        config_entity::delete(&self.conn, "media_type", bundle)
            .await
            .map_err(db)?;
        crud::invalidate(
            &self.conn,
            &[
                "config:entity_form_display_list",
                "config:entity_view_display_list",
                "entity_bundles",
                "entity_field_info",
                "views_data",
            ],
        )
        .await
        .map_err(|e| db(e.to_string()))?;
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("media type")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            "status",
        );
        // EntityDeleteFormTrait::logDeletionMessage(): `getSingularLabel()`
        // (a TranslatableMarkup of the type's `label_singular`).
        self.log
            .log_values(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "media",
                "The @entity-type %label has been deleted.",
                &[
                    (
                        "@entity-type".to_owned(),
                        rupal_logger::LogValue::Translatable("media type".into()),
                    ),
                    (
                        "%label".to_owned(),
                        rupal_logger::LogValue::Str(self.label.clone()),
                    ),
                ],
                "",
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

/// The number of media items of a type (`getQuery()->accessCheck(FALSE)
/// ->condition('bundle', ...)->count()`).
async fn count_items(conn: &rupal_database::Connection, bundle: &str) -> Result<i64, PageError> {
    Ok(conn
        .fetch_field(
            "SELECT COUNT(*) FROM {media} WHERE [bundle] = :b",
            &rupal_database::args![":b" => bundle.to_owned()],
        )
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

/// The form of the route's `{media_type}`.
async fn delete_form(
    ctx: &PageContext,
    request: &rupal_page::controller::ControllerRequest,
) -> Result<MediaTypeDeleteForm, PageError> {
    let id = ctx
        .request
        .raw_parameter("media_type")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let values = admin_list::config_object(&request.services.conn, &format!("media.type.{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    Ok(MediaTypeDeleteForm {
        label: text(values.get("label")),
        count: count_items(&request.services.conn, &id).await?,
        id,
        conn: Arc::clone(&request.services.conn),
        log: LogContext::of(ctx, request),
    })
}

rupal_page::request_controller!(
    /// `entity_form.media_type.delete` (`entity.media_type.delete_form`).
    MediaTypeDeleteController,
    "entity_form.media_type.delete",
    |ctx, request| {
        let form = delete_form(ctx, request).await?;
        admin_list::form(&form, ctx, request).await
    }
);
