//! Date formats: `DateFormatListBuilder`
//! (`entity.date_format.collection`, `/admin/config/regional/date-time`),
//! `DateFormatAddForm`/`DateFormatEditForm` (`DateFormatFormBase`) and the
//! delete form. Locked formats (`html_*`, `fallback`) have no operations
//! (DateFormatAccessControlHandler). The pattern preview of
//! `drupal.system.date` is not ported (the "Displayed as" text stays
//! empty without JS in PHP too).

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

const PREFIX: &str = "core.date_format.";
const COLLECTION: &str = "entity.date_format.collection";
/// The `#machine_name['exists']` callback name.
const EXISTS: &str = "Drupal\\system\\Form\\DateFormatFormBase::exists";

fn locked(format: &PhpArray) -> bool {
    admin_list::truthy(format.get("locked"))
}

/// `DateFormatListBuilder::render()`.
async fn list_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let mut formats = admin_list::config_entities(&request.services.conn, PREFIX).await?;
    admin_list::sort_config_entities(&mut formats, "label");
    let now = request.services.time.request_time();
    let destination = "/admin/config/regional/date-time";
    let mut header = PhpArray::new();
    header.insert("label", t("Name", &[]));
    header.insert("pattern", t("Pattern", &[]));
    header.insert("operations", t("Operations", &[]));
    let mut rows = PhpArray::new();
    let mut objects = ctx.config.clone();
    for (id, f) in &formats {
        objects.objects.insert(format!("{PREFIX}{id}"), f.clone());
    }
    for (id, f) in &formats {
        let label = text(f.get("label"));
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&label));
        row.insert(
            "pattern",
            Value::str(&rupal_page::context::format_date(&objects, now, id, "", "")),
        );
        let mut ops = Vec::new();
        if !locked(f) && ctx.account.has_permission("administer site configuration") {
            ops.push((
                "edit",
                admin_list::operation(
                    t("Edit", &[]),
                    &admin_list::route_url(
                        "entity.date_format.edit_form",
                        &[("date_format", id)],
                        Some(destination),
                    ),
                ),
            ));
            ops.push((
                "delete",
                admin_list::operation(
                    t("Delete", &[]),
                    &admin_list::route_url(
                        "entity.date_format.delete_form",
                        &[("date_format", id)],
                        Some(destination),
                    ),
                ),
            ));
        }
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.insert(id.as_str(), Value::Array(row));
    }
    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t(
            "There are no @label yet.",
            &[("@label", Value::str("date formats"))],
        ),
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:date_format_list"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&arr(&[("table", Value::Array(table))]))
}

rupal_page::request_controller!(
    /// `entity_list.date_format` (`entity.date_format.collection`).
    DateFormatListController,
    "entity_list.date_format",
    |ctx, request| { list_page(ctx, request).await }
);

