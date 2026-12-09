//! The permissions pages: `UserPermissionsForm`
//! (`user.admin_permissions`, `/admin/people/permissions`), its module
//! specific (`user.admin_permissions.module`) and role specific
//! (`entity.user_role.edit_permissions_form`) variants, and the role save
//! they share with the role forms ([`save_role`]: `Role::preSave()` and
//! `calculateDependencies()` on the permission registry of
//! [`rupal_page::permissions`]).
//!
//! Like PHP, the submit saves every role of the form (`changePermissions()`
//! then `save()`). With content_translation or rest enabled the form
//! answers 501: their permission callbacks are not ported.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::permissions::{PermissionDef, permissions};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

pub use rupal_page::permissions::{change_permissions, permission_config, save_role};

/// `PermissionHandler::getPermissions()` of the site, or 501 when an
/// enabled module's callbacks are not ported.
///
/// # Errors
///
/// [`PageError::NotImplemented`], a database error.
pub async fn site_permissions(
    ctx: &PageContext,
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<PermissionDef>, PageError> {
    let unported = rupal_page::permissions::unported_callbacks(&ctx.modules);
    if !unported.is_empty() {
        return Err(PageError::NotImplemented(format!(
            "the permission callbacks of {}",
            unported.join(", ")
        )));
    }
    Ok(permissions(&ctx.modules, &permission_config(conn).await?))
}

/// The roles (`user.role.*`) in `ConfigEntityBase::sort()` order.
///
/// # Errors
///
/// A config or database error.
pub async fn roles(
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<(String, PhpArray)>, PageError> {
    let mut roles = admin_list::config_entities(conn, "user.role.").await?;
    admin_list::sort_config_entities(&mut roles, "label");
    Ok(roles)
}

/// Which roles and permissions the form shows.
#[derive(Debug, Clone)]
pub enum Variant {
    /// Every role and permission.
    All,
    /// The permissions of these modules (`UserPermissionsModuleSpecificForm`).
    Modules(Vec<String>),
    /// One role (`UserPermissionsRoleSpecificForm`).
    Role(String),
    /// The permissions that depend on a bundle's config or on config that
    /// depends on it (`EntityPermissionsForm`: the names).
    Bundle(Vec<String>),
}

/// `UserPermissionsForm` and its variants.
#[derive(Debug, Clone)]
pub struct UserPermissionsForm {
    /// The variant.
    pub variant: Variant,
    /// The roles of the form (id, values).
    pub roles: Vec<(String, PhpArray)>,
    /// The permission definitions.
    pub defs: Vec<PermissionDef>,
    /// Whether the node module is enabled (`access content` moves there).
    pub node: bool,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
}

impl UserPermissionsForm {
    /// `permissionsByProvider()`: the permissions grouped by provider in
    /// sort order, `access content` moved before `view own unpublished
    /// content` of node when node is enabled.
    fn by_provider(&self) -> Vec<(String, String, Vec<&PermissionDef>)> {
        let mut groups: Vec<(String, String, Vec<&PermissionDef>)> = Vec::new();
        for d in &self.defs {
            if let Variant::Modules(m) = &self.variant
                && !m.contains(&d.provider)
            {
                continue;
            }
            // EntityPermissionsForm::permissionsByProvider().
            if let Variant::Bundle(names) = &self.variant
                && !d
                    .dependencies
                    .iter()
                    .filter(|(kind, _)| kind == "config")
                    .any(|(_, deps)| deps.iter().any(|n| names.contains(n)))
            {
                continue;
            }
            match groups.iter_mut().find(|(p, _, _)| *p == d.provider) {
                Some(g) => g.2.push(d),
                None => groups.push((d.provider.clone(), d.provider_name.clone(), vec![d])),
            }
        }
        if self.node
            && !matches!(self.variant, Variant::Bundle(_))
            && let Some(si) = groups.iter().position(|(p, _, _)| p == "system")
            && let Some(ai) = groups[si].2.iter().position(|d| d.name == "access content")
            && groups.iter().any(|(p, _, _)| p == "node")
        {
            let access = groups[si].2.remove(ai);
            if groups[si].2.is_empty() {
                groups.remove(si);
            }
            if let Some(node) = groups.iter_mut().find(|(p, _, _)| p == "node") {
                let offset = node
                    .2
                    .iter()
                    .position(|d| d.name == "view own unpublished content")
                    .unwrap_or(0);
                node.2.insert(offset, access);
            }
        }
        groups
    }
}

fn escape(s: &str) -> String {
    rupal_component::html::escape(s)
}

#[async_trait]
impl FormInterface for UserPermissionsForm {
    fn form_id(&self) -> String {
        "user_admin_permissions".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut role_names = PhpArray::new();
        for (rid, r) in &self.roles {
            role_names.insert(rid.as_str(), Value::str(&text(r.get("label"))));
        }
        form.insert(
            "role_names",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::Array(role_names)),
            ])),
        );
        let mut filters = arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["table-filter", "js-show"]))])),
            ),
        ]);
        filters.insert(
            "text",
            Value::Array(arr(&[
                ("#type", Value::str("search")),
                ("#title", t("Filter permissions", &[])),
                ("#title_display", Value::str("invisible")),
                ("#size", Value::Int(30)),
                ("#placeholder", t("Filter by permission name", &[])),
                ("#description", t("Enter permission name", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["table-filter-text"])),
                        ("data-table", Value::str("#permissions")),
                        ("autocomplete", Value::str("off")),
                    ])),
                ),
            ])),
        );
        form.insert("filters", Value::Array(filters));
        let mut header = PhpArray::new();
        header.push(t("Permission", &[]));
        for (_, r) in &self.roles {
            header.push(Value::Array(arr(&[
                ("data", Value::str(&text(r.get("label")))),
                ("class", list(&["checkbox"])),
            ])));
        }
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#empty", t("No permissions found.", &[])),
            ("#header", Value::Array(header)),
            ("#id", Value::str("permissions")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["permissions", "js-permissions"]))])),
            ),
            ("#sticky", Value::Bool(true)),
        ]);
        let colspan = i64::try_from(self.roles.len() + 1).unwrap_or(1);
        for (provider, provider_name, perms) in self.by_provider() {
            let mut module_row = PhpArray::new();
            module_row.push(Value::Array(arr(&[
                (
                    "#wrapper_attributes",
                    Value::Array(arr(&[
                        ("colspan", Value::Int(colspan)),
                        ("class", list(&["module"])),
                        ("id", Value::str(&format!("module-{provider}"))),
                    ])),
                ),
                ("#markup", Value::str(&escape(&provider_name))),
            ])));
            table.insert(
                format!("module_{provider}").as_str(),
                Value::Array(module_row),
            );
            for d in perms {
                let title = d.title_markup();
                let description = d.description_markup();
                let warning = d.warning_markup();
                // The inline template of PHP's form, as markup.
                let mut markup = format!(
                    "<div class=\"permission\"><span class=\"title table-filter-text-source\">{title}</span>"
                );
                if !description.is_empty() || !warning.is_empty() {
                    markup.push_str("<div class=\"description\">");
                    if !warning.is_empty() {
                        markup
                            .push_str(&format!("<em class=\"permission-warning\">{warning}</em> "));
                    }
                    markup.push_str(&description);
                    markup.push_str("</div>");
                }
                markup.push_str("</div>");
                let mut row = arr(&[(
                    "description",
                    Value::Array(arr(&[("#markup", Value::str(&markup))])),
                )]);
                let plain_title = d.title_text();
                for (rid, r) in &self.roles {
                    let granted = r
                        .get("permissions")
                        .and_then(Value::as_array)
                        .is_some_and(|p| p.iter().any(|(_, v)| text(Some(v)) == d.name));
                    let is_admin = admin_list::truthy(r.get("is_admin"));
                    let mut cb = arr(&[
                        (
                            "#title",
                            Value::str(&format!("{}: {plain_title}", text(r.get("label")))),
                        ),
                        ("#title_display", Value::str("invisible")),
                        (
                            "#wrapper_attributes",
                            Value::Array(arr(&[("class", list(&["checkbox"]))])),
                        ),
                        ("#type", Value::str("checkbox")),
                        ("#default_value", Value::Int(i64::from(granted || is_admin))),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "class",
                                list(&[&format!("rid-{rid}"), &format!("js-rid-{rid}")]),
                            )])),
                        ),
                        ("#parents", list(&[rid, &d.name])),
                    ]);
                    if is_admin {
                        cb.insert("#disabled", Value::Bool(true));
                    }
                    row.insert(rid.as_str(), Value::Array(cb));
                }
                table.insert(d.name.as_str(), Value::Array(row));
            }
        }
        form.insert("permissions", Value::Array(table));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save permissions", &[])),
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
        for (rid, role) in &self.roles {
            let values = state
                .get_value(rid)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut role = role.clone();
            change_permissions(&mut role, &values);
            let langcode = text(role.get("langcode"));
            save_role(&self.conn, role, &self.defs, false, &langcode)
                .await
                .map_err(rupal_form::FormError::Database)?;
        }
        ctx.messenger
            .add_message(t("The changes have been saved.", &[]), "status");
        Ok(())
    }
}

