//! Route access checks (`AccessManager::check()` with the core access checks).
//!
//! Drupal runs every access check that applies to a route (one for each
//! requirement key that a check service handles) and combines the results
//! with `andIf()`; a route without access checks is neutral. Access is
//! granted only for an "allowed" result (`AccessAwareRouter`).
//!
//! Ported checks: `_access` (`DefaultAccessCheck`), `_permission`
//! (`PermissionAccessCheck`), `_role` (`RoleAccessCheck`),
//! `_user_is_logged_in` (`LoginStatusCheck`), `_csrf_token`
//! (`CsrfAccessCheck`). Any other requirement key that starts with `_`
//! (except the route filter keys `_format`, `_content_type_format` and the
//! build-time key `_module_dependencies`) is an access check that Rupal does
//! not have yet. When a ported check already denies access, the result is
//! "denied" whatever the other checks say (`andIf()` cannot become allowed);
//! otherwise it is "not implemented".

use rupal_routing::Route;
use rupal_session::AccountInterface;

/// `AccessResult` without cacheability metadata (moved to `rupal-access`; the full result with cacheability is `rupal_access::AccessResult`).
pub use rupal_access::AccessKind as AccessResult;
/// The `drupal` scope item of the current user's calculated permissions
/// (`rupal_access::AccessPolicyProcessor`: `UserRolesAccessPolicy`,
/// `SuperUserAccessPolicy`).
pub use rupal_access::Permissions;

/// The result of all access checks of a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteAccess {
    /// Access granted.
    Allowed,
    /// Access denied (403).
    Denied,
    /// The ported checks allow access, but the route also has checks that
    /// Rupal does not have (the requirement keys).
    NotImplemented(Vec<String>),
}

/// What the access checks need from the request.
#[derive(Debug)]
pub struct AccessInput<'a> {
    /// The current user.
    pub account: &'a dyn AccountInterface,
    /// Its permissions.
    pub permissions: &'a Permissions,
    /// The result of the CSRF token check for this route (`None`: the route
    /// has no `_csrf_token` requirement). The caller computes it because
    /// it needs the session and the private key.
    pub csrf_valid: Option<bool>,
    /// `user.settings:register` (for `_access_user_register`; `None`: not read).
    pub user_register: Option<String>,
    /// `CronAccessCheck` (`_access_system_cron`;
    /// `None`: not computed).
    pub system_cron: Option<AccessResult>,
    /// `$settings['update_free_access']` (`_access_system_update`).
    pub update_free_access: bool,
    /// The result of `_entity_access` when Rupal can compute it (`None`:
    /// not implemented for this entity type or operation).
    pub entity_access: Option<AccessResult>,
    /// The result of `_entity_create_access` / `_entity_create_any_access`
    /// (`None`: not computed).
    pub entity_create_access: Option<AccessResult>,
    /// `BlockContentIsReusableAccessCheck` (`_block_content_reusable`;
    /// `None`: not computed).
    pub block_content_reusable: Option<AccessResult>,
    /// `SystemAdminMenuBlockAccessCheck` (`_access_admin_menu_block_page`,
    /// `_access_admin_overview_page`): TRUE allowed, FALSE neutral; `None`:
    /// not computed.
    pub admin_block_access: Option<bool>,
    /// `CustomAccessCheck` (`_custom_access`) results of the ported
    /// callbacks, by callable (see [`custom_access_callables`]).
    pub custom_access: &'a [(String, AccessResult)],
    /// `ThemeAccessCheck` (`_access_theme`): the `{theme}` parameter is an
    /// installed theme (`None`: not computed).
    pub theme_access: Option<AccessResult>,
    /// `ViewModeAccessCheck` / `FormModeAccessCheck` of a route whose mode
    /// is a path parameter (`{view_mode_name}`, `{form_mode_name}`): the
    /// mode is `default`, or the display `<entity type>.<bundle>.<mode>`
    /// exists with `status: true` (see [`display_mode_enabled`]). `None`:
    /// not computed.
    pub display_mode_enabled: Option<bool>,
    /// `LayoutBuilderAccessCheck` (`_layout_builder_access`) of the
    /// `overrides` section storage (`None`: not
    /// computed).
    pub layout_builder_access: Option<AccessResult>,
    /// `LatestRevisionCheck` (`_content_moderation_latest_version`; `None`: not computed).
    pub content_moderation_latest_version: Option<AccessResult>,
    /// `WorkflowStateTransitionOperationsAccessCheck` (`_workflow_access`; `None`: not computed).
    pub workflow_access: Option<AccessResult>,
    /// `ContentTranslationOverviewAccess` / `ContentTranslationManageAccessCheck`
    /// (`_access_content_translation_overview`, `_access_content_translation_manage`)
    /// of a node route (`None`: not computed).
    pub content_translation_access: Option<AccessResult>,
    /// `FieldReuseAccessCheck` (`_field_ui_field_reuse_access`, see
    /// [`field_reuse_access`]; `None`: not computed).
    pub field_reuse_access: Option<AccessResult>,
}

