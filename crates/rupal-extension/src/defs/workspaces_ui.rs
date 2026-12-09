//! `workspaces_ui` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/workspaces_ui`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route, RouteSource};

pub(crate) const EXTENSION: Extension = Extension::new(
    "workspaces_ui",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/workspaces_ui"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("WorkspacesUiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Workspaces UI")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a user interface for creating and managing workspaces."),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("configure", Str("entity.workspace.collection")),
    ("dependencies", List(&[Str("drupal:workspaces")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.workspace.collection",
        path: "/admin/config/workflow/workspaces",
        defaults: &[
            ("_title", Str("Workspaces")),
            ("_entity_list", Str("workspace")),
        ],
        requirements: &[(
            "_permission",
            "view any workspace+administer workspaces+edit any workspace",
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.activate_form",
        path: "/admin/config/workflow/workspaces/manage/{workspace}/activate",
        defaults: &[
            ("_entity_form", Str("workspace.activate")),
            ("_title", Str("Activate Workspace")),
        ],
        requirements: &[
            ("_entity_access", "workspace.view"),
            (
                "_custom_access",
                r"\Drupal\workspaces_ui\Form\WorkspaceActivateForm::checkAccess",
            ),
        ],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.publish_form",
        path: "/admin/config/workflow/workspaces/manage/{workspace}/publish",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\workspaces_ui\Form\WorkspacePublishForm"),
            ),
            ("_title", Str("Publish workspace")),
        ],
        requirements: &[("_permission", "administer workspaces")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[("workspace", Map(&[("type", Str("entity:workspace"))]))]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.merge_form",
        path: "/admin/config/workflow/workspaces/manage/{source_workspace}/{target_workspace}/merge",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\workspaces_ui\Form\WorkspaceMergeForm"),
            ),
            ("_title", Str("Merge workspace")),
        ],
        requirements: &[("_permission", "administer workspaces")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "source_workspace",
                        Map(&[("type", Str("entity:workspace"))]),
                    ),
                    (
                        "target_workspace",
                        Map(&[("type", Str("entity:workspace"))]),
                    ),
                ]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "workspaces.switch_to_live",
        path: "/admin/config/workflow/workspaces/switch-to-live",
        defaults: &[
            ("_form", Str(r"\Drupal\workspaces_ui\Form\SwitchToLiveForm")),
            ("_title", Str("Switch to Live")),
        ],
        requirements: &[
            ("_user_is_logged_in", "TRUE"),
            ("_has_active_workspace", "TRUE"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.add_form",
        path: "/admin/config/workflow/workspaces/add",
        defaults: &[
            ("_entity_form", Str("workspace.add")),
            ("entity_type_id", Str("workspace")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "workspace")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.canonical",
        path: "/admin/config/workflow/workspaces/manage/{workspace}",
        defaults: &[
            ("_entity_view", Str("workspace.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[("_entity_access", "workspace.view")],
        options: &[(
            "parameters",
            Map(&[(
                "workspace",
                Map(&[
                    ("type", Str("entity:workspace")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.delete_form",
        path: "/admin/config/workflow/workspaces/manage/{workspace}/delete",
        defaults: &[
            ("_entity_form", Str("workspace.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[("_entity_access", "workspace.delete")],
        options: &[(
            "parameters",
            Map(&[(
                "workspace",
                Map(&[
                    ("type", Str("entity:workspace")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.edit_form",
        path: "/admin/config/workflow/workspaces/manage/{workspace}/edit",
        defaults: &[
            ("_entity_form", Str("workspace.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[("_entity_access", "workspace.update")],
        options: &[(
            "parameters",
            Map(&[(
                "workspace",
                Map(&[
                    ("type", Str("entity:workspace")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.workspace.default",
        path: "/admin/config/workflow/workspaces/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("workspace")),
            ("bundle", Str("workspace")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer workspace form display",
            ),
            ("_module_dependencies", "field_ui"),
        ],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.workspace",
        path: "/admin/config/workflow/workspaces/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("workspace")),
            ("bundle", Str("workspace")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer workspace display"),
            ("_module_dependencies", "field_ui"),
        ],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workspace.field_ui_fields",
        path: "/admin/config/workflow/workspaces/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("workspace")),
            ("bundle", Str("workspace")),
        ],
        requirements: &[
            ("_permission", "administer workspace fields"),
            ("_module_dependencies", "field_ui"),
        ],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.workspace.collection",
    def: &[
        ("title", Str("Workspaces")),
        ("parent", Str("system.admin_config_workflow")),
        ("description", Str("Create and manage workspaces.")),
        ("route_name", Str("entity.workspace.collection")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.workspace.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.workspace.collection")),
            ("base_route", Str("entity.workspace.collection")),
        ],
    },
    Definition {
        id: "entity.workspace.canonical",
        def: &[
            ("title", Str("Manage")),
            ("route_name", Str("entity.workspace.canonical")),
            ("base_route", Str("entity.workspace.canonical")),
        ],
    },
    Definition {
        id: "entity.workspace.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.workspace.edit_form")),
            ("base_route", Str("entity.workspace.canonical")),
        ],
    },
    Definition {
        id: "entity.workspace.delete_form",
        def: &[
            ("title", Str("Delete")),
            ("route_name", Str("entity.workspace.delete_form")),
            ("base_route", Str("entity.workspace.canonical")),
            ("weight", Int(10)),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "entity.workspace.add_form",
        def: &[
            ("route_name", Str("entity.workspace.add_form")),
            ("title", Str("Add workspace")),
            ("appears_on", List(&[Str("entity.workspace.collection")])),
        ],
    },
    Definition {
        id: "entity.workspace.switch_to",
        def: &[
            ("route_name", Str("entity.workspace.activate_form")),
            ("title", Str("Switch to this workspace")),
            ("appears_on", List(&[Str("entity.workspace.canonical")])),
        ],
    },
];
