//! `user` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/user`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "user",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/user"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("UserHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("User")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to register and log in, and manages user roles and permissions."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("required", Bool(true)),
    ("configure", Str("user.admin_index")),
    ("dependencies", List(&[Str("drupal:system")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "user.register",
        path: "/user/register",
        defaults: &[
            ("_entity_form", Str("user.register")),
            ("_title", Str("Create new account")),
        ],
        requirements: &[("_access_user_register", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "user.admin_index",
        path: "/admin/config/people",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("People")),
        ],
        requirements: &[("_permission", "access administration pages")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.admin_form",
        path: "/admin/config/people/accounts",
        defaults: &[
            ("_form", Str(r"\Drupal\user\AccountSettingsForm")),
            ("_title", Str("Account settings")),
        ],
        requirements: &[("_permission", "administer account settings")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.collection",
        path: "/admin/people",
        defaults: &[("_entity_list", Str("user")), ("_title", Str("People"))],
        requirements: &[("_permission", "administer users")],
        ..Route::DEFAULT
    },
    Route {
        name: "user.admin_create",
        path: "/admin/people/create",
        defaults: &[
            ("_entity_form", Str("user.register")),
            ("_title", Str("Add user")),
        ],
        requirements: &[("_entity_create_access", "user")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user_role.collection",
        path: "/admin/people/roles",
        defaults: &[("_entity_list", Str("user_role")), ("_title", Str("Roles"))],
        requirements: &[("_permission", "administer permissions")],
        ..Route::DEFAULT
    },
    Route {
        name: "user.role_add",
        path: "/admin/people/roles/add",
        defaults: &[
            ("_entity_form", Str("user_role.default")),
            ("_title", Str("Add role")),
        ],
        requirements: &[("_permission", "administer permissions")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user_role.edit_form",
        path: "/admin/people/roles/manage/{user_role}",
        defaults: &[
            ("_entity_form", Str("user_role.default")),
            ("_title", Str("Edit role")),
        ],
        requirements: &[("_entity_access", "user_role.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user_role.delete_form",
        path: "/admin/people/roles/manage/{user_role}/delete",
        defaults: &[
            ("_entity_form", Str("user_role.delete")),
            ("_title", Str("Delete role")),
        ],
        requirements: &[("_entity_access", "user_role.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "user.login.http",
        path: "/user/login",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserAuthenticationController::login"),
        )],
        requirements: &[("_user_is_logged_in", "FALSE"), ("_format", "json")],
        methods: &["POST"],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.pass.http",
        path: "/user/password",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserAuthenticationController::resetPassword"),
        )],
        requirements: &[("_access", "TRUE"), ("_format", "json")],
        methods: &["POST"],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.logout.http",
        path: "/user/logout",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserAuthenticationController::logout"),
        )],
        requirements: &[
            ("_user_is_logged_in", "TRUE"),
            ("_format", "json"),
            ("_csrf_token", "TRUE"),
        ],
        methods: &["POST"],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.login_status.http",
        path: "/user/login_status",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserAuthenticationController::loginStatus"),
        )],
        requirements: &[("_access", "TRUE"), ("_format", "json")],
        methods: &["GET"],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.reset",
        path: "/user/reset/{uid}/{timestamp}/{hash}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::resetPass"),
            ),
            ("_title", Str("Reset password")),
        ],
        requirements: &[("_access", "TRUE")],
        options: &[
            ("_maintenance_access", Bool(true)),
            ("no_cache", Bool(true)),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.reset.form",
        path: "/user/reset/{uid}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::getResetPassForm"),
            ),
            ("_title", Str("Reset password")),
        ],
        requirements: &[("_user_is_logged_in", "FALSE")],
        options: &[
            ("_maintenance_access", Bool(true)),
            ("no_cache", Bool(true)),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.reset.login",
        path: "/user/reset/{uid}/{timestamp}/{hash}/login",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::resetPassLogin"),
            ),
            ("_title", Str("Reset password")),
        ],
        requirements: &[("_user_is_logged_in", "FALSE")],
        options: &[
            ("_maintenance_access", Bool(true)),
            ("no_cache", Bool(true)),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.page",
        path: "/user",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::userPage"),
            ),
            ("_title", Str("My account")),
        ],
        requirements: &[("_user_is_logged_in", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.edit",
        path: "/user/edit",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::userEditPage"),
            ),
            ("_title", Str("Edit account")),
        ],
        requirements: &[("_user_is_logged_in", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.well-known.change_password",
        path: "/.well-known/change-password",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserController::userEditPage"),
        )],
        requirements: &[("_user_is_logged_in", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.logout",
        path: "/user/logout",
        defaults: &[(
            "_controller",
            Str(r"Drupal\user\Controller\UserController::logout"),
        )],
        requirements: &[("_user_is_logged_in", "TRUE"), ("_csrf_token", "TRUE")],
        options: &[("_csrf_confirm_form_route", Str("user.logout.confirm"))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.cancel_confirm",
        path: "/user/{user}/cancel/confirm/{timestamp}/{hashed_pass}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\user\Controller\UserController::confirmCancel"),
            ),
            ("timestamp", Int(0)),
            ("hashed_pass", Str("")),
            ("_title", Str("Confirm account cancellation")),
        ],
        requirements: &[("_entity_access", "user.delete"), ("user", r"\d+")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.multiple_cancel_confirm",
        path: "/admin/people/cancel",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\UserMultipleCancelConfirm")),
            ("_title", Str("Cancel user")),
        ],
        requirements: &[("_permission", "administer users")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.role.settings",
        path: "/admin/people/role-settings",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\RoleSettingsForm")),
            ("_title", Str("Role settings")),
        ],
        requirements: &[("_permission", "administer permissions")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.login",
        path: "/user/login",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\UserLoginForm")),
            ("_title", Str("Log in")),
        ],
        requirements: &[("_user_is_logged_in", "FALSE")],
        options: &[("_maintenance_access", Bool(true))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.admin_permissions",
        path: "/admin/people/permissions",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\UserPermissionsForm")),
            ("_title", Str("Permissions")),
        ],
        requirements: &[("_permission", "administer permissions")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.logout.confirm",
        path: "/user/logout/confirm",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\UserLogoutConfirm")),
            ("_title", Str("Log out")),
        ],
        requirements: &[("_user_is_logged_in", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.pass",
        path: "/user/password",
        defaults: &[
            ("_form", Str(r"Drupal\user\Form\UserPasswordForm")),
            ("_title", Str("Reset your password")),
        ],
        requirements: &[("_access", "TRUE")],
        options: &[("_maintenance_access", Bool(true))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "user.admin_permissions.module",
        path: "/admin/people/permissions/module/{modules}",
        defaults: &[
            (
                "_form",
                Str(r"Drupal\user\Form\UserPermissionsModuleSpecificForm"),
            ),
            ("_title", Str("Module Permissions")),
        ],
        requirements: &[
            ("_permission", "administer permissions"),
            ("modules", "[a-z][a-z0-9_,]*"),
            (
                "_custom_access",
                r"Drupal\user\Form\UserPermissionsModuleSpecificForm::access",
            ),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user_role.edit_permissions_form",
        path: "/admin/people/permissions/{user_role}",
        defaults: &[
            (
                "_form",
                Str(r"Drupal\user\Form\UserPermissionsRoleSpecificForm"),
            ),
            ("_title", Str("Edit role")),
        ],
        requirements: &[("_entity_access", "user_role.update")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.canonical",
        path: "/user/{user}",
        defaults: &[
            ("_entity_view", Str("user.full")),
            (
                "_title_callback",
                Str(r"Drupal\user\Controller\UserController::userTitle"),
            ),
        ],
        requirements: &[("user", r"\d+"), ("_entity_access", "user.view")],
        options: &[(
            "parameters",
            Map(&[(
                "user",
                Map(&[
                    ("type", Str("entity:user")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.edit_form",
        path: "/user/{user}/edit",
        defaults: &[
            ("_entity_form", Str("user.default")),
            (
                "_title_callback",
                Str(r"Drupal\user\Controller\UserController::userTitle"),
            ),
        ],
        requirements: &[("user", r"\d+"), ("_entity_access", "user.update")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "user",
                    Map(&[
                        ("type", Str("entity:user")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.cancel_form",
        path: "/user/{user}/cancel",
        defaults: &[
            ("_title", Str("Cancel account")),
            ("_entity_form", Str("user.cancel")),
        ],
        requirements: &[("user", r"\d+"), ("_entity_access", "user.delete")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "user",
                    Map(&[
                        ("type", Str("entity:user")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content_type.entity_permissions_form",
        path: "/admin/structure/block-content/manage/{block_content_type}/permissions",
        defaults: &[
            ("_title", Str("Manage permissions")),
            ("_form", Str(r"Drupal\user\Form\EntityPermissionsForm")),
            ("entity_type_id", Str("block_content")),
            ("bundle_entity_type", Str("block_content_type")),
        ],
        requirements: &[
            ("_permission", "administer permissions"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("with_config_overrides", Bool(true)),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node_type.entity_permissions_form",
        path: "/admin/structure/types/manage/{node_type}/permissions",
        defaults: &[
            ("_title", Str("Manage permissions")),
            ("_form", Str(r"Drupal\user\Form\EntityPermissionsForm")),
            ("entity_type_id", Str("node")),
            ("bundle_entity_type", Str("node_type")),
        ],
        requirements: &[
            ("_permission", "administer permissions"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("with_config_overrides", Bool(true)),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.entity_permissions_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/permissions",
        defaults: &[
            ("_title", Str("Manage permissions")),
            ("_form", Str(r"Drupal\user\Form\EntityPermissionsForm")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle_entity_type", Str("taxonomy_vocabulary")),
        ],
        requirements: &[
            ("_permission", "administer permissions"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("with_config_overrides", Bool(true)),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media_type.entity_permissions_form",
        path: "/admin/structure/media/manage/{media_type}/permissions",
        defaults: &[
            ("_title", Str("Manage permissions")),
            ("_form", Str(r"Drupal\user\Form\EntityPermissionsForm")),
            ("entity_type_id", Str("media")),
            ("bundle_entity_type", Str("media_type")),
        ],
        requirements: &[
            ("_permission", "administer permissions"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "media_type",
                    Map(&[
                        ("type", Str("entity:media_type")),
                        ("with_config_overrides", Bool(true)),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer permissions",
        title: "Administer roles and permissions",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "administer account settings",
        title: "Administer account settings",
        description: Some(
            "Configure site-wide settings and behavior for user accounts and registration. This includes account cancellation methods, the content of user emails and fields attached to users.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "administer users",
        title: "Administer users",
        description: Some(
            "Manage all user accounts. This includes editing all user information, changes of email addresses and passwords, issuing emails to users and blocking and deleting user accounts.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "access user profiles",
        title: "View user information",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view user email addresses",
        title: "View user email addresses",
        description: Some(
            "Users without this permission will not have access to email addresses on user pages or other places where they might be shown, such as Views and JSON:API responses.",
        ),
        restrict_access: false,
    },
    Permission {
        name: "change own username",
        title: "Change own username",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "select account cancellation method",
        title: "Select method for cancelling account",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "cancel account",
        title: "Cancel own user account",
        description: Some(
            "Note: content may be kept, unpublished, deleted or transferred to the anonymous user depending on the configured user settings.",
        ),
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "user.page",
        def: &[
            ("title", Str("My account")),
            ("weight", Int(-10)),
            ("route_name", Str("user.page")),
            ("menu_name", Str("account")),
        ],
    },
    Definition {
        id: "user.logout",
        def: &[
            ("weight", Int(10)),
            ("menu_name", Str("account")),
            ("class", Str(r"Drupal\user\Plugin\Menu\LoginLogoutMenuLink")),
        ],
    },
    Definition {
        id: "entity.user.collection",
        def: &[
            ("title", Str("People")),
            ("route_name", Str("entity.user.collection")),
            (
                "description",
                Str("Manage user accounts, roles, and permissions."),
            ),
            ("parent", Str("system.admin")),
            ("weight", Int(4)),
        ],
    },
    Definition {
        id: "user.admin_index",
        def: &[
            ("title", Str("People")),
            ("route_name", Str("user.admin_index")),
            ("parent", Str("system.admin_config")),
            ("description", Str("Configure user accounts.")),
            ("position", Str("left")),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "entity.user.admin_form",
        def: &[
            ("title", Str("Account settings")),
            ("parent", Str("user.admin_index")),
            (
                "description",
                Str(
                    "Configure default user account settings, including fields, registration requirements, and email messages.",
                ),
            ),
            ("weight", Int(-10)),
            ("route_name", Str("entity.user.admin_form")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.user_role.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.user_role.edit_form")),
            ("base_route", Str("entity.user_role.edit_form")),
        ],
    },
    Definition {
        id: "entity.user_role.edit_permissions_form",
        def: &[
            ("title", Str("Permissions")),
            ("route_name", Str("entity.user_role.edit_permissions_form")),
            ("base_route", Str("entity.user_role.edit_form")),
        ],
    },
    Definition {
        id: "user.account_settings_tab",
        def: &[
            ("route_name", Str("entity.user.admin_form")),
            ("title", Str("Settings")),
            ("base_route", Str("entity.user.admin_form")),
        ],
    },
    Definition {
        id: "user.register",
        def: &[
            ("route_name", Str("user.register")),
            ("base_route", Str("user.page")),
            ("title", Str("Create new account")),
        ],
    },
    Definition {
        id: "user.pass",
        def: &[
            ("route_name", Str("user.pass")),
            ("base_route", Str("user.page")),
            ("title", Str("Reset your password")),
        ],
    },
    Definition {
        id: "user.login",
        def: &[
            ("route_name", Str("user.login")),
            ("base_route", Str("user.page")),
            ("title", Str("Log in")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "entity.user.canonical",
        def: &[
            ("route_name", Str("entity.user.canonical")),
            ("base_route", Str("entity.user.canonical")),
            ("title", Str("View")),
        ],
    },
    Definition {
        id: "entity.user.edit_form",
        def: &[
            ("route_name", Str("entity.user.edit_form")),
            ("base_route", Str("entity.user.canonical")),
            ("title", Str("Edit")),
        ],
    },
    Definition {
        id: "entity.user.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.user.collection")),
            ("base_route", Str("entity.user.collection")),
        ],
    },
    Definition {
        id: "user.admin_permissions",
        def: &[
            ("title", Str("Permissions")),
            ("route_name", Str("user.admin_permissions")),
            ("base_route", Str("entity.user.collection")),
        ],
    },
    Definition {
        id: "entity.bundle.permission_form",
        def: &[
            ("class", Str(r"\Drupal\Core\Menu\LocalTaskDefault")),
            (
                "deriver",
                Str(r"\Drupal\user\Plugin\Derivative\UserLocalTask"),
            ),
        ],
    },
    Definition {
        id: "entity.user_role.collection",
        def: &[
            ("title", Str("Roles")),
            ("route_name", Str("entity.user_role.collection")),
            ("base_route", Str("entity.user.collection")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "user.role.settings",
        def: &[
            ("title", Str("Role settings")),
            ("route_name", Str("user.role.settings")),
            ("base_route", Str("entity.user.collection")),
            ("weight", Int(11)),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "user_admin_create",
        def: &[
            ("route_name", Str("user.admin_create")),
            ("title", Str("Add user")),
            ("appears_on", List(&[Str("entity.user.collection")])),
        ],
    },
    Definition {
        id: "user.role_add",
        def: &[
            ("route_name", Str("user.role_add")),
            ("title", Str("Add role")),
            ("appears_on", List(&[Str("entity.user_role.collection")])),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[Definition {
    id: "entity.user_role.delete_form",
    def: &[
        ("title", Str("Delete role")),
        ("group", Str("role")),
        ("weight", Int(10)),
        ("route_name", Str("entity.user_role.delete_form")),
    ],
}];