/// A config field storage that `FieldReuseAccessCheck` counts: not locked,
/// of a field type with a UI (`no_ui` not set).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReusableStorage {
    /// The entity type.
    pub entity_type: String,
    /// The bundles that have a field of the storage.
    pub bundles: Vec<String>,
}

/// The bundle entity type's route parameter of a Field UI route of the
/// fieldable entity types of the standard profile.
pub fn field_ui_bundle_parameter(entity_type: &str) -> Option<&'static str> {
    match entity_type {
        "node" => Some("node_type"),
        "block_content" => Some("block_content_type"),
        "taxonomy_term" => Some("taxonomy_vocabulary"),
        "media" => Some("media_type"),
        "comment" => Some("comment_type"),
        _ => None,
    }
}

/// `FieldReuseAccessCheck::access()`: the permission of the requirement
/// when a storage of the route's entity type has no field in the bundle,
/// else neutral. `None`: no such requirement.
pub fn field_reuse_access(
    route: &Route,
    parameters: &rupal_php_compat::PhpArray,
    storages: &[ReusableStorage],
    permissions: &Permissions,
) -> Option<AccessResult> {
    let permission = route.requirement("_field_ui_field_reuse_access")?;
    let Some(entity_type) = route
        .default("entity_type_id")
        .and_then(rupal_php_compat::Value::as_str)
    else {
        return Some(AccessResult::Neutral);
    };
    let bundle = route
        .default("bundle")
        .and_then(rupal_php_compat::Value::as_str)
        .filter(|b| !b.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            field_ui_bundle_parameter(entity_type)
                .and_then(|p| parameters.get(p))
                .map(php_text)
        })
        .unwrap_or_default();
    let reusable = storages
        .iter()
        .any(|s| s.entity_type == entity_type && !s.bundles.contains(&bundle));
    Some(if reusable {
        permission_access(permission, permissions)
    } else {
        AccessResult::Neutral
    })
}

/// The pseudo operation under which the precomputed entity access list
/// keeps the `overrides` Layout Builder access of an entity.
pub const LAYOUT_BUILDER_OVERRIDES: &str = "layout_builder:overrides";

/// The pseudo operation under which the precomputed entity access list
/// keeps `LatestRevisionCheck` of an entity.
pub const LATEST_VERSION: &str = "content_moderation:latest_version";

/// PHP truthiness of a config value (`TRUE`, `1`, `"1"`).
pub(crate) fn php_truthy(v: &rupal_php_compat::Value) -> bool {
    use rupal_php_compat::Value;
    match v {
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::String(s) => !s.is_empty() && s.as_slice() != b"0",
        _ => false,
    }
}

/// The route parameter that names the display mode of a Field UI display
/// route (`view_mode_name` or `form_mode_name`), and the config prefix of
/// its displays.
pub fn display_mode_parameter(route: &Route) -> Option<(&'static str, &'static str)> {
    if route.requirement("_field_ui_view_mode_access").is_some()
        && route.path().contains("{view_mode_name}")
    {
        Some(("view_mode_name", "core.entity_view_display"))
    } else if route.requirement("_field_ui_form_mode_access").is_some()
        && route.path().contains("{form_mode_name}")
    {
        Some(("form_mode_name", "core.entity_form_display"))
    } else {
        None
    }
}

/// `ViewModeAccessCheck::access()` visibility: `default` is always
/// enabled; another mode when its display config exists with
/// `status: true`. `enabled_displays`: the names of the enabled display
/// configs (`core.entity_view_display.node.article.teaser`).
pub fn display_mode_enabled(
    route: &Route,
    parameters: &rupal_php_compat::PhpArray,
    enabled_displays: &[String],
) -> Option<bool> {
    let (param, prefix) = display_mode_parameter(route)?;
    let mode = parameters.get(param).map(php_text)?;
    if mode == "default" {
        return Some(true);
    }
    let entity_type = route
        .default("entity_type_id")
        .and_then(rupal_php_compat::Value::as_str)?;
    // The bundle: the `bundle` default, else the bundle entity parameter
    // (`node_type` for nodes, `bundle_key`).
    let bundle = route
        .default("bundle")
        .and_then(rupal_php_compat::Value::as_str)
        .filter(|b| !b.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let key = route
                .default("bundle_key")
                .and_then(rupal_php_compat::Value::as_str)
                .unwrap_or(match entity_type {
                    "node" => "node_type",
                    "taxonomy_term" => "taxonomy_vocabulary",
                    "block_content" => "block_content_type",
                    _ => entity_type,
                });
            parameters.get(key).map(php_text)
        })?;
    let name = format!("{prefix}.{entity_type}.{bundle}.{mode}");
    Some(enabled_displays.contains(&name))
}

/// The `_custom_access` callables that Rupal can compute.
pub const CUSTOM_ACCESS_CALLABLES: [&str; 1] =
    ["\\Drupal\\standard\\Controller\\WelcomeController::access"];

/// Whether Rupal computes this `_custom_access` callable.
pub fn custom_access_callables(callable: &str) -> bool {
    let c = callable.trim_start_matches('\\');
    CUSTOM_ACCESS_CALLABLES
        .iter()
        .any(|k| k.trim_start_matches('\\') == c)
}

