//! `node` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/node`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteAlias,
    RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "node",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/node"),
    INFO,
)
.with_routes(ROUTES)
.with_route_aliases(ROUTE_ALIASES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"\Drupal\node\NodePermissions::nodeTypePermissions"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("NodeHelpHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Node")),
    ("type", Str("module")),
    (
        "description",
        Str("Manages the creation, configuration, and display of the main site content."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("entity.node_type.collection")),
    ("dependencies", List(&[Str("drupal:text")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "node.multiple_delete_confirm",
        path: "/admin/content/node/delete",
        defaults: &[
            ("_form", Str(r"\Drupal\node\Form\DeleteMultiple")),
            ("entity_type_id", Str("node")),
        ],
        requirements: &[("_entity_delete_multiple_access", "node")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.delete_multiple_form",
        path: "/admin/content/node/delete",
        defaults: &[
            ("_form", Str(r"\Drupal\node\Form\DeleteMultiple")),
            ("entity_type_id", Str("node")),
        ],
        requirements: &[("_entity_delete_multiple_access", "node")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.preview",
        path: "/node/preview/{node_preview}/{view_mode_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\node\Controller\NodePreviewController::view"),
        )],
        requirements: &[("_node_preview_access", "{node_preview}")],
        options: &[
            ("no_cache", Bool(true)),
            (
                "parameters",
                Map(&[("node_preview", Map(&[("type", Str("node_preview"))]))]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.version_history",
        path: "/node/{node}/revisions",
        defaults: &[
            ("_title", Str("Revisions")),
            (
                "_controller",
                Str(r"\Drupal\node\Controller\NodeController::revisionOverview"),
            ),
        ],
        requirements: &[
            ("_entity_access", "node.view all revisions"),
            ("node", r"\d+"),
        ],
        options: &[
            ("_node_operation_route", Bool(true)),
            (
                "parameters",
                Map(&[("node", Map(&[("type", Str("entity:node"))]))]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.revision",
        path: "/node/{node}/revisions/{node_revision}/view",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\node\Controller\NodeController::revisionShow"),
        )],
        requirements: &[
            ("_entity_access", "node_revision.view revision"),
            ("node", r"\d+"),
        ],
        options: &[(
            "parameters",
            Map(&[
                ("node", Map(&[("type", Str("entity:node"))])),
                (
                    "node_revision",
                    Map(&[("type", Str("entity_revision:node"))]),
                ),
            ]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "node.revision_revert_confirm",
        path: "/node/{node}/revisions/{node_revision}/revert",
        defaults: &[
            ("_form", Str(r"\Drupal\node\Form\NodeRevisionRevertForm")),
            ("_title", Str("Revert to earlier revision")),
        ],
        requirements: &[
            ("_entity_access", "node_revision.revert revision"),
            ("node", r"\d+"),
        ],
        options: &[
            ("_node_operation_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    ("node", Map(&[("type", Str("entity:node"))])),
                    (
                        "node_revision",
                        Map(&[("type", Str("entity_revision:node"))]),
                    ),
                ]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "node.revision_revert_translation_confirm",
        path: "/node/{node}/revisions/{node_revision}/revert/{langcode}",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\node\Form\NodeRevisionRevertTranslationForm"),
            ),
            ("_title", Str("Revert to earlier revision of a translation")),
        ],
        requirements: &[
            ("_entity_access", "node_revision.revert revision"),
            ("node", r"\d+"),
        ],
        options: &[
            ("_node_operation_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    ("node", Map(&[("type", Str("entity:node"))])),
                    (
                        "node_revision",
                        Map(&[("type", Str("entity_revision:node"))]),
                    ),
                ]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "node.revision_delete_confirm",
        path: "/node/{node}/revisions/{node_revision}/delete",
        defaults: &[
            ("_form", Str(r"\Drupal\node\Form\NodeRevisionDeleteForm")),
            ("_title", Str("Delete earlier revision")),
        ],
        requirements: &[
            ("_entity_access", "node_revision.delete revision"),
            ("node", r"\d+"),
        ],
        options: &[
            ("_node_operation_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    ("node", Map(&[("type", Str("entity:node"))])),
                    (
                        "node_revision",
                        Map(&[("type", Str("entity_revision:node"))]),
                    ),
                ]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node_type.collection",
        path: "/admin/structure/types",
        defaults: &[
            ("_entity_list", Str("node_type")),
            ("_title", Str("Content types")),
        ],
        requirements: &[("_permission", "administer content types")],
        ..Route::DEFAULT
    },
    Route {
        name: "node.type_add",
        path: "/admin/structure/types/add",
        defaults: &[
            ("_entity_form", Str("node_type.add")),
            ("_title", Str("Add content type")),
        ],
        requirements: &[("_permission", "administer content types")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node_type.edit_form",
        path: "/admin/structure/types/manage/{node_type}",
        defaults: &[
            ("_entity_form", Str("node_type.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[("_permission", "administer content types")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node_type.delete_form",
        path: "/admin/structure/types/manage/{node_type}/delete",
        defaults: &[
            ("_entity_form", Str("node_type.delete")),
            ("_title", Str("Delete")),
        ],
        requirements: &[("_entity_access", "node_type.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "node.configure_rebuild_confirm",
        path: "/admin/reports/status/rebuild",
        defaults: &[("_form", Str(r"\Drupal\node\Form\RebuildPermissionsForm"))],
        requirements: &[("_permission", "rebuild node access permissions")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.canonical",
        path: "/node/{node}",
        defaults: &[
            ("_entity_view", Str("node.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[("_entity_access", "node.view"), ("node", r"\d+")],
        options: &[(
            "parameters",
            Map(&[(
                "node",
                Map(&[
                    ("type", Str("entity:node")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.edit_form",
        path: "/node/{node}/edit",
        defaults: &[
            ("_entity_form", Str("node.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[("_entity_access", "node.update"), ("node", r"\d+")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node",
                    Map(&[
                        ("type", Str("entity:node")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
            ("_node_operation_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.delete_form",
        path: "/node/{node}/delete",
        defaults: &[
            ("_entity_form", Str("node.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[("_entity_access", "node.delete"), ("node", r"\d+")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node",
                    Map(&[
                        ("type", Str("entity:node")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
            ("_node_operation_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "node.add_page",
        path: "/node/add",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\node\Controller\NodeController::addPage"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
            ("entity_type_id", Str("node")),
            ("_title", Str("Add content")),
        ],
        requirements: &[("_entity_create_any_access", "node")],
        options: &[("_node_operation_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "node.add",
        path: "/node/add/{node_type}",
        defaults: &[
            ("_entity_form", Str("node.default")),
            ("entity_type_id", Str("node")),
            (
                "_title_callback",
                Str(r"Drupal\node\Controller\NodeController::addPageTitle"),
            ),
            ("bundle_parameter", Str("node_type")),
        ],
        requirements: &[
            ("_entity_create_access", "node:{node_type}"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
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
            ("_node_operation_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const ROUTE_ALIASES: &[RouteAlias] = &[
    RouteAlias {
        name: "entity.node.add_page",
        target: "node.add_page",
        deprecated: None,
    },
    RouteAlias {
        name: "entity.node.add_form",
        target: "node.add",
        deprecated: None,
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "bypass node access",
        title: "Bypass content access control",
        description: Some(
            "View, edit and delete all content regardless of permission restrictions.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "administer content types",
        title: "Administer content types",
        description: Some(
            "Maintain the types of content available and the fields that are associated with those types.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "administer nodes",
        title: "Administer content",
        description: Some(
            "Promote, change ownership, edit revisions, and perform other tasks across all content types.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "access content overview",
        title: "Access the Content overview page",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view own unpublished content",
        title: "View own unpublished content",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view all revisions",
        title: "View all revisions",
        description: Some("To view a revision, you also need permission to view the content item."),
        restrict_access: false,
    },
    Permission {
        name: "revert all revisions",
        title: "Revert all revisions",
        description: Some(
            "To revert a revision, you also need permission to edit the content item.",
        ),
        restrict_access: false,
    },
    Permission {
        name: "delete all revisions",
        title: "Delete all revisions",
        description: Some(
            "To delete a revision, you also need permission to delete the content item.",
        ),
        restrict_access: false,
    },
    Permission {
        name: "rebuild node access permissions",
        title: "Rebuild content access permissions",
        description: Some(
            "Trigger a content access permission rebuild. This can be a potentially long and disruptive process.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "administer node published status",
        title: "Administer node published status",
        description: Some("Edit the published status of a node across all content types."),
        restrict_access: true,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "entity.node_type.collection",
        def: &[
            ("title", Str("Content types")),
            ("parent", Str("system.admin_structure")),
            (
                "description",
                Str("Create and manage fields, forms, and display settings for your content."),
            ),
            ("route_name", Str("entity.node_type.collection")),
        ],
    },
    Definition {
        id: "node.add_page",
        def: &[
            ("title", Str("Add content")),
            ("route_name", Str("entity.node.add_page")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.node.canonical",
        def: &[
            ("route_name", Str("entity.node.canonical")),
            ("base_route", Str("entity.node.canonical")),
            ("title", Str("View")),
        ],
    },
    Definition {
        id: "entity.node.edit_form",
        def: &[
            ("route_name", Str("entity.node.edit_form")),
            ("base_route", Str("entity.node.canonical")),
            ("title", Str("Edit")),
        ],
    },
    Definition {
        id: "entity.node.delete_form",
        def: &[
            ("route_name", Str("entity.node.delete_form")),
            ("base_route", Str("entity.node.canonical")),
            ("title", Str("Delete")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "entity.node.version_history",
        def: &[
            ("route_name", Str("entity.node.version_history")),
            ("base_route", Str("entity.node.canonical")),
            ("title", Str("Revisions")),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "entity.node_type.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.node_type.edit_form")),
            ("base_route", Str("entity.node_type.edit_form")),
        ],
    },
    Definition {
        id: "entity.node_type.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.node_type.collection")),
            ("base_route", Str("entity.node_type.collection")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "node.type_add",
        def: &[
            ("route_name", Str("node.type_add")),
            ("title", Str("Add content type")),
            ("appears_on", List(&[Str("entity.node_type.collection")])),
        ],
    },
    Definition {
        id: "node.add_page",
        def: &[
            ("route_name", Str("entity.node.add_page")),
            ("title", Str("Add content")),
            ("appears_on", List(&[Str("system.admin_content")])),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "entity.node.edit_form",
        def: &[
            ("route_name", Str("entity.node.edit_form")),
            ("group", Str("node")),
            ("title", Str("Edit")),
        ],
    },
    Definition {
        id: "entity.node.delete_form",
        def: &[
            ("route_name", Str("entity.node.delete_form")),
            ("group", Str("node")),
            ("title", Str("Delete")),
            ("weight", Int(10)),
        ],
    },
];
