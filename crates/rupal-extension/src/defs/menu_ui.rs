//! `menu_ui` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/menu_ui`.

use crate::Val::{List, Map, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "menu_ui",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/menu_ui"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("MenuUiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Menu UI")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a user interface for managing menus."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("entity.menu.collection")),
    ("dependencies", List(&[Str("drupal:menu_link_content")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.menu.collection",
        path: "/admin/structure/menu",
        defaults: &[("_entity_list", Str("menu")), ("_title", Str("Menus"))],
        requirements: &[("_permission", "administer menu")],
        ..Route::DEFAULT
    },
    Route {
        name: "menu_ui.parent_options_js",
        path: "/admin/structure/menu/parents",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\menu_ui\Controller\MenuController::getParentOptions"),
        )],
        requirements: &[("_permission", "administer menu")],
        ..Route::DEFAULT
    },
    Route {
        name: "menu_ui.link_edit",
        path: "/admin/structure/menu/link/{menu_link_plugin}/edit",
        defaults: &[
            ("_form", Str(r"\Drupal\menu_ui\Form\MenuLinkEditForm")),
            ("_title", Str("Edit menu link")),
        ],
        requirements: &[("_permission", "administer menu")],
        options: &[(
            "parameters",
            Map(&[(
                "menu_link_plugin",
                Map(&[("type", Str("menu_link_plugin"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "menu_ui.link_reset",
        path: "/admin/structure/menu/link/{menu_link_plugin}/reset",
        defaults: &[
            ("_form", Str(r"\Drupal\menu_ui\Form\MenuLinkResetForm")),
            ("_title", Str("Reset menu link")),
        ],
        requirements: &[
            ("_permission", "administer menu"),
            (
                "_custom_access",
                r"\Drupal\menu_ui\Form\MenuLinkResetForm::linkIsResettable",
            ),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "menu_link_plugin",
                Map(&[("type", Str("menu_link_plugin"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu.add_form",
        path: "/admin/structure/menu/add",
        defaults: &[
            ("_entity_form", Str("menu.add")),
            ("_title", Str("Add menu")),
        ],
        requirements: &[("_entity_create_access", "menu")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu.edit_form",
        path: "/admin/structure/menu/manage/{menu}",
        defaults: &[
            ("_entity_form", Str("menu.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\menu_ui\Controller\MenuController::menuTitle"),
            ),
        ],
        requirements: &[("_entity_access", "menu.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu.delete_form",
        path: "/admin/structure/menu/manage/{menu}/delete",
        defaults: &[
            ("_entity_form", Str("menu.delete")),
            ("_title", Str("Delete menu")),
        ],
        requirements: &[("_entity_access", "menu.delete")],
        ..Route::DEFAULT
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.menu.collection",
    def: &[
        ("title", Str("Menus")),
        ("description", Str("Manage menus and menu links.")),
        ("route_name", Str("entity.menu.collection")),
        ("parent", Str("system.admin_structure")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.menu.edit_form",
        def: &[
            ("title", Str("Edit menu")),
            ("route_name", Str("entity.menu.edit_form")),
            ("base_route", Str("entity.menu.edit_form")),
        ],
    },
    Definition {
        id: "entity.menu.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.menu.collection")),
            ("base_route", Str("entity.menu.collection")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "entity.menu.add_link_form",
        def: &[
            ("route_name", Str("entity.menu.add_link_form")),
            ("title", Str("Add link")),
            (
                "class",
                Str(r"\Drupal\Core\Menu\LocalActionWithDestination"),
            ),
            ("appears_on", List(&[Str("entity.menu.edit_form")])),
        ],
    },
    Definition {
        id: "entity.menu.add_form",
        def: &[
            ("route_name", Str("entity.menu.add_form")),
            ("title", Str("Add menu")),
            ("appears_on", List(&[Str("entity.menu.collection")])),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[Definition {
    id: "entity.menu.edit_form",
    def: &[
        ("title", Str("Edit menu")),
        ("route_name", Str("entity.menu.edit_form")),
        ("group", Str("menu")),
    ],
}];
