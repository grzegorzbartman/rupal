//! `CommentTypeListBuilder` (`entity.comment_type.collection`,
//! `/admin/structure/comment`): comment type, description,
//! target entity type and the operations (edit and delete; the Field UI
//! operations of `field_ui_entity_operation()` for users with the Field UI
//! permissions). `CommentTypeForm` (add and edit; a new
//! type gets `CommentManager::addBodyField()`) and `CommentTypeDeleteForm`
//! (refused while comments or comment fields use the type; else the type
//! with its fields and displays). With content_translation the form answers
//! 501 (its language settings are not ported).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// The collection route.
const COLLECTION: &str = "entity.comment_type.collection";
/// The `#machine_name['exists']` callback name.
const EXISTS: &str = "\\Drupal\\comment\\Entity\\CommentType::load";

async fn type_list(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let mut types = admin_list::config_entities(&request.services.conn, "comment.type.").await?;
    admin_list::sort_config_entities(&mut types, "label");
    let mut header = PhpArray::new();
    header.insert("type", t("Comment type", &[]));
    header.insert("description", t("Description", &[]));
    header.insert("target", t("Target entity type", &[]));
    header.insert("operations", t("Operations", &[]));
    let destination = "/admin/structure/comment";
    let mut rows = PhpArray::new();
    for (id, c) in &types {
        let target = text(c.get("target_entity_type_id"));
        let target_label = rupal_entity::entity_type::entity_type(&target)
            .map_or_else(|| target.clone(), |t| t.label.to_owned());
        let mut ops = vec![(
            "edit",
            admin_list::operation(
                t("Edit", &[]),
                &admin_list::route_url(
                    "entity.comment_type.edit_form",
                    &[("comment_type", id)],
                    Some(destination),
                ),
            ),
        )];
        if ctx.module_exists("field_ui") {
            for (key, title, route, permission) in [
                (
                    "manage-fields",
                    "Manage fields",
                    "entity.comment.field_ui_fields",
                    "administer comment fields",
                ),
                (
                    "manage-form-display",
                    "Manage form display",
                    "entity.entity_form_display.comment.default",
                    "administer comment form display",
                ),
                (
                    "manage-display",
                    "Manage display",
                    "entity.entity_view_display.comment.default",
                    "administer comment display",
                ),
            ] {
                if ctx.account.has_permission(permission) {
                    ops.push((
                        key,
                        admin_list::operation(
                            t(title, &[]),
                            &admin_list::route_url(route, &[("comment_type", id)], None),
                        ),
                    ));
                }
            }
        }
        ops.push((
            "delete",
            admin_list::operation(
                t("Delete", &[]),
                &admin_list::route_url(
                    "entity.comment_type.delete_form",
                    &[("comment_type", id)],
                    Some(destination),
                ),
            ),
        ));
        let mut row = PhpArray::new();
        row.insert("type", Value::str(&text(c.get("label"))));
        row.insert(
            "description",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[("#markup", Value::str(&text(c.get("description"))))])),
            )])),
        );
        row.insert("target", Value::str(&target_label));
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.push(Value::Array(row));
    }
    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t(
            "There are no @label yet.",
            &[("@label", Value::str("comment types"))],
        ),
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:comment_type_list"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&arr(&[("table", Value::Array(table))]))
}

rupal_page::request_controller!(
    /// `entity_list.comment_type` (`entity.comment_type.collection`).
    CommentTypeListController,
    "entity_list.comment_type",
    |ctx, request| { type_list(ctx, request).await }
);

/// The entity types a new comment type may target (`CommentTypeForm`: an
/// integer ID and a `field_ui_base_route`), in `getDefinitions()` order.
const TARGETS: &[(&str, &str, &str)] = &[
    ("block_content", "block_content", "Content block"),
    ("comment", "comment", "Comment"),
    ("media", "media", "Media"),
    ("node", "node", "Content"),
    ("taxonomy_term", "taxonomy", "Taxonomy term"),
    ("user", "user", "User"),
];

