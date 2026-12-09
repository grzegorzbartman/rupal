//! `standard` (profile): the definitions of Drupal 12.0.0-rc1 `core/profiles/standard`.

use crate::Val::{Int, List, Map, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "standard",
    ExtensionKind::Profile,
    ExtensionPath::Core("profiles/standard"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS);

const INFO: crate::Pairs = &[
    ("name", Str("Standard")),
    ("type", Str("profile")),
    (
        "description",
        Str("Install with commonly used features pre-configured."),
    ),
    ("version", Str("VERSION")),
    (
        "install",
        List(&[
            Str("node"),
            Str("block"),
            Str("breakpoint"),
            Str("ckeditor5"),
            Str("config"),
            Str("contextual"),
            Str("menu_link_content"),
            Str("datetime"),
            Str("block_content"),
            Str("editor"),
            Str("help"),
            Str("image"),
            Str("menu_ui"),
            Str("options"),
            Str("path"),
            Str("page_cache"),
            Str("dynamic_page_cache"),
            Str("big_pipe"),
            Str("taxonomy"),
            Str("dblog"),
            Str("navigation"),
            Str("field_ui"),
            Str("file"),
            Str("views"),
            Str("views_ui"),
            Str("automated_cron"),
            Str("announcements_feed"),
        ]),
    ),
    ("themes", List(&[Str("default_admin")])),
];

const ROUTES: &[Route] = &[Route {
    name: "standard.welcome",
    path: "/admin/welcome",
    defaults: &[
        (
            "_controller",
            Str(r"\Drupal\standard\Controller\WelcomeController::welcome"),
        ),
        ("_title", Str("Welcome to Drupal Core")),
    ],
    requirements: &[
        (
            "_custom_access",
            r"\Drupal\standard\Controller\WelcomeController::access",
        ),
        ("_permission", "access administration pages"),
    ],
    ..Route::DEFAULT
}];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "standard.front_page",
        def: &[
            ("title", Str("Home")),
            ("route_name", Str("<front>")),
            ("menu_name", Str("main")),
        ],
    },
    Definition {
        id: "standard.welcome",
        def: &[
            ("title", Str("Welcome")),
            (
                "description",
                Str("Learn about Drupal Core and Drupal CMS."),
            ),
            ("route_name", Str("standard.welcome")),
            ("parent", Str("system.admin")),
            ("weight", Int(-15)),
            (
                "options",
                Map(&[("icon", Map(&[("icon_id", Str("signpost"))]))]),
            ),
        ],
    },
];