/// Requirement keys that are not access checks.
const NOT_ACCESS_CHECKS: &[&str] = &["_format", "_content_type_format", "_module_dependencies"];

/// `AccessManager::check()` for a route.
pub fn check_route(route: &Route, input: &AccessInput<'_>) -> RouteAccess {
    let mut result: Option<AccessResult> = None;
    let mut missing = Vec::new();
    for (key, value) in route.requirements() {
        if !key.starts_with('_') || NOT_ACCESS_CHECKS.contains(&key.as_str()) {
            continue;
        }
        let one = check_one(key, value, route, input);
        match one {
            Some(r) => result = Some(result.unwrap_or(AccessResult::Allowed).and_if(r)),
            None => missing.push(key.clone()),
        }
    }
    match (result, missing.is_empty()) {
        // No access check applies: neutral.
        (None, true) => RouteAccess::Denied,
        (Some(AccessResult::Allowed), true) => RouteAccess::Allowed,
        (Some(AccessResult::Allowed) | None, false) => RouteAccess::NotImplemented(missing),
        (Some(_), _) => RouteAccess::Denied,
    }
}

/// One access check of `AccessManager::check()`: the result of the check
/// service of requirement `key`, `None` when Rupal does not compute it.
fn check_one(
    key: &str,
    value: &str,
    route: &Route,
    input: &AccessInput<'_>,
) -> Option<AccessResult> {
    match key {
        "_access" => Some(default_access(value)),
        "_permission" => Some(permission_access(value, input.permissions)),
        "_role" => Some(role_access(value, input.account)),
        "_user_is_logged_in" => Some(login_status(value, input.account)),
        // workspaces' ActiveWorkspaceCheck.
        "_has_active_workspace" => Some(AccessResult::allowed_if(
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "on" | "yes"
            ) == rupal_entity::workspaces::active().is_some(),
        )),
        // RegisterAccessCheck: anonymous, and registration is not admin-only.
        "_entity_access" | "_entity_delete_multiple_access" => input.entity_access,
        "_entity_create_access" | "_entity_create_any_access" => input.entity_create_access,
        "_block_content_reusable" => input.block_content_reusable,
        "_content_moderation_latest_version" => input.content_moderation_latest_version,
        "_workflow_access" => input.workflow_access,
        // LayoutBuilderAccessCheck: NavigationSectionStorage::access()
        // (handles_permission_check: no `configure any layout`).
        "_layout_builder_access"
            if route
                .default("section_storage_type")
                .and_then(rupal_php_compat::Value::as_str)
                == Some("navigation") =>
        {
            Some(permission_access(
                "configure navigation layout",
                input.permissions,
            ))
        }
        // The `overrides` and `defaults` storages of nodes (computed
        // by the pipeline from the path or the route defaults).
        "_layout_builder_access" if input.layout_builder_access.is_some() => {
            input.layout_builder_access
        }
        "_custom_access" => {
            let c = value.trim_start_matches('\\');
            input
                .custom_access
                .iter()
                .find(|(k, _)| k.trim_start_matches('\\') == c)
                .map(|(_, r)| *r)
        }
        "_access_admin_menu_block_page" | "_access_admin_overview_page" => {
            input.admin_block_access.map(|b| {
                if b {
                    AccessResult::Allowed
                } else {
                    AccessResult::Neutral
                }
            })
        }
        "_access_theme" => input.theme_access,
        "_access_user_register" => input.user_register.as_deref().map(|register| {
            AccessResult::allowed_if(input.account.is_anonymous() && register != "admin_only")
        }),
        // FormModeAccessCheck / ViewModeAccessCheck: the `default`
        // mode (also the default of the `$view_mode_name` argument) is
        // always enabled; another mode (a path parameter) only when
        // its display is enabled, else neutral (the field_ui local
        // tasks of disabled view modes are hidden).
        "_field_ui_form_mode_access" | "_field_ui_view_mode_access" => {
            let path = route.path();
            if path.contains("{view_mode_name}") || path.contains("{form_mode_name}") {
                input.display_mode_enabled.map(|enabled| {
                    if enabled {
                        permission_access(value, input.permissions)
                    } else {
                        AccessResult::Neutral
                    }
                })
            } else {
                let mode = route
                    .default("form_mode_name")
                    .or_else(|| route.default("view_mode_name"))
                    .and_then(rupal_php_compat::Value::as_str);
                matches!(mode, None | Some("default"))
                    .then(|| permission_access(value, input.permissions))
            }
        }
        // ConfigTranslationOverviewAccess / ConfigTranslationFormAccess
        // of the simple config mappers: the permission; the
        // mapper's schema and source language are checked by the
        // controllers (the form answers 404 or 403 for a target
        // language it cannot translate to).
        "_config_translation_overview_access" | "_config_translation_form_access" => Some(
            permission_access("translate configuration", input.permissions),
        ),
        // ContentTranslationOverviewAccess: without any translate
        // permission every branch is neutral (content_translation_translate_access(),
        // `translate any entity`, `translate [bundle] <type>`); with one,
        // the check needs the entity's translatability: not ported.
        "_access_content_translation_manage" => input.content_translation_access,
        "_access_content_translation_overview" if input.content_translation_access.is_some() => {
            input.content_translation_access
        }
        "_access_content_translation_overview" => {
            let has_any = input.permissions.is_admin
                || [
                    "create content translations",
                    "update content translations",
                    "delete content translations",
                    "translate editable entities",
                    "translate any entity",
                ]
                .iter()
                .any(|p| input.permissions.has(p))
                || input
                    .permissions
                    .names
                    .iter()
                    .any(|p| p.starts_with("translate ") && p.ends_with(&format!(" {value}")));
            (!has_any).then_some(AccessResult::Neutral)
        }
        "_field_ui_field_reuse_access" => input.field_reuse_access,
        "_access_system_cron" => input.system_cron,
        // UpdateAccessCheck: `administer software updates` or
        // `$settings['update_free_access']`.
        "_access_system_update" => Some(
            if input.update_free_access || input.permissions.has("administer software updates") {
                AccessResult::Allowed
            } else {
                AccessResult::Neutral
            },
        ),
        "_csrf_token" => Some(match input.csrf_valid {
            Some(true) => AccessResult::Allowed,
            _ => AccessResult::Forbidden,
        }),
        _ => None,
    }
}

