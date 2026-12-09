//! The media delete form: `ContentEntityDeleteForm`
//! for media (`entity.media.delete_form`) with the `file` usage removal of
//! `FileFieldItemList::delete()`. The add and edit forms (`MediaForm`) are
//! not ported: their `image_image` widget with the alt field and the
//! `file_generic` widget have no Rupal markup yet.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form as entity_form;
use rupal_form::php::t as tr;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, MainContent, PageContext, PageError, RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// `$media->label()`.
pub fn label_of(media: &ContentEntity) -> String {
    media
        .get_value("name", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

/// Loads the media item of the `{media}` route parameter.
pub(crate) async fn load_media(
    req: &ControllerRequest,
    ctx: &PageContext,
) -> Result<ContentEntity, PageError> {
    let id = ctx
        .request
        .raw_parameter("media")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| setup("no media parameter"))?;
    let t = rupal_entity::entity_type::entity_type("media")
        .ok_or_else(|| setup("no media entity type"))?;
    let storage = SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?;
    storage
        .load_entity(id)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("media {id} vanished")))
}

/// `$media->delete()`: the rows of the media tables, the path aliases of
/// its internal path, the `file` usages of its file and image fields
/// (`FileFieldItemList::delete()` of the default translation: all usages
/// of the item), the cache tags.
///
/// # Errors
///
/// A database error.
pub async fn delete_media(services: &RequestServices, media: &ContentEntity) -> Result<(), String> {
    let conn = &services.conn;
    let id = media.id().unwrap_or(0);
    let t = media.entity_type();
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let mut fids: Vec<i64> = Vec::new();
    for s in storage.table_mapping().storages() {
        if !matches!(s.field_type.as_str(), "file" | "image") {
            continue;
        }
        for item in media.get(&s.name) {
            if let Some(fid) = item
                .iter()
                .find(|(k, _)| k == "target_id")
                .and_then(|(_, v)| v.as_i64())
                && !fids.contains(&fid)
            {
                fids.push(fid);
            }
        }
    }
    entity_form::delete_entity(conn, "media", id).await?;
    entity_form::delete_path_aliases(conn, &format!("/media/{id}/edit")).await?;
    for fid in fids {
        conn.query(
            "DELETE FROM {file_usage} WHERE [fid] = :fid AND [module] = 'file' AND [type] = 'media' AND [id] = :id",
            &rupal_database::args![":fid" => fid, ":id" => id],
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    let bundle = media.bundle();
    let tags = vec![
        format!("media:{id}"),
        "media_list".to_owned(),
        format!("media_list:{bundle}"),
    ];
    rupal_cache::invalidate_tags_now(conn, &tags)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `ContentEntityDeleteForm` for media.
#[derive(Clone)]
pub struct MediaDeleteForm {
    /// The media item.
    pub media: ContentEntity,
    /// The services of the request.
    pub services: RequestServices,
    /// `http://<host><request uri>` of the request (watchdog `location`).
    pub location: String,
    /// The client IP (watchdog `hostname`).
    pub ip: String,
    /// The configurable languages (a translation's name).
    pub languages: Vec<(String, String)>,
    /// The current user (the save of a translation's removal).
    pub uid: i64,
    /// The site default language.
    pub default_langcode: String,
}

impl std::fmt::Debug for MediaDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MediaDeleteForm")
    }
}

fn collection() -> rupal_routing::Url {
    rupal_routing::Url::from_route("entity.media.collection", PhpArray::new(), PhpArray::new())
}

#[async_trait]
impl FormInterface for MediaDeleteForm {
    fn form_id(&self) -> String {
        format!("media_{}_delete_form", self.media.bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("media_confirm_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let id = self.media.id().unwrap_or(0);
        let label = label_of(&self.media);
        if !self.media.is_default_translation() {
            // ContentEntityDeleteForm of a translation: the question, the
            // canonical URL as the cancel link, the submit label.
            let language =
                entity_form::translation::language_name(&self.languages, &self.media.langcode());
            let cancel = rupal_routing::Url::from_route(
                "entity.media.canonical",
                arr(&[("media", Value::Int(id))]),
                arr(&[("language", Value::str(&self.media.langcode()))]),
            );
            let mut form = entity_form::confirm_form(
                form,
                &format!("media:{id}"),
                entity_form::translation::delete_question(&language, "media item", &label),
                &cancel,
            );
            if let Some(Value::Array(actions)) = form.get_mut("actions")
                && let Some(Value::Array(submit)) = actions.get_mut("submit")
            {
                submit.insert(
                    "#value",
                    entity_form::translation::delete_submit_label(&language),
                );
            }
            return Ok(form);
        }
        // EntityDeleteFormTrait::getCancelUrl(): the collection.
        Ok(entity_form::confirm_form(
            form,
            &format!("media:{id}"),
            tr(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("media item")),
                    ("%label", Value::str(&label)),
                ],
            ),
            &collection(),
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if !self.media.is_default_translation() {
            return self.delete_translation(state, ctx).await;
        }
        delete_media(&self.services, &self.media)
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            tr(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("media item")),
                    ("%label", Value::str(&label_of(&self.media))),
                ],
            ),
            "status",
        );
        // EntityDeleteFormTrait::logDeletionMessage(): `@entity-type` is
        // the TranslatableMarkup of getSingularLabel().
        crate::media_form::log_media(
            &self.services,
            &self.location,
            &self.ip,
            "The @entity-type %label has been deleted.",
            &[
                (
                    "@entity-type",
                    rupal_logger::LogValue::Translatable("media item".into()),
                ),
                ("%label", label_of(&self.media).into()),
            ],
            "",
        )
        .await;
        state.set_redirect("entity.media.collection", PhpArray::new());
        Ok(())
    }
}

