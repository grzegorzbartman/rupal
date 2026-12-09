//! Roles: `RoleListBuilder` (`entity.user_role.collection`,
//! `/admin/people/roles`: a `DraggableListBuilder` form, form ID
//! `user_admin_roles_form`), `RoleForm` (add and edit) and the role delete
//! form.
//!
//! `RoleForm::save()` also creates the `user_add_role_action.<rid>` and
//! `user_remove_role_action.<rid>` actions of a new role. Deleting a role
//! deletes those two actions (the config that depends on the role) and
//! removes the role from the users that have it (`user_user_role_delete()`);
//! other config that depends on the role answers 501.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::permissions::PermissionDef;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::permissions::{roles, save_role, site_permissions};

const COLLECTION: &str = "entity.user_role.collection";
/// The `#machine_name['exists']` callback (`Role::load`).
const EXISTS: &str = "\\Drupal\\user\\Entity\\Role::load";
const LOCKED: [&str; 2] = ["anonymous", "authenticated"];

/// `RoleListBuilder` as a form (`DraggableListBuilderTrait::buildForm()`).
#[derive(Debug, Clone)]
pub struct RoleListForm {
    /// The roles in sort order.
    pub roles: Vec<(String, PhpArray)>,
    /// The permission definitions (a weight change saves the role).
    pub defs: Vec<PermissionDef>,
    /// The active theme (element info of the operations).
    pub theme: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for RoleListForm {
    fn form_id(&self) -> String {
        "user_admin_roles_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut header = PhpArray::new();
        header.insert("label", t("Name", &[]));
        header.insert("weight", t("Weight", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#empty",
                t(
                    "There are no @label yet.",
                    &[("@label", Value::str("roles"))],
                ),
            ),
            (
                "#tabledrag",
                Value::Array(arr(&[(
                    "0",
                    Value::Array(arr(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("weight")),
                    ])),
                )])),
            ),
        ]);
        let delta = if self.roles.len() > 20 {
            i64::try_from(self.roles.len().div_ceil(2)).unwrap_or(10)
        } else {
            10
        };
        let destination = "/admin/people/roles";
        for (rid, r) in &self.roles {
            let label = text(r.get("label"));
            let weight = r.get("weight").and_then(Value::as_int).unwrap_or(0);
            let mut ops = vec![(
                "edit",
                admin_list::operation(
                    t("Edit", &[]),
                    &admin_list::route_url(
                        "entity.user_role.edit_form",
                        &[("user_role", rid)],
                        Some(destination),
                    ),
                ),
            )];
            ops.push((
                "permissions",
                admin_list::operation(
                    t("Edit permissions", &[]),
                    &admin_list::route_url(
                        "entity.user_role.edit_permissions_form",
                        &[("user_role", rid)],
                        None,
                    ),
                ),
            ));
            if !LOCKED.contains(&rid.as_str()) {
                ops.push((
                    "delete",
                    admin_list::operation(
                        t("Delete", &[]),
                        &admin_list::route_url(
                            "entity.user_role.delete_form",
                            &[("user_role", rid)],
                            Some(destination),
                        ),
                    ),
                ));
            }
            let row = arr(&[
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["draggable"]))])),
                ),
                ("#weight", Value::Int(weight)),
                (
                    "label",
                    Value::Array(arr(&[("#plain_text", Value::str(&label))])),
                ),
                (
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#title",
                            t("Weight for @title", &[("@title", Value::str(&label))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::Int(weight)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["weight"]))])),
                        ),
                        ("#delta", Value::Int(delta)),
                    ])),
                ),
                (
                    "operations",
                    Value::Array({
                        let mut cell = admin_list::operations_cell(ops, &self.theme)
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        // A form table cell: the operations element itself.
                        cell.remove("data")
                            .and_then(|d| d.as_array().cloned())
                            .unwrap_or_else(|| std::mem::take(&mut cell))
                    }),
                ),
            ]);
            table.insert(rid.as_str(), Value::Array(row));
        }
        form.insert("entities", Value::Array(table));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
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
        let values = state
            .get_value("entities")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (rid, role) in &self.roles {
            let Some(new) = values
                .get(rid.as_str())
                .and_then(Value::as_array)
                .and_then(|v| v.get("weight"))
                .map(|w| rupal_form::php::to_str(w).parse::<i64>().unwrap_or(0))
            else {
                continue;
            };
            // Save the entity only when its weight changed.
            if role.get("weight").and_then(Value::as_int) == Some(new) {
                continue;
            }
            let mut role = role.clone();
            role.insert("weight", Value::Int(new));
            let langcode = text(role.get("langcode"));
            save_role(&self.conn, role, &self.defs, false, &langcode)
                .await
                .map_err(rupal_form::FormError::Database)?;
        }
        ctx.messenger
            .add_message(t("The role settings have been updated.", &[]), "status");
        Ok(())
    }
}

