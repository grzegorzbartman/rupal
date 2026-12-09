//! `block_content` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/block_content`.

use crate::Val::{Bool, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteAlias,
    RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "block_content",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/block_content"),
    INFO,
)
.with_routes(ROUTES)
.with_route_aliases(ROUTE_ALIASES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[
    r"\Drupal\block_content\BlockContentPermissions::blockTypePermissions",
])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("BlockContentHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Block Content")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows the creation of content blocks and block types."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:block"), Str("drupal:text"), Str("drupal:user")]),
    ),
    ("configure", Str("entity.block_content.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "block_content.add_form",
        path: "/block/add/{block_content_type}",
        defaults: &[(
            "_controller",
            Str(r"Drupal\block_content\Controller\BlockContentController::addForm"),
        )],
        requirements: &[(
            "_entity_create_access",
            "block_content:{block_content_type}",
        )],
        options: &[("_admin_route", Bool(true))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content_type.collection",
        path: "/admin/structure/block-content",
        defaults: &[
            ("_entity_list", Str("block_content_type")),
            ("_title", Str("Block types")),
            ("_title_context", Str("")),
        ],
        requirements: &[("_permission", "administer block types")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.collection",
        path: "/admin/content/block",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views\Routing\ViewPageController::handle"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\views\Routing\ViewPageController::getTitle"),
            ),
            ("view_id", Str("block_content")),
            ("display_id", Str("page_1")),
            ("_view_display_show_admin_links", Bool(true)),
        ],
        requirements: &[("_permission", "access block library"), ("_format", "html")],
        options: &[
            ("_view_argument_map", List(&[])),
            ("_view_display_plugin_id", Str("page")),
            (
                "_view_display_plugin_class",
                Str(r"Drupal\views\Plugin\views\display\Page"),
            ),
            ("_view_display_show_admin_links", Bool(true)),
            ("returns_response", Bool(false)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "block_content.add_page",
        path: "/block/add",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addPage"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
            ("entity_type_id", Str("block_content")),
        ],
        requirements: &[("_entity_create_any_access", "block_content")],
        options: &[("_admin_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "block_content.type_add",
        path: "/admin/structure/block-content/add",
        defaults: &[
            ("_entity_form", Str("block_content_type.add")),
            ("entity_type_id", Str("block_content_type")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "block_content_type")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.canonical",
        path: "/admin/content/block/{block_content}",
        defaults: &[
            ("_entity_form", Str("block_content.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content.update"),
            ("block_content", r"\d+"),
            ("_block_content_reusable", "TRUE"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "block_content",
                Map(&[
                    ("type", Str("entity:block_content")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.edit_form",
        path: "/admin/content/block/{block_content}",
        defaults: &[
            ("_entity_form", Str("block_content.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content.update"),
            ("block_content", r"\d+"),
            ("_block_content_reusable", "TRUE"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "block_content",
                Map(&[
                    ("type", Str("entity:block_content")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.delete_form",
        path: "/admin/content/block/{block_content}/delete",
        defaults: &[
            ("_entity_form", Str("block_content.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content.delete"),
            ("block_content", r"\d+"),
            ("_block_content_reusable", "TRUE"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "block_content",
                Map(&[
                    ("type", Str("entity:block_content")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    // RevisionHtmlRouteProvider: the
    // version history and the revision revert/delete forms.
    Route {
        name: "entity.block_content.version_history",
        path: "/admin/content/block/{block_content}/revisions",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\VersionHistoryController"),
            ),
            ("_title", Str("Revisions")),
        ],
        requirements: &[("_entity_access", "block_content.view all revisions")],
        options: &[
            ("entity_type_id", Str("block_content")),
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "block_content",
                    Map(&[
                        ("type", Str("entity:block_content")),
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
        name: "entity.block_content.revision_revert_form",
        path: "/admin/content/block/{block_content}/revision/{block_content_revision}/revert",
        defaults: &[
            ("_entity_form", Str("block_content.revision-revert")),
            ("_title", Str("Revert revision")),
        ],
        requirements: &[("_entity_access", "block_content_revision.revert")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "block_content",
                        Map(&[
                            ("type", Str("entity:block_content")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "block_content_revision",
                        Map(&[
                            ("type", Str("entity_revision:block_content")),
                            ("converter", Str("paramconverter.entity_revision")),
                        ]),
                    ),
                ]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.revision_delete_form",
        path: "/admin/content/block/{block_content}/revision/{block_content_revision}/delete",
        defaults: &[
            ("_entity_form", Str("block_content.revision-delete")),
            ("_title", Str("Delete revision")),
        ],
        requirements: &[("_entity_access", "block_content_revision.delete revision")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "block_content",
                        Map(&[
                            ("type", Str("entity:block_content")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "block_content_revision",
                        Map(&[
                            ("type", Str("entity_revision:block_content")),
                            ("converter", Str("paramconverter.entity_revision")),
                        ]),
                    ),
                ]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content_type.edit_form",
        path: "/admin/structure/block-content/manage/{block_content_type}",
        defaults: &[
            ("_entity_form", Str("block_content_type.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content_type.update"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "block_content_type",
                Map(&[
                    ("type", Str("entity:block_content_type")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content_type.delete_form",
        path: "/admin/structure/block-content/manage/{block_content_type}/delete",
        defaults: &[
            ("_entity_form", Str("block_content_type.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "block_content_type.delete"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "block_content_type",
                Map(&[
                    ("type", Str("entity:block_content_type")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const ROUTE_ALIASES: &[RouteAlias] = &[
    RouteAlias {
        name: "entity.block_content_type.add_form",
        target: "block_content.type_add",
        deprecated: None,
    },
    RouteAlias {
        name: "entity.block_content.add_page",
        target: "block_content.add_page",
        deprecated: None,
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "access block library",
        title: "Access the Content blocks overview page",
        description: Some("Get an overview of all content blocks."),
        restrict_access: false,
    },
    Permission {
        name: "administer block types",
        title: "Administer block types",
        description: Some(
            "Maintain the block types of block content available and the fields that are associated with those types.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "administer block content",
        title: "Administer block content",
        description: Some(
            "View, edit and delete all block content regardless of permission restrictions.",
        ),
        restrict_access: true,
    },
    Permission {
        name: "view unpublished block content",
        title: "View unpublished block content",
        description: Some("Allows viewing unpublished block content"),
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.block_content_type.collection",
    def: &[
        ("title", Str("Block types")),
        ("parent", Str("system.admin_structure")),
        (
            "description",
            Str("Create and manage fields, forms, and display settings for your content blocks."),
        ),
        ("route_name", Str("entity.block_content_type.collection")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.block_content.collection",
        def: &[
            ("title", Str("Blocks")),
            ("route_name", Str("entity.block_content.collection")),
            ("base_route", Str("system.admin_content")),
        ],
    },
    Definition {
        id: "entity.block_content.canonical",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.block_content.canonical")),
            ("base_route", Str("entity.block_content.canonical")),
        ],
    },
    Definition {
        id: "entity.block_content.delete_form",
        def: &[
            ("title", Str("Delete")),
            ("route_name", Str("entity.block_content.delete_form")),
            ("base_route", Str("entity.block_content.canonical")),
        ],
    },
    Definition {
        id: "entity.block_content_type.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.block_content_type.edit_form")),
            ("base_route", Str("entity.block_content_type.edit_form")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "block_content_type_add",
        def: &[
            ("route_name", Str("block_content.type_add")),
            ("title", Str("Add block type")),
            (
                "appears_on",
                List(&[Str("entity.block_content_type.collection")]),
            ),
        ],
    },
    Definition {
        id: "block_content_add_action",
        def: &[
            ("route_name", Str("block_content.add_page")),
            ("title", Str("Add content block")),
            (
                "appears_on",
                List(&[
                    Str("block.admin_library"),
                    Str("entity.block_content.collection"),
                ]),
            ),
            (
                "class",
                Str(r"\Drupal\block_content\Plugin\Menu\LocalAction\BlockContentAddLocalAction"),
            ),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[Definition {
    id: "block_content.block_edit",
    def: &[
        ("title", Str("Edit")),
        ("group", Str("block_content")),
        ("route_name", Str("entity.block_content.edit_form")),
    ],
}];