/// `AccessResultReasonInterface::getReason()` of a check's result (the
/// checks that set one: `PermissionAccessCheck`, `LoginStatusCheck`,
/// `CsrfAccessCheck`); empty for the others (also for checks whose PHP
/// result has a reason that Rupal does not compute, such as entity access).
fn check_reason(key: &str, value: &str, result: AccessResult, csrf_token_present: bool) -> String {
    match key {
        // AccessResult::allowedIfHasPermissions() (also on an allowed result).
        "_permission" => {
            let and: Vec<&str> = value.split(',').collect();
            let (list, conjunction) = if and.len() > 1 {
                (and, "AND")
            } else {
                (value.split('+').collect(), "OR")
            };
            match list.as_slice() {
                [one] => format!("The '{one}' permission is required."),
                _ => format!(
                    "The following permissions are required: {}.",
                    list.iter()
                        .map(|p| format!("'{p}'"))
                        .collect::<Vec<_>>()
                        .join(&format!(" {conjunction} "))
                ),
            }
        }
        "_user_is_logged_in" if result != AccessResult::Allowed => {
            let required = matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "on" | "yes"
            );
            if required {
                "This route can only be accessed by authenticated users.".to_owned()
            } else {
                "This route can only be accessed by anonymous users.".to_owned()
            }
        }
        "_csrf_token" if result == AccessResult::Forbidden => if csrf_token_present {
            "'csrf_token' URL query argument is invalid."
        } else {
            "'csrf_token' URL query argument is missing."
        }
        .to_owned(),
        _ => String::new(),
    }
}

/// The message of the `AccessDeniedHttpException` of a route access denial
/// (`AccessAwareRouter::checkAccess()`): the reason of the combined result,
/// with `andIf()`'s rules (the first result that is not allowed keeps its
/// reason; a forbidden result wins). `csrf_token_present`: the request has
/// a `token` query argument.
pub fn denied_reason(route: &Route, input: &AccessInput<'_>, csrf_token_present: bool) -> String {
    let mut kind = AccessResult::Allowed;
    let mut reason = String::new();
    for (key, value) in route.requirements() {
        if !key.starts_with('_') || NOT_ACCESS_CHECKS.contains(&key.as_str()) {
            continue;
        }
        let Some(other) = check_one(key, value, route, input) else {
            continue;
        };
        let other_reason = check_reason(key, value, other, csrf_token_present);
        // AccessResult::andIf().
        let next = kind.and_if(other);
        match next {
            AccessResult::Forbidden if kind != AccessResult::Forbidden => reason = other_reason,
            AccessResult::Neutral if kind != AccessResult::Neutral => reason = other_reason,
            AccessResult::Allowed => reason.clear(),
            _ => {}
        }
        kind = next;
    }
    reason
}