async fn list_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let form = RoleListForm {
        roles: roles(conn).await?,
        defs: site_permissions(ctx, conn).await?,
        theme: ctx.theme.clone(),
        conn: Arc::clone(conn),
    };
    admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `entity_list.user_role` (`entity.user_role.collection`).
    RoleListController,
    "entity_list.user_role",
    |ctx, request| { list_page(ctx, request).await }
);

/// `RoleForm`.
#[derive(Debug, Clone)]
pub struct RoleForm {
    /// The role's values (empty for a new role).
    pub values: PhpArray,
    /// Whether the role is new.
    pub is_new: bool,
    /// The permission definitions.
    pub defs: Vec<PermissionDef>,
    /// The site's default language.
    pub langcode: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context.
    pub log: LogContext,
}

/// An action config entity of `RoleForm::save()`.
fn role_action(rid: &str, add: bool, label: &str) -> PhpArray {
    let (kind, text) = if add {
        ("add", "Add the @label role to the selected users")
    } else {
        ("remove", "Remove the @label role from the selected users")
    };
    let mut config = PhpArray::new();
    config.insert("rid", Value::str(rid));
    let mut deps = PhpArray::new();
    deps.insert("config", list(&[&format!("user.role.{rid}")]));
    deps.insert("module", list(&["user"]));
    arr(&[
        ("id", Value::str(&format!("user_{kind}_role_action.{rid}"))),
        (
            "label",
            Value::str(&rupal_form::php::to_str(&t(
                text,
                &[("@label", Value::str(label))],
            ))),
        ),
        ("type", Value::str("user")),
        ("plugin", Value::str(&format!("user_{kind}_role_action"))),
        ("configuration", Value::Array(config)),
        ("dependencies", Value::Array(deps)),
    ])
}

