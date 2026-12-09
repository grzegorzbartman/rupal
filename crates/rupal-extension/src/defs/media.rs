//! `media` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/media`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "media",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/media"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"\Drupal\media\MediaPermissions::mediaTypePermissions"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("MediaHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Media")),
    (
        "description",
        Str("Manages the creation, configuration, and display of media items."),
    ),
    ("type", Str("module")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:file"), Str("drupal:image"), Str("drupal:user")]),
    ),
    ("configure", Str("media.settings")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "media.oembed_iframe",
        path: "/media/oembed",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\media\Controller\OEmbedIframeController::render"),
        )],
        requirements: &[("_permission", "view media")],
        ..Route::DEFAULT
    },
    Route {
        name: "media.settings",
        path: "/admin/config/media/media-settings",
        defaults: &[
            ("_form", Str(r"\Drupal\media\Form\MediaSettingsForm")),
            ("_title", Str("Media settings")),
        ],
        requirements: &[("_permission", "administer media")],
        ..Route::DEFAULT
    },
    Route {
        name: "media.filter.preview",
        path: "/media/{filter_format}/preview",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\media\Controller\MediaFilterController::preview"),
        )],
        requirements: &[
            ("_entity_access", "filter_format.use"),
            (
                "_custom_access",
                r"\Drupal\media\Controller\MediaFilterController::formatUsesMediaEmbedFilter",
            ),
        ],
        methods: &["GET"],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.add_form",
        path: "/media/add/{media_type}",
        defaults: &[
            ("_entity_form", Str("media.add")),
            ("entity_type_id", Str("media")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addBundleTitle"),
            ),
            ("bundle_parameter", Str("media_type")),
        ],
        requirements: &[
            ("_entity_create_access", "media:{media_type}"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[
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
            ("_admin_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.add_page",
        path: "/media/add",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addPage"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
            ("entity_type_id", Str("media")),
        ],
        requirements: &[("_entity_create_any_access", "media")],
        options: &[("_admin_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.canonical",
        path: "/media/{media}/edit",
        defaults: &[
            ("_entity_form", Str("media.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[("_entity_access", "media.update"), ("media", r"\d+")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
            ("_admin_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.collection",
        path: "/admin/content/media",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views\Routing\ViewPageController::handle"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\views\Routing\ViewPageController::getTitle"),
            ),
            ("view_id", Str("media")),
            ("display_id", Str("media_page_list")),
            ("_view_display_show_admin_links", Bool(true)),
        ],
        requirements: &[
            ("_permission", "access media overview"),
            ("_format", "html"),
        ],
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
        name: "entity.media.delete_form",
        path: "/media/{media}/delete",
        defaults: &[
            ("_entity_form", Str("media.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[("_entity_access", "media.delete"), ("media", r"\d+")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
            ("_admin_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.delete_multiple_form",
        path: "/media/delete",
        defaults: &[
            ("_form", Str(r"Drupal\Core\Entity\Form\DeleteMultipleForm")),
            ("entity_type_id", Str("media")),
        ],
        requirements: &[("_entity_delete_multiple_access", "media")],
        options: &[("_admin_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.edit_form",
        path: "/media/{media}/edit",
        defaults: &[
            ("_entity_form", Str("media.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[("_entity_access", "media.update"), ("media", r"\d+")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
            ("_admin_route", Bool(true)),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.revision",
        path: "/media/{media}/revisions/{media_revision}/view",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\EntityRevisionViewController"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityRevisionViewController::title"),
            ),
        ],
        requirements: &[("_entity_access", "media_revision.view revision")],
        options: &[(
            "parameters",
            Map(&[
                (
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                ),
                (
                    "media_revision",
                    Map(&[
                        ("type", Str("entity_revision:media")),
                        ("converter", Str("paramconverter.entity_revision")),
                    ]),
                ),
            ]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.revision_delete_form",
        path: "/media/{media}/revision/{media_revision}/delete",
        defaults: &[
            ("_entity_form", Str("media.revision-delete")),
            ("_title", Str("Delete revision")),
        ],
        requirements: &[("_entity_access", "media_revision.delete revision")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "media",
                        Map(&[
                            ("type", Str("entity:media")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "media_revision",
                        Map(&[
                            ("type", Str("entity_revision:media")),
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
        name: "entity.media.revision_revert_form",
        path: "/media/{media}/revision/{media_revision}/revert",
        defaults: &[
            ("_entity_form", Str("media.revision-revert")),
            ("_title", Str("Revert revision")),
        ],
        requirements: &[("_entity_access", "media_revision.revert")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "media",
                        Map(&[
                            ("type", Str("entity:media")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "media_revision",
                        Map(&[
                            ("type", Str("entity_revision:media")),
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
        name: "entity.media.version_history",
        path: "/media/{media}/revisions",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\VersionHistoryController"),
            ),
            ("_title", Str("Revisions")),
        ],
        requirements: &[("_entity_access", "media.view all revisions")],
        options: &[
            ("entity_type_id", Str("media")),
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "media",
                    Map(&[
                        ("type", Str("entity:media")),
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
        name: "entity.media_type.add_form",
        path: "/admin/structure/media/add",
        defaults: &[
            ("_entity_form", Str("media_type.add")),
            ("entity_type_id", Str("media_type")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "media_type")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media_type.collection",
        path: "/admin/structure/media",
        defaults: &[
            ("_entity_list", Str("media_type")),
            ("_title", Str("Media types")),
            ("_title_context", Str("")),
        ],
        requirements: &[("_permission", "administer media types")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media_type.delete_form",
        path: "/admin/structure/media/manage/{media_type}/delete",
        defaults: &[
            ("_entity_form", Str("media_type.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "media_type.delete"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "media_type",
                Map(&[
                    ("type", Str("entity:media_type")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media_type.edit_form",
        path: "/admin/structure/media/manage/{media_type}",
        defaults: &[
            ("_entity_form", Str("media_type.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "media_type.update"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "media_type",
                Map(&[
                    ("type", Str("entity:media_type")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer media",
        title: "Administer media",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "administer media types",
        title: "Administer media types",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "view media",
        title: "View media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "update media",
        title: "Update own media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "update any media",
        title: "Update any media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete media",
        title: "Delete own media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete any media",
        title: "Delete any media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "create media",
        title: "Create media",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view all media revisions",
        title: "View all media revisions",
        description: Some("To view a revision, you also need permission to view the media item."),
        restrict_access: false,
    },
    Permission {
        name: "access media overview",
        title: "Access media overview",
        description: Some("Users with this permission can access the media overview page."),
        restrict_access: false,
    },
    Permission {
        name: "view own unpublished media",
        title: "View own unpublished media",
        description: None,
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "entity.media_type.collection",
        def: &[
            ("title", Str("Media types")),
            ("parent", Str("system.admin_structure")),
            ("description", Str("Manage media types.")),
            ("route_name", Str("entity.media_type.collection")),
        ],
    },
    Definition {
        id: "media.settings",
        def: &[
            ("title", Str("Media settings")),
            ("parent", Str("system.admin_config_media")),
            ("description", Str("Manage media settings.")),
            ("route_name", Str("media.settings")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "media.tasks",
        def: &[(
            "deriver",
            Str(r"Drupal\media\Plugin\Derivative\DynamicLocalTasks"),
        )],
    },
    Definition {
        id: "entity.media_type.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.media_type.edit_form")),
            ("base_route", Str("entity.media_type.edit_form")),
        ],
    },
    Definition {
        id: "entity.media_type.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.media_type.collection")),
            ("base_route", Str("entity.media_type.collection")),
        ],
    },
    Definition {
        id: "entity.media.collection",
        def: &[
            ("title", Str("Media")),
            ("route_name", Str("entity.media.collection")),
            ("base_route", Str("system.admin_content")),
            ("weight", Int(10)),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "media.bundle_add",
        def: &[
            ("route_name", Str("entity.media_type.add_form")),
            ("title", Str("Add media type")),
            ("appears_on", List(&[Str("entity.media_type.collection")])),
        ],
    },
    Definition {
        id: "media.add",
        def: &[
            ("route_name", Str("entity.media.add_page")),
            ("title", Str("Add media")),
            ("weight", Int(10)),
            ("appears_on", List(&[Str("entity.media.collection")])),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "entity.media.edit_form",
        def: &[
            ("route_name", Str("entity.media.edit_form")),
            ("group", Str("media")),
            ("title", Str("Edit")),
        ],
    },
    Definition {
        id: "entity.media.delete_form",
        def: &[
            ("route_name", Str("entity.media.delete_form")),
            ("group", Str("media")),
            ("title", Str("Delete")),
            ("weight", Int(10)),
        ],
    },
];