/// The display spec of a comment bundle (`addBodyField()`, the delete):
/// the `subject` form widget, the `author` form and `links` view extra
/// fields.
fn display_spec(
    context: rupal_field::crud::DisplayContext,
    bundle: &str,
    config_fields: Vec<(String, String)>,
    langcode: &str,
) -> rupal_field::crud::DisplaySpec {
    use rupal_field::entity_view::{ExtraField, FieldDisplayDefault};
    let (base_fields, extra) = match context {
        rupal_field::crud::DisplayContext::Form => (
            vec![FieldDisplayDefault {
                name: "subject".into(),
                configurable: true,
                options: arr(&[
                    ("type", Value::str("string_textfield")),
                    ("weight", Value::Int(10)),
                ]),
            }],
            vec![ExtraField {
                name: "author".into(),
                weight: -2,
                visible: true,
            }],
        ),
        rupal_field::crud::DisplayContext::View => (
            Vec::new(),
            vec![ExtraField {
                name: "links".into(),
                weight: 100,
                visible: true,
            }],
        ),
    };
    rupal_field::crud::DisplaySpec {
        context,
        entity_type: "comment".into(),
        bundle: bundle.into(),
        mode: "default".into(),
        base_fields,
        extra,
        config_fields,
        bundle_config: format!("comment.type.{bundle}").into(),
        langcode: langcode.into(),
        mode_config: None,
    }
}

/// `CommentManager::addBodyField()`: the `comment_body` field of a new
/// comment type and its default form and view display components.
///
/// # Errors
///
/// A config or database error.
pub async fn add_body_field(
    conn: &rupal_database::Connection,
    bundle: &str,
    langcode: &str,
) -> Result<(), rupal_field::crud::CrudError> {
    use rupal_field::crud;
    let name = format!("field.field.comment.{bundle}.comment_body");
    if crud::read_config(conn, &name).await?.is_some() {
        return Ok(());
    }
    let Some(storage) = crud::read_config(conn, "field.storage.comment.comment_body").await? else {
        return Ok(());
    };
    let type_id = text(storage.get("type"));
    let mut field = crud::new_field(
        "comment",
        bundle,
        "comment_body",
        &type_id,
        "Comment",
        &format!("comment.type.{bundle}").into(),
    )?;
    field.insert("required", Value::Bool(true));
    // `FieldConfigBase::$translatable` defaults to TRUE.
    field.insert("translatable", Value::Bool(true));
    crud::create_field(conn, field, langcode).await?;
    let fields = vec![("comment_body".to_owned(), type_id)];
    let mut form = crud::EntityDisplay::load(
        conn,
        display_spec(crud::DisplayContext::Form, bundle, fields.clone(), langcode),
    )
    .await?;
    form.set_component(
        "comment_body",
        arr(&[("type", Value::str("text_textarea"))]),
    );
    form.save(conn).await?;
    let mut view = crud::EntityDisplay::load(
        conn,
        display_spec(crud::DisplayContext::View, bundle, fields, langcode),
    )
    .await?;
    view.set_component(
        "comment_body",
        arr(&[
            ("label", Value::str("hidden")),
            ("type", Value::str("text_default")),
            ("weight", Value::Int(0)),
        ]),
    );
    view.save(conn).await
}

/// `CommentTypeForm` (add and edit).
#[derive(Debug, Clone)]
pub struct CommentTypeForm {
    /// The type's values (empty for a new one).
    pub values: PhpArray,
    /// Whether the type is new.
    pub is_new: bool,
    /// The enabled modules (the target entity types).
    pub modules: Vec<String>,
    /// The site's default language.
    pub langcode: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context of the request.
    pub log: LogContext,
}