/// `EntityAccessControlHandler::checkAccess()` of config entity types
/// whose access is their admin permission (block: `BlockAccessControlHandler`
/// for operations other than `view`; menu: `MenuAccessControlHandler`, a
/// locked menu cannot be deleted; menu_link_content: `update`/`delete` by
/// `administer menu`, the route access of the link target is not checked:
/// uid 1 and admin roles have `link to any page`). `None`: not ported.
pub fn admin_permission_entity_access(
    entity_type: &str,
    operation: &str,
    locked: bool,
    permissions: &Permissions,
) -> Option<AccessResult> {
    let permission = match entity_type {
        "block" if operation != "view" => "administer blocks",
        "menu" if operation == "view label" => return Some(AccessResult::Allowed),
        "menu" if operation == "delete" && locked => return Some(AccessResult::Forbidden),
        "menu" => "administer menu",
        // LanguageAccessControlHandler: unlocked languages (the locked
        // ones, `und` and `zxx`, have no admin pages); delete needs the
        // default language (pipeline::config_entity_access).
        "configurable_language" if operation == "update" && !locked => "administer languages",
        // ViewAccessControlHandler: `view` is allowed, else the admin
        // permission of the view entity type.
        "view" if operation == "view" => return Some(AccessResult::Allowed),
        "view" => "administer views",
        // VocabularyAccessControlHandler (modules/taxonomy).
        "taxonomy_vocabulary" if matches!(operation, "access taxonomy overview" | "view") => {
            return Some(AccessResult::allowed_if(
                permissions.has("administer taxonomy")
                    || permissions.has("access taxonomy overview"),
            ));
        }
        "taxonomy_vocabulary" => "administer taxonomy",
        // WorkflowAccessControlHandler: the admin permission for the
        // operations of the workflow pages (`delete-state:*` needs the
        // workflow: pipeline).
        "workflow" if !operation.starts_with("delete-state") => "administer workflows",
        // WorkspaceAccessControlHandler: the admin permission allows
        // every operation (the owner's permissions need the workspace:
        // pipeline::entity_access).
        "workspace" if permissions.has("administer workspaces") => {
            return Some(AccessResult::Allowed);
        }
        // The admin permission of `path_alias`.
        "path_alias" => "administer url aliases",
        // MediaTypeAccessControlHandler: `view label` with `view media`,
        // else the admin permission (anonymous gets 403 on the media type
        // pages, not 501).
        "media_type" if operation == "view label" => "view media",
        "media_type" => "administer media types",
        // MenuLinkContentAccessControlHandler::checkAccess(): without
        // `administer menu` neutral (anonymous gets 403, not 501); with it,
        // `update` without `link to any page` also needs the access of the
        // link's route (not ported: `None`).
        "menu_link_content" if matches!(operation, "update" | "delete") => {
            if permissions.has("administer menu")
                && !permissions.has("link to any page")
                && operation == "update"
            {
                return None;
            }
            "administer menu"
        }
        _ => return None,
    };
    Some(AccessResult::allowed_if(permissions.has(permission)))
}

/// The menus of the standard install that are `locked` (system menus).
pub const LOCKED_MENUS: &[&str] = &[
    "account",
    "admin",
    "footer",
    "main",
    "tools",
    "navigation-user-links",
    "content",
];

/// `EntityCreateAccessCheck` for entity types whose create access is their
/// admin permission (`menu`, `menu_link_content`: `administer menu`;
/// `block`: `administer blocks`). `None`: not ported.
///
/// `EntityCreateAnyAccessCheck` for `block_content` (the
/// `block_content.add_page` route of the "Add content block" local action):
/// allowed when the user may create a block type (`administer block types`,
/// the bundle entity's admin permission) or any block
/// (`administer block content`, `BlockContentAccessControlHandler`). A user
/// with only `create <bundle> block content` needs the bundle list: `None`.
pub fn admin_permission_create_access(
    spec: &str,
    permissions: &Permissions,
) -> Option<AccessResult> {
    // WorkspaceAccessControlHandler::checkCreateAccess().
    if spec == "workspace" {
        return Some(AccessResult::allowed_if(
            permissions.has("administer workspaces") || permissions.has("create workspace"),
        ));
    }
    if spec == "block_content" {
        if permissions.has("administer block types") || permissions.has("administer block content")
        {
            return Some(AccessResult::Allowed);
        }
        // No `create <bundle> block content` at all (anonymous): no
        // bundle can be created, the bundle list is not needed (the
        // breadcrumb of the 403 page of `/block/add/basic`).
        let creates_some = permissions
            .names
            .iter()
            .any(|p| p.starts_with("create ") && p.ends_with(" block content"));
        return (!creates_some).then_some(AccessResult::Neutral);
    }
    let permission = match spec.split(':').next().unwrap_or(spec) {
        "menu" | "menu_link_content" => "administer menu",
        "block" => "administer blocks",
        // BlockTypeAccessControlHandler: the admin permission.
        "block_content_type" => "administer block types",
        // MediaTypeAccessControlHandler: the admin permission.
        "media_type" => "administer media types",
        // WorkflowAccessControlHandler::checkCreateAccess(): the admin
        // permission and a workflow type (content_moderation).
        "workflow" => "administer workflows",
        "view" => "administer views",
        // UserAccessControlHandler: the `admin_permission` of the user type.
        "user" => "administer users",
        // LanguageAccessControlHandler::checkCreateAccess(): the type's
        // admin permission.
        "configurable_language" => "administer languages",
        // PathAliasAccessControlHandler: the `admin_permission` of the type.
        "path_alias" => "administer url aliases",
        // The admin permissions of the config entity types of the admin
        // list pages (their local actions check these).
        "filter_format" => "administer filters",
        "date_format" => "administer site configuration",
        "image_style" => "administer image styles",
        "responsive_image_style" => "administer responsive images",
        "comment_type" => "administer comment types",
        "user_role" => "administer permissions",
        "entity_view_mode" | "entity_form_mode" => "administer display modes",
        // VocabularyAccessControlHandler (admin permission); a term of an
        // unresolved bundle (`taxonomy_term:{taxonomy_vocabulary}`) only with
        // the admin permission (page.rs precomputes `taxonomy_term:<vid>`).
        "taxonomy_vocabulary" | "taxonomy_term" => "administer taxonomy",
        _ => return None,
    };
    Some(AccessResult::allowed_if(permissions.has(permission)))
}