/// `DateFormatAddForm`/`DateFormatEditForm`.
#[derive(Debug, Clone)]
pub struct DateFormatForm {
    /// The format's values (empty for a new one).
    pub values: PhpArray,
    /// Whether the format is new.
    pub is_new: bool,
    /// The site's default language (a new format's `langcode`).
    pub langcode: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for DateFormatForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "date_format_add_form".into()
        } else {
            "date_format_edit_form".into()
        }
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
                    "Edit date format %format",
                    &[("%format", Value::str(&text(v.get("label"))))],
                ),
            );
        }
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", Value::str("Name")),
                ("#maxlength", Value::Int(100)),
                ("#description", t("Name of the date format", &[])),
                ("#default_value", Value::str(&text(v.get("label")))),
            ])),
        );
        form.insert(
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                (
                    "#description",
                    t(
                        "A unique machine-readable name. Can only contain lowercase letters, numbers, and underscores.",
                        &[],
                    ),
                ),
                ("#disabled", Value::Bool(!self.is_new)),
                ("#default_value", Value::str(&text(v.get("id")))),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str(EXISTS)),
                        ("replace_pattern", Value::str("([^a-z0-9_]+)|(^custom$)")),
                        (
                            "error",
                            t(
                                "The machine-readable name must be unique, and can only contain lowercase letters, numbers, and underscores. Additionally, it can not be the reserved word \"custom\".",
                                &[],
                            ),
                        ),
                    ])),
                ),
            ])),
        );
        form.insert(
            "date_format_pattern",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Format string", &[])),
                ("#maxlength", Value::Int(100)),
                (
                    "#description",
                    t(
                        "A user-defined date format. See the <a href=\"https://www.php.net/manual/datetime.format.php#refsect1-datetime.format-parameters\">PHP manual</a> for available options.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
                ("#default_value", Value::str(&text(v.get("pattern")))),
            ])),
        );
        form.insert(
            "langcode",
            Value::Array(arr(&[
                ("#type", Value::str("language_select")),
                ("#title", t("Language", &[])),
                ("#languages", Value::Int(3)),
                (
                    "#default_value",
                    Value::str(&if self.is_new {
                        self.langcode.clone()
                    } else {
                        text(v.get("langcode"))
                    }),
                ),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                (
                    "#value",
                    t(
                        if self.is_new {
                            "Add format"
                        } else {
                            "Save format"
                        },
                        &[],
                    ),
                ),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // DateFormatFormBase::validateForm(): the unchanged pattern of the
        // edited format.
        let pattern = text(state.get_value("date_format_pattern"));
        if !self.is_new && text(self.values.get("pattern")) == pattern.trim() {
            ctx.messenger.add_message(
                t(
                    "The existing format/name combination has not been altered.",
                    &[],
                ),
                "status",
            );
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut values = self.values.clone();
        if self.is_new {
            values.insert("id", Value::str(&text(state.get_value("id"))));
            values.insert("locked", Value::Bool(false));
        }
        values.insert("label", Value::str(&text(state.get_value("label"))));
        values.insert(
            "pattern",
            Value::str(text(state.get_value("date_format_pattern")).trim()),
        );
        values.insert("langcode", Value::str(&text(state.get_value("langcode"))));
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        let langcode = text(values.get("langcode"));
        config_entity::save(&self.conn, "date_format", values, &langcode, self.is_new)
            .await
            .map_err(rupal_form::FormError::Database)?;
        ctx.messenger.add_message(
            t(
                if self.is_new {
                    "Custom date format added."
                } else {
                    "Custom date format updated."
                },
                &[],
            ),
            "status",
        );
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

async fn load(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<(String, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("date_format")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let format = admin_list::config_object(&request.services.conn, &format!("{PREFIX}{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    Ok((id, format))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let values = if is_new {
        PhpArray::new()
    } else {
        load(ctx, request).await?.1
    };
    let form = DateFormatForm {
        values,
        is_new,
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        conn: Arc::clone(&request.services.conn),
    };
    let existing: Vec<String> = admin_list::config_entities(&request.services.conn, PREFIX)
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
    /// `entity_form.date_format.add` (`system.date_format_add`).
    DateFormatAddController,
    "entity_form.date_format.add",
    |ctx, request| { form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.date_format.edit` (`entity.date_format.edit_form`).
    DateFormatEditController,
    "entity_form.date_format.edit",
    |ctx, request| { form_page(ctx, request, false).await }
);

rupal_page::request_controller!(
    /// `entity_form.date_format.delete` (`entity.date_format.delete_form`).
    DateFormatDeleteController,
    "entity_form.date_format.delete",
    |ctx, request| {
        let (id, format) = load(ctx, request).await?;
        let form = config_entity::DeleteForm {
            form_id: "date_format_delete_form".into(),
            entity_type: "date_format".into(),
            provider: "system".into(),
            singular_label: "date format".into(),
            label: text(format.get("label")),
            id,
            collection_route: COLLECTION.into(),
            conn: Arc::clone(&request.services.conn),
            log: LogContext::of(ctx, request),
        };
        admin_list::form(&form, ctx, request).await
    }
);
