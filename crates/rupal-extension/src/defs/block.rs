//! `block` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/block`.

use crate::Val::{Bool, Null, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "block",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/block"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("BlockHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Block")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Allows users to configure blocks (containing content, forms, etc.) and to place them in the regions of a theme.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("block.admin_display")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.block.delete_form",
        path: "/admin/structure/block/manage/{block}/delete",
        defaults: &[
            ("_entity_form", Str("block.delete")),
            ("_title", Str("Remove block")),
        ],
        requirements: &[("_permission", "administer blocks")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block.edit_form",
        path: "/admin/structure/block/manage/{block}",
        defaults: &[
            ("_entity_form", Str("block.default")),
            ("_title", Str("Configure block")),
        ],
        requirements: &[("_entity_access", "block.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "block.admin_display",
        path: "/admin/structure/block",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockListController::listing"),
            ),
            ("_title", Str("Block layout")),
        ],
        requirements: &[("_permission", "administer blocks")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "block.admin_display_theme",
        path: "/admin/structure/block/list/{theme}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockListController::listing"),
            ),
            ("_title", Str("Block layout")),
        ],
        requirements: &[
            ("_access_theme", "TRUE"),
            ("_permission", "administer blocks"),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block.enable",
        path: "/admin/structure/block/manage/{block}/enable",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockController::performOperation"),
            ),
            ("op", Str("enable")),
        ],
        requirements: &[("_entity_access", "block.enable"), ("_csrf_token", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block.disable",
        path: "/admin/structure/block/manage/{block}/disable",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockController::performOperation"),
            ),
            ("op", Str("disable")),
        ],
        requirements: &[("_entity_access", "block.disable"), ("_csrf_token", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "block.admin_demo",
        path: "/admin/structure/block/demo/{theme}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockController::demo"),
            ),
            ("_title_callback", Str("theme_handler:getName")),
        ],
        requirements: &[
            ("_access_theme", "TRUE"),
            ("_permission", "administer blocks"),
        ],
        options: &[("_admin_route", Bool(false))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "block.admin_add",
        path: "/admin/structure/block/add/{plugin_id}/{theme}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockAddController::blockAddConfigureForm"),
            ),
            ("theme", Null),
            ("_title", Str("Configure block")),
        ],
        requirements: &[("_permission", "administer blocks")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "block.admin_library",
        path: "/admin/structure/block/library/{theme}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\block\Controller\BlockLibraryController::listBlocks"),
            ),
            ("_title", Str("Place block")),
        ],
        requirements: &[
            ("_access_theme", "TRUE"),
            ("_permission", "administer blocks"),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "block.category_autocomplete",
        path: "/block-category/autocomplete",
        defaults: &[(
            "_controller",
            Str(r"Drupal\block\Controller\CategoryAutocompleteController::autocomplete"),
        )],
        requirements: &[("_permission", "administer blocks")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer blocks",
    title: "Administer blocks",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "block.admin_display",
    def: &[
        ("title", Str("Block layout")),
        ("parent", Str("system.admin_structure")),
        (
            "description",
            Str("Configure what block content appears in your site's sidebars and other regions."),
        ),
        ("route_name", Str("block.admin_display")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.block.edit_form",
        def: &[
            ("title", Str("Configure block")),
            ("route_name", Str("entity.block.edit_form")),
            ("base_route", Str("entity.block.edit_form")),
        ],
    },
    Definition {
        id: "block.admin_display",
        def: &[
            ("title", Str("Block layout")),
            ("route_name", Str("block.admin_display")),
            ("base_route", Str("block.admin_display")),
        ],
    },
    Definition {
        id: "block.admin_display_theme",
        def: &[
            ("title", Str("Block layout")),
            ("route_name", Str("block.admin_display_theme")),
            ("parent_id", Str("block.admin_display")),
            (
                "deriver",
                Str(r"Drupal\block\Plugin\Derivative\ThemeLocalTask"),
            ),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "block_configure",
        def: &[
            ("title", Str("Configure block")),
            ("route_name", Str("entity.block.edit_form")),
            ("group", Str("block")),
        ],
    },
    Definition {
        id: "block_remove",
        def: &[
            ("title", Str("Remove block")),
            ("route_name", Str("entity.block.delete_form")),
            ("group", Str("block")),
        ],
    },
];