/// `DefaultAccessCheck`: `'TRUE'` allowed, `'FALSE'` forbidden, else neutral.
fn default_access(value: &str) -> AccessResult {
    match value {
        "TRUE" => AccessResult::Allowed,
        "FALSE" => AccessResult::Forbidden,
        _ => AccessResult::Neutral,
    }
}

/// `PermissionAccessCheck`: `a,b` needs all, `a+b` needs one.
fn permission_access(value: &str, permissions: &Permissions) -> AccessResult {
    let and: Vec<&str> = value.split(',').collect();
    if and.len() > 1 {
        return AccessResult::allowed_if(and.iter().all(|p| permissions.has(p)));
    }
    AccessResult::allowed_if(value.split('+').any(|p| permissions.has(p)))
}

/// `RoleAccessCheck`: `a,b` needs all roles, `a+b` needs one.
fn role_access(value: &str, account: &dyn AccountInterface) -> AccessResult {
    let roles = account.roles(false);
    let has = |r: &str| roles.iter().any(|x| x == r);
    let and: Vec<&str> = value.split(',').collect();
    if and.len() > 1 {
        return AccessResult::allowed_if(and.iter().all(|r| has(r)));
    }
    AccessResult::allowed_if(value.split('+').any(has))
}

/// `LoginStatusCheck`: `filter_var($value, FILTER_VALIDATE_BOOLEAN)` must
/// equal `isAuthenticated()`.
fn login_status(value: &str, account: &dyn AccountInterface) -> AccessResult {
    let required = matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "yes"
    );
    AccessResult::allowed_if(required == account.is_authenticated())
}

/// The target of a user entity access check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserEntity {
    /// `uid`.
    pub uid: u64,
    /// `status` (active).
    pub active: bool,
}

/// `UserAccessControlHandler` (`rupal_entity::access::user_access()`) for
/// `view`, `update` and `delete`, without hook results (workspaces' hook
/// is neutral for users). `None` for other operations.
pub fn user_entity_access(
    operation: &str,
    target: UserEntity,
    account: &dyn AccountInterface,
    permissions: &Permissions,
) -> Option<AccessResult> {
    if !matches!(operation, "view" | "update" | "delete") {
        return None;
    }
    let account = rupal_access::Account {
        session: rupal_session::UserSession {
            uid: account.id(),
            roles: account.roles(false),
            ..rupal_session::UserSession::anonymous()
        },
        permissions: rupal_access::CalculatedPermissions {
            item: Some(permissions.clone()),
            ..Default::default()
        },
    };
    let uid = i64::try_from(target.uid).unwrap_or(i64::MAX);
    Some(rupal_entity::access::user_access(uid, target.active, operation, &account).kind())
}

/// The value that `CsrfAccessCheck` validates: the route path without the
/// leading `/`, with each `{param}` replaced by its raw value.
pub fn csrf_path(route: &Route, raw_parameters: &rupal_php_compat::PhpArray) -> String {
    let mut path = route.path().trim_start_matches('/').to_owned();
    for (key, value) in raw_parameters.iter() {
        let name = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        path = path.replace(&format!("{{{name}}}"), &php_text(value));
    }
    path
}

