//! `help` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/help`.

use crate::Val::{Int, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "help",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/help"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_help(HelpHook::Class("HelpHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Help")),
    ("type", Str("module")),
    (
        "description",
        Str("Generates help pages and provides a Help block with page-level help."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "help.main",
        path: "/admin/help",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\help\Controller\HelpController::helpMain"),
            ),
            ("_title", Str("Help")),
        ],
        requirements: &[("_permission", "access help pages")],
        ..Route::DEFAULT
    },
    Route {
        name: "help.page",
        path: "/admin/help/{name}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\help\Controller\HelpController::helpPage"),
            ),
            ("_title", Str("Help")),
        ],
        requirements: &[("_permission", "access help pages")],
        ..Route::DEFAULT
    },
    Route {
        name: "help.help_topic",
        path: "/admin/help/topic/{id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\help\Controller\HelpTopicPluginController::viewHelpTopic"),
        )],
        requirements: &[("_permission", "access help pages")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "access help pages",
    title: "Use help pages",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "help.main",
    def: &[
        ("title", Str("Help")),
        (
            "description",
            Str("Reference for usage, configuration, and modules."),
        ),
        ("route_name", Str("help.main")),
        ("weight", Int(9)),
        ("parent", Str("system.admin")),
    ],
}];