#[async_trait]
impl FormInterface for CommentTypeForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "comment_type_add_form".into()
        } else {
            "comment_type_edit_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("comment_type_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.values;
        if !self.is_new {
            form.insert(
                "#title",
                t(
                    "Edit %label comment type",
                    &[("%label", Value::str(&text(v.get("label"))))],
                ),
            );
        }
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Label", &[])),
                ("#maxlength", Value::Int(255)),
                ("#default_value", Value::str(&text(v.get("label")))),
                (
                    "#description",
                    t(
                        "The human-readable name for this comment type, displayed on the <em>Comment types</em> page.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        form.insert(
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&text(v.get("id")))),
                (
                    "#machine_name",
                    Value::Array(arr(&[("exists", Value::str(EXISTS))])),
                ),
                (
                    "#description",
                    t(
                        "Unique machine-readable name: lowercase letters, numbers, and underscores only.",
                        &[],
                    ),
                ),
                ("#maxlength", Value::Int(32)),
                ("#disabled", Value::Bool(!self.is_new)),
            ])),
        );
        form.insert(
            "description",
            Value::Array(arr(&[
                ("#type", Value::str("textarea")),
                ("#default_value", Value::str(&text(v.get("description")))),
                (
                    "#description",
                    t("Displays on the <em>Comment types</em> page.", &[]),
                ),
                ("#title", t("Description", &[])),
            ])),
        );
        if self.is_new {
            let mut options = PhpArray::new();
            for (id, module, label) in TARGETS {
                if self.modules.iter().any(|m| m == module) {
                    options.insert(*id, Value::str(label));
                }
            }
            form.insert(
                "target_entity_type_id",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#default_value", Value::Null),
                    ("#title", t("Target entity type", &[])),
                    ("#required", Value::Bool(true)),
                    ("#empty_value", Value::str("_none")),
                    ("#options", Value::Array(options)),
                    (
                        "#description",
                        t(
                            "The target entity type can not be changed after the comment type has been created.",
                            &[],
                        ),
                    ),
                ])),
            );
        } else {
            let target = text(v.get("target_entity_type_id"));
            let label = TARGETS
                .iter()
                .find(|(id, _, _)| *id == target)
                .map_or(target.as_str(), |(_, _, l)| l)
                .to_owned();
            let item = arr(&[
                ("#type", Value::str("item")),
                ("#markup", Value::str(&label)),
                ("#title", t("Target entity type", &[])),
            ]);
            form.insert("target_entity_type_id_display", Value::Array(item));
        }
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = rupal_form::FormError::Database;
        let mut values = self.values.clone();
        let id = if self.is_new {
            text(state.get_value("id"))
        } else {
            text(values.get("id"))
        };
        values.insert("id", Value::str(&id));
        values.insert("label", Value::str(&text(state.get_value("label"))));
        if self.is_new {
            values.insert(
                "target_entity_type_id",
                Value::str(&text(state.get_value("target_entity_type_id"))),
            );
        }
        values.insert(
            "description",
            Value::str(&text(state.get_value("description"))),
        );
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        let langcode = if self.is_new {
            self.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        let saved = config_entity::save(&self.conn, "comment_type", values, &langcode, self.is_new)
            .await
            .map_err(db)?;
        let label = text(saved.get("label"));
        let edit = format!("/admin/structure/comment/manage/{id}");
        let link = format!("<a href=\"{edit}\">{}</a>", to_str(&t("Edit", &[])));
        let message = if self.is_new {
            add_body_field(&self.conn, &id, &langcode)
                .await
                .map_err(|e| db(e.to_string()))?;
            "Comment type %label has been added."
        } else {
            "Comment type %label has been updated."
        };
        ctx.messenger
            .add_message(t(message, &[("%label", Value::str(&label))]), "status");
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Notice,
                "comment",
                message,
                &[("%label", label.clone())],
                &link,
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

async fn load_type(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<(String, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("comment_type")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let values = admin_list::config_object(&request.services.conn, &format!("comment.type.{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    Ok((id, values))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    if ctx.module_exists("content_translation") {
        return Err(PageError::NotImplemented(
            "the comment type form with content_translation (language settings)".into(),
        ));
    }
    let values = if is_new {
        PhpArray::new()
    } else {
        load_type(ctx, request).await?.1
    };
    let form = CommentTypeForm {
        values,
        is_new,
        modules: ctx.modules.clone(),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        conn: Arc::clone(&request.services.conn),
        log: LogContext::of(ctx, request),
    };
    let existing: Vec<String> =
        admin_list::config_entities(&request.services.conn, "comment.type.")
            .await?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `entity_form.comment_type.add` (`entity.comment_type.add_form`).
    CommentTypeAddController,
    "entity_form.comment_type.add",
    |ctx, request| { form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.comment_type.edit` (`entity.comment_type.edit_form`).
    CommentTypeEditController,
    "entity_form.comment_type.edit",
    |ctx, request| { form_page(ctx, request, false).await }
);

/// `CommentTypeDeleteForm`: refused while comments or comment fields use
/// the type; else `EntityDeleteForm` and the bundle's fields and displays
/// (`ConfigEntityBundleBase::preDelete()`, `field_entity_bundle_delete()`).
#[derive(Debug, Clone)]
pub struct CommentTypeDeleteForm {
    /// The type's ID.
    pub id: String,
    /// The type's values.
    pub values: PhpArray,
    /// The refusal text (empty: the type can be deleted).
    pub caption: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context of the request.
    pub log: LogContext,
}

#[async_trait]
impl FormInterface for CommentTypeDeleteForm {
    fn form_id(&self) -> String {
        "comment_type_delete_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if !self.caption.is_empty() {
            form.insert(
                "description",
                Value::Array(arr(&[("#markup", Value::str(&self.caption))])),
            );
            return Ok(form);
        }
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        Ok(config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("comment type")),
                    ("%label", Value::str(&text(self.values.get("label")))),
                ],
            ),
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
        let prefix = format!("field.field.comment.{bundle}.");
        for name in crud::list_config(&self.conn, &prefix)
            .await
            .map_err(|e| db(e.to_string()))?
        {
            let field = name.trim_start_matches(&prefix).to_owned();
            crud::delete_field(&self.conn, Vec::new(), "comment", bundle, &field)
                .await
                .map_err(|e| db(e.to_string()))?;
        }
        for prefix in [
            format!("core.entity_form_display.comment.{bundle}."),
            format!("core.entity_view_display.comment.{bundle}."),
            format!("core.base_field_override.comment.{bundle}."),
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
        config_entity::delete(&self.conn, "comment_type", bundle)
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
        let label = text(self.values.get("label"));
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("comment type")),
                    ("%label", Value::str(&label)),
                ],
            ),
            "status",
        );
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "comment",
                "@entity-type %label has been deleted.",
                &[
                    ("@entity-type", "comment type".to_owned()),
                    ("%label", label),
                ],
                "",
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

/// The refusal text of `CommentTypeDeleteForm::buildForm()`.
async fn delete_caption(
    conn: &Arc<rupal_database::Connection>,
    id: &str,
    values: &PhpArray,
) -> Result<String, PageError> {
    let label = text(values.get("label"));
    let target = text(values.get("target_entity_type_id"));
    let mut caption = String::new();
    // CommentManager::getFields(): the comment field storages of the target
    // type, here the storages whose `comment_type` is this type.
    for (_, storage) in
        admin_list::config_entities(conn, &format!("field.storage.{target}.")).await?
    {
        if text(storage.get("type")) != "comment" {
            continue;
        }
        let comment_type = storage
            .get("settings")
            .and_then(Value::as_array)
            .map(|s| text(s.get("comment_type")))
            .unwrap_or_default();
        if comment_type == id {
            caption.push_str(&format!(
                "<p>{}</p>",
                to_str(&t(
                    "%label is used by the %field field on your site. You can not remove this comment type until you have removed the field.",
                    &[
                        ("%label", Value::str(&label)),
                        ("%field", Value::str(&text(storage.get("field_name")))),
                    ],
                ))
            ));
        }
    }
    let count = conn
        .fetch_field(
            "SELECT COUNT(*) FROM {comment} WHERE [comment_type] = :t",
            &rupal_database::args![":t" => id.to_owned()],
        )
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if count > 0 {
        #[allow(clippy::cast_precision_loss)]
        let form = rupal_string_translation::format_plural(
            count as f64,
            "%label is used by 1 comment on your site. You can not remove this comment type until you have removed all of the %label comments.",
            "%label is used by @count comments on your site. You may not remove %label until you have removed all of the %label comments.",
            "",
            None,
        );
        caption.push_str(&format!(
            "<p>{}</p>",
            rupal_form::php::format(
                &form,
                &[
                    ("%label", Value::str(&label)),
                    ("@count", Value::Int(count)),
                ],
            )
        ));
    }
    Ok(caption)
}

rupal_page::request_controller!(
    /// `entity_form.comment_type.delete` (`entity.comment_type.delete_form`).
    CommentTypeDeleteController,
    "entity_form.comment_type.delete",
    |ctx, request| {
        let (id, values) = load_type(ctx, request).await?;
        let caption = delete_caption(&request.services.conn, &id, &values).await?;
        let form = CommentTypeDeleteForm {
            id,
            values,
            caption,
            conn: Arc::clone(&request.services.conn),
            log: LogContext::of(ctx, request),
        };
        admin_list::form(&form, ctx, request).await
    }
);
