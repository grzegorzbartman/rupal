//! `workflows` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/workflows`.

use crate::Val::{List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "workflows",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/workflows"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("WorkflowsHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Workflows")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides an interface to create workflows with transitions between different states (for example publication or user status) provided by other modules.",
        ),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("configure", Str("entity.workflow.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.workflow.add_state_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/add_state",
        defaults: &[
            ("_entity_form", Str("workflow.add-state")),
            ("_title", Str("Add state")),
        ],
        requirements: &[("_workflow_access", "add-state")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.edit_state_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/state/{workflow_state}",
        defaults: &[
            ("_entity_form", Str("workflow.edit-state")),
            ("_title", Str("Edit state")),
        ],
        requirements: &[("_workflow_access", "update-state")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.delete_state_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/state/{workflow_state}/delete",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\workflows\Form\WorkflowStateDeleteForm"),
            ),
            ("_title", Str("Delete state")),
        ],
        requirements: &[("_workflow_access", "delete-state")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.add_transition_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/add_transition",
        defaults: &[
            ("_entity_form", Str("workflow.add-transition")),
            ("_title", Str("Add transition")),
        ],
        requirements: &[("_workflow_access", "add-transition")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.edit_transition_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/transition/{workflow_transition}",
        defaults: &[
            ("_entity_form", Str("workflow.edit-transition")),
            ("_title", Str("Edit transition")),
        ],
        requirements: &[("_workflow_access", "update-transition")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.delete_transition_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/transition/{workflow_transition}/delete",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\workflows\Form\WorkflowTransitionDeleteForm"),
            ),
            ("_title", Str("Delete transition")),
        ],
        requirements: &[("_workflow_access", "delete-transition")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.add_form",
        path: "/admin/config/workflow/workflows/add",
        defaults: &[
            ("_entity_form", Str("workflow.add")),
            ("entity_type_id", Str("workflow")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "workflow")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.collection",
        path: "/admin/config/workflow/workflows",
        defaults: &[
            ("_entity_list", Str("workflow")),
            ("_title", Str("Workflows")),
            ("_title_context", Str("")),
        ],
        requirements: &[("_permission", "administer workflows")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.delete_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/delete",
        defaults: &[
            ("_entity_form", Str("workflow.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "workflow.delete"),
            ("workflow", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "workflow",
                Map(&[
                    ("type", Str("entity:workflow")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.workflow.edit_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}",
        defaults: &[
            ("_entity_form", Str("workflow.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "workflow.update"),
            ("workflow", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "workflow",
                Map(&[
                    ("type", Str("entity:workflow")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer workflows",
    title: "Administer workflows",
    description: Some("Create and edit workflows."),
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.workflow.collection",
    def: &[
        ("title", Str("Workflows")),
        ("route_name", Str("entity.workflow.collection")),
        ("description", Str("Configure workflows.")),
        ("parent", Str("system.admin_config_workflow")),
    ],
}];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "entity.workflow.add_form",
    def: &[
        ("route_name", Str("entity.workflow.add_form")),
        ("title", Str("Add workflow")),
        ("appears_on", List(&[Str("entity.workflow.collection")])),
    ],
}];
