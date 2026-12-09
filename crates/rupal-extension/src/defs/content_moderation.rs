//! `content_moderation` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/content_moderation`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "content_moderation",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/content_moderation"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"\Drupal\content_moderation\Permissions::transitionPermissions"])
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("ContentModerationHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Content Moderation")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides additional publication states that can be used by other modules to moderate content.",
        ),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("configure", Str("entity.workflow.collection")),
    ("dependencies", List(&[Str("drupal:workflows")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "content_moderation.admin_moderated_content",
        path: "/admin/content/moderated",
        defaults: &[
            (
                "_controller",
                Str(
                    r"\Drupal\content_moderation\Controller\ModeratedContentController::nodeListing",
                ),
            ),
            ("_title", Str("Moderated content")),
        ],
        requirements: &[
            ("_module_dependencies", "node"),
            ("_permission", "view any unpublished content"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "content_moderation.workflow_type_edit_form",
        path: "/admin/config/workflow/workflows/manage/{workflow}/type/{entity_type_id}",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\content_moderation\Form\ContentModerationConfigureEntityTypesForm"),
            ),
            (
                "_title_callback",
                Str(
                    r"\Drupal\content_moderation\Form\ContentModerationConfigureEntityTypesForm::getTitle",
                ),
            ),
        ],
        requirements: &[("_permission", "administer workflows")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.latest_version",
        path: "/admin/content/block/{block_content}/latest",
        defaults: &[
            ("_entity_view", Str("block_content.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content.view"),
            ("_content_moderation_latest_version", "TRUE"),
            ("block_content", r"\d+"),
        ],
        options: &[
            ("_content_moderation_entity_type", Str("block_content")),
            (
                "parameters",
                Map(&[(
                    "block_content",
                    Map(&[
                        ("type", Str("entity:block_content")),
                        ("load_latest_revision", Bool(true)),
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
        name: "entity.media.latest_version",
        path: "/media/{media}/edit/latest",
        defaults: &[
            ("_entity_view", Str("media.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "media.view"),
            ("_content_moderation_latest_version", "TRUE"),
            ("media", r"\d+"),
        ],
        options: &[
            ("_content_moderation_entity_type", Str("media")),
            (
                "parameters",
                Map(&[(
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
                        ("load_latest_revision", Bool(true)),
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
        name: "entity.menu_link_content.latest_version",
        path: "/admin/structure/menu/item/{menu_link_content}/edit/latest",
        defaults: &[
            ("_entity_view", Str("menu_link_content.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "menu_link_content.view"),
            ("_content_moderation_latest_version", "TRUE"),
            ("menu_link_content", r"\d+"),
        ],
        options: &[
            ("_content_moderation_entity_type", Str("menu_link_content")),
            (
                "parameters",
                Map(&[(
                    "menu_link_content",
                    Map(&[
                        ("type", Str("entity:menu_link_content")),
                        ("load_latest_revision", Bool(true)),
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
        name: "entity.node.latest_version",
        path: "/node/{node}/latest",
        defaults: &[
            ("_entity_view", Str("node.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "node.view"),
            ("_content_moderation_latest_version", "TRUE"),
            ("node", r"\d+"),
        ],
        options: &[
            ("_content_moderation_entity_type", Str("node")),
            (
                "parameters",
                Map(&[(
                    "node",
                    Map(&[
                        ("type", Str("entity:node")),
                        ("load_latest_revision", Bool(true)),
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
        name: "entity.taxonomy_term.latest_version",
        path: "/taxonomy/term/{taxonomy_term}/latest",
        defaults: &[
            ("_entity_view", Str("taxonomy_term.full")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.view"),
            ("_content_moderation_latest_version", "TRUE"),
            ("taxonomy_term", r"\d+"),
        ],
        options: &[
            ("_content_moderation_entity_type", Str("taxonomy_term")),
            (
                "parameters",
                Map(&[(
                    "taxonomy_term",
                    Map(&[
                        ("type", Str("entity:taxonomy_term")),
                        ("load_latest_revision", Bool(true)),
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
        name: "view any unpublished content",
        title: "View any unpublished content",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view latest version",
        title: "View the latest version",
        description: Some(
            "Requires the \"View any unpublished content\" or \"View own unpublished content\" permission",
        ),
        restrict_access: false,
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "content_moderation.workflows",
        def: &[
            (
                "deriver",
                Str(r"Drupal\content_moderation\Plugin\Derivative\DynamicLocalTasks"),
            ),
            ("weight", Int(100)),
        ],
    },
    Definition {
        id: "content_moderation.content",
        def: &[
            ("title", Str("Overview")),
            ("route_name", Str("system.admin_content")),
            ("parent_id", Str("system.admin_content")),
        ],
    },
];