/// `(string) $value` for the scalars of route parameters.
pub fn php_text(value: &rupal_php_compat::Value) -> String {
    use rupal_php_compat::Value;
    match value {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Bool(true) => "1".to_owned(),
        Value::Float(f) => rupal_php_compat::format_php_float(*f),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_routing::parse_routing_yml;
    use rupal_session::UserSession;

    fn route(requirements: &str) -> Route {
        let yml = format!("r:\n  path: '/x'\n  requirements:\n{requirements}");
        let file = parse_routing_yml(yml.as_bytes()).unwrap();
        file.routes.get("r").unwrap().clone()
    }

    fn check(req: &str, account: &UserSession, perms: &Permissions) -> RouteAccess {
        check_route(
            &route(req),
            &AccessInput {
                account,
                permissions: perms,
                csrf_valid: Some(false),
                user_register: Some("visitors".into()),
                system_cron: None,
                update_free_access: false,
                entity_access: None,
                entity_create_access: None,
                block_content_reusable: None,
                admin_block_access: None,
                custom_access: &[],
                theme_access: None,
                display_mode_enabled: None,
                layout_builder_access: None,
                content_moderation_latest_version: None,
                workflow_access: None,
                content_translation_access: None,
                field_reuse_access: None,
            },
        )
    }

    fn reason(req: &str, account: &UserSession, perms: &Permissions, token: bool) -> String {
        denied_reason(
            &route(req),
            &AccessInput {
                account,
                permissions: perms,
                csrf_valid: Some(false),
                user_register: Some("visitors".into()),
                system_cron: None,
                update_free_access: false,
                entity_access: None,
                entity_create_access: None,
                block_content_reusable: None,
                admin_block_access: None,
                custom_access: &[],
                theme_access: None,
                display_mode_enabled: None,
                layout_builder_access: None,
                content_moderation_latest_version: None,
                workflow_access: None,
                content_translation_access: None,
                field_reuse_access: None,
            },
            token,
        )
    }

    /// The messages of PHP's route access denials (`getReason()` after
    /// `andIf()`), as `{"message": ...}` of a views REST export shows them.
    #[test]
    fn denied_reasons_like_php() {
        let anon = UserSession::anonymous();
        let none = Permissions::default();
        assert_eq!(
            reason(
                "    _permission: 'access user profiles'\n",
                &anon,
                &none,
                false
            ),
            "The 'access user profiles' permission is required."
        );
        assert_eq!(
            reason("    _permission: 'a,b'\n", &anon, &none, false),
            "The following permissions are required: 'a' AND 'b'."
        );
        assert_eq!(
            reason("    _permission: 'a+b'\n", &anon, &none, false),
            "The following permissions are required: 'a' OR 'b'."
        );
        assert_eq!(
            reason("    _user_is_logged_in: 'TRUE'\n", &anon, &none, false),
            "This route can only be accessed by authenticated users."
        );
        // `_access: TRUE` is allowed without a reason; the permission's
        // neutral result keeps its own.
        assert_eq!(
            reason(
                "    _access: 'TRUE'\n    _permission: 'p'\n",
                &anon,
                &none,
                false
            ),
            "The 'p' permission is required."
        );
        // A forbidden result wins with its reason.
        assert_eq!(
            reason(
                "    _permission: 'p'\n    _csrf_token: 'TRUE'\n",
                &anon,
                &none,
                true
            ),
            "'csrf_token' URL query argument is invalid."
        );
        assert_eq!(reason("    _access: 'FALSE'\n", &anon, &none, false), "");
    }

    /// MediaTypeAccessControlHandler: `view label` by `view media`, the other
    /// operations by `administer media types`.
    #[test]
    fn media_type_access_is_its_admin_permission() {
        let viewer = Permissions {
            is_admin: false,
            names: ["view media".to_owned()].into_iter().collect(),
        };
        let admin = Permissions {
            is_admin: false,
            names: ["administer media types".to_owned()].into_iter().collect(),
        };
        let access = |op: &str, p: &Permissions| {
            admin_permission_entity_access("media_type", op, false, p)
                .map(|r| r == AccessResult::Allowed)
        };
        assert_eq!(access("view label", &viewer), Some(true));
        assert_eq!(access("update", &viewer), Some(false));
        assert_eq!(access("update", &admin), Some(true));
        assert_eq!(access("delete", &admin), Some(true));
    }

    /// `FieldReuseAccessCheck`: the permission only when a storage of the
    /// entity type has no field in the bundle (PHP: 403 on article, which
    /// has all node fields of the standard profile; allowed on page).
    #[test]
    fn field_reuse_needs_a_storage_outside_the_bundle() {
        let yml = "r:\n  path: '/admin/structure/types/manage/{node_type}/fields/reuse'\n  defaults:\n    entity_type_id: 'node'\n    bundle: ''\n  requirements:\n    _field_ui_field_reuse_access: 'administer node fields'\n";
        let file = parse_routing_yml(yml.as_bytes()).unwrap();
        let r = file.routes.get("r").unwrap().clone();
        let storages = [
            ReusableStorage {
                entity_type: "node".into(),
                bundles: vec!["article".into(), "page".into()],
            },
            ReusableStorage {
                entity_type: "node".into(),
                bundles: vec!["article".into()],
            },
            ReusableStorage {
                entity_type: "user".into(),
                bundles: vec!["user".into()],
            },
        ];
        let perms = Permissions {
            is_admin: false,
            names: ["administer node fields".to_owned()].into_iter().collect(),
        };
        let params = |b: &str| {
            let mut p = rupal_php_compat::PhpArray::new();
            p.insert("node_type", rupal_php_compat::Value::str(b));
            p
        };
        assert_eq!(
            field_reuse_access(&r, &params("article"), &storages, &perms),
            Some(AccessResult::Neutral)
        );
        assert_eq!(
            field_reuse_access(&r, &params("page"), &storages, &perms),
            Some(AccessResult::Allowed)
        );
        let none = Permissions {
            is_admin: false,
            names: Default::default(),
        };
        assert_eq!(
            field_reuse_access(&r, &params("page"), &storages, &none),
            Some(AccessResult::Neutral)
        );
        assert_eq!(
            field_reuse_access(
                &route("    _access: 'TRUE'\n"),
                &params("page"),
                &storages,
                &perms
            ),
            None
        );
    }

    #[test]
    fn media_type_access_is_the_admin_permission() {
        let none = Permissions::default();
        let admin = Permissions {
            is_admin: false,
            names: ["administer media types".to_owned()].into_iter().collect(),
        };
        let viewer = Permissions {
            is_admin: false,
            names: ["view media".to_owned()].into_iter().collect(),
        };
        for op in ["update", "delete"] {
            assert_eq!(
                admin_permission_entity_access("media_type", op, false, &none),
                Some(AccessResult::Neutral)
            );
            assert_eq!(
                admin_permission_entity_access("media_type", op, false, &admin),
                Some(AccessResult::Allowed)
            );
        }
        assert_eq!(
            admin_permission_entity_access("media_type", "view label", false, &viewer),
            Some(AccessResult::Allowed)
        );
    }

    #[test]
    fn core_checks_combine_with_and_if() {
        let anon = UserSession::anonymous();
        let mut user = UserSession::anonymous();
        user.uid = 2;
        user.roles = vec!["authenticated".into(), "editor".into()];
        let none = Permissions::default();
        let some = Permissions {
            is_admin: false,
            names: ["access content".to_owned()].into_iter().collect(),
        };
        assert_eq!(
            check("    _access: 'TRUE'\n", &anon, &none),
            RouteAccess::Allowed
        );
        assert_eq!(
            check("    _access: 'FALSE'\n", &anon, &none),
            RouteAccess::Denied
        );
        assert_eq!(check("    id: '\\d+'\n", &anon, &none), RouteAccess::Denied);
        assert_eq!(
            check("    _permission: 'access content'\n", &anon, &some),
            RouteAccess::Allowed
        );
        assert_eq!(
            check("    _permission: 'access content,x'\n", &anon, &some),
            RouteAccess::Denied
        );
        assert_eq!(
            check("    _permission: 'x+access content'\n", &anon, &some),
            RouteAccess::Allowed
        );
        assert_eq!(
            check("    _user_is_logged_in: 'TRUE'\n", &anon, &none),
            RouteAccess::Denied
        );
        assert_eq!(
            check("    _user_is_logged_in: 'TRUE'\n", &user, &none),
            RouteAccess::Allowed
        );
        assert_eq!(
            check("    _role: 'a+editor'\n", &user, &none),
            RouteAccess::Allowed
        );
        assert_eq!(
            check("    _role: 'a,editor'\n", &user, &none),
            RouteAccess::Denied
        );
        assert_eq!(
            check("    _csrf_token: 'TRUE'\n", &user, &none),
            RouteAccess::Denied
        );
        // Unported checks: denied if a ported one denies, else not implemented.
        assert_eq!(
            check(
                "    _entity_access: 'node.view'\n    _permission: 'x'\n",
                &anon,
                &none
            ),
            RouteAccess::Denied
        );
        assert_eq!(
            check(
                "    _entity_access: 'node.view'\n    _format: 'html'\n",
                &anon,
                &none
            ),
            RouteAccess::NotImplemented(vec!["_entity_access".into()])
        );
    }

    /// ViewModeAccessCheck: the `full` tab of a bundle without an enabled
    /// `full` display is neutral (hidden); an enabled display and `default`
    /// need the permission (the article display page of the reference site).
    #[test]
    fn view_mode_tabs_need_an_enabled_display() {
        let yml = "r:\n  path: '/admin/structure/types/manage/{node_type}/display/{view_mode_name}'\n  defaults:\n    entity_type_id: 'node'\n    bundle: ''\n    bundle_key: 'node_type'\n  requirements:\n    _field_ui_view_mode_access: 'administer node display'\n";
        let file = parse_routing_yml(yml.as_bytes()).unwrap();
        let route = file.routes.get("r").unwrap().clone();
        let enabled = vec!["core.entity_view_display.node.article.teaser".to_owned()];
        let params = |mode: &str| {
            let mut p = rupal_php_compat::PhpArray::new();
            p.insert("node_type", rupal_php_compat::Value::str("article"));
            p.insert("view_mode_name", rupal_php_compat::Value::str(mode));
            p
        };
        assert_eq!(
            display_mode_enabled(&route, &params("full"), &enabled),
            Some(false)
        );
        assert_eq!(
            display_mode_enabled(&route, &params("teaser"), &enabled),
            Some(true)
        );
        assert_eq!(
            display_mode_enabled(&route, &params("default"), &enabled),
            Some(true)
        );
        let mut admin = UserSession::anonymous();
        admin.uid = 1;
        let perms = Permissions {
            is_admin: false,
            names: ["administer node display".to_owned()].into_iter().collect(),
        };
        let input = |enabled| AccessInput {
            account: &admin,
            permissions: &perms,
            csrf_valid: None,
            user_register: None,
            system_cron: None,
            update_free_access: false,
            entity_access: None,
            entity_create_access: None,
            block_content_reusable: None,
            admin_block_access: None,
            custom_access: &[],
            theme_access: None,
            display_mode_enabled: enabled,
            layout_builder_access: None,
            content_moderation_latest_version: None,
            workflow_access: None,
            content_translation_access: None,
            field_reuse_access: None,
        };
        assert_eq!(
            check_route(&route, &input(Some(false))),
            RouteAccess::Denied
        );
        assert_eq!(
            check_route(&route, &input(Some(true))),
            RouteAccess::Allowed
        );
        assert!(matches!(
            check_route(&route, &input(None)),
            RouteAccess::NotImplemented(_)
        ));
    }
}
