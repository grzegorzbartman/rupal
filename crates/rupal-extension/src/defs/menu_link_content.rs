//! `menu_link_content` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/menu_link_content`.

use crate::Val::{List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "menu_link_content",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/menu_link_content"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("MenuLinkContentHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Custom Menu Links")),
    ("type", Str("module")),
    ("description", Str("Allows users to create menu links.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:link")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.menu.add_link_form",
        path: "/admin/structure/menu/manage/{menu}/add",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\menu_link_content\Controller\MenuController::addLink"),
            ),
            ("_title", Str("Add menu link")),
        ],
        requirements: &[("_entity_create_access", "menu_link_content")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu_link_content.canonical",
        path: "/admin/structure/menu/item/{menu_link_content}/edit",
        defaults: &[
            ("_entity_form", Str("menu_link_content.default")),
            ("_title", Str("Edit menu link")),
        ],
        requirements: &[("_entity_access", "menu_link_content.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu_link_content.edit_form",
        path: "/admin/structure/menu/item/{menu_link_content}/edit",
        defaults: &[
            ("_entity_form", Str("menu_link_content.default")),
            ("_title", Str("Edit menu link")),
        ],
        requirements: &[("_entity_access", "menu_link_content.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.menu_link_content.delete_form",
        path: "/admin/structure/menu/item/{menu_link_content}/delete",
        defaults: &[
            ("_entity_form", Str("menu_link_content.delete")),
            ("_title", Str("Delete menu link")),
        ],
        requirements: &[("_entity_access", "menu_link_content.delete")],
        ..Route::DEFAULT
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "menu_link_content",
    def: &[
        (
            "class",
            Str(r"\Drupal\menu_link_content\Plugin\Menu\MenuLinkContent"),
        ),
        (
            "form_class",
            Str(r"\Drupal\menu_link_content\Form\MenuLinkContentForm"),
        ),
        (
            "deriver",
            Str(r"\Drupal\menu_link_content\Plugin\Deriver\MenuLinkContentDeriver"),
        ),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "entity.menu_link_content.canonical",
    def: &[
        ("route_name", Str("entity.menu_link_content.canonical")),
        ("base_route", Str("entity.menu_link_content.canonical")),
        ("title", Str("Edit")),
    ],
}];