async fn permissions_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    variant: Variant,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let defs = site_permissions(ctx, conn).await?;
    let mut roles = roles(conn).await?;
    if let Variant::Role(rid) = &variant {
        roles.retain(|(id, _)| id == rid);
        if roles.is_empty() {
            return Err(PageError::NotFound);
        }
    }
    let form = UserPermissionsForm {
        variant: variant.clone(),
        roles,
        defs,
        node: ctx.module_exists("node"),
        conn: Arc::clone(conn),
    };
    let mut response = admin_list::form(&form, ctx, request).await?;
    // UserPermissionsRoleSpecificForm: the role's label as the title.
    if let (Variant::Role(_), ControllerResponse::Page(page)) = (&variant, &mut response)
        && let Some((_, r)) = form.roles.first()
    {
        page.title = Some(Value::str(&text(r.get("label"))));
    }
    Ok(response)
}

rupal_page::request_controller!(
    /// `UserPermissionsForm` (`user.admin_permissions`).
    UserPermissionsController,
    "Drupal\\user\\Form\\UserPermissionsForm",
    |ctx, request| { permissions_page(ctx, request, Variant::All).await }
);

rupal_page::request_controller!(
    /// `UserPermissionsModuleSpecificForm` (`user.admin_permissions.module`).
    UserPermissionsModuleController,
    "Drupal\\user\\Form\\UserPermissionsModuleSpecificForm",
    |ctx, request| {
        let modules: Vec<String> = ctx
            .request
            .raw_parameter("modules")
            .unwrap_or_default()
            .split(',')
            .map(str::to_owned)
            .collect();
        permissions_page(ctx, request, Variant::Modules(modules)).await
    }
);