#[async_trait]
impl FormInterface for RoleForm {
    fn form_id(&self) -> String {
        "user_role_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let v = &self.values;
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Role name", &[])),
                ("#default_value", Value::str(&text(v.get("label")))),
                ("#size", Value::Int(30)),
                ("#required", Value::Bool(true)),
                ("#maxlength", Value::Int(64)),
                (
                    "#description",
                    t(
                        "The name for this role. Example: \"Moderator\", \"Editorial board\", \"Site architect\".",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert(
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&text(v.get("id")))),
                ("#required", Value::Bool(true)),
                ("#disabled", Value::Bool(!self.is_new)),
                ("#size", Value::Int(30)),
                ("#maxlength", Value::Int(166)),
                (
                    "#machine_name",
                    Value::Array(arr(&[(
                        "exists",
                        list(&["\\Drupal\\user\\Entity\\Role", "load"]),
                    )])),
                ),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        if !self.is_new && !LOCKED.contains(&text(v.get("id")).as_str()) {
            let url = admin_list::route_url(
                "entity.user_role.delete_form",
                &[("user_role", &text(v.get("id")))],
                None,
            );
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["button", "button--danger"]))])),
                    ),
                    ("#url", rupal_theme::values::url_value(&url)),
                ])),
            );
        }
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = rupal_form::FormError::Database;
        let mut values = self.values.clone();
        let rid = if self.is_new {
            text(state.get_value("id"))
        } else {
            text(values.get("id"))
        };
        let label = text(state.get_value("label")).trim().to_owned();
        values.insert("id", Value::str(&rid));
        values.insert("label", Value::str(&label));
        if self.is_new {
            values.insert("permissions", Value::Array(PhpArray::new()));
            // Role::preSave(): the weight of a new role makes it last.
            let max = crate::permissions::roles(&self.conn)
                .await
                .map_err(|e| err(e.to_string()))?
                .iter()
                .map(|(_, r)| r.get("weight").and_then(Value::as_int).unwrap_or(0))
                .fold(0, |max, w| if max > w { max } else { w + 1 });
            values.insert("weight", Value::Int(max));
        }
        let langcode = if self.is_new {
            self.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        save_role(&self.conn, values, &self.defs, self.is_new, &langcode)
            .await
            .map_err(err)?;
        if !LOCKED.contains(&rid.as_str()) {
            for add in [true, false] {
                let action = role_action(&rid, add, &label);
                let name = format!("system.action.{}", text(action.get("id")));
                if admin_list::config_object(&self.conn, &name)
                    .await
                    .map_err(|e| err(e.to_string()))?
                    .is_none()
                {
                    rupal_page::config_entity::save(&self.conn, "action", action, &langcode, true)
                        .await
                        .map_err(err)?;
                }
            }
        }
        let args = [("%label", Value::str(&label))];
        let edit =
            admin_list::route_url("entity.user_role.edit_form", &[("user_role", &rid)], None);
        let link = format!(
            "<a href=\"/admin/people/roles/manage/{}\">{}</a>",
            rupal_component::html::escape(&rid),
            rupal_form::php::to_str(&t("Edit", &[]))
        );
        let _ = edit;
        let (message, log) = if self.is_new {
            ("Role %label has been added.", "Role %label has been added.")
        } else {
            (
                "Role %label has been updated.",
                "Role %label has been updated.",
            )
        };
        ctx.messenger.add_message(t(message, &args), "status");
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Info,
                "user",
                log,
                &[("%label", label.clone())],
                &link,
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

async fn load_role(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<(String, PhpArray), PageError> {
    let rid = ctx
        .request
        .raw_parameter("user_role")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let role = admin_list::config_object(&request.services.conn, &format!("user.role.{rid}"))
        .await?
        .ok_or(PageError::NotFound)?;
    Ok((rid, role))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let is_new = ctx.request.raw_parameter("user_role").is_none();
    let values = if is_new {
        PhpArray::new()
    } else {
        load_role(ctx, request).await?.1
    };
    let conn = &request.services.conn;
    let form = RoleForm {
        values,
        is_new,
        defs: site_permissions(ctx, conn).await?,
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        conn: Arc::clone(conn),
        log: LogContext::of(ctx, request),
    };
    let existing: Vec<String> = roles(conn).await?.into_iter().map(|(id, _)| id).collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `entity_form.user_role.default` (`user.role_add`, `entity.user_role.edit_form`).
    RoleFormController,
    "entity_form.user_role.default",
    |ctx, request| { form_page(ctx, request).await }
);

/// The role delete form (`EntityDeleteForm`): deletes the role's actions,
/// the role, and the role from its users.
#[derive(Debug, Clone)]
pub struct RoleDeleteForm {
    /// The role ID.
    pub rid: String,
    /// Its label.
    pub label: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context.
    pub log: LogContext,
}

/// The config that may depend on a role and is deleted with it.
fn deletable_dependent(name: &str, rid: &str) -> bool {
    name == format!("system.action.user_add_role_action.{rid}")
        || name == format!("system.action.user_remove_role_action.{rid}")
}

/// Deletes a role: its actions, the role, the `user__roles` rows
/// (`user_user_role_delete()`); the `config:user_role_list` and `user`
/// cache tags are invalidated.
///
/// # Errors
///
/// Other dependent config (not ported), a config or database error.
pub async fn delete_role(conn: &rupal_database::Connection, rid: &str) -> Result<(), String> {
    let name = format!("user.role.{rid}");
    let deps = rupal_page::config_entity::dependents(conn, &name).await?;
    let others: Vec<&String> = deps
        .iter()
        .filter(|d| !deletable_dependent(d, rid))
        .collect();
    if !others.is_empty() {
        return Err(format!(
            "config that depends on the role {rid} ({}): its update on the role's removal is not ported to Rupal",
            others
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for action in deps {
        let id = action.trim_start_matches("system.action.");
        rupal_page::config_entity::delete(conn, "action", id).await?;
    }
    rupal_page::config_entity::delete(conn, "user_role", rid).await?;
    if conn
        .table_exists("user__roles")
        .await
        .map_err(|e| e.to_string())?
    {
        conn.query(
            "DELETE FROM {user__roles} WHERE [roles_target_id] = :rid",
            &rupal_database::args![":rid" => rid],
        )
        .await
        .map_err(|e| e.to_string())?;
        // UserStorage::deleteRoleReferences(): `resetCache()` of all users.
        rupal_entity::memory_cache::reset_cache_all(conn, "user").await;
    }
    rupal_page::config_entity::invalidate(conn, &["user_list".to_owned()]).await
}

#[async_trait]
impl FormInterface for RoleDeleteForm {
    fn form_id(&self) -> String {
        "user_role_delete_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        Ok(rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("role")),
                    ("%label", Value::str(&self.label)),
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
        delete_role(&self.conn, &self.rid)
            .await
            .map_err(rupal_form::FormError::Database)?;
        let args = [
            ("@entity-type", Value::str("role")),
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
                "user",
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", "role".into()),
                    ("%label", self.label.clone()),
                ],
                "",
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

rupal_page::request_controller!(
    /// `entity_form.user_role.delete` (`entity.user_role.delete_form`).
    RoleDeleteController,
    "entity_form.user_role.delete",
    |ctx, request| {
        let (rid, role) = load_role(ctx, request).await?;
        if LOCKED.contains(&rid.as_str()) {
            return Err(PageError::AccessDenied);
        }
        let form = RoleDeleteForm {
            label: text(role.get("label")),
            rid,
            conn: Arc::clone(&request.services.conn),
            log: LogContext::of(ctx, request),
        };
        admin_list::form(&form, ctx, request).await
    }
);

/// `ConfigEntityStorage::delete()` of a role for the "Delete all roles"
/// batch of the uninstall page.
fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    rid: &'a str,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(delete_role(&request.services.conn, rid))
}

inventory::submit! {
    rupal_page::entity_delete::ConfigEntityDelete {
        entity_type: "user_role",
        delete: delete_registered,
    }
}