impl MediaDeleteForm {
    /// `ContentEntityDeleteForm::submitForm()` of a translation:
    /// `removeTranslation()` and `save()`, the translation's path aliases,
    /// the message and log row of a translation, the redirect to the item in
    /// its original language.
    async fn delete_translation(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = self.media.id().unwrap_or(0);
        let langcode = self.media.langcode();
        let label = label_of(&self.media);
        let mut media = self.media.clone();
        media.remove_translation(&langcode);
        let save_ctx = rupal_entity::save::SaveContext {
            time: self.services.time.as_ref(),
            current_user: self.uid,
            default_langcode: &self.default_langcode,
        };
        let t = rupal_entity::entity_type::entity_type("media")
            .ok_or_else(|| form_err("no media entity type"))?;
        SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(form_err)?
            .save(&mut media, &save_ctx)
            .await
            .map_err(form_err)?;
        let conn = &self.services.conn;
        let ids = conn
            .fetch_all(
                "SELECT [id] FROM {path_alias} WHERE [path] = :p AND [langcode] = :l",
                &rupal_database::args![":p" => format!("/media/{id}"), ":l" => langcode.clone()],
            )
            .await
            .map_err(form_err)?;
        for row in ids {
            if let Some(alias) = row.get("id").and_then(DbValue::as_i64) {
                entity_form::delete_entity(conn, "path_alias", alias)
                    .await
                    .map_err(form_err)?;
            }
        }
        let bundle = media.bundle();
        entity_form::invalidate_tags(
            &self.services,
            &[
                format!("media:{id}"),
                "media_list".to_owned(),
                format!("media_list:{bundle}"),
            ],
        )
        .await;
        let language = entity_form::translation::language_name(&self.languages, &langcode);
        let message = "The @entity-type %label @language translation has been deleted.";
        ctx.messenger.add_message(
            tr(
                message,
                &[
                    ("@entity-type", Value::str("media item")),
                    ("%label", Value::str(&label)),
                    ("@language", Value::str(&language)),
                ],
            ),
            "status",
        );
        crate::media_form::log_media(
            &self.services,
            &self.location,
            &self.ip,
            message,
            &[
                (
                    "@entity-type",
                    rupal_logger::LogValue::Translatable("media item".into()),
                ),
                ("%label", label.into()),
                ("@language", language.into()),
            ],
            "",
        )
        .await;
        state.redirect = Some(rupal_routing::Url::from_route(
            "entity.media.canonical",
            arr(&[("media", Value::Int(id))]),
            arr(&[(
                "language",
                Value::str(&media.default_translation_langcode()),
            )]),
        ));
        Ok(())
    }
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn needs_request() -> PageError {
    PageError::NotImplemented("media forms need the request".into())
}

/// `entity_form.media.delete` (`entity.media.delete_form`).
#[plugin(Controller, id = "entity_form.media.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.media.delete"),
})]
#[derive(Debug)]
pub struct MediaDeleteController;

impl CreatePlugin<Controller> for MediaDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut media = load_media(request, ctx).await?;
            // EntityConverter: getTranslationFromContext().
            media.switch_translation(&ctx.request.language.content);
            let form = MediaDeleteForm {
                media,
                languages: entity_form::translation::language_names(ctx),
                uid: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: ctx
                    .config
                    .string("system.site", &["default_langcode"])
                    .unwrap_or_else(|| "en".into()),
                services: request.services.clone(),
                location: format!(
                    "http://{}{}",
                    rupal_page::form::http_host(ctx),
                    request.request_uri
                ),
                ip: request.client_ip.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `$media->delete()` by ID for the "Delete all media items" batch of the
/// uninstall page.
fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let t = rupal_entity::entity_type::entity_type("media")
            .ok_or_else(|| "no media entity type".to_owned())?;
        let storage = SqlContentEntityStorage::new(&request.services.conn, t)
            .await
            .map_err(|e| e.to_string())?;
        let Some(media) = storage.load_entity(id).await.map_err(|e| e.to_string())? else {
            return Ok(());
        };
        delete_media(&request.services, &media).await
    })
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "media",
        delete: delete_registered,
    }
}