rupal_page::request_controller!(
    /// `UserPermissionsRoleSpecificForm` (`entity.user_role.edit_permissions_form`).
    UserPermissionsRoleController,
    "Drupal\\user\\Form\\UserPermissionsRoleSpecificForm",
    |ctx, request| {
        let rid = ctx
            .request
            .raw_parameter("user_role")
            .ok_or(PageError::NotFound)?
            .to_owned();
        permissions_page(ctx, request, Variant::Role(rid)).await
    }
);

/// The config prefix of a bundle entity type of an entity permissions
/// route.
fn bundle_config_prefix(bundle_entity_type: &str) -> Option<&'static str> {
    Some(match bundle_entity_type {
        "node_type" => "node.type",
        "taxonomy_vocabulary" => "taxonomy.vocabulary",
        "block_content_type" => "block_content.type",
        "media_type" => "media.type",
        "comment_type" => "comment.type",
        _ => return None,
    })
}

rupal_page::request_controller!(
    /// `EntityPermissionsForm` (`entity.<bundle type>.entity_permissions_form`):
    /// the permissions whose config dependencies name the bundle or config
    /// that depends on it (`ConfigManager::findConfigEntityDependencies()`).
    EntityPermissionsController,
    "Drupal\\user\\Form\\EntityPermissionsForm",
    |ctx, request| {
        let bundle_entity_type = ctx
            .request
            .route_default("bundle_entity_type")
            .unwrap_or_default()
            .to_owned();
        let prefix = bundle_config_prefix(&bundle_entity_type).ok_or_else(|| {
            PageError::NotImplemented(format!(
                "EntityPermissionsForm of {bundle_entity_type}"
            ))
        })?;
        let bundle = ctx
            .request
            .raw_parameter(&bundle_entity_type)
            .ok_or(PageError::NotFound)?
            .to_owned();
        let config_name = format!("{prefix}.{bundle}");
        let storage = rupal_config::DatabaseStorage::new(&request.services.conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let mut manager = rupal_config::entity::ConfigDependencyManager::from_factory(&factory)
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?;
        let mut names = manager.get_dependent_entities("config", &config_name);
        names.push(config_name);
        permissions_page(ctx, request, Variant::Bundle(names)).await
    }
);

/// `UserPermissionsModuleSpecificForm::access()`: one of the modules
/// provides permissions.
fn module_access<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let modules = args
            .raw_parameters
            .get("modules")
            .map(rupal_form::php::to_str)
            .unwrap_or_default();
        Ok(
            if modules.split(',').any(admin_list::provides_permissions) {
                CustomAccess::Allowed
            } else {
                CustomAccess::Forbidden
            },
        )
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: "Drupal\\user\\Form\\UserPermissionsModuleSpecificForm::access",
        module: "user",
        check: module_access,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_permissions_grants_and_revokes() {
        let mut role = arr(&[("permissions", list(&["a", "b"]))]);
        let values = arr(&[
            ("a", Value::Int(0)),
            ("c", Value::str("c")),
            ("b", Value::Int(1)),
        ]);
        change_permissions(&mut role, &values);
        let got: Vec<String> = role
            .get("permissions")
            .and_then(Value::as_array)
            .expect("permissions")
            .iter()
            .map(|(_, v)| text(Some(v)))
            .collect();
        assert_eq!(got, ["b", "c"]);
    }

    #[test]
    fn admin_roles_are_not_granted_permissions() {
        let mut role = arr(&[("is_admin", Value::Bool(true)), ("permissions", list(&[]))]);
        change_permissions(&mut role, &arr(&[("a", Value::Int(1))]));
        assert!(
            role.get("permissions")
                .and_then(Value::as_array)
                .expect("p")
                .is_empty()
        );
    }
}
